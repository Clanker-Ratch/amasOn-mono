//! Shared rules for the document API and the FTPS server.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessLevel {
    View,
    Edit,
    Owner,
}

impl AccessLevel {
    pub fn value(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::Edit => "edit",
            Self::Owner => "owner",
        }
    }

    pub fn from_rank(rank: i32) -> Option<Self> {
        match rank {
            1 => Some(Self::View),
            2 => Some(Self::Edit),
            3 => Some(Self::Owner),
            _ => None,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "view" => Some(Self::View),
            "edit" => Some(Self::Edit),
            "owner" => Some(Self::Owner),
            _ => None,
        }
    }

    /// Listing and reading require any grant. Creating or uploading requires edit.
    pub fn can_write(self) -> bool {
        self >= Self::Edit
    }

    /// Renaming, moving and removing metadata or file content follow the same rule.
    pub fn can_change(self, user_id: i32, owner_id: i32) -> bool {
        self == Self::Owner || (self == Self::Edit && user_id == owner_id)
    }
}

/// The owner of a private drive and administrators of shared drives always have
/// full control. A private drive stays hidden from an administrator unless shared.
pub fn controls_drive(user_id: i32, administrator: bool, drive_owner: Option<i32>) -> bool {
    drive_owner == Some(user_id) || (drive_owner.is_none() && administrator)
}

/// Resolve an otherwise visible document using its own grants when it has them.
/// A folder owner can change visible children. An unshared private file still
/// has no level.
pub fn document_level(
    folder: Option<AccessLevel>,
    own: Option<AccessLevel>,
    has_own_grants: bool,
) -> Option<AccessLevel> {
    let level = if has_own_grants { own } else { folder }?;
    Some(if folder == Some(AccessLevel::Owner) {
        AccessLevel::Owner
    } else {
        level
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_only_changes_owned_items() {
        for (level, write, own, other) in [
            (AccessLevel::View, false, false, false),
            (AccessLevel::Edit, true, true, false),
            (AccessLevel::Owner, true, true, true),
        ] {
            assert_eq!(level.can_write(), write);
            assert_eq!(level.can_change(1, 1), own);
            assert_eq!(level.can_change(1, 2), other);
            assert_eq!(AccessLevel::parse(level.value()), Some(level));
        }
        assert_eq!(AccessLevel::parse("none"), None);
        assert_eq!(AccessLevel::from_rank(0), None);
        assert_eq!(AccessLevel::from_rank(3), Some(AccessLevel::Owner));
    }

    #[test]
    fn documents_keep_specific_grants_and_drive_privacy() {
        use AccessLevel::{Edit, Owner, View};
        assert_eq!(document_level(Some(Edit), Some(View), true), Some(View));
        assert_eq!(document_level(Some(Owner), Some(View), true), Some(Owner));
        assert_eq!(document_level(Some(Edit), None, true), None);
        assert_eq!(document_level(None, Some(Owner), true), Some(Owner));
        assert_eq!(document_level(None, None, true), None);
        assert!(controls_drive(1, false, Some(1)));
        assert!(controls_drive(1, true, None));
        assert!(!controls_drive(1, true, Some(2)));
    }
}
