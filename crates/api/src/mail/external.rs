//! Who external mail may go to and come from (COM-02, #552).
//!
//! Internal mail has no limit. An outside address is allowed when it belongs
//! to an active collaborator or customer account (the account is the
//! approval, so customers can still answer their invoices) or when the
//! administrator put it, or its whole domain, on the allowlist. The
//! same rule applies to the web, to mail clients and to incoming mail.
//!
//! The allowlist lives in `setting`, one row per entry under the key
//! `mail.allow:<entry>`, so it needs no table of its own.

use sqlx::MySqlPool;

use crate::error::AppError;
use crate::tables::sql;

/// Prefix of the `setting` keys that hold the allowlist.
pub(crate) const ALLOW_KEY: &str = "mail.allow:";
/// `setting.setting_key` is `VARCHAR(80)`: what is left after the prefix.
const MAX_ENTRY: usize = 80 - ALLOW_KEY.len();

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

/// Whether mail may be exchanged with the outside address `email`: an active
/// collaborator or customer, the exact address on the allowlist, or its domain.
pub(crate) async fn is_allowed(database: &MySqlPool, email: &str) -> Result<bool, AppError> {
    let email = email.trim().to_lowercase();
    let Some((_, domain)) = email.rsplit_once('@') else {
        return Ok(false);
    };
    let listed: bool = sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}setting WHERE setting_key IN (?, ?))",
    ))
    .bind(format!("{ALLOW_KEY}{email}"))
    .bind(format!("{ALLOW_KEY}{domain}"))
    .fetch_one(database)
    .await
    .map_err(|_| AppError::Internal("Mail allowlist lookup failed".into()))?;
    if listed {
        return Ok(true);
    }
    sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}app_user
            WHERE LOWER(email) = ? AND active = 1 AND type IN ('collaborator', 'customer'))",
    ))
    .bind(&email)
    .fetch_one(database)
    .await
    .map_err(|_| AppError::Internal("Account lookup failed".into()))
}

/// An allowlist entry: a whole domain (`partner.com`) or one address
/// (`ana@partner.com`), in lower case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry(String);

impl Entry {
    /// Checks and normalizes what the administrator typed. A leading `@`
    /// (`@partner.com`) is read as the domain, as mail clients write it.
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        let entry = raw.trim().to_lowercase();
        // Only `@domain` drops its `@`: `@ana@partner.com` is a typo.
        let entry = match entry.strip_prefix('@') {
            Some(domain) if !domain.contains('@') => domain.to_owned(),
            Some(_) => return None,
            None => entry,
        };
        if entry.is_empty() || entry.len() > MAX_ENTRY {
            return None;
        }
        let domain = match entry.rsplit_once('@') {
            Some((local, domain)) => {
                // The usual characters of a mailbox name; anything else is
                // more likely a typo than a real address.
                let local_ok = !local.is_empty()
                    && !local.starts_with('.')
                    && !local.ends_with('.')
                    && local
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "._%+-'".contains(c));
                if !local_ok {
                    return None;
                }
                domain
            }
            None => &entry,
        };
        let labels: Vec<&str> = domain.split('.').collect();
        let domain_ok = labels.len() >= 2
            && labels.iter().all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            });
        domain_ok.then_some(Self(entry))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// The domain the entry names or belongs to.
    pub(crate) fn domain(&self) -> &str {
        self.0
            .rsplit_once('@')
            .map_or(&self.0, |(_, domain)| domain)
    }

    pub(crate) fn is_domain(&self) -> bool {
        !self.0.contains('@')
    }

    pub(crate) fn key(&self) -> String {
        format!("{ALLOW_KEY}{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_domains_or_addresses_in_lower_case() {
        let domain = Entry::parse("  @Partner.COM ").unwrap();
        assert_eq!((domain.as_str(), domain.is_domain()), ("partner.com", true));
        let address = Entry::parse("Ana.Ruiz+offers@mail.partner.com").unwrap();
        assert_eq!(address.as_str(), "ana.ruiz+offers@mail.partner.com");
        assert_eq!(address.domain(), "mail.partner.com");
        assert!(!address.is_domain());
        assert_eq!(address.key(), "mail.allow:ana.ruiz+offers@mail.partner.com");
    }

    #[test]
    fn malformed_entries_are_refused() {
        for raw in [
            "",
            "@",
            "localhost",
            "partner..com",
            "-partner.com",
            "ana@",
            "@ana@partner.com",
            "a b@partner.com",
            ".ana@partner.com",
            "ana@partner_com.com",
            "ana@partner.com;drop",
        ] {
            assert!(Entry::parse(raw).is_none(), "{raw}");
        }
        // Labels have at most 63 characters, so the longest entry has two.
        let longest = format!("{}.{}.com", "a".repeat(30), "b".repeat(MAX_ENTRY - 35));
        assert!(Entry::parse(&longest).is_some());
        assert!(Entry::parse(&format!("a{longest}")).is_none());
    }
}
