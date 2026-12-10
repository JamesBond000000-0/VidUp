//! Automation shapes: the per-template `automationSettings`
//! object (`AutomationSettings.cs:8-23`, nested in template
//! records) and the upload-result file written for after-upload
//! automation scripts (`UploadResultAutomationInfo.cs`).

use crate::domain::enums::UplStatus;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn default_add_with_status() -> UplStatus {
    UplStatus::ReadyForUpload
}

/// `AutomationSettings` JSON object (nested under a template's
/// `automationSettings` key).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutomationSettingsRaw {
    pub add_new_files_automatically: bool,
    pub file_filter: Option<String>,
    pub deviating_folder_path: Option<String>,
    #[serde(default = "default_add_with_status")]
    pub add_with_status: UplStatus,
    pub start_uploading_after_add: bool,
    pub execute_after_each_path: Option<String>,
    pub execute_after_template_path: Option<String>,
    pub execute_after_all_path: Option<String>,
}

impl Default for AutomationSettingsRaw {
    fn default() -> Self {
        Self {
            add_new_files_automatically: false,
            file_filter: None,
            deviating_folder_path: None,
            add_with_status: default_add_with_status(),
            start_uploading_after_add: false,
            execute_after_each_path: None,
            execute_after_template_path: None,
            execute_after_all_path: None,
        }
    }
}

/// Content of the per-run upload-result file consumed by external
/// automation scripts. No domain counterpart exists (the C# type
/// lives in `VidUp.Json`), so this DTO is the payload type.
/// `template_name` follows C#'s `NullValueHandling.Ignore`: it is
/// omitted entirely when `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UploadResultAutomationInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template_name: Option<String>,
    pub uploaded_files: BTreeMap<String, String>,
}
