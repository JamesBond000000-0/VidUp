//! `templatelist.json`: `{ "templates": [ ... ] }` — the template
//! record shape mirrors `Template.cs:16-69` (27 fields in
//! declaration order). Reference fields are ID strings/values
//! (`uploads` = upload GUIDs, `playlist` = playlist id, `category`
//! = category id, `youtubeAccount` = account GUID).

use crate::domain::enums::{TemplateMode, Visibility};
use crate::persistence::bytes::{
    default_min, deserialize_null_as_empty, deserialize_wall_clock, serialize_wall_clock,
};
use crate::persistence::raw::automation::AutomationSettingsRaw;
use crate::persistence::raw::schedule::ScheduleRaw;
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

fn default_visibility() -> Visibility {
    Visibility::Public
}
fn default_template_mode() -> TemplateMode {
    TemplateMode::FolderBased
}

/// One persisted template record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TemplateRaw {
    pub guid: Uuid,
    #[serde(
        serialize_with = "serialize_wall_clock",
        deserialize_with = "deserialize_wall_clock",
        default = "default_min"
    )]
    pub created: NaiveDateTime,
    #[serde(
        serialize_with = "serialize_wall_clock",
        deserialize_with = "deserialize_wall_clock",
        default = "default_min"
    )]
    pub last_modified: NaiveDateTime,
    pub name: String,
    pub title: Option<String>,
    pub description: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_as_empty")]
    pub tags: Vec<String>,
    #[serde(default = "default_visibility")]
    pub visibility: Visibility,
    #[serde(default, deserialize_with = "deserialize_null_as_empty")]
    pub uploads: Vec<Uuid>,
    pub image_file_path: Option<String>,
    #[serde(default = "default_template_mode")]
    pub template_mode: TemplateMode,
    pub root_folder_path: Option<String>,
    pub part_of_file_name: Option<String>,
    pub thumbnail_folder_path: Option<String>,
    pub thumbnail_fallback_file_path: Option<String>,
    pub is_default: bool,
    pub placeholder_folder_path: Option<String>,
    pub playlist: Option<String>,
    pub use_publish_at_schedule: bool,
    pub publish_at_schedule: Option<ScheduleRaw>,
    pub set_playlist_after_publication: bool,
    pub video_language: Option<String>,
    pub description_language: Option<String>,
    pub category: Option<i32>,
    pub youtube_account: Uuid,
    pub enable_automation: bool,
    pub automation_settings: Option<AutomationSettingsRaw>,
}

impl Default for TemplateRaw {
    fn default() -> Self {
        Self {
            guid: Uuid::default(),
            created: default_min(),
            last_modified: default_min(),
            name: String::new(),
            title: None,
            description: None,
            tags: Vec::new(),
            visibility: default_visibility(),
            uploads: Vec::new(),
            image_file_path: None,
            template_mode: default_template_mode(),
            root_folder_path: None,
            part_of_file_name: None,
            thumbnail_folder_path: None,
            thumbnail_fallback_file_path: None,
            is_default: false,
            placeholder_folder_path: None,
            playlist: None,
            use_publish_at_schedule: false,
            publish_at_schedule: None,
            set_playlist_after_publication: false,
            video_language: None,
            description_language: None,
            category: None,
            youtube_account: Uuid::default(),
            enable_automation: false,
            automation_settings: None,
        }
    }
}

/// Root shape of `templatelist.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TemplateListRaw {
    pub templates: Option<Vec<TemplateRaw>>,
}
