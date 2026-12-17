use std::{env, io::ErrorKind, path::PathBuf, sync::Arc, time::Duration};

use rustls::{
    ClientConfig, RootCertStore,
    pki_types::{CertificateDer, pem::PemObject},
};
use suppaftp::{
    FtpError, Mode, Status,
    tokio::{AsyncRustlsConnector, AsyncRustlsFtpStream},
    types::FileType,
};
use tokio::{
    fs,
    io::{AsyncReadExt, AsyncWriteExt},
    time::timeout,
};
use tokio_rustls::TlsConnector;
use uuid::Uuid;

use crate::{MAX_FILE_BYTES, StorageError};

const FTP_TIMEOUT: Duration = Duration::from_secs(15);

// Only used inside this workspace, where the futures need no `Send` bound.
#[allow(async_fn_in_trait)]
pub trait DocumentStorage {
    async fn store(&self, key: Uuid, bytes: &[u8]) -> Result<(), StorageError>;
    async fn read(&self, key: Uuid, expected: usize) -> Result<Vec<u8>, StorageError>;
    async fn remove(&self, key: Uuid) -> Result<(), StorageError>;
}

#[derive(Clone)]
pub struct Storage(Backend);

#[derive(Clone)]
enum Backend {
    Local(LocalStorage),
    Ftp(Arc<FtpStorage>),
}

impl Storage {
    pub fn local(path: PathBuf) -> Self {
        Self(Backend::Local(LocalStorage(path)))
    }

    pub fn local_default() -> Self {
        Self::local(
            env::var_os("DOCUMENT_STORAGE_DIR")
                .map_or_else(|| PathBuf::from("var/documents"), PathBuf::from),
        )
    }

    pub fn from_env() -> Result<Self, &'static str> {
        match env::var("DOCUMENT_STORAGE_BACKEND").as_deref() {
            Ok("local") | Err(env::VarError::NotPresent) => Ok(Self::local_default()),
            Ok("ftp") => {
                FtpStorage::from_env().map(|settings| Self(Backend::Ftp(Arc::new(settings))))
            }
            _ => Err("DOCUMENT_STORAGE_BACKEND must be local or ftp"),
        }
    }
}

impl DocumentStorage for Storage {
    async fn store(&self, key: Uuid, bytes: &[u8]) -> Result<(), StorageError> {
        match &self.0 {
            Backend::Local(storage) => storage.store(key, bytes).await,
            Backend::Ftp(storage) => storage.store(key, bytes).await,
        }
    }

    async fn read(&self, key: Uuid, expected: usize) -> Result<Vec<u8>, StorageError> {
        match &self.0 {
            Backend::Local(storage) => storage.read(key, expected).await,
            Backend::Ftp(storage) => storage.read(key, expected).await,
        }
    }

    async fn remove(&self, key: Uuid) -> Result<(), StorageError> {
        match &self.0 {
            Backend::Local(storage) => storage.remove(key).await,
            Backend::Ftp(storage) => storage.remove(key).await,
        }
    }
}

#[derive(Clone)]
struct LocalStorage(PathBuf);

impl DocumentStorage for LocalStorage {
    async fn store(&self, key: Uuid, bytes: &[u8]) -> Result<(), StorageError> {
        fs::create_dir_all(&self.0).await.map_err(io_error)?;
        let path = self.0.join(key.to_string());
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .await
            .map_err(io_error)?;
        let result = async {
            file.write_all(bytes).await?;
            file.sync_all().await
        }
        .await;
        drop(file);
        if result.is_err() {
            let _ = fs::remove_file(path).await;
        }
        result.map_err(io_error)
    }

    async fn read(&self, key: Uuid, expected: usize) -> Result<Vec<u8>, StorageError> {
        let file = fs::File::open(self.0.join(key.to_string()))
            .await
            .map_err(io_error)?;
        let mut bytes = Vec::new();
        file.take(MAX_FILE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(io_error)?;
        checked_size(bytes, expected)
    }

    async fn remove(&self, key: Uuid) -> Result<(), StorageError> {
        match fs::remove_file(self.0.join(key.to_string())).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(io_error(error)),
        }
    }
}

struct FtpStorage {
    host: String,
    port: u16,
    user: String,
    password: String,
    directory: String,
    tls: Option<(String, Arc<ClientConfig>)>,
}

