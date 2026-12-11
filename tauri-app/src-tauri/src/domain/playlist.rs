//! Playlist, mirroring .NET `Drexel.VidUp.Business.Playlist`
//! (`VidUp.Business/Playlist.cs`): exactly the six `[JsonProperty]` fields.
//! The C# `youtubeAccount` object reference becomes the domain-typed
//! `youtube_account_id`. JSON (de)serialization lives in the raw DTO
//! layer (Task 7); the domain type derives no serde.

use chrono::NaiveDateTime;
use uuid::Uuid;

/// A YouTube playlist belonging to one account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playlist {
    pub playlist_id: String,
    pub title: String,
    pub created: NaiveDateTime,
    pub last_modified: NaiveDateTime,
    pub not_exists_on_youtube: bool,
    pub youtube_account_id: Uuid,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use uuid::Uuid;

    #[test]
    fn constructs_from_fixture_values() {
        let created = NaiveDate::from_ymd_opt(2020, 1, 2)
            .unwrap()
            .and_hms_opt(3, 4, 5)
            .unwrap();
        let playlist = Playlist {
            playlist_id: "FirstPlaylistId".to_string(),
            title: "First Playlist".to_string(),
            created,
            last_modified: created,
            not_exists_on_youtube: false,
            youtube_account_id: Uuid::parse_str("8aa4ba25-5c5e-4206-86f1-9de211b34bd0").unwrap(),
        };
        assert_eq!(playlist.playlist_id, "FirstPlaylistId");
        assert_eq!(playlist.title, "First Playlist");
        assert_eq!(playlist.created, created);
        assert_eq!(playlist.last_modified, created);
        assert!(!playlist.not_exists_on_youtube);
        assert_eq!(
            playlist.youtube_account_id,
            Uuid::parse_str("8aa4ba25-5c5e-4206-86f1-9de211b34bd0").unwrap()
        );
        assert_eq!(playlist.clone(), playlist);
    }
}
