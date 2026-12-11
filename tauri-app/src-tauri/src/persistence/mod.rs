//! Persistence layer: storage paths, atomic writes, first-write
//! backup, raw JSON DTOs, domain conversions, the save path
//! (`ContentStore`), content loading with salvage (`load.rs`),
//! and debounced saves (`debounce.rs`).

pub mod atomic;
pub mod backup;
pub mod bytes;
pub mod convert;
pub mod debounce;
pub mod load;
pub mod paths;
pub mod raw;
pub mod save;

pub use debounce::{DEBOUNCE_DELAY, Debouncer};
pub use load::{LoadOutcome, ReserializeFlags, load_content, load_settings};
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
