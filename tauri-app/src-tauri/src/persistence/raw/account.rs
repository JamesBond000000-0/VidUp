//! `accountlist.json`: `{ "youtubeAccounts": [ ... ] }` — the
//! account record shape mirrors `YoutubeAccount.cs:12-19`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// One persisted YouTube account. `refresh_token` fields are
/// credentials: never exposed to the frontend or logs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct YoutubeAccountRaw {
    pub guid: Uuid,
    pub name: String,
    pub refresh_token: Option<String>,
    pub refresh_token_custom_api_credentials: Option<String>,
}

/// Root shape of `accountlist.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountListRaw {
    pub youtube_accounts: Option<Vec<YoutubeAccountRaw>>,
}
