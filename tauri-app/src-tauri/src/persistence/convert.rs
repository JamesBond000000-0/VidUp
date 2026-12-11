//! Domain ⇄ raw DTO conversions. Reference fields become ID
//! strings; repairs that need the whole graph (unknown account /
//! playlist / category / culture substitution, GUID relinking) are
//! the Task 8 loader's job — these functions are pure per-entity
//! mappings mirroring the C# JsonConverters' write side and their
//! null/blank read rules.

use crate::domain::account::YoutubeAccount;
use crate::domain::automation_settings::AutomationSettings;
use crate::domain::playlist::Playlist;
use crate::domain::status_information::StatusInformation;
use crate::domain::template::Template;
use crate::domain::upload::Upload;
use crate::domain::user_settings::UserSettings;
use crate::persistence::raw::account::YoutubeAccountRaw;
use crate::persistence::raw::automation::AutomationSettingsRaw;
use crate::persistence::raw::playlist::PlaylistRaw;
use crate::persistence::raw::settings::SettingsRaw;
use crate::persistence::raw::template::TemplateRaw;
use crate::persistence::raw::upload::{StatusInformationRaw, UploadRaw};

/// C# `PlaylistPlaylistIdConverter` read rule: a blank playlist id
/// resolves to no playlist.
fn non_blank(value: &Option<String>) -> Option<String> {
    value.clone().filter(|text| !text.trim().is_empty())
}

/// Domain account -> raw (tokens copied verbatim; see the security
/// note on `domain::YoutubeAccount`).
pub fn youtube_account_to_raw(account: &YoutubeAccount) -> YoutubeAccountRaw {
    YoutubeAccountRaw {
        guid: account.guid,
        name: account.name.clone(),
        refresh_token: account.refresh_token.clone(),
        refresh_token_custom_api_credentials: account.refresh_token_custom_api_credentials.clone(),
    }
}

/// Raw account -> domain account.
pub fn raw_to_youtube_account(raw: &YoutubeAccountRaw) -> YoutubeAccount {
    YoutubeAccount {
        guid: raw.guid,
        name: raw.name.clone(),
        refresh_token: raw.refresh_token.clone(),
        refresh_token_custom_api_credentials: raw.refresh_token_custom_api_credentials.clone(),
    }
}

/// Domain playlist -> raw (account reference becomes its GUID).
pub fn playlist_to_raw(playlist: &Playlist) -> PlaylistRaw {
    PlaylistRaw {
        playlist_id: playlist.playlist_id.clone(),
        title: playlist.title.clone(),
        created: playlist.created,
        last_modified: playlist.last_modified,
        not_exists_on_youtube: playlist.not_exists_on_youtube,
        youtube_account: playlist.youtube_account_id,
    }
}

/// Raw playlist -> domain playlist.
pub fn raw_to_playlist(raw: &PlaylistRaw) -> Playlist {
    Playlist {
        playlist_id: raw.playlist_id.clone(),
        title: raw.title.clone(),
        created: raw.created,
        last_modified: raw.last_modified,
        not_exists_on_youtube: raw.not_exists_on_youtube,
        youtube_account_id: raw.youtube_account,
    }
}

/// Domain automation settings -> raw.
pub fn automation_settings_to_raw(settings: &AutomationSettings) -> AutomationSettingsRaw {
    AutomationSettingsRaw {
        add_new_files_automatically: settings.add_new_files_automatically,
        file_filter: settings.file_filter.clone(),
        deviating_folder_path: settings.deviating_folder_path.clone(),
        add_with_status: settings.add_with_status,
        start_uploading_after_add: settings.start_uploading_after_add,
        execute_after_each_path: settings.execute_after_each_path.clone(),
        execute_after_template_path: settings.execute_after_template_path.clone(),
        execute_after_all_path: settings.execute_after_all_path.clone(),
    }
}

/// Raw automation settings -> domain.
pub fn raw_to_automation_settings(raw: &AutomationSettingsRaw) -> AutomationSettings {
    AutomationSettings {
        add_new_files_automatically: raw.add_new_files_automatically,
        file_filter: raw.file_filter.clone(),
        deviating_folder_path: raw.deviating_folder_path.clone(),
        add_with_status: raw.add_with_status,
        start_uploading_after_add: raw.start_uploading_after_add,
        execute_after_each_path: raw.execute_after_each_path.clone(),
        execute_after_template_path: raw.execute_after_template_path.clone(),
        execute_after_all_path: raw.execute_after_all_path.clone(),
    }
}

