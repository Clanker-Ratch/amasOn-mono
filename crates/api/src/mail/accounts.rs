//! Keeps each employee's mailbox password equal to their login password, so
//! the same address and password open the web and a mail client (#551).
//!
//! The mail server gets the Argon2 hash of `app_user.password_hash`, never the
//! password, and the API never learns it. A loop compares the hashes with the
//! ones it last gave the server, so a new employee, a changed or reset
//! password and a deactivated account all reach the server within one
//! interval, whichever service changed the row.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use sqlx::MySqlPool;

use crate::tables::sql;
use mail_service::{Addresses, Mailboxes};

/// How long a password change takes, at most, to reach the mail server.
pub const SYNC_INTERVAL: Duration = Duration::from_secs(30);

/// What each mailbox was last given: the hash, or `None` for no password.
pub type Synced = HashMap<String, Option<String>>;

/// Checks the accounts every [`SYNC_INTERVAL`], from the first moment on.
pub fn spawn_account_sync(
    database: MySqlPool,
    mailboxes: Arc<dyn Mailboxes>,
    addresses: Addresses,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut synced = Synced::new();
        let mut interval = tokio::time::interval(SYNC_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            if let Err(error) =
                sync_accounts(&database, mailboxes.as_ref(), &addresses, &mut synced).await
            {
                eprintln!("mail accounts not synced: {error}");
            }
        }
    })
}

/// One pass. A mailbox that fails is retried on the next pass; the others go
/// on. Returns an error only when the accounts could not be read.
pub async fn sync_accounts(
    database: &MySqlPool,
    mailboxes: &dyn Mailboxes,
    addresses: &Addresses,
    synced: &mut Synced,
) -> Result<(), sqlx::Error> {
    let rows: Vec<(String, Option<String>, bool)> = sqlx::query_as(&sql(
        "SELECT email, password_hash, active FROM {prefix}app_user
         WHERE type IN ('employee', 'admin')",
    ))
    .fetch_all(database)
    .await?;
    let mut wanted: HashMap<String, Option<String>> = HashMap::new();
    for (email, hash, active) in rows {
        let Some(mailbox) = addresses.mailbox(&email) else {
            continue;
        };
        wanted.insert(mailbox, login_hash(active, hash));
    }
    // A mailbox whose address left the database (changed or deleted) keeps no
    // password: only the API opens it from then on.
    for mailbox in synced.keys() {
        wanted.entry(mailbox.clone()).or_insert(None);
    }
    for (mailbox, hash) in wanted {
        if synced.get(&mailbox) == Some(&hash) {
            continue;
        }
        match mailboxes.set_password(&mailbox, hash.clone()).await {
            Ok(()) => {
                synced.insert(mailbox, hash);
            }
            Err(error) => eprintln!("mail password of {mailbox} not set: {}", error.0),
        }
    }
    Ok(())
}

/// The hash the mailbox gets: the login one while the account may log in.
/// Only Argon2id hashes are passed on, the only kind the API writes and
/// checks: anything else would be a password that opens mail but not the web.
fn login_hash(active: bool, hash: Option<String>) -> Option<String> {
    hash.filter(|hash| active && hash.starts_with("$argon2id$"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_active_accounts_with_argon2id_keep_their_hash() {
        let hash = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA".to_owned();
        assert_eq!(login_hash(true, Some(hash.clone())), Some(hash.clone()));
        assert_eq!(login_hash(false, Some(hash)), None);
        assert_eq!(login_hash(true, Some("plain text".to_owned())), None);
        assert_eq!(login_hash(true, None), None);
    }
}
