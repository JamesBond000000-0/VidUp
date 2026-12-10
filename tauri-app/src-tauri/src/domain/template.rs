//! Upload template, mirroring .NET `Drexel.VidUp.Business.Template`
//! (`VidUp.Business/Template.cs:16-69`): exactly the `[JsonProperty]`
//! fields, in declaration order. Object references become domain-typed
//! ids: `uploads` -> `upload_ids`, `playlist` -> `playlist_id`,
//! `category` -> `category_id`, `youtubeAccount` -> `youtube_account_id`,
//! and `CultureInfo` languages become plain strings. JSON
//! (de)serialization lives in the raw DTO layer (Task 7); the domain
//! type derives no serde.

use crate::domain::automation_settings::AutomationSettings;
use crate::domain::enums::{TemplateMode, Visibility};
use crate::domain::schedule::Schedule;
use chrono::NaiveDateTime;
use uuid::Uuid;

/// A reusable upload template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub guid: Uuid,
    pub created: NaiveDateTime,
    pub last_modified: NaiveDateTime,
    pub name: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub visibility: Visibility,
    pub upload_ids: Vec<Uuid>,
    pub image_file_path: Option<String>,
    pub template_mode: TemplateMode,
    pub root_folder_path: Option<String>,
    pub part_of_file_name: Option<String>,
    pub thumbnail_folder_path: Option<String>,
    pub thumbnail_fallback_file_path: Option<String>,
    pub is_default: bool,
    pub placeholder_folder_path: Option<String>,
    pub playlist_id: Option<String>,
    pub use_publish_at_schedule: bool,
    pub publish_at_schedule: Option<Schedule>,
    pub set_playlist_after_publication: bool,
    pub video_language: Option<String>,
    pub description_language: Option<String>,
    pub category_id: Option<i32>,
    pub youtube_account_id: Uuid,
    pub enable_automation: bool,
    pub automation_settings: Option<AutomationSettings>,
}

impl Template {
    /// Post-load normalization, mirroring C# `[OnDeserialized]`
    /// (`Template.cs:383-398`, BUG-23): explicit `null` `uploads`/`tags`
    /// are restored to empty lists. In the domain type both are `Vec`,
    /// which cannot be `null`, so the null-to-empty mapping happens in
    /// the raw DTO layer (Task 7) before construction — this helper is
    /// therefore a deliberate no-op kept for symmetry with
    /// [`Upload::normalize_after_load`](crate::domain::upload::Upload::normalize_after_load)
    /// and for future post-load invariants.
    pub fn normalize_after_load(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::automation_settings::AutomationSettings;
    use crate::domain::enums::{TemplateMode, UplStatus, Visibility};
    use chrono::NaiveDate;
    use uuid::Uuid;

    fn stamp() -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(2022, 3, 4)
            .unwrap()
            .and_hms_opt(5, 6, 7)
            .unwrap()
    }

    fn sample_template() -> Template {
        Template {
            guid: Uuid::parse_str("61ed37cf-2e7c-4f98-8348-9b469a76fc66").unwrap(),
            created: stamp(),
            last_modified: stamp(),
            name: "First Template".to_string(),
            title: Some("First Title".to_string()),
            description: Some("First Description".to_string()),
            tags: vec!["one".to_string(), "two".to_string()],
            visibility: Visibility::Private,
            upload_ids: vec![Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap()],
            image_file_path: Some(r"C:\Images\first.jpg".to_string()),
            template_mode: TemplateMode::FolderBased,
            root_folder_path: Some(r"C:\Root".to_string()),
            part_of_file_name: Some("part".to_string()),
            thumbnail_folder_path: Some(r"C:\Thumbs".to_string()),
            thumbnail_fallback_file_path: Some(r"C:\Thumbs\fallback.jpg".to_string()),
            is_default: true,
            placeholder_folder_path: Some(r"C:\Placeholder".to_string()),
            playlist_id: Some("FirstPlaylistId".to_string()),
            use_publish_at_schedule: false,
            publish_at_schedule: None,
            set_playlist_after_publication: true,
            video_language: Some("en-US".to_string()),
            description_language: Some("de-DE".to_string()),
            category_id: Some(24),
            youtube_account_id: Uuid::parse_str("8aa4ba25-5c5e-4206-86f1-9de211b34bd0").unwrap(),
            enable_automation: true,
            automation_settings: Some(AutomationSettings {
                add_with_status: UplStatus::Paused,
                ..AutomationSettings::default()
            }),
        }
    }

    #[test]
    fn constructs_from_fixture_values() {
        let template = sample_template();
        assert_eq!(
            template.guid,
            Uuid::parse_str("61ed37cf-2e7c-4f98-8348-9b469a76fc66").unwrap()
        );
        assert_eq!(template.created, stamp());
        assert_eq!(template.last_modified, stamp());
        assert_eq!(template.name, "First Template");
        assert_eq!(template.title.as_deref(), Some("First Title"));
        assert_eq!(template.description.as_deref(), Some("First Description"));
        assert_eq!(template.tags, vec!["one".to_string(), "two".to_string()]);
        assert_eq!(template.visibility, Visibility::Private);
        assert_eq!(
            template.upload_ids,
            vec![Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap()]
        );
        assert_eq!(template.template_mode, TemplateMode::FolderBased);
        assert_eq!(template.playlist_id.as_deref(), Some("FirstPlaylistId"));
        assert_eq!(template.category_id, Some(24));
        assert_eq!(
            template.youtube_account_id,
            Uuid::parse_str("8aa4ba25-5c5e-4206-86f1-9de211b34bd0").unwrap()
        );
        assert!(template.is_default);
        assert!(!template.use_publish_at_schedule);
        assert_eq!(template.publish_at_schedule, None);
        assert!(template.set_playlist_after_publication);
        assert_eq!(template.video_language.as_deref(), Some("en-US"));
        assert_eq!(template.description_language.as_deref(), Some("de-DE"));
        assert!(template.enable_automation);
        assert_eq!(
            template
                .automation_settings
                .as_ref()
                .map(|settings| settings.add_with_status),
            Some(UplStatus::Paused)
        );
        assert_eq!(template.clone(), template);
    }

    #[test]
    fn normalize_after_load_preserves_domain_values() {
        let mut template = sample_template();
        let before = template.clone();
        template.normalize_after_load();
        assert_eq!(template, before);
    }
}