/// Domain template -> raw. The publish-at schedule is the domain
/// `Schedule` itself (raw aliases its serde shape); object
/// references become IDs.
pub fn template_to_raw(template: &Template) -> TemplateRaw {
    TemplateRaw {
        guid: template.guid,
        created: template.created,
        last_modified: template.last_modified,
        name: template.name.clone(),
        title: template.title.clone(),
        description: template.description.clone(),
        tags: template.tags.clone(),
        visibility: template.visibility,
        uploads: template.upload_ids.clone(),
        image_file_path: template.image_file_path.clone(),
        template_mode: template.template_mode,
        root_folder_path: template.root_folder_path.clone(),
        part_of_file_name: template.part_of_file_name.clone(),
        thumbnail_folder_path: template.thumbnail_folder_path.clone(),
        thumbnail_fallback_file_path: template.thumbnail_fallback_file_path.clone(),
        is_default: template.is_default,
        placeholder_folder_path: template.placeholder_folder_path.clone(),
        playlist: template.playlist_id.clone(),
        use_publish_at_schedule: template.use_publish_at_schedule,
        publish_at_schedule: template.publish_at_schedule.clone(),
        set_playlist_after_publication: template.set_playlist_after_publication,
        video_language: template.video_language.clone(),
        description_language: template.description_language.clone(),
        category: template.category_id,
        youtube_account: template.youtube_account_id,
        enable_automation: template.enable_automation,
        automation_settings: template
            .automation_settings
            .as_ref()
            .map(automation_settings_to_raw),
    }
}

/// Raw template -> domain template. (Explicit-null
/// `tags`/`uploads` already became empty lists in the DTO layer,
/// BUG-23.) A blank playlist id becomes `None` (playlist
/// converter rule).
pub fn raw_to_template(raw: &TemplateRaw) -> Template {
    Template {
        guid: raw.guid,
        created: raw.created,
        last_modified: raw.last_modified,
        name: raw.name.clone(),
        title: raw.title.clone(),
        description: raw.description.clone(),
        tags: raw.tags.clone(),
        visibility: raw.visibility,
        upload_ids: raw.uploads.clone(),
        image_file_path: raw.image_file_path.clone(),
        template_mode: raw.template_mode,
        root_folder_path: raw.root_folder_path.clone(),
        part_of_file_name: raw.part_of_file_name.clone(),
        thumbnail_folder_path: raw.thumbnail_folder_path.clone(),
        thumbnail_fallback_file_path: raw.thumbnail_fallback_file_path.clone(),
        is_default: raw.is_default,
        placeholder_folder_path: raw.placeholder_folder_path.clone(),
        playlist_id: non_blank(&raw.playlist),
        use_publish_at_schedule: raw.use_publish_at_schedule,
        publish_at_schedule: raw.publish_at_schedule.clone(),
        set_playlist_after_publication: raw.set_playlist_after_publication,
        video_language: raw.video_language.clone(),
        description_language: raw.description_language.clone(),
        category_id: raw.category,
        youtube_account_id: raw.youtube_account,
        enable_automation: raw.enable_automation,
        automation_settings: raw
            .automation_settings
            .as_ref()
            .map(raw_to_automation_settings),
    }
}

/// Domain status information -> raw (nested directly).
pub fn status_information_to_raw(info: &StatusInformation) -> StatusInformationRaw {
    StatusInformationRaw {
        date_time: info.date_time,
        code: info.code.clone(),
        message: info.message.clone(),
        status_information_type: info.status_information_type,
    }
}

/// Raw status information -> domain.
pub fn raw_to_status_information(raw: &StatusInformationRaw) -> StatusInformation {
    StatusInformation {
        date_time: raw.date_time,
        code: raw.code.clone(),
        message: raw.message.clone(),
        status_information_type: raw.status_information_type,
    }
}

