//! `uploadlist.json`: `{ "uploads": [<guid>, ...] }` — the upload
//! list's GUID order (C# `UploadListGuids`).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Root shape of `uploadlist.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UploadListRaw {
    pub uploads: Option<Vec<Uuid>>,
}
