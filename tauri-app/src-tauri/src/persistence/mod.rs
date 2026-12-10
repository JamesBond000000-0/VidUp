//! Persistence layer: storage paths, atomic writes, first-write
//! backup, raw JSON DTOs, domain conversions, and the save path
//! (`ContentStore`). File loading lands in Task 8 (`load.rs`).

pub mod atomic;
pub mod backup;
pub mod bytes;
pub mod convert;
pub mod paths;
pub mod raw;
pub mod save;

pub use paths::{StoragePaths, documents_data_dir, resolve_folder_suffix};
pub use save::{ContentGraph, ContentStore};

/// Errors from the persistence layer.
#[derive(Debug, thiserror::Error)]
pub enum PersistenceError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serialize(#[from] serde_json::Error),
    #[error("invalid input: {0}")]
    InvalidInput(String),
}
