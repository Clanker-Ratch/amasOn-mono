//! The FTPS server of the documents (#548): employees log in with their own
//! user and password from any FTP client and find there the same folders,
//! files and permissions as in Documents (`documents::ftp`). It runs as its
//! own process of this binary (`api --ftp-service`), like the authentication
//! service, so it shares the rules without copying them.
//!
//! Explicit TLS is required on the control and data connections whenever a
//! certificate is configured, so passwords never travel in clear. Anonymous
//! logins are refused. Every login, logout and failed login is written to the
//! audit log, and the tree writes every operation and refusal.

use std::{
    fmt::{self, Debug, Display},
    io::Cursor,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use async_trait::async_trait;
use auth_service::{
    credentials::authenticate_employee,
    sessions::{LOCK_MINUTES, StaffDomains, staff_email},
};
use files_service::{MAX_FILE_BYTES, Storage};
use libunftp::{
    ServerBuilder,
    notification::{EventMeta, PresenceEvent, PresenceListener},
    options::{FtpsRequired, PassiveHost},
};
use serde_json::json;
use sqlx::MySqlPool;
use tokio::io::{AsyncRead, AsyncReadExt};
use unftp_core::{
    auth::{
        AuthenticationError, Authenticator, Credentials, Principal, UserDetail, UserDetailError,
        UserDetailProvider,
    },
    storage::{Error, ErrorKind, Fileinfo, Metadata, Result, StorageBackend},
};

use crate::documents::ftp::{DocumentTree, Entry, Kind, TreeError};
use crate::tables::sql;

/// The settings of the server, from the environment.
pub struct FtpConfig {
    /// `FTP_BIND_ADDR`, `0.0.0.0:21` by default.
    pub bind: String,
    /// `FTP_PASSIVE_PORTS` (`30000-30009`): the data ports the firewall opens.
    pub passive_ports: std::ops::RangeInclusive<u16>,
    /// `FTP_PASSIVE_HOST`: the public IP or name clients connect back to.
    /// Unset: the address the client reached.
    pub passive_host: Option<String>,
    /// `FTP_TLS_CERT` and `FTP_TLS_KEY`, PEM files. Without them the server
    /// only accepts plain FTP, which is for local development.
    pub tls: Option<(PathBuf, PathBuf)>,
}

impl FtpConfig {
    pub fn from_env() -> std::result::Result<Self, String> {
        let var = |name: &str| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.trim().is_empty())
        };
        let passive_ports = match var("FTP_PASSIVE_PORTS") {
            Some(range) => {
                let (low, high) = range
                    .split_once('-')
                    .ok_or("FTP_PASSIVE_PORTS must look like 30000-30009")?;
                let low: u16 = low
                    .trim()
                    .parse()
                    .map_err(|_| "invalid FTP_PASSIVE_PORTS")?;
                let high: u16 = high
                    .trim()
                    .parse()
                    .map_err(|_| "invalid FTP_PASSIVE_PORTS")?;
                if low == 0 || low > high {
                    return Err("invalid FTP_PASSIVE_PORTS".into());
                }
                low..=high
            }
            None => 30000..=30009,
        };
        let tls = match (var("FTP_TLS_CERT"), var("FTP_TLS_KEY")) {
            (Some(cert), Some(key)) => Some((PathBuf::from(cert), PathBuf::from(key))),
            (None, None) => None,
            _ => return Err("set both FTP_TLS_CERT and FTP_TLS_KEY, or neither".into()),
        };
        Ok(Self {
            bind: var("FTP_BIND_ADDR").unwrap_or_else(|| "0.0.0.0:21".to_owned()),
            passive_ports,
            passive_host: var("FTP_PASSIVE_HOST"),
            tls,
        })
    }
}

/// An employee logged in to the FTP server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FtpUser {
    pub id: i32,
}

impl Display for FtpUser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "user {}", self.id)
    }
}

impl UserDetail for FtpUser {}

/// Checks the app's user and password, with the same lock after failed
/// attempts as `POST /auth/login`. Only employees and administrators have
/// documents, so only they log in.
#[derive(Debug)]
pub struct AppAuthenticator {
    database: MySqlPool,
}

