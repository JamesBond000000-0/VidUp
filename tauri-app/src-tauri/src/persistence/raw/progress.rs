//! `uploadprogress.json`: `{ "uploadGuid": ..., "bytesSent": ... }`
//! (`VidUp.Business/UploadProgress.cs`). There is no domain
//! counterpart type (the file is a transient progress marker the
//! loader applies to an upload, then deletes), so this DTO is the
//! payload type for `ContentStore::serialize_upload_progress`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Persisted mid-upload byte progress for one upload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UploadProgressRaw {
    pub upload_guid: Uuid,
    pub bytes_sent: i64,
}
