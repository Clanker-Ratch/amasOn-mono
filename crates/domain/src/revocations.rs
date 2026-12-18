//! A local cutoff for each account whose access tokens were invalidated.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{
    events::{DomainEvent, EventEnvelope},
    jwt::{ACCESS_SECONDS, Purpose, Session},
};

#[derive(Clone, Default)]
pub struct Revocations(Arc<Mutex<HashMap<i32, u64>>>);

impl Revocations {
    pub fn apply(&self, envelope: &EventEnvelope) {
        let user_id = match envelope.event {
            DomainEvent::UserDisabled { user_id } | DomainEvent::PermissionsChanged { user_id } => {
                user_id
            }
            _ => return,
        };
        let Ok(at) = u64::try_from(envelope.occurred_at.timestamp()) else {
            return;
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let mut cutoffs = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        cutoffs.retain(|_, cutoff| cutoff.saturating_add(ACCESS_SECONDS) > now);
        if at.saturating_add(ACCESS_SECONDS) > now {
            let cutoff = cutoffs.entry(user_id).or_insert(at);
            *cutoff = (*cutoff).max(at);
        }
    }

    pub fn rejects(&self, session: &Session) -> bool {
        session.purpose == Purpose::Access
            && self
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&session.user_id)
                .is_some_and(|&cutoff| session.access_issued_at() <= cutoff)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jwt::{AccessGrant, AccountKind, Jwt};
    use chrono::{DateTime, Utc};

    #[test]
    fn replay_cannot_restore_an_old_access_token() {
        let jwt = Jwt::new(&[1; 32]).unwrap();
        let now = crate::jwt::now();
        let access = |user, at| {
            let token = jwt
                .issue_access(user, AccountKind::Employee, AccessGrant::default(), at)
                .unwrap();
            jwt.verify(&token).unwrap()
        };
        let revoke = |user_id, at| {
            EventEnvelope::new(
                DomainEvent::PermissionsChanged { user_id },
                None,
                DateTime::<Utc>::from_timestamp(at as i64, 0).unwrap(),
            )
        };

        let cache = Revocations::default();
        cache.apply(&revoke(7, now - 2));
        cache.apply(&revoke(7, now - 5));
        assert!(cache.rejects(&access(7, now - 3)));
        assert!(cache.rejects(&access(7, now - 2)));
        assert!(!cache.rejects(&access(7, now - 1)));
        assert!(!cache.rejects(&access(8, now - 3)));
    }
}