/// The audit entry of a session: `login`, `login_failed` or `logout`.
async fn audit_session(database: &MySqlPool, user: i32, action: &str) {
    let result = sqlx::query(&sql(
        "INSERT INTO {prefix}audit_log (user_id, action, entity, entity_id, data_after, occurred_at)
         VALUES (?, ?, 'user', ?, ?, UTC_TIMESTAMP(3))",
    ))
    .bind(user)
    .bind(action)
    .bind(user)
    .bind(json!({"channel": "ftp"}).to_string())
    .execute(database)
    .await;
    if let Err(error) = result {
        eprintln!("FTP {action} not audited: {error}");
    }
}

#[async_trait]
impl Authenticator for AppAuthenticator {
    async fn authenticate(
        &self,
        username: &str,
        credentials: &Credentials,
    ) -> std::result::Result<Principal, AuthenticationError> {
        let login = username.trim();
        if login.is_empty() || login.len() > 150 || login.eq_ignore_ascii_case("anonymous") {
            return Err(AuthenticationError::BadUser);
        }
        let Some(password) = credentials.password.clone().filter(|p| !p.is_empty()) else {
            return Err(AuthenticationError::BadPassword);
        };
        if password.len() > 1024 {
            return Err(AuthenticationError::BadPassword);
        }
        // `ana`, `ana@<mail domain>` or the address in the database.
        let email =
            staff_email(login, &StaffDomains::from_env()).unwrap_or_else(|| login.to_lowercase());
        let id = authenticate_employee(&self.database, &email, password, LOCK_MINUTES)
            .await
            .map_err(|error| AuthenticationError::ImplPropagated(error.to_string(), None))?;
        match id {
            Some(id) => {
                audit_session(&self.database, id, "login").await;
                Ok(Principal {
                    username: id.to_string(),
                })
            }
            None => {
                // A known employee's failed attempt counts and is audited;
                // an unknown name has nobody to write it for.
                if let Some(id) = employee_id(&self.database, login).await {
                    audit_session(&self.database, id, "login_failed").await;
                }
                Err(AuthenticationError::BadPassword)
            }
        }
    }
}

#[derive(Debug)]
struct Users;

#[async_trait]
impl UserDetailProvider for Users {
    type User = FtpUser;

    async fn provide_user_detail(
        &self,
        principal: &Principal,
    ) -> std::result::Result<FtpUser, UserDetailError> {
        principal
            .username
            .parse()
            .map(|id| FtpUser { id })
            .map_err(|_| UserDetailError::UserNotFound {
                username: principal.username.clone(),
            })
    }
}

/// Writes `logout` when a session that logged in ends. The server names the
/// session by the login the client typed, so it is resolved as at login.
#[derive(Debug)]
struct Sessions {
    database: MySqlPool,
    open: std::sync::Mutex<std::collections::HashSet<String>>,
}

/// The id of an active employee or administrator from what they typed.
async fn employee_id(database: &MySqlPool, login: &str) -> Option<i32> {
    let email = staff_email(login, &StaffDomains::from_env())
        .unwrap_or_else(|| login.trim().to_lowercase());
    sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}app_user WHERE email = ? AND type IN ('employee', 'admin')",
    ))
    .bind(&email)
    .fetch_optional(database)
    .await
    .ok()
    .flatten()
}

#[async_trait]
impl PresenceListener for Sessions {
    async fn receive_presence_event(&self, event: PresenceEvent, meta: EventMeta) {
        // The lock is never held across an await.
        let ended = {
            let mut open = self
                .open
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            match event {
                PresenceEvent::LoggedIn => {
                    open.insert(meta.trace_id);
                    false
                }
                PresenceEvent::LoggedOut => open.remove(&meta.trace_id),
            }
        };
        if ended && let Some(id) = employee_id(&self.database, &meta.username).await {
            audit_session(&self.database, id, "logout").await;
        }
    }
}

