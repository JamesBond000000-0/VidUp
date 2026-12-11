//! `playlistlist.json`: `{ "playlists": [ ... ] }` — the playlist
//! record shape mirrors `Playlist.cs:10-21`. The `youtubeAccount`
//! reference is the account GUID string (C#
//! `YoutubeAccountGuidStringConverter`).

use crate::persistence::bytes::{default_min, deserialize_wall_clock, serialize_wall_clock};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// One persisted playlist record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlaylistRaw {
    pub playlist_id: String,
    pub title: String,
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
    pub not_exists_on_youtube: bool,
    pub youtube_account: Uuid,
}

impl Default for PlaylistRaw {
    fn default() -> Self {
        Self {
            playlist_id: String::new(),
            title: String::new(),
            created: default_min(),
            last_modified: default_min(),
            not_exists_on_youtube: false,
            youtube_account: Uuid::default(),
        }
    }
}

/// Root shape of `playlistlist.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PlaylistListRaw {
    pub playlists: Option<Vec<PlaylistRaw>>,
}