/// Domain upload -> raw (references become IDs).
pub fn upload_to_raw(upload: &Upload) -> UploadRaw {
    UploadRaw {
        guid: upload.guid,
        created: upload.created,
        last_modified: upload.last_modified,
        upload_start: upload.upload_start,
        upload_end: upload.upload_end,
        file_path: upload.file_path.clone(),
        thumbnail_file_path: upload.thumbnail_file_path.clone(),
        playlist: upload.playlist_id.clone(),
        template: upload.template_id,
        status: upload.status,
        publish_at: upload.publish_at,
        status_information: upload
            .status_information
            .iter()
            .map(status_information_to_raw)
            .collect(),
        title: upload.title.clone(),
        description: upload.description.clone(),
        tags: upload.tags.clone(),
        visibility: upload.visibility,
        resumable_session_uri: upload.resumable_session_uri.clone(),
        bytes_sent: upload.bytes_sent,
        video_id: upload.video_id.clone(),
        not_exists_on_youtube: upload.not_exists_on_youtube,
        video_language: upload.video_language.clone(),
        description_language: upload.description_language.clone(),
        category: upload.category_id,
        youtube_account: upload.youtube_account_id,
    }
}

/// Raw upload -> domain upload. (Explicit-null `tags`/
/// `statusInformation` already became empty lists in the DTO
/// layer, BUG-23.) The
/// non-persisted `status_on_deserialization` stays `None` here —
/// the Task 8 loader calls `Upload::normalize_after_load` exactly
/// once after conversion.
pub fn raw_to_upload(raw: &UploadRaw) -> Upload {
    Upload {
        guid: raw.guid,
        created: raw.created,
        last_modified: raw.last_modified,
        upload_start: raw.upload_start,
        upload_end: raw.upload_end,
        file_path: raw.file_path.clone(),
        thumbnail_file_path: raw.thumbnail_file_path.clone(),
        playlist_id: non_blank(&raw.playlist),
        template_id: raw.template,
        status: raw.status,
        status_on_deserialization: None,
        publish_at: raw.publish_at,
        status_information: raw
            .status_information
            .iter()
            .map(raw_to_status_information)
            .collect(),
        title: raw.title.clone(),
        description: raw.description.clone(),
        tags: raw.tags.clone(),
        visibility: raw.visibility,
        resumable_session_uri: raw.resumable_session_uri.clone(),
        bytes_sent: raw.bytes_sent,
        video_id: raw.video_id.clone(),
        not_exists_on_youtube: raw.not_exists_on_youtube,
        video_language: raw.video_language.clone(),
        description_language: raw.description_language.clone(),
        category_id: raw.category,
        youtube_account_id: raw.youtube_account,
    }
}

/// Domain user settings -> raw.
pub fn settings_to_raw(settings: &UserSettings) -> SettingsRaw {
    SettingsRaw {
        trace: settings.trace,
        trace_level: settings.trace_level,
        auto_set_playlists: settings.auto_set_playlists,
        last_auto_add_to_playlist: settings.last_auto_add_to_playlist,
        window_width: settings.window_width,
        window_height: settings.window_height,
        window_left: settings.window_left,
        window_top: settings.window_top,
        video_languages_filter: Some(settings.video_languages_filter.clone()),
        postpone_post_upload_action_process_name: settings
            .postpone_post_upload_action_process_name
            .clone(),
        use_custom_youtube_api_credentials: settings.use_custom_youtube_api_credentials,
        client_id: settings.client_id.clone(),
        client_secret: settings.client_secret.clone(),
        network_package_size_in_bytes: settings.network_package_size_in_bytes,
        keep_last_upload_per_template: settings.keep_last_upload_per_template,
        keep_last_upload_per_template_side: settings.keep_last_upload_per_template_side,
        automation_delay_in_seconds: settings.automation_delay_in_seconds,
    }
}

