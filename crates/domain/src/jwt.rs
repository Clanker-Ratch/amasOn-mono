//! Signed credentials for every kind of account and the position simulator.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};

pub const ACCESS_SECONDS: u64 = 15 * 60;
pub const REFRESH_SECONDS: u64 = 8 * 60 * 60;
/// The simulator token is kept in each environment's secret store, so it
/// must outlive a working day; deactivating the account revokes it.
pub const SIMULATOR_SECONDS: u64 = 30 * 24 * 60 * 60;
const ISSUER: &str = "amason-api";

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    Access,
    Refresh,
    Simulator,
}

/// Which kind of account a token was issued to. Tokens issued before
/// customers existed carry no claim and are employee ones.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    #[default]
    Employee,
    Customer,
    /// An outside driver, pickup point or seller (see `v_collaborator`).
    Collaborator,
}

impl Purpose {
    fn lifetime(self) -> u64 {
        match self {
            Self::Access => ACCESS_SECONDS,
            Self::Refresh => REFRESH_SECONDS,
            Self::Simulator => SIMULATOR_SECONDS,
        }
    }
}

#[derive(Clone)]
pub struct Jwt {
    encode_key: EncodingKey,
    decode_key: DecodingKey,
    validation: Validation,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct AccessGrant {
    pub department_id: Option<i32>,
    pub permissions: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Claims {
    sub: String,
    iss: String,
    exp: u64,
    purpose: Purpose,
    #[serde(default)]
    account: AccountKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    department_id: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    permissions: Option<Vec<String>>,
}

pub struct Session {
    pub user_id: i32,
    pub purpose: Purpose,
    pub account: AccountKind,
    expires_at: u64,
    pub access_grant: Option<AccessGrant>,
}

impl Session {
    /// Access JWTs have a fixed lifetime, including those issued before revocation.
    pub fn access_issued_at(&self) -> u64 {
        self.expires_at.saturating_sub(ACCESS_SECONDS)
    }

    pub fn remaining(&self) -> Duration {
        Duration::from_secs(self.expires_at.saturating_sub(now()))
    }
}

impl Jwt {
    pub fn new(secret: &[u8]) -> Option<Self> {
        if secret.len() < 32 {
            return None;
        }
        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = 0;
        validation.set_issuer(&[ISSUER]);
        validation.set_required_spec_claims(&["sub", "iss", "exp"]);
        Some(Self {
            encode_key: EncodingKey::from_secret(secret),
            decode_key: DecodingKey::from_secret(secret),
            validation,
        })
    }

    /// Issues a token for an employee, an administrator or a service account.
    pub fn issue(&self, user_id: i32, purpose: Purpose) -> jsonwebtoken::errors::Result<String> {
        self.issue_for(user_id, purpose, AccountKind::Employee)
    }

    pub fn issue_for(
        &self,
        user_id: i32,
        purpose: Purpose,
        account: AccountKind,
    ) -> jsonwebtoken::errors::Result<String> {
        self.issue_until(user_id, purpose, account, now() + purpose.lifetime(), None)
    }

    pub fn issue_access(
        &self,
        user_id: i32,
        account: AccountKind,
        grant: AccessGrant,
        grant_checked_at: u64,
    ) -> jsonwebtoken::errors::Result<String> {
        self.issue_until(
            user_id,
            Purpose::Access,
            account,
            grant_checked_at.saturating_add(ACCESS_SECONDS),
            Some(grant),
        )
    }

    fn issue_until(
        &self,
        user_id: i32,
        purpose: Purpose,
        account: AccountKind,
        expires_at: u64,
        grant: Option<AccessGrant>,
    ) -> jsonwebtoken::errors::Result<String> {
        let department_id = grant.as_ref().and_then(|grant| grant.department_id);
        encode(
            &Header::new(Algorithm::HS256),
            &Claims {
                sub: user_id.to_string(),
                iss: ISSUER.to_owned(),
                exp: expires_at,
                purpose,
                account,
                department_id,
                permissions: grant.map(|grant| grant.permissions),
            },
            &self.encode_key,
        )
    }

    pub fn verify(&self, token: &str) -> Option<Session> {
        let claims = decode::<Claims>(token, &self.decode_key, &self.validation)
            .ok()?
            .claims;
        let user_id = claims.sub.parse::<i32>().ok()?;
        (user_id > 0 && claims.exp > now()).then_some(Session {
            user_id,
            purpose: claims.purpose,
            account: claims.account,
            expires_at: claims.exp,
            access_grant: if claims.purpose == Purpose::Access {
                claims.permissions.map(|permissions| AccessGrant {
                    department_id: claims.department_id,
                    permissions,
                })
            } else {
                None
            },
        })
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_signature_lifetimes_and_token_purpose() {
        let jwt = Jwt::new(&[1; 32]).unwrap();
        let other = Jwt::new(&[2; 32]).unwrap();
        assert!(Jwt::new(&[1; 31]).is_none());
        for purpose in [Purpose::Access, Purpose::Refresh, Purpose::Simulator] {
            let token = jwt.issue(42, purpose).unwrap();
            let session = jwt.verify(&token).unwrap();
            assert_eq!(session.user_id, 42);
            assert!(session.purpose == purpose);
            assert!(session.remaining().as_secs() <= purpose.lifetime());
            assert!(session.remaining().as_secs() >= purpose.lifetime() - 2);
            assert!(other.verify(&token).is_none());
        }
        let customer = jwt
            .issue_for(42, Purpose::Access, AccountKind::Customer)
            .unwrap();
        assert_eq!(
            jwt.verify(&customer).unwrap().account,
            AccountKind::Customer
        );
        assert_eq!(
            jwt.verify(&jwt.issue(42, Purpose::Access).unwrap())
                .unwrap()
                .account,
            AccountKind::Employee
        );
        let expired = jwt
            .issue_until(42, Purpose::Access, AccountKind::Employee, now() - 1, None)
            .unwrap();
        assert!(jwt.verify(&expired).is_none());
    }
}
