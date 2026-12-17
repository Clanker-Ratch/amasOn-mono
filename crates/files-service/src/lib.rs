//! Document storage: bytes of uploaded documents, on a local directory or on
//! the internal FTPS server (ADR 0008, ADR 0009).
//!
//! `files-service` is the only process that talks to the file server once the
//! split of ADR 0009 is complete. Until the event bus exists the API links
//! this crate and calls it in process, so behaviour does not change.

mod storage;

pub use storage::{DocumentStorage, Storage};

/// Largest document accepted, shared by the API (upload limit) and the
/// storage readers (they never read more than this plus one byte).
pub const MAX_FILE_BYTES: usize = 10 * 1024 * 1024;

/// Why a storage operation failed. It carries no path, host or credential,
/// so it is safe to log and to map to an HTTP error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageError {
    /// The stored file does not exist.
    NotFound,
    Failed(&'static str),
}