#[derive(Debug, Clone)]
pub struct Meta {
    size: u64,
    folder: bool,
    modified: i64,
}

impl Metadata for Meta {
    fn len(&self) -> u64 {
        self.size
    }
    fn is_dir(&self) -> bool {
        self.folder
    }
    fn is_file(&self) -> bool {
        !self.folder
    }
    fn is_symlink(&self) -> bool {
        false
    }
    fn modified(&self) -> Result<SystemTime> {
        let seconds = u64::try_from(self.modified).unwrap_or(0);
        Ok(UNIX_EPOCH + Duration::from_secs(seconds))
    }
    fn gid(&self) -> u32 {
        0
    }
    fn uid(&self) -> u32 {
        0
    }
}

/// The FTP side of `DocumentTree`.
#[derive(Clone)]
pub struct Documents {
    database: MySqlPool,
    storage: Storage,
}

impl Debug for Documents {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Documents")
    }
}

impl Documents {
    pub fn new(database: MySqlPool, storage: Storage) -> Self {
        Self { database, storage }
    }

    fn tree(&self, user: &FtpUser) -> DocumentTree {
        DocumentTree::new(self.database.clone(), self.storage.clone(), user.id)
    }

    /// The answer of a tree operation for the client. A refusal goes to the
    /// audit log here, once the operation's transaction is over: inside it,
    /// the user's row is locked and the log's foreign key to it would wait
    /// for that same transaction.
    async fn checked<T>(
        &self,
        user: &FtpUser,
        result: std::result::Result<T, TreeError>,
    ) -> Result<T> {
        if let Err(TreeError::Denied(Some(refusal))) = &result {
            let detail =
                json!({"channel": "ftp", "operation": refusal.operation, "path": refusal.path});
            if let Err(error) = crate::audit::record_unnumbered(
                &self.database,
                user.id,
                "denied",
                "document",
                detail,
            )
            .await
            {
                eprintln!("refused FTP operation not audited: {error:?}");
            }
        }
        result.map_err(ftp_error)
    }
}

fn text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn ftp_error(error: TreeError) -> Error {
    match error {
        TreeError::NotFound => ErrorKind::PermanentFileNotAvailable.into(),
        TreeError::Denied(_) => ErrorKind::PermissionDenied.into(),
        TreeError::Invalid(why) => Error::new(ErrorKind::FileNameNotAllowedError, why),
        TreeError::Internal(why) => {
            eprintln!("FTP storage error: {why}");
            ErrorKind::LocalError.into()
        }
    }
}

#[async_trait]
impl StorageBackend<FtpUser> for Documents {
    type Metadata = Meta;

    fn name(&self) -> &str {
        "amasOn documents"
    }

    async fn metadata<P: AsRef<Path> + Send + Debug>(
        &self,
        user: &FtpUser,
        path: P,
    ) -> Result<Meta> {
        let stat = self
            .checked(user, self.tree(user).stat(&text(path.as_ref())).await)
            .await?;
        Ok(match stat {
            Some((size, modified)) => Meta {
                size,
                folder: false,
                modified,
            },
            None => Meta {
                size: 0,
                folder: true,
                modified: 0,
            },
        })
    }

    async fn list<P: AsRef<Path> + Send + Debug>(
        &self,
        user: &FtpUser,
        path: P,
    ) -> Result<Vec<Fileinfo<PathBuf, Meta>>> {
        let entries = self
            .checked(user, self.tree(user).list(&text(path.as_ref())).await)
            .await?;
        Ok(entries
            .into_iter()
            .map(|Entry { name, kind }| Fileinfo {
                path: PathBuf::from(name),
                metadata: match kind {
                    Kind::Folder => Meta {
                        size: 0,
                        folder: true,
                        modified: 0,
                    },
                    Kind::File { size, modified } => Meta {
                        size,
                        folder: false,
                        modified,
                    },
                },
            })
            .collect())
    }

