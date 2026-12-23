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
    /// Reads a private object that has no document row recording its size.
    /// Both backends still enforce the same maximum and verify transfer completion.
    pub async fn read_private(&self, key: Uuid) -> Result<Vec<u8>, StorageError> {
        match &self.0 {
            Backend::Local(storage) => storage.read_bytes(key, None).await,
            Backend::Ftp(storage) => storage.read_bytes(key, None).await,
        }
    }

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
        self.read_bytes(key, Some(expected)).await
    }

    async fn remove(&self, key: Uuid) -> Result<(), StorageError> {
        match fs::remove_file(self.0.join(key.to_string())).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(io_error(error)),
        }
    }
}

impl LocalStorage {
    async fn read_bytes(
        &self,
        key: Uuid,
        expected: Option<usize>,
    ) -> Result<Vec<u8>, StorageError> {
        let file = fs::File::open(self.0.join(key.to_string()))
            .await
            .map_err(io_error)?;
        let expected = match expected {
            Some(size) => size,
            None => usize::try_from(file.metadata().await.map_err(io_error)?.len())
                .map_err(|_| storage_error())?,
        };
        let mut bytes = Vec::new();
        file.take(MAX_FILE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(io_error)?;
        checked_size(bytes, expected)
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
                // rustls 0.23.49 (needed by the FTP server's libunftp, #548)
                // deprecates the ring provider the whole workspace uses.
                #[allow(deprecated)]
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
        self.read_bytes(key, Some(expected)).await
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

impl FtpStorage {
    async fn read_bytes(
        &self,
        key: Uuid,
        expected: Option<usize>,
    ) -> Result<Vec<u8>, StorageError> {
        timeout(FTP_TIMEOUT, async {
            let mut session = self.connect().await?;
            let expected = match expected {
                Some(size) => size,
                None => session.size(key.to_string()).await.map_err(|error| {
                    if file_missing(&error) {
                        StorageError::NotFound
                    } else {
                        ftp_error(error)
                    }
                })?,
            };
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
            // Require both the expected byte count and a successful FTP reply.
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A private directory under the system temp folder, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            Self(env::temp_dir().join(format!("amason-files-test-{}", Uuid::new_v4())))
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn stores_reads_and_removes_a_document() {
        let dir = TempDir::new();
        // The directory does not exist yet: storing creates it.
        let storage = Storage::local(dir.0.join("nested"));
        let key = Uuid::new_v4();

        storage.store(key, b"hello").await.unwrap();
        assert_eq!(storage.read(key, 5).await.unwrap(), b"hello");

        storage.remove(key).await.unwrap();
        assert_eq!(storage.read(key, 5).await, Err(StorageError::NotFound));
    }

    #[tokio::test]
    async fn the_file_is_named_after_the_uuid_only() {
        let dir = TempDir::new();
        let storage = Storage::local(dir.0.clone());
        let key = Uuid::new_v4();
        storage.store(key, b"x").await.unwrap();

        let names: Vec<_> = std::fs::read_dir(&dir.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, [key.to_string()]);
    }

    #[tokio::test]
    async fn storing_twice_under_one_key_never_overwrites() {
        let dir = TempDir::new();
        let storage = Storage::local(dir.0.clone());
        let key = Uuid::new_v4();
        storage.store(key, b"first").await.unwrap();

        assert!(storage.store(key, b"second").await.is_err());
        assert_eq!(storage.read(key, 5).await.unwrap(), b"first");
    }

    #[tokio::test]
    async fn an_empty_document_can_be_stored_and_read() {
        let dir = TempDir::new();
        let storage = Storage::local(dir.0.clone());
        let key = Uuid::new_v4();
        storage.store(key, b"").await.unwrap();
        assert_eq!(storage.read(key, 0).await.unwrap(), Vec::<u8>::new());
    }

    #[tokio::test]
    async fn reading_checks_the_size_recorded_in_the_database() {
        let dir = TempDir::new();
        let storage = Storage::local(dir.0.clone());
        let key = Uuid::new_v4();
        storage.store(key, b"hello").await.unwrap();

        for expected in [0, 4, 6] {
            assert_eq!(
                storage.read(key, expected).await,
                Err(StorageError::Failed("Stored document size does not match")),
                "expected {expected}"
            );
        }
    }

    #[tokio::test]
    async fn a_file_over_the_limit_is_never_returned() {
        let dir = TempDir::new();
        let storage = Storage::local(dir.0.clone());
        let key = Uuid::new_v4();
        storage
            .store(key, &vec![0; MAX_FILE_BYTES + 1])
            .await
            .unwrap();
        // Even if the caller claims the right size, the reader stops at the limit.
        assert!(storage.read(key, MAX_FILE_BYTES + 1).await.is_err());
        assert!(storage.read_private(key).await.is_err());

        let exact = Uuid::new_v4();
        storage
            .store(exact, &vec![0; MAX_FILE_BYTES])
            .await
            .unwrap();
        assert_eq!(
            storage.read(exact, MAX_FILE_BYTES).await.unwrap().len(),
            MAX_FILE_BYTES
        );
        assert_eq!(
            storage.read_private(exact).await.unwrap().len(),
            MAX_FILE_BYTES
        );
    }

    #[tokio::test]
    async fn removing_a_missing_document_is_not_an_error() {
        let dir = TempDir::new();
        let storage = Storage::local(dir.0.clone());
        storage.remove(Uuid::new_v4()).await.unwrap();
        // Also when the directory itself was never created.
        Storage::local(dir.0.join("never-created"))
            .remove(Uuid::new_v4())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn documents_do_not_leak_between_keys() {
        let dir = TempDir::new();
        let storage = Storage::local(dir.0.clone());
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        storage.store(a, b"aaa").await.unwrap();
        storage.store(b, b"bbbb").await.unwrap();

        storage.remove(a).await.unwrap();
        assert_eq!(storage.read(a, 3).await, Err(StorageError::NotFound));
        assert_eq!(storage.read(b, 4).await.unwrap(), b"bbbb");
    }

    #[tokio::test]
    async fn a_storage_path_that_is_a_file_fails_without_leaking_the_path() {
        let dir = TempDir::new();
        std::fs::create_dir_all(&dir.0).unwrap();
        let file = dir.0.join("not-a-directory");
        std::fs::write(&file, b"x").unwrap();

        let error = Storage::local(file)
            .store(Uuid::new_v4(), b"data")
            .await
            .unwrap_err();
        assert_eq!(
            error,
            StorageError::Failed("Document storage operation failed")
        );
    }

    #[test]
    fn checked_size_accepts_only_the_exact_size_within_the_limit() {
        assert_eq!(checked_size(vec![1, 2, 3], 3), Ok(vec![1, 2, 3]));
        assert!(checked_size(vec![1, 2, 3], 2).is_err());
        assert!(checked_size(vec![0; MAX_FILE_BYTES + 1], MAX_FILE_BYTES + 1).is_err());
    }

    #[test]
    fn io_errors_map_to_not_found_or_a_generic_failure() {
        use std::io::{Error, ErrorKind};
        assert_eq!(
            io_error(Error::from(ErrorKind::NotFound)),
            StorageError::NotFound
        );
        assert_eq!(
            io_error(Error::from(ErrorKind::PermissionDenied)),
            StorageError::Failed("Document storage operation failed")
        );
    }
}
