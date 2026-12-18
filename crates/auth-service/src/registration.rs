//! Customer account storage. The caller owns the registration transaction.

use domain::tables::sql;
use sqlx::{MySql, Transaction};

pub async fn insert_customer_account(
    transaction: &mut Transaction<'_, MySql>,
    email: &str,
    password_hash: &str,
    name: &str,
    last_name: Option<&str>,
    phone: Option<&str>,
    active: bool,
) -> Result<i32, sqlx::Error> {
    let user = sqlx::query(&sql(
        "INSERT INTO {prefix}app_user
         (email, password_hash, name, last_name, phone, type, is_department_head,
          active, failed_attempts, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, 'customer', 0, ?, 0, UTC_TIMESTAMP(), UTC_TIMESTAMP())",
    ))
    .bind(email)
    .bind(password_hash)
    .bind(name)
    .bind(last_name)
    .bind(phone)
    .bind(active)
    .execute(&mut **transaction)
    .await?;
    i32::try_from(user.last_insert_id())
        .map_err(|_| sqlx::Error::Protocol("Invalid inserted user ID".into()))
}
