//! Who external mail may go to (COM-02).
//!
//! Internal mail has no limit. External mail only goes to accounts
//! registered as collaborators: the `email` of an active `user` whose
//! `type` is `collaborator`. There is no list of approved contacts; the
//! collaborator's account is the approval.

use sqlx::MySqlPool;

use crate::error::AppError;
use crate::tables::sql;

/// Whether `email` belongs to an active collaborator account.
///
/// The comparison ignores case and surrounding spaces, because people type
/// addresses by hand and the mailbox part is case-insensitive in practice.
pub async fn is_collaborator(database: &MySqlPool, email: &str) -> Result<bool, AppError> {
    sqlx::query_scalar(&sql("SELECT EXISTS(SELECT 1 FROM {prefix}app_user
            WHERE LOWER(email) = ? AND active = 1 AND type = 'collaborator')"))
    .bind(email.trim().to_lowercase())
    .fetch_one(database)
    .await
    .map_err(|_| AppError::Internal("Collaborator lookup failed".into()))
}