impl FtpStorage {
    fn from_env() -> Result<Self, &'static str> {
        let host = required("DOCUMENT_FTP_HOST")?;
        let user = required("DOCUMENT_FTP_USERNAME")?;
        let password = required("DOCUMENT_FTP_PASSWORD")?;
        let port = env::var("DOCUMENT_FTP_PORT")
            .unwrap_or_else(|_| "21".into())
            .parse::<u16>()
            .ok()
            .filter(|port| *port > 0)
            .ok_or("DOCUMENT_FTP_PORT must be a valid TCP port")?;
        let directory = env::var("DOCUMENT_FTP_DIRECTORY").unwrap_or_else(|_| ".".into());
        if directory.is_empty() || directory.chars().any(char::is_control) {
            return Err("DOCUMENT_FTP_DIRECTORY is invalid");
        }
        let tls = match env::var("DOCUMENT_FTP_TLS").as_deref() {
            Ok("false") => None,
            Ok("true") | Err(env::VarError::NotPresent) => {
                let server_name =
                    env::var("DOCUMENT_FTP_TLS_NAME").unwrap_or_else(|_| host.clone());
                if rustls::pki_types::ServerName::try_from(server_name.clone()).is_err() {
                    return Err("DOCUMENT_FTP_TLS_NAME must match the FTP server certificate");
                }
                let mut roots = RootCertStore::empty();
                roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
                if let Some(path) = env::var_os("DOCUMENT_FTP_CA_FILE") {
                    let certificates = CertificateDer::pem_file_iter(path)
                        .map_err(|_| "Cannot read DOCUMENT_FTP_CA_FILE")?;
                    let mut loaded = false;
                    for certificate in certificates {
                        let certificate =
                            certificate.map_err(|_| "Invalid PEM in DOCUMENT_FTP_CA_FILE")?;
                        roots
                            .add(certificate)
                            .map_err(|_| "Invalid CA in DOCUMENT_FTP_CA_FILE")?;
                        loaded = true;
                    }
                    if !loaded {
                        return Err("DOCUMENT_FTP_CA_FILE contains no certificates");
                    }
                }
                if roots.is_empty() {
                    return Err("No trusted certificates are available for document FTPS");
                }
                let config = ClientConfig::builder()
                    .with_root_certificates(roots)
                    .with_no_client_auth();
                Some((server_name, Arc::new(config)))
            }
            _ => return Err("DOCUMENT_FTP_TLS must be true or false"),
        };
        Ok(Self {
            host,
            port,
            user,
            password,
            directory,
            tls,
        })
    }

    async fn connect(&self) -> Result<AsyncRustlsFtpStream, StorageError> {
        let stream = AsyncRustlsFtpStream::connect((self.host.as_str(), self.port))
            .await
            .map_err(ftp_error)?;
        let mut stream = if let Some((server_name, config)) = &self.tls {
            let connector = AsyncRustlsConnector::from(TlsConnector::from(config.clone()));
            stream
                .into_secure(connector, server_name)
                .await
                .map_err(ftp_error)?
        } else {
            stream
        };
        stream.set_mode(Mode::ExtendedPassive);
        stream
            .login(&self.user, &self.password)
            .await
            .map_err(ftp_error)?;
        stream
            .transfer_type(FileType::Binary)
            .await
            .map_err(ftp_error)?;
        stream.cwd(&self.directory).await.map_err(ftp_error)?;
        Ok(stream)
    }
}

impl DocumentStorage for FtpStorage {
    async fn store(&self, key: Uuid, mut bytes: &[u8]) -> Result<(), StorageError> {
        let temporary = format!("{key}.upload");
        let result = timeout(FTP_TIMEOUT, async {
            let mut session = self.connect().await?;
            session
                .put_file(&temporary, &mut bytes)
                .await
                .map_err(ftp_error)?;
            session
                .rename(&temporary, &key.to_string())
                .await
                .map_err(ftp_error)?;
            let _ = session.quit().await;
            Ok(())
        })
        .await
        .unwrap_or_else(|_| Err(storage_error()));
        if result.is_err() {
            let _ = timeout(FTP_TIMEOUT, async {
                self.connect()
                    .await?
                    .rm(&temporary)
                    .await
                    .map_err(ftp_error)
            })
            .await;
        }
        result
    }

    async fn read(&self, key: Uuid, expected: usize) -> Result<Vec<u8>, StorageError> {
        timeout(FTP_TIMEOUT, async {
            let mut session = self.connect().await?;
            let mut transfer = session
                .retr_as_stream(key.to_string())
                .await
                .map_err(|error| {
                    if file_missing(&error) {
                        StorageError::NotFound
                    } else {
                        ftp_error(error)
                    }
                })?;
            let mut bytes = Vec::new();
            let result = (&mut transfer)
                .take(MAX_FILE_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .await;
            // Some FTPS servers close the data socket without TLS close_notify.
            // Require both the recorded byte count and a successful FTP reply.
            if let Err(error) = result
                && error.kind() != ErrorKind::UnexpectedEof
            {
                return Err(io_error(error));
            }
            let bytes = checked_size(bytes, expected)?;
            transfer
                .finish()
                .await
                .map_err(|_| StorageError::Failed("Document FTP transfer did not complete"))?;
            let _ = session.quit().await;
            Ok(bytes)
        })
        .await
        .unwrap_or_else(|_| Err(storage_error()))
    }

    async fn remove(&self, key: Uuid) -> Result<(), StorageError> {
        timeout(FTP_TIMEOUT, async {
            match self.connect().await?.rm(key.to_string()).await {
                Ok(()) => Ok(()),
                Err(error) if file_missing(&error) => Ok(()),
                Err(error) => Err(ftp_error(error)),
            }
        })
        .await
        .unwrap_or_else(|_| Err(storage_error()))
    }
}

fn required(name: &'static str) -> Result<String, &'static str> {
    env::var(name).ok().filter(|value| !value.is_empty() && !value.chars().any(char::is_control))
        .ok_or("Set DOCUMENT_FTP_HOST, DOCUMENT_FTP_USERNAME and DOCUMENT_FTP_PASSWORD for FTP storage")
}

fn checked_size(bytes: Vec<u8>, expected: usize) -> Result<Vec<u8>, StorageError> {
    if bytes.len() > MAX_FILE_BYTES || bytes.len() != expected {
        return Err(StorageError::Failed("Stored document size does not match"));
    }
    Ok(bytes)
}

fn file_missing(error: &FtpError) -> bool {
    matches!(error, FtpError::UnexpectedResponse(response) if response.status == Status::FileUnavailable)
}

fn storage_error() -> StorageError {
    StorageError::Failed("Document storage operation failed")
}
fn ftp_error(_: FtpError) -> StorageError {
    storage_error()
}

fn io_error(error: std::io::Error) -> StorageError {
    if error.kind() == ErrorKind::NotFound {
        StorageError::NotFound
    } else {
        storage_error()
    }
}
