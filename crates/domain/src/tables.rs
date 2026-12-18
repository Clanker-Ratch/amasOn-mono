//! Table names of the environment (ADR 0007).
//!
//! Dev and prod share one database, so each environment puts its own prefix
//! before the table names. Queries put `{prefix}` before the table and go through
//! [`sql`].

use std::sync::OnceLock;

const PLACEHOLDER: &str = "{prefix}";
/// Used only when nobody set a prefix, as in the tests: `main` always sets it.
/// It is the dev one so that a mistake never reaches the prod tables.
const FALLBACK: &str = "dev_";

static PREFIX: OnceLock<String> = OnceLock::new();

/// Fixes the prefix for the whole process. Empty is valid: prod has none.
pub fn set_prefix(prefix: &str) -> Result<(), &'static str> {
    if !is_valid(prefix) {
        return Err("DB_TABLE_PREFIX can only contain ASCII letters, digits and underscores");
    }
    PREFIX
        .set(prefix.to_owned())
        .map_err(|_| "The table prefix was already set")
}

/// Replaces every `{prefix}` of a query with the prefix of this environment.
pub fn sql(query: &str) -> String {
    with_prefix(query, PREFIX.get().map_or(FALLBACK, String::as_str))
}

fn with_prefix(query: &str, prefix: &str) -> String {
    query.replace(PLACEHOLDER, prefix)
}

/// The prefix becomes part of the SQL text, where it cannot be a bound value.
fn is_valid(prefix: &str) -> bool {
    prefix
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUERY: &str = concat!(
        "SELECT 1 FROM {prefix}",
        "first_fixture JOIN {prefix}",
        "second_fixture"
    );

    #[test]
    fn puts_the_prefix_before_every_table() {
        assert_eq!(
            with_prefix(QUERY, "dev_"),
            "SELECT 1 FROM dev_first_fixture JOIN dev_second_fixture"
        );
    }

    #[test]
    fn an_empty_prefix_leaves_the_plain_names() {
        assert_eq!(
            with_prefix(QUERY, ""),
            "SELECT 1 FROM first_fixture JOIN second_fixture"
        );
    }

    #[test]
    fn rejects_a_prefix_that_could_change_the_query() {
        assert!(is_valid(""));
        assert!(is_valid("dev_"));
        for prefix in ["dev-", "dev ", "`", "x; DROP TABLE y", "dév_"] {
            assert!(!is_valid(prefix), "{prefix}");
        }
    }
}
