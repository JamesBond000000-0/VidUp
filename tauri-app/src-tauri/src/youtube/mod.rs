pub mod auth;
pub mod client;
pub mod credentials;
pub mod dto;
pub mod error;
pub mod playlists;
pub mod thumbnail;
pub mod token;
pub mod token_cache;
pub mod upload;
pub mod videos;

pub use auth::{
    AuthService, BrowserOpener, TokenCacheRemover, build_authorization_url, pkce_challenge,
    random_base64url_32, sign_out,
};
pub use client::{standard_client, upload_client};
pub use credentials::{CredentialSnapshot, resolve_credentials};
pub use dto::{
    YoutubePlaylistItemPostRequest, YoutubePlaylistItemPostRequestResourceId,
    YoutubePlaylistItemPostRequestSnippet, YoutubePlaylistItemsGetResponse,
    YoutubePlaylistItemsGetResponsePlaylistItem, YoutubePlaylistItemsGetResponseResourceId,
    YoutubePlaylistItemsGetResponseSnippet, YoutubePlaylistsGetResponse,
    YoutubePlaylistsGetResponsePlaylist, YoutubePlaylistsGetResponseSnippet,
    YoutubeVideosGetResponse, YoutubeVideosGetResponseStatus, YoutubeVideosGetResponseVideo,
};
pub use error::{
    HttpStatusError, YoutubeError, create_generic_status_information,
    create_http_status_information,
};
pub use playlists::{
    AddToPlaylistOutcome, GetPlaylistItemsOutcome, GetPlaylistsOutcome, PLAYLIST_ITEMS_ENDPOINT,
    PLAYLISTS_ENDPOINT, PlaylistApi, PlaylistItemsInput, add_to_playlist, get_playlist_items,
    get_playlists,
};
pub use thumbnail::{AddThumbnailOutcome, THUMBNAILS_SET_ENDPOINT, ThumbnailData, add_thumbnail};
pub use token::{AccessToken, parse_access_token_response, refresh_token_to_store};
pub use token_cache::{TOKEN_REFRESH_MARGIN, TokenService};
pub use upload::{
    RETRY_DELAY, ResumeCheckResult, ResumeOutcome, UPLOAD_VIDEOS_ENDPOINT, UploadFailure,
    UploadFailureKind, UploadSessionView, YoutubeVideoPostRequest, YoutubeVideoPostResponse,
    evaluate_resume, initiate_session, query_resume_position,
};
pub use videos::{IsPublicOutcome, VIDEOS_ENDPOINT, is_public};