/// Raw user settings -> domain (null filter list becomes empty).
pub fn raw_to_settings(raw: &SettingsRaw) -> UserSettings {
    UserSettings {
        trace: raw.trace,
        trace_level: raw.trace_level,
        auto_set_playlists: raw.auto_set_playlists,
        last_auto_add_to_playlist: raw.last_auto_add_to_playlist,
        window_width: raw.window_width,
        window_height: raw.window_height,
        window_left: raw.window_left,
        window_top: raw.window_top,
        video_languages_filter: raw.video_languages_filter.clone().unwrap_or_default(),
        postpone_post_upload_action_process_name: raw
            .postpone_post_upload_action_process_name
            .clone(),
        use_custom_youtube_api_credentials: raw.use_custom_youtube_api_credentials,
        client_id: raw.client_id.clone(),
        client_secret: raw.client_secret.clone(),
        network_package_size_in_bytes: raw.network_package_size_in_bytes,
        keep_last_upload_per_template: raw.keep_last_upload_per_template,
        keep_last_upload_per_template_side: raw.keep_last_upload_per_template_side,
        automation_delay_in_seconds: raw.automation_delay_in_seconds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::automation_settings::AutomationSettings;
    use crate::domain::enums::{
        ScheduleFrequency, StatusInformationType, TemplateMode, TraceLevel, UplStatus, Visibility,
    };
    use crate::domain::schedule::Schedule;
    use crate::domain::schedule_time::ScheduleTime;
    use crate::domain::status_information::StatusInformation;
    use chrono::NaiveDate;
    use uuid::Uuid;

    fn uid(value: &str) -> Uuid {
        Uuid::parse_str(value).unwrap()
    }
    fn stamp() -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(2022, 3, 4)
            .unwrap()
            .and_hms_opt(5, 6, 7)
            .unwrap()
    }
    const ACCT: &str = "8aa4ba25-5c5e-4206-86f1-9de211b34bd0";

    fn sample_template() -> Template {
        Template {
            guid: uid("61ed37cf-2e7c-4f98-8348-9b469a76fc66"),
            created: stamp(),
            last_modified: stamp(),
            name: "First Template".to_string(),
            title: Some("First Title".to_string()),
            description: None,
            tags: vec!["one".to_string()],
            visibility: Visibility::Private,
            upload_ids: vec![uid("11111111-2222-3333-4444-555555555555")],
            image_file_path: None,
            template_mode: TemplateMode::FileNameBased,
            root_folder_path: Some(r"C:\Root".to_string()),
            part_of_file_name: Some("part".to_string()),
            thumbnail_folder_path: None,
            thumbnail_fallback_file_path: None,
            is_default: true,
            placeholder_folder_path: None,
            playlist_id: Some("FirstPlaylistId".to_string()),
            use_publish_at_schedule: false,
            publish_at_schedule: None,
            set_playlist_after_publication: true,
            video_language: Some("en-US".to_string()),
            description_language: None,
            category_id: Some(24),
            youtube_account_id: uid(ACCT),
            enable_automation: true,
            automation_settings: Some(AutomationSettings {
                add_new_files_automatically: true,
                add_with_status: UplStatus::Paused,
                ..AutomationSettings::default()
            }),
        }
    }

    fn sample_upload() -> Upload {
        Upload {
            guid: uid("11111111-2222-3333-4444-555555555555"),
            created: stamp(),
            last_modified: stamp(),
            upload_start: Some(stamp()),
            upload_end: None,
            file_path: r"C:\Videos\first.mkv".to_string(),
            thumbnail_file_path: None,
            playlist_id: Some("FirstPlaylistId".to_string()),
            template_id: Some(uid("61ed37cf-2e7c-4f98-8348-9b469a76fc66")),
            status: UplStatus::Paused,
            status_on_deserialization: None,
            publish_at: None,
            status_information: vec![StatusInformation {
                date_time: stamp(),
                code: "500".to_string(),
                message: "Boom".to_string(),
                status_information_type: StatusInformationType::Other,
            }],
            title: "First Upload".to_string(),
            description: Some("Desc".to_string()),
            tags: vec!["tag".to_string()],
            visibility: Visibility::Unlisted,
            resumable_session_uri: None,
            bytes_sent: 42,
            video_id: Some("dQw4w9WgXcQ".to_string()),
            not_exists_on_youtube: true,
            video_language: Some("en-US".to_string()),
            description_language: None,
            category_id: Some(24),
            youtube_account_id: uid(ACCT),
        }
    }

    #[test]
    fn template_domain_raw_domain_round_trip_is_identity() {
        let template = sample_template();
        let raw = template_to_raw(&template);
        // Reference fields become plain ID strings/values.
        assert_eq!(raw.playlist.as_deref(), Some("FirstPlaylistId"));
        assert_eq!(raw.category, Some(24));
        assert_eq!(raw.youtube_account, uid(ACCT));
        assert_eq!(
            raw.uploads,
            vec![uid("11111111-2222-3333-4444-555555555555")]
        );
        assert_eq!(
            raw.automation_settings.as_ref().unwrap().add_with_status,
            UplStatus::Paused
        );
        assert_eq!(raw_to_template(&raw), template);
    }

    #[test]
    fn template_with_schedule_round_trips_through_domain_schedule() {
        let mut template = sample_template();
        let mut schedule = Schedule::new(stamp());
        schedule.schedule_frequency = ScheduleFrequency::Daily;
        schedule.daily_default_time = ScheduleTime::from_hms(9, 30, 0).unwrap();
        template.use_publish_at_schedule = true;
        template.publish_at_schedule = Some(schedule);
        let raw = template_to_raw(&template);
        assert_eq!(raw.publish_at_schedule, template.publish_at_schedule);
        assert_eq!(raw_to_template(&raw), template);
    }

    #[test]
    fn upload_domain_raw_domain_round_trip_is_identity() {
        let upload = sample_upload();
        let raw = upload_to_raw(&upload);
        assert_eq!(
            raw.template,
            Some(uid("61ed37cf-2e7c-4f98-8348-9b469a76fc66"))
        );
        assert_eq!(raw.playlist.as_deref(), Some("FirstPlaylistId"));
        assert_eq!(raw.status, UplStatus::Paused);
        assert_eq!(raw.status_information.len(), 1);
        assert_eq!(raw_to_upload(&raw), upload);
    }

    #[test]
    fn raw_null_collections_become_empty_domain_vecs() {
        // BUG-23: explicit nulls normalize to empty at conversion.
        let text = r#"{"guid":"61ed37cf-2e7c-4f98-8348-9b469a76fc66","name":"T","tags":null,"uploads":null,"youtubeAccount":"8aa4ba25-5c5e-4206-86f1-9de211b34bd0"}"#;
        let raw: TemplateRaw = serde_json::from_str(text).unwrap();
        let template = raw_to_template(&raw);
        assert!(template.tags.is_empty());
        assert!(template.upload_ids.is_empty());

        let text = r#"{"guid":"11111111-2222-3333-4444-555555555555","filePath":"f.mkv","title":"t","tags":null,"statusInformation":null,"youtubeAccount":"8aa4ba25-5c5e-4206-86f1-9de211b34bd0"}"#;
        let raw: UploadRaw = serde_json::from_str(text).unwrap();
        let upload = raw_to_upload(&raw);
        assert!(upload.tags.is_empty());
        assert!(upload.status_information.is_empty());
        // Conversion does not run the loader's normalize_after_load.
        assert_eq!(upload.status_on_deserialization, None);
    }

    #[test]
    fn blank_playlist_id_becomes_none_like_the_csharp_converter() {
        let mut raw = upload_to_raw(&sample_upload());
        raw.playlist = Some("   ".to_string());
        assert_eq!(raw_to_upload(&raw).playlist_id, None);
        raw.playlist = Some(String::new());
        assert_eq!(raw_to_upload(&raw).playlist_id, None);
    }

    #[test]
    fn account_playlist_settings_round_trips_are_identity() {
        let account = YoutubeAccount {
            guid: uid(ACCT),
            name: "DefaultAccount".to_string(),
            refresh_token: None,
            refresh_token_custom_api_credentials: Some("custom".to_string()),
        };
        assert_eq!(
            raw_to_youtube_account(&youtube_account_to_raw(&account)),
            account
        );

        let playlist = Playlist {
            playlist_id: "FirstPlaylistId".to_string(),
            title: "First Playlist".to_string(),
            created: stamp(),
            last_modified: stamp(),
            not_exists_on_youtube: true,
            youtube_account_id: uid(ACCT),
        };
        assert_eq!(raw_to_playlist(&playlist_to_raw(&playlist)), playlist);

        let settings = UserSettings {
            trace: true,
            trace_level: TraceLevel::Detailed,
            window_width: Some(800),
            video_languages_filter: vec!["en-US".to_string()],
            client_id: Some("cid".to_string()),
            network_package_size_in_bytes: 7,
            automation_delay_in_seconds: 3,
            ..UserSettings::default()
        };
        assert_eq!(raw_to_settings(&settings_to_raw(&settings)), settings);

        let info = StatusInformation {
            date_time: stamp(),
            code: "quotaExceeded".to_string(),
            message: "Quota".to_string(),
            status_information_type: StatusInformationType::QuotaError,
        };
        assert_eq!(
            raw_to_status_information(&status_information_to_raw(&info)),
            info
        );

        let automation = AutomationSettings {
            add_new_files_automatically: true,
            file_filter: Some("*.mkv".to_string()),
            add_with_status: UplStatus::Failed,
            ..AutomationSettings::default()
        };
        assert_eq!(
            raw_to_automation_settings(&automation_settings_to_raw(&automation)),
            automation
        );
    }
}
