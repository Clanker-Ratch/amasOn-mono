//! Credential verification for authentication-owned accounts.

use std::sync::LazyLock;

use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};
use sqlx::{MySql, MySqlPool, Transaction};

use domain::{jwt::AccountKind, tables::sql};

const MAX_FAILED_ATTEMPTS: i8 = 5;
const MIN_PASSWORD_CHARS: usize = 10;
/// Argon2 accepts longer input, but a bound keeps hashing cheap to request.
const MAX_PASSWORD_BYTES: usize = 1024;
const SEND_POSITIONS: &str = "tracking.positions.send";

static DUMMY_HASH: LazyLock<String> = LazyLock::new(|| {
    let salt = SaltString::encode_b64(b"amason-dummy-salt").expect("fixed valid salt");
    Argon2::default()
        .hash_password(b"unused dummy credential", &salt)
        .expect("fixed valid dummy credential")
        .to_string()
});

/// Returns the employee's ID if the credentials are valid.
pub async fn authenticate_employee(
    database: &MySqlPool,
    email: &str,
    password: String,
    lock_minutes: u16,
) -> Result<Option<i32>, sqlx::Error> {
    let check = authenticate(database, email, password, lock_minutes, false).await?;
    Ok(check.valid().map(|(id, _)| id))
}

/// Like [`authenticate_employee`], but customers and collaborators can log in
/// too. There is one login for every account, so the kind tells the caller
/// which one it was.
pub async fn authenticate_account(
    database: &MySqlPool,
    email: &str,
    password: String,
    lock_minutes: u16,
) -> Result<Option<(i32, AccountKind)>, sqlx::Error> {
    let check = check_account_login(database, email, password, lock_minutes).await?;
    Ok(check.valid())
}

/// What a login attempt found.
pub enum LoginCheck {
    Valid(i32, AccountKind),
    /// A wrong password or a locked account, with the account when the email
    /// belongs to one that may log in, so the caller can record the attempt.
    Rejected(Option<(i32, AccountKind)>),
}

impl LoginCheck {
    pub fn valid(self) -> Option<(i32, AccountKind)> {
        match self {
            Self::Valid(id, kind) => Some((id, kind)),
            Self::Rejected(_) => None,
        }
    }
}

/// Like [`authenticate_account`], but a rejected attempt keeps the account.
pub async fn check_account_login(
    database: &MySqlPool,
    email: &str,
    password: String,
    lock_minutes: u16,
) -> Result<LoginCheck, sqlx::Error> {
    authenticate(database, email, password, lock_minutes, true).await
}

/// The row lock serializes verification and counter updates for each account.
async fn authenticate(
    database: &MySqlPool,
    email: &str,
    password: String,
    lock_minutes: u16,
    outside_accounts: bool,
) -> Result<LoginCheck, sqlx::Error> {
    let mut transaction = database.begin().await?;
    let record = sqlx::query_as::<_, (i32, String, i8, bool, bool, String)>(&sql(
        "SELECT id, password_hash, failed_attempts, locked_until IS NOT NULL,
                COALESCE(locked_until > UTC_TIMESTAMP(), 0), CAST(type AS CHAR)
         FROM {prefix}app_user
         WHERE email = ? AND active = 1
             AND (type IN ('employee', 'admin')
                 OR (? AND type IN ('customer', 'collaborator')))
         FOR UPDATE",
    ))
    .bind(email)
    .bind(outside_accounts)
    .fetch_optional(&mut *transaction)
    .await?;

    let account_kind = |kind: &str| match kind {
        "customer" => AccountKind::Customer,
        "collaborator" => AccountKind::Collaborator,
        _ => AccountKind::Employee,
    };
    let Some((id, hash, failures, had_lock, false, kind)) = record else {
        transaction.rollback().await?;
        // Use the same verifier for rejected accounts without holding a row lock.
        verify_password(password, None).await?;
        // A locked account is still known, so the attempt can be recorded.
        let locked = record.map(|(id, .., kind)| (id, account_kind(&kind)));
        return Ok(LoginCheck::Rejected(locked));
    };

    let authenticated = verify_password(password, Some(hash)).await?;
    let attempts = if authenticated {
        0
    } else if had_lock {
        1
    } else {
        failures.clamp(0, MAX_FAILED_ATTEMPTS - 1) + 1
    };

    sqlx::query(&sql("UPDATE {prefix}app_user
         SET failed_attempts = ?,
             locked_until = IF(?, TIMESTAMPADD(MINUTE, ?, UTC_TIMESTAMP()), NULL),
             updated_at = UTC_TIMESTAMP()
         WHERE id = ?"))
    .bind(attempts)
    .bind(attempts == MAX_FAILED_ATTEMPTS)
    .bind(lock_minutes)
    .bind(id)
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;

    let kind = account_kind(&kind);
    Ok(if authenticated {
        LoginCheck::Valid(id, kind)
    } else {
        LoginCheck::Rejected(Some((id, kind)))
    })
}

pub async fn active_employee(database: &MySqlPool, user_id: i32) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(&sql("SELECT EXISTS(SELECT 1 FROM {prefix}app_user
         WHERE id = ? AND active = 1 AND type IN ('employee', 'admin'))"))
    .bind(user_id)
    .fetch_one(database)
    .await
}

/// A collaborator account (`app_user` of type `collaborator`) that is active.
pub async fn active_collaborator(database: &MySqlPool, user_id: i32) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(&sql("SELECT EXISTS(SELECT 1 FROM {prefix}app_user
         WHERE id = ? AND active = 1 AND type = 'collaborator')"))
    .bind(user_id)
    .fetch_one(database)
    .await
}

/// A simulator credential is valid only for an active service account that
/// has the positions permission and no other application permission.
pub async fn active_simulator(database: &MySqlPool, user_id: i32) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(&sql("SELECT EXISTS(
            SELECT 1 FROM {prefix}app_user AS u
            JOIN {prefix}user_role AS ur ON ur.user_id = u.id
            JOIN {prefix}role_permission AS rp ON rp.role_id = ur.role_id
            JOIN {prefix}permission AS p ON p.id = rp.permission_id
            WHERE u.id = ? AND u.active = 1 AND u.type = 'service'
            GROUP BY u.id
            HAVING SUM(p.code = ?) > 0 AND SUM(p.code <> ?) = 0
         )"))
    .bind(user_id)
    .bind(SEND_POSITIONS)
    .bind(SEND_POSITIONS)
    .fetch_one(database)
    .await
}

/// Password policy for new users and password changes.
pub fn acceptable_new_password(password: &str) -> bool {
    password.chars().count() >= MIN_PASSWORD_CHARS && password.len() <= MAX_PASSWORD_BYTES
}

/// Hashes a password with Argon2id and a random salt, off the async runtime.
pub async fn hash_password(password: String) -> Result<String, sqlx::Error> {
    tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes(), &SaltString::generate(OsRng))
            .map(|hash| hash.to_string())
    })
    .await
    .map_err(|error| sqlx::Error::Protocol(format!("password hashing task failed: {error}")))?
    .map_err(|error| sqlx::Error::Protocol(format!("password hashing failed: {error}")))
}

