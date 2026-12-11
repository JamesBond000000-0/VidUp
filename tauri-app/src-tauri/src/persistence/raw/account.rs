//! `accountlist.json`: `{ "youtubeAccounts": [ ... ] }` — the
//! account record shape mirrors `YoutubeAccount.cs:12-19`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// One persisted YouTube account. `refresh_token` fields are
/// credentials: never exposed to the frontend or logs.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct YoutubeAccountRaw {
    pub guid: Uuid,
    pub name: String,
    pub refresh_token: Option<String>,
    pub refresh_token_custom_api_credentials: Option<String>,
}

impl std::fmt::Debug for YoutubeAccountRaw {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("YoutubeAccountRaw")
            .field("guid", &self.guid)
            .field("name", &self.name)
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field(
                "refresh_token_custom_api_credentials",
                &self
                    .refresh_token_custom_api_credentials
                    .as_ref()
                    .map(|_| "<redacted>"),
            )
            .finish()
    }
}

/// Root shape of `accountlist.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountListRaw {
    pub youtube_accounts: Option<Vec<YoutubeAccountRaw>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacts_refresh_tokens() {
        let raw = YoutubeAccountRaw {
            guid: Uuid::nil(),
            name: "A".to_string(),
            refresh_token: Some("SENTINEL_RAW_REFRESH".to_string()),
            refresh_token_custom_api_credentials: Some("SENTINEL_RAW_CUSTOM".to_string()),
        };
        let debug = format!("{raw:?}");
        assert!(!debug.contains("SENTINEL_RAW_REFRESH"), "{debug}");
        assert!(!debug.contains("SENTINEL_RAW_CUSTOM"), "{debug}");
        assert!(debug.contains("<redacted>"), "{debug}");
        let list = AccountListRaw {
            youtube_accounts: Some(vec![raw]),
        };
        assert!(!format!("{list:?}").contains("SENTINEL_RAW_REFRESH"));
    }
}
