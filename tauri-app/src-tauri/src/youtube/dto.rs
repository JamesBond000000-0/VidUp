//! YouTube API DTOs for the query services (`playlists`, `playlistItems`,
//! `videos`) plus the playlist-item post-request DTO consumed by the
//! post-processing service (Task 7).
//!
//! Ports the `Data/` DTOs under `VidUp.Youtube/PlaylistService`,
//! `PlaylistItemService`, and `VideoService`, including the BUG-17 fix:
//! the API omits `items` entirely for empty result sets, so every
//! `items` field is `#[serde(default, deserialize_with =
//! "deserialize_null_as_empty")]` (the Phase 1 null-normalization
//! pattern in `persistence::bytes`): a missing key and an explicit
//! JSON `null` both deserialize to an empty `Vec` — a documented
//! strengthening over C#, where an explicit `null` still yielded a
//! null array and the services had to guard every dereference.
//!
//! Nested `snippet`/`status`/`resourceId` objects are `Option` (the C#
//! DTOs expose reference types that are null when the key is absent).
//! The services treat an item whose nested object is missing as
//! skippable rather than fatal — a documented robust-reading deviation
//! from the C# `NullReferenceException` those shapes produced — see
//! `playlists.rs`/`videos.rs`.
//!
//! The post-request DTO mirrors `YoutubePlaylistItemPostRequest*`:
//! `resourceId.kind` is the constant `"youtube#video"` (a getter-only
//! property in C#), set by `YoutubePlaylistItemPostRequest::new` /
//! `YoutubePlaylistItemPostRequestResourceId::new`.

use serde::{Deserialize, Serialize};