    async fn get<P: AsRef<Path> + Send + Debug>(
        &self,
        user: &FtpUser,
        path: P,
        start_pos: u64,
    ) -> Result<Box<dyn AsyncRead + Send + Sync + Unpin>> {
        let bytes = self
            .checked(user, self.tree(user).read(&text(path.as_ref())).await)
            .await?;
        let start = usize::try_from(start_pos)
            .unwrap_or(usize::MAX)
            .min(bytes.len());
        Ok(Box::new(Cursor::new(bytes[start..].to_vec())))
    }

    async fn put<P: AsRef<Path> + Send + Debug, R: AsyncRead + Send + Sync + Unpin + 'static>(
        &self,
        user: &FtpUser,
        input: R,
        path: P,
        start_pos: u64,
    ) -> Result<u64> {
        if start_pos > 0 {
            // A file is stored whole, as in the web: no resumed uploads.
            return Err(ErrorKind::CommandNotImplemented.into());
        }
        // One byte more than allowed tells a file that is too large.
        let mut bytes = Vec::new();
        input
            .take(MAX_FILE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| Error::from(ErrorKind::ConnectionClosed))?;
        if bytes.len() > MAX_FILE_BYTES {
            return Err(Error::new(
                ErrorKind::ExceededStorageAllocationError,
                "files are at most 10 MiB",
            ));
        }
        let written = bytes.len() as u64;
        self.checked(
            user,
            self.tree(user).write(&text(path.as_ref()), bytes).await,
        )
        .await?;
        Ok(written)
    }

    async fn del<P: AsRef<Path> + Send + Debug>(&self, user: &FtpUser, path: P) -> Result<()> {
        self.checked(
            user,
            self.tree(user).delete_file(&text(path.as_ref())).await,
        )
        .await
    }

    async fn mkd<P: AsRef<Path> + Send + Debug>(&self, user: &FtpUser, path: P) -> Result<()> {
        self.checked(
            user,
            self.tree(user).create_folder(&text(path.as_ref())).await,
        )
        .await
    }

    async fn rename<P: AsRef<Path> + Send + Debug>(
        &self,
        user: &FtpUser,
        from: P,
        to: P,
    ) -> Result<()> {
        self.checked(
            user,
            self.tree(user)
                .rename(&text(from.as_ref()), &text(to.as_ref()))
                .await,
        )
        .await
    }

    async fn rmd<P: AsRef<Path> + Send + Debug>(&self, user: &FtpUser, path: P) -> Result<()> {
        self.checked(
            user,
            self.tree(user).delete_folder(&text(path.as_ref())).await,
        )
        .await
    }

    async fn cwd<P: AsRef<Path> + Send + Debug>(&self, user: &FtpUser, path: P) -> Result<()> {
        let result = self.tree(user).is_folder(&text(path.as_ref())).await;
        match self.checked(user, result).await? {
            true => Ok(()),
            false => Err(ErrorKind::PermanentDirectoryNotAvailable.into()),
        }
    }
}

/// Builds the server over the documents of `database` and `storage`.
pub fn server(
    database: MySqlPool,
    storage: Storage,
    config: &FtpConfig,
) -> std::result::Result<libunftp::Server<Documents, FtpUser>, String> {
    let documents = Documents::new(database.clone(), storage);
    let mut builder = ServerBuilder::with_user_detail_provider(
        Box::new(move || documents.clone()),
        Arc::new(Users),
    )
    .authenticator(Arc::new(AppAuthenticator {
        database: database.clone(),
    }))
    .notify_presence(Sessions {
        database,
        open: Default::default(),
    })
    .greeting("amasOn documents")
    .passive_ports(config.passive_ports.clone())
    .idle_session_timeout(600);
    if let Some(host) = &config.passive_host {
        builder = builder.passive_host(match host.parse::<std::net::Ipv4Addr>() {
            Ok(ip) => PassiveHost::Ip(ip),
            Err(_) => PassiveHost::Dns(host.clone()),
        });
    }
    if let Some((cert, key)) = &config.tls {
        builder = builder
            .ftps(cert.clone(), key.clone())
            .ftps_required(FtpsRequired::All, FtpsRequired::All);
    }
    builder.build().map_err(|error| error.to_string())
}