pub async fn account_email(database: &MySqlPool, user_id: i32) -> Result<String, sqlx::Error> {
    sqlx::query_scalar(&sql("SELECT email FROM {prefix}app_user WHERE id = ?"))
        .bind(user_id)
        .fetch_one(database)
        .await
}

pub async fn set_password(
    transaction: &mut Transaction<'_, MySql>,
    user_id: i32,
    hash: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(&sql(
        "UPDATE {prefix}app_user SET password_hash = ?, updated_at = UTC_TIMESTAMP() WHERE id = ?",
    ))
    .bind(hash)
    .bind(user_id)
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

pub async fn verify_password(password: String, hash: Option<String>) -> Result<bool, sqlx::Error> {
    tokio::task::spawn_blocking(move || {
        let parsed = hash
            .as_deref()
            .and_then(|hash| PasswordHash::new(hash).ok())
            .filter(|hash| hash.algorithm.as_str() == "argon2id");
        if let Some(parsed) = parsed {
            return Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok();
        }

        let dummy = PasswordHash::new(DUMMY_HASH.as_str()).expect("generated valid dummy hash");
        let _ = Argon2::default().verify_password(password.as_bytes(), &dummy);
        false
    })
    .await
    .map_err(|error| sqlx::Error::Protocol(format!("password verification task failed: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn verifies_argon2id_and_rejects_missing_or_invalid_hashes() {
        let salt = SaltString::encode_b64(b"credential-test-salt").unwrap();
        let hash = Argon2::default()
            .hash_password(b"known password", &salt)
            .unwrap()
            .to_string();

        assert!(
            verify_password("known password".into(), Some(hash.clone()))
                .await
                .unwrap()
        );
        assert!(
            !verify_password("wrong password".into(), Some(hash))
                .await
                .unwrap()
        );
        assert!(
            !verify_password("known password".into(), None)
                .await
                .unwrap()
        );
        assert!(
            !verify_password("known password".into(), Some("broken".into()))
                .await
                .unwrap()
        );

        let hash = hash_password("another password".into()).await.unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert!(
            verify_password("another password".into(), Some(hash))
                .await
                .unwrap()
        );
    }

    #[test]
    fn new_passwords_need_ten_characters_and_at_most_1024_bytes() {
        assert!(!acceptable_new_password("123456789"));
        assert!(acceptable_new_password("1234567890"));
        // Characters, not bytes, count towards the minimum.
        assert!(acceptable_new_password("ñññññññññÑ"));
        assert!(acceptable_new_password(&"a".repeat(1024)));
        assert!(!acceptable_new_password(&"a".repeat(1025)));
    }
}
