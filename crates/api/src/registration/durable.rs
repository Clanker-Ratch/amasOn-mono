//! Durable registration coordinated through the shared JetStream outbox.

use std::time::Duration;

use auth_service::{credentials::verify_password, registration::insert_customer_account};
use domain::events::{CustomerProvision, DomainEvent, StoredEvent};
use sha2::{Digest, Sha256};
use sqlx::{MySql, MySqlPool, Transaction};

use crate::{AppState, error::AppError, events::EventBus, tables::sql};

use super::{Registered, conflict, failed, hash_password, registration_error};

pub(super) struct AccountDetails<'a> {
    pub name: &'a str,
    pub last_name: Option<&'a str>,
    pub customer: CustomerProvision,
}

const WAIT: Duration = Duration::from_secs(8);
const POLL: Duration = Duration::from_millis(150);

pub(super) async fn register(
    state: &AppState,
    details: AccountDetails<'_>,
    password: String,
) -> Result<Registered, AppError> {
    let customer = &details.customer;
    let canonical = serde_json::to_vec(&(details.name, details.last_name, customer))
        .map_err(|_| AppError::Internal("Could not encode registration details".into()))?;
    let digest = Sha256::digest(&canonical);
    let pool = &state.database;
    let existing: Option<(i32, String, Option<Vec<u8>>)> =
        sqlx::query_as(&sql("SELECT u.id, u.password_hash, r.request_digest
         FROM {prefix}app_user u LEFT JOIN {prefix}auth_registration r ON r.user_id=u.id
         WHERE u.email=?"))
        .bind(&customer.email)
        .fetch_optional(pool)
        .await
        .map_err(failed)?;
    let user_id = if let Some((id, hash, saved)) = existing {
        if saved.as_deref() != Some(&digest[..])
            || !verify_password(password, Some(hash))
                .await
                .map_err(failed)?
        {
            return Err(conflict());
        }
        id
    } else {
        let hash = hash_password(password).await.map_err(failed)?;
        let mut tx = pool.begin().await.map_err(failed)?;
        let id = insert_customer_account(
            &mut tx,
            &customer.email,
            &hash,
            details.name,
            details.last_name,
            customer.phone.as_deref(),
            false,
        )
        .await
        .map_err(registration_error)?;
        sqlx::query(&sql(
            "INSERT INTO {prefix}auth_registration (user_id, request_digest) VALUES (?,?)",
        ))
        .bind(id)
        .bind(&digest[..])
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
        let request = DomainEvent::CustomerProvisionRequested {
            user_id: id,
            customer: customer.clone(),
        };
        state.events.stage(&mut *tx, None, request).await?;
        tx.commit().await.map_err(failed)?;
        id
    };

    let result = tokio::time::timeout(WAIT, async {
        loop {
            let (status, customer_id): (String, Option<i32>) = sqlx::query_as(&sql(
                "SELECT CAST(status AS CHAR), customer_id FROM {prefix}auth_registration WHERE user_id=?",
            ))
            .bind(user_id)
            .fetch_one(pool)
            .await
            .map_err(failed)?;
            match (status.as_str(), customer_id) {
                ("confirmed", Some(customer_id)) => return Ok(customer_id),
                ("rejected", _) => return Err(conflict()),
                _ => tokio::time::sleep(POLL).await,
            }
        }
    })
    .await
    .map_err(|_| AppError::Unavailable {
        code: "REGISTRATION_PENDING",
        message: "Registration is still pending. Retry with the same details.",
    })??;
    Ok(Registered {
        user_id,
        customer_id: result,
        email: customer.email.clone(),
    })
}

/// Runs on the customer owner. Inserts only the customer and the outcome.
async fn provision(
    tx: &mut Transaction<'_, MySql>,
    events: &EventBus,
    user_id: i32,
    customer: CustomerProvision,
) -> Result<(), AppError> {
    let existing: Option<i32> = sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}customer WHERE user_id=? FOR UPDATE",
    ))
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(failed)?;
    let customer_id = if let Some(id) = existing {
        Some(id)
    } else {
        let result = sqlx::query(&sql("INSERT INTO {prefix}customer
             (type, tax_id, name, email, phone, user_id, active, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, 1, UTC_TIMESTAMP(), UTC_TIMESTAMP())"))
        .bind(customer.kind)
        .bind(customer.tax_id)
        .bind(customer.name)
        .bind(customer.email)
        .bind(customer.phone)
        .bind(user_id)
        .execute(&mut **tx)
        .await;
        match result {
            Ok(row) => Some(
                i32::try_from(row.last_insert_id())
                    .map_err(|_| AppError::Internal("Invalid inserted customer ID".into()))?,
            ),
            Err(error)
                if error
                    .as_database_error()
                    .is_some_and(|e| e.is_unique_violation()) =>
            {
                None
            }
            Err(error) => return Err(failed(error)),
        }
    };
    events
        .stage(
            &mut **tx,
            None,
            DomainEvent::CustomerProvisionFinished {
                user_id,
                customer_id,
            },
        )
        .await?;
    Ok(())
}

/// Runs on the account owner. A rejected request frees the email reservation.
async fn finish(
    tx: &mut Transaction<'_, MySql>,
    user_id: i32,
    customer_id: Option<i32>,
    split: bool,
) -> Result<(), AppError> {
    let status = if customer_id.is_some() {
        "confirmed"
    } else {
        "rejected"
    };
    let change = sqlx::query(&sql(
        "UPDATE {prefix}auth_registration SET status=?, customer_id=? WHERE user_id=? AND status='pending'",
    ))
    .bind(status)
    .bind(customer_id)
    .bind(user_id)
    .execute(&mut **tx)
    .await
    .map_err(failed)?;
    if change.rows_affected() != 0 {
        if customer_id.is_some() && split {
            sqlx::query(&sql(
                "INSERT INTO {prefix}auth_customer_access (user_id,customer_active) VALUES (?,1)
                 ON DUPLICATE KEY UPDATE customer_active=1",
            ))
            .bind(user_id)
            .execute(&mut **tx)
            .await
            .map_err(failed)?;
        }
        let statement = if customer_id.is_some() {
            "UPDATE {prefix}app_user SET active=1, updated_at=UTC_TIMESTAMP() WHERE id=? AND type='customer'"
        } else {
            "DELETE FROM {prefix}app_user WHERE id=? AND type='customer' AND active=0"
        };
        sqlx::query(&sql(statement))
            .bind(user_id)
            .execute(&mut **tx)
            .await
            .map_err(failed)?;
    }
    Ok(())
}

pub(crate) async fn handle(
    database: &MySqlPool,
    events: &EventBus,
    stored: StoredEvent,
) -> Result<(), AppError> {
    let consumer = match &stored.envelope.event {
        DomainEvent::CustomerProvisionRequested { .. } => "management-registration",
        DomainEvent::CustomerProvisionFinished { .. } => "auth-registration",
        _ => return Ok(()),
    };
    let mut tx = database.begin().await.map_err(failed)?;
    let receipt = sqlx::query(&sql(
        "INSERT IGNORE INTO {prefix}event_receipt (consumer, event_id) VALUES (?,?)",
    ))
    .bind(consumer)
    .bind(stored.id)
    .execute(&mut *tx)
    .await
    .map_err(failed)?;
    if receipt.rows_affected() != 0 {
        match stored.envelope.event {
            DomainEvent::CustomerProvisionRequested { user_id, customer } => {
                provision(&mut tx, events, user_id, customer).await?;
            }
            DomainEvent::CustomerProvisionFinished {
                user_id,
                customer_id,
            } => {
                finish(&mut tx, user_id, customer_id, events.split()).await?;
            }
            _ => {}
        }
    }
    tx.commit().await.map_err(failed)?;
    Ok(())
}
