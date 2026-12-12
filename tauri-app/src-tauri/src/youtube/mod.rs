pub mod auth;
pub mod client;
pub mod credentials;
pub mod dto;
pub mod error;
pub mod playlists;
pub mod queue;
pub mod stats;
pub mod throttle;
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
    PlaylistPrivacy, YoutubePlaylistCreateRequest, YoutubePlaylistCreateRequestSnippet,
    YoutubePlaylistCreateRequestStatus, YoutubePlaylistCreateResponse,
    YoutubePlaylistCreateResponseSnippet, YoutubePlaylistItemPostRequest,
    YoutubePlaylistItemPostRequestResourceId, YoutubePlaylistItemPostRequestSnippet,
    YoutubePlaylistItemsGetResponse, YoutubePlaylistItemsGetResponsePlaylistItem,
    YoutubePlaylistItemsGetResponseResourceId, YoutubePlaylistItemsGetResponseSnippet,
    YoutubePlaylistsGetResponse, YoutubePlaylistsGetResponsePlaylist,
    YoutubePlaylistsGetResponseSnippet, YoutubeVideosGetResponse, YoutubeVideosGetResponseStatus,
    YoutubeVideosGetResponseVideo,
};
pub use error::{
    HttpStatusError, YoutubeError, create_generic_status_information,
    create_http_status_information,
};
pub use queue::{
    STATS_TICK_INTERVAL, UPLOAD_PROGRESS_INTERVAL, UploadEvent, UploadEventSink, UploadRunner,
    UploadRunnerError, UploadSessionParams, UploaderResult,
};
pub use playlists::{
    AddToPlaylistOutcome, CreatePlaylistOutcome, GetPlaylistItemsOutcome, GetPlaylistsOutcome,
    PLAYLIST_ITEMS_ENDPOINT, PLAYLISTS_ENDPOINT, PlaylistApi, PlaylistItemsInput,
    add_to_playlist, create_playlist, get_playlist_items, get_playlists,
};
pub use thumbnail::{AddThumbnailOutcome, THUMBNAILS_SET_ENDPOINT, ThumbnailData, add_thumbnail};
pub use token::{AccessToken, parse_access_token_response, refresh_token_to_store};
pub use token_cache::{TOKEN_REFRESH_MARGIN, TokenService};
pub use throttle::{
    MAX_DELAY, RING_SIZE, SLOTS_PER_SECOND, SLOT_DURATION, STATS_HISTORY_SLOTS,
    UPLOAD_HISTORY_SLOTS, Throttle, should_delay, slot_at, speed_at,
};
pub use upload::{
    CHUNK_SIZE, RETRY_DELAY, ResumeCheckResult, ResumeOutcome, SendOutcome,
    UPLOAD_VIDEOS_ENDPOINT, UploadFailure, UploadFailureKind, UploadResult, UploadSessionView,
    YoutubeVideoPostRequest, YoutubeVideoPostResponse, evaluate_resume, get_result,
    initiate_session, query_resume_position, send_chunks,
};
pub use stats::{
    BYTE_MEGA_BYTE_FACTOR, UploadStatView, UploadStats, UploadStatsSnapshot,
    get_remaining_bytes_of_files_to_upload,
    get_remaining_bytes_of_files_to_upload_including_resumable,
    get_total_bytes_of_files_to_upload, get_total_bytes_of_files_to_upload_including_resumable,
};
pub use videos::{IsPublicOutcome, VIDEOS_ENDPOINT, is_public};
