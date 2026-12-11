//! Automation settings, mirroring .NET `AutomationSettings`
//! (`VidUp.Business/AutomationSettings.cs`): exactly the eight
//! `[JsonProperty]` fields. JSON (de)serialization lives in the raw DTO
//! layer (Task 7); the domain type derives no serde.

use crate::domain::enums::UplStatus;

/// Per-template automation options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomationSettings {
    pub add_new_files_automatically: bool,
    pub file_filter: Option<String>,
    pub deviating_folder_path: Option<String>,
    pub add_with_status: UplStatus,
    pub start_uploading_after_add: bool,
    pub execute_after_each_path: Option<String>,
    pub execute_after_template_path: Option<String>,
    pub execute_after_all_path: Option<String>,
}

impl Default for AutomationSettings {
    /// Mirrors the C# parameterless constructor: zero values (`false` /
    /// `null` / `UplStatus.ReadyForUpload`).
    fn default() -> Self {
        Self {
            add_new_files_automatically: false,
            file_filter: None,
            deviating_folder_path: None,
            add_with_status: UplStatus::ReadyForUpload,
            start_uploading_after_add: false,
            execute_after_each_path: None,
            execute_after_template_path: None,
            execute_after_all_path: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::enums::UplStatus;

    #[test]
    fn constructs_with_all_fields() {
        let settings = AutomationSettings {
            add_new_files_automatically: true,
            file_filter: Some("*.mkv".to_string()),
            deviating_folder_path: Some(r"C:\Watch".to_string()),
            add_with_status: UplStatus::Paused,
            start_uploading_after_add: true,
            execute_after_each_path: Some(r"C:\each.cmd".to_string()),
            execute_after_template_path: Some(r"C:\template.cmd".to_string()),
            execute_after_all_path: Some(r"C:\all.cmd".to_string()),
        };
        assert!(settings.add_new_files_automatically);
        assert_eq!(settings.file_filter.as_deref(), Some("*.mkv"));
        assert_eq!(settings.deviating_folder_path.as_deref(), Some(r"C:\Watch"));
        assert_eq!(settings.add_with_status, UplStatus::Paused);
        assert!(settings.start_uploading_after_add);
        assert_eq!(
            settings.execute_after_each_path.as_deref(),
            Some(r"C:\each.cmd")
        );
        assert_eq!(
            settings.execute_after_template_path.as_deref(),
            Some(r"C:\template.cmd")
        );
        assert_eq!(
            settings.execute_after_all_path.as_deref(),
            Some(r"C:\all.cmd")
        );
    }

    #[test]
    fn default_matches_csharp_parameterless_constructor() {
        let settings = AutomationSettings::default();
        assert!(!settings.add_new_files_automatically);
        assert_eq!(settings.file_filter, None);
        assert_eq!(settings.deviating_folder_path, None);
        assert_eq!(settings.add_with_status, UplStatus::ReadyForUpload);
        assert!(!settings.start_uploading_after_add);
        assert_eq!(settings.execute_after_each_path, None);
        assert_eq!(settings.execute_after_template_path, None);
        assert_eq!(settings.execute_after_all_path, None);
    }
}