use crate::persistence::bytes::deserialize_null_as_empty;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YoutubePlaylistsGetResponse {
    #[serde(rename = "nextPageToken")]
    pub next_page_token: Option<String>,
    #[serde(rename = "prevPageToken")]
    pub prev_page_token: Option<String>,
    #[serde(
        default,
        deserialize_with = "deserialize_null_as_empty",
        rename = "items"
    )]
    pub items: Vec<YoutubePlaylistsGetResponsePlaylist>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YoutubePlaylistsGetResponsePlaylist {
    #[serde(rename = "id")]
    pub id: Option<String>,
    #[serde(rename = "snippet")]
    pub snippet: Option<YoutubePlaylistsGetResponseSnippet>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YoutubePlaylistsGetResponseSnippet {
    #[serde(rename = "title")]
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YoutubePlaylistItemsGetResponse {
    #[serde(rename = "nextPageToken")]
    pub next_page_token: Option<String>,
    #[serde(rename = "prevPageToken")]
    pub prev_page_token: Option<String>,
    #[serde(
        default,
        deserialize_with = "deserialize_null_as_empty",
        rename = "items"
    )]
    pub items: Vec<YoutubePlaylistItemsGetResponsePlaylistItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YoutubePlaylistItemsGetResponsePlaylistItem {
    #[serde(rename = "snippet")]
    pub snippet: Option<YoutubePlaylistItemsGetResponseSnippet>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YoutubePlaylistItemsGetResponseSnippet {
    #[serde(rename = "resourceId")]
    pub resource_id: Option<YoutubePlaylistItemsGetResponseResourceId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YoutubePlaylistItemsGetResponseResourceId {
    #[serde(rename = "videoId")]
    pub video_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YoutubeVideosGetResponse {
    #[serde(
        default,
        deserialize_with = "deserialize_null_as_empty",
        rename = "items"
    )]
    pub items: Vec<YoutubeVideosGetResponseVideo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YoutubeVideosGetResponseVideo {
    #[serde(rename = "id")]
    pub id: Option<String>,
    #[serde(rename = "status")]
    pub status: Option<YoutubeVideosGetResponseStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YoutubeVideosGetResponseStatus {
    #[serde(rename = "privacyStatus")]
    pub privacy_status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct YoutubePlaylistItemPostRequest {
    #[serde(rename = "snippet")]
    pub snippet: YoutubePlaylistItemPostRequestSnippet,
}

impl YoutubePlaylistItemPostRequest {
    /// Builds the add-to-playlist request body for `video_id` in
    /// `playlist_id`, with the constant `resourceId.kind` set (the C#
    /// getter-only `Kind` property always serialized that constant).
    pub fn new(playlist_id: impl Into<String>, video_id: impl Into<String>) -> Self {
        Self {
            snippet: YoutubePlaylistItemPostRequestSnippet {
                playlist_id: playlist_id.into(),
                resource_id: YoutubePlaylistItemPostRequestResourceId::new(video_id),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct YoutubePlaylistItemPostRequestSnippet {
    #[serde(rename = "playlistId")]
    pub playlist_id: String,
    #[serde(rename = "resourceId")]
    pub resource_id: YoutubePlaylistItemPostRequestResourceId,
}

/// `kind` is private (Task 6 review carry-over): the C# getter-only
/// property always serialized the constant `"youtube#video"`, and a
/// public field would let callers bypass that invariant. Construction
/// goes through [`YoutubePlaylistItemPostRequestResourceId::new`] (or
/// [`YoutubePlaylistItemPostRequest::new`]); serialization still emits
/// the constant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct YoutubePlaylistItemPostRequestResourceId {
    #[serde(rename = "kind")]
    kind: &'static str,
    #[serde(rename = "videoId")]
    pub video_id: String,
}

impl YoutubePlaylistItemPostRequestResourceId {
    pub fn new(video_id: impl Into<String>) -> Self {
        Self {
            kind: "youtube#video",
            video_id: video_id.into(),
        }
    }
}

/// Playlist visibility for the create-playlist request (Phase 7a §4.1;
/// new feature, no C# precedent). The serde wire values are exactly
/// the YouTube API `privacyStatus` strings, so the same enum is the
/// command argument (frontend → backend) and the request-body value
/// (backend → API). `Private` is the safe default (design §4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaylistPrivacy {
    Public,
    Private,
    Unlisted,
}

impl Default for PlaylistPrivacy {
    fn default() -> Self {
        Self::Private
    }
}

/// Create-playlist POST body (`POST youtube/v3/playlists`):
/// `{"snippet":{"title":…,"description":…},"status":{"privacyStatus":…}}`.
/// An absent description is omitted from the JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct YoutubePlaylistCreateRequest {
    #[serde(rename = "snippet")]
    pub snippet: YoutubePlaylistCreateRequestSnippet,
    #[serde(rename = "status")]
    pub status: YoutubePlaylistCreateRequestStatus,
}

impl YoutubePlaylistCreateRequest {
    pub fn new(
        title: impl Into<String>,
        description: Option<String>,
        privacy: PlaylistPrivacy,
    ) -> Self {
        Self {
            snippet: YoutubePlaylistCreateRequestSnippet {
                title: title.into(),
                description,
            },
            status: YoutubePlaylistCreateRequestStatus {
                privacy_status: privacy,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct YoutubePlaylistCreateRequestSnippet {
    #[serde(rename = "title")]
    pub title: String,
    #[serde(rename = "description", skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct YoutubePlaylistCreateRequestStatus {
    #[serde(rename = "privacyStatus")]
    pub privacy_status: PlaylistPrivacy,
}

/// Create-playlist response: the created playlist's `id` (the local
/// registration key) plus its server snippet, when present.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YoutubePlaylistCreateResponse {
    #[serde(rename = "id")]
    pub id: Option<String>,
    #[serde(rename = "snippet")]
    pub snippet: Option<YoutubePlaylistCreateResponseSnippet>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YoutubePlaylistCreateResponseSnippet {
    #[serde(rename = "title")]
    pub title: Option<String>,
    #[serde(rename = "description")]
    pub description: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlists_response_items_missing_or_null_is_empty() {
        // ApiResponseNullTests.PlaylistsResponse_WithoutItems_ItemsIsEmpty + explicit null.
        let missing: YoutubePlaylistsGetResponse = serde_json::from_str(
            "{\"kind\":\"youtube#playlistListResponse\",\"pageInfo\":{\"totalResults\":0}}",
        )
        .unwrap();
        assert!(missing.items.is_empty());
        assert_eq!(missing.next_page_token, None);

        let null_items: YoutubePlaylistsGetResponse =
            serde_json::from_str("{\"items\":null,\"nextPageToken\":\"T1\"}").unwrap();
        assert!(null_items.items.is_empty());
        assert_eq!(null_items.next_page_token.as_deref(), Some("T1"));
    }

    #[test]
    fn playlists_response_parses_items() {
        // ApiResponseNullTests.PlaylistsResponse_WithItems_ParsesItems.
        let parsed: YoutubePlaylistsGetResponse = serde_json::from_str(
            "{\"items\":[{\"id\":\"PL123\",\"snippet\":{\"title\":\"My Playlist\"}}]}",
        )
        .unwrap();
        assert_eq!(parsed.items.len(), 1);
        assert_eq!(parsed.items[0].id.as_deref(), Some("PL123"));
        assert_eq!(
            parsed.items[0].snippet.as_ref().unwrap().title.as_deref(),
            Some("My Playlist")
        );
    }

    #[test]
    fn playlist_items_response_items_missing_or_null_is_empty_and_nested_parses() {
        let missing: YoutubePlaylistItemsGetResponse = serde_json::from_str(
            "{\"kind\":\"youtube#playlistItemListResponse\",\"pageInfo\":{\"totalResults\":0}}",
        )
        .unwrap();
        assert!(missing.items.is_empty());

        let null_items: YoutubePlaylistItemsGetResponse =
            serde_json::from_str("{\"items\":null}").unwrap();
        assert!(null_items.items.is_empty());

        let parsed: YoutubePlaylistItemsGetResponse = serde_json::from_str(
            "{\"items\":[{\"snippet\":{\"resourceId\":{\"videoId\":\"v1\"}}}]}",
        )
        .unwrap();
        assert_eq!(parsed.items.len(), 1);
        assert_eq!(
            parsed.items[0]
                .snippet
                .as_ref()
                .unwrap()
                .resource_id
                .as_ref()
                .unwrap()
                .video_id
                .as_deref(),
            Some("v1")
        );
    }

    #[test]
    fn videos_response_items_missing_or_null_is_empty_and_nested_parses() {
        let missing: YoutubeVideosGetResponse = serde_json::from_str(
            "{\"kind\":\"youtube#videoListResponse\",\"pageInfo\":{\"totalResults\":0}}",
        )
        .unwrap();
        assert!(missing.items.is_empty());

        let null_items: YoutubeVideosGetResponse =
            serde_json::from_str("{\"items\":null}").unwrap();
        assert!(null_items.items.is_empty());

        let parsed: YoutubeVideosGetResponse = serde_json::from_str(
            "{\"items\":[{\"id\":\"v1\",\"status\":{\"privacyStatus\":\"public\"}}]}",
        )
        .unwrap();
        assert_eq!(parsed.items.len(), 1);
        assert_eq!(parsed.items[0].id.as_deref(), Some("v1"));
        assert_eq!(
            parsed.items[0]
                .status
                .as_ref()
                .unwrap()
                .privacy_status
                .as_deref(),
            Some("public")
        );
    }

    #[test]
    fn nested_fields_missing_deserialize_as_none() {
        let playlist: YoutubePlaylistsGetResponse =
            serde_json::from_str("{\"items\":[{\"id\":\"PL1\"}]}").unwrap();
        assert_eq!(playlist.items[0].snippet, None);

        let item: YoutubePlaylistItemsGetResponse =
            serde_json::from_str("{\"items\":[{\"snippet\":{}}]}").unwrap();
        assert_eq!(item.items[0].snippet.as_ref().unwrap().resource_id, None);

        let video: YoutubeVideosGetResponse =
            serde_json::from_str("{\"items\":[{\"id\":\"v1\"}]}").unwrap();
        assert_eq!(video.items[0].status, None);
    }

    #[test]
    fn playlist_item_post_request_serializes_with_constant_kind() {
        let request = YoutubePlaylistItemPostRequest::new("PL123", "vid456");
        assert_eq!(
            serde_json::to_string(&request).unwrap(),
            "{\"snippet\":{\"playlistId\":\"PL123\",\"resourceId\":{\"kind\":\"youtube#video\",\"videoId\":\"vid456\"}}}"
        );
    }

    #[test]
    fn playlist_privacy_wire_values_are_the_lowercase_api_values() {
        // Phase 7a §4.1: the serde wire strings are exactly the YouTube
        // API `privacyStatus` values, in both directions (the frontend
        // sends them to the command, the service sends them to the API).
        for (privacy, wire) in [
            (PlaylistPrivacy::Public, "\"public\""),
            (PlaylistPrivacy::Private, "\"private\""),
            (PlaylistPrivacy::Unlisted, "\"unlisted\""),
        ] {
            assert_eq!(serde_json::to_string(&privacy).unwrap(), wire);
            assert_eq!(serde_json::from_str::<PlaylistPrivacy>(wire).unwrap(), privacy);
        }
        assert_eq!(PlaylistPrivacy::default(), PlaylistPrivacy::Private);
    }

    #[test]
    fn playlist_create_request_serializes_snippet_and_status() {
        let request = YoutubePlaylistCreateRequest::new(
            "My Playlist",
            Some("A description".to_string()),
            PlaylistPrivacy::Private,
        );
        assert_eq!(
            serde_json::to_string(&request).unwrap(),
            "{\"snippet\":{\"title\":\"My Playlist\",\"description\":\"A description\"},\"status\":{\"privacyStatus\":\"private\"}}"
        );

        // No description: the field is omitted, not sent as null/empty.
        let request =
            YoutubePlaylistCreateRequest::new("My Playlist", None, PlaylistPrivacy::Public);
        assert_eq!(
            serde_json::to_string(&request).unwrap(),
            "{\"snippet\":{\"title\":\"My Playlist\"},\"status\":{\"privacyStatus\":\"public\"}}"
        );
    }

    #[test]
    fn playlist_create_response_parses_id_and_snippet_title() {
        let parsed: YoutubePlaylistCreateResponse = serde_json::from_str(
            "{\"id\":\"PLnew\",\"snippet\":{\"title\":\"Server Title\",\"description\":\"d\"}}",
        )
        .unwrap();
        assert_eq!(parsed.id.as_deref(), Some("PLnew"));
        assert_eq!(
            parsed.snippet.as_ref().unwrap().title.as_deref(),
            Some("Server Title")
        );

        let bare: YoutubePlaylistCreateResponse = serde_json::from_str("{}").unwrap();
        assert_eq!(bare.id, None);
        assert_eq!(bare.snippet, None);
    }
}
