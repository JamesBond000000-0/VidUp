//! Upload queue orchestration: port of `VidUp.Youtube/Uploader.cs`
//! (the `UploadAsync` loop, its predicates, the Finished quotas,
//! the 2-second stats timer and the 30-second progress persistence)
//! plus the per-upload engine of
//! `VidUp.Youtube/VideoUploadService/YoutubeVideoUploadService.cs`
//! (`UploadAsync`: clear errors, file-exists check, session
//! initiation or resume query, then the chunked send), expressed
//! over the Task 9 primitives in [`super::upload`]. After a
//! `Finished` send only, thumbnail then playlist post-processing
//! runs and its records are appended to the upload in the graph.
//!
//! Binding semantics / documented deviations from C#:
//!
//! - **Session token:** [`UploadRunner::run`] installs a fresh
//!   [`CancellationToken`] per session and clears it at session
//!   end; [`UploadRunner::stop`] cancels only the current one
//!   (C# BUG-09). A second concurrent `run` is rejected with
//!   [`UploadRunnerError::AlreadyRunning`] (C# had no guard; the
//!   Phase 4 command layer is expected to serialize sessions, and
//!   rejecting is safer than orphaning a session's token).
//! - **Status transitions** go through the domain setter
//!   ([`Upload::set_status_with_length`]) in C# order, so its side
//!   effects apply exactly as in C#: `Uploading`/`Stopped` clear
//!   the status information — a stopped upload therefore ends the
//!   session with an empty record list (the records accumulated
//!   during the attempt are wiped by the `Stopped` set, C# parity),
//!   while `Failed` keeps them.
//! - **Serialize points** mirror C#: after session initiation (the
//!   C# post-init `SerializeAllUploads`, which persists the new
//!   resumable URI before the first chunk), after each upload's
//!   send (success, failure, and best-effort in the unexpected
//!   path), and the template list at session end when data was
//!   sent. Serialize errors are swallowed (logged nowhere, like
//!   the store's own `schedule_*` policy) instead of escaping like
//!   C# throws — documented deviation.
//! - **Unexpected errors** (upload/account vanished from the
//!   graph, file metadata unreadable after the exists check) end
//!   the session like C#'s `Uploader` catch: mark `Failed` only
//!   if still `Uploading`, best-effort serialize, `Finished`
//!   event, stop. No ERR0028 record is added here: in C# that
//!   record came from the *service's* catch, whose failure modes
//!   are all typed values in this port.
//! - **Stats thread** replaces the C# `System.Threading.Timer`:
//!   a spawned task ticking every 2 s (immediate first tick), each
//!   tick refreshing the graph's `bytes_sent` from the
//!   server-confirmed progress the sender reported, emitting the
//!   bytes-sent and stats events, and persisting
//!   `uploadprogress.json` once at least 30 s elapsed since the
//!   last persist (reset per upload, like C#'s
//!   `lastSerialization`). Tick failures are isolated
//!   (`catch_unwind`, C# H-4) and sink panics are isolated per
//!   event, so neither can abort the session.
//! - **Schedule updates** at session end (data sent only) collect
//!   each distinct template of the session uploads and apply
//!   `Template::set_schedule_progress_with_now` with the real
//!   clock over the template's finished uploads passing the C#
//!   pre-filter (see the domain method's docs); schedule errors
//!   are ignored after partial advances persist (C# propagated
//!   them out of `UploadAsync` — documented deviation).
//! - **Account snapshot:** each upload's account (refresh token
//!   selection via the session's custom-credentials flag) is read
//!   once at upload start; C# re-read it per request. Credentials
//!   are the caller-resolved pair from one settings snapshot.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::NaiveDateTime;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::domain::YoutubeAccount;
use crate::domain::enums::{StatusInformationType, UplStatus};
use crate::domain::status_information::StatusInformation;
use crate::domain::upload::Upload;
use crate::persistence::raw::progress::UploadProgressRaw;
use crate::persistence::{ContentGraph, ContentStore};
use crate::youtube::stats::{UploadStatView, UploadStats, UploadStatsSnapshot};
use crate::youtube::throttle::Throttle;
use crate::youtube::thumbnail::ThumbnailData;
use crate::youtube::token_cache::TokenService;
use crate::youtube::upload::{
    ResumeOutcome, UploadFailure, UploadFailureKind, UploadResult, UploadSessionView, get_result,
    initiate_session_with_endpoint, query_resume_position, send_chunks,
};

/// C# stats timer period (`new Timer(..., 0, 2000)`).
pub const STATS_TICK_INTERVAL: Duration = Duration::from_secs(2);
/// C# progress-persist interval (`serializationInterval = 30d`
/// seconds, checked on each stats tick).
pub const UPLOAD_PROGRESS_INTERVAL: Duration = Duration::from_secs(30);

/// Port of C# `UploaderResult`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UploaderResult {
    NothingDone,
    NoDataSent,
    DataSent,
}

/// Errors returned before a session starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum UploadRunnerError {
    #[error("an upload session is already running")]
    AlreadyRunning,
}

/// One runner event, mirroring the C# `Uploader` events. Phase 4
/// forwards these to Tauri events; tests collect them in a `Vec`
/// through a test sink.
#[derive(Debug, Clone, PartialEq)]
pub enum UploadEvent {
    /// C# `UploadStarting`.
    UploadStarting { upload_guid: Uuid },
    /// C# `UploadFinished`.
    UploadFinished { upload_guid: Uuid },
    /// C# `UploadBytesSent` (fired by the stats tick after the
    /// graph's `bytes_sent` was refreshed).
    UploadBytesSent { upload_guid: Uuid, bytes_sent: u64 },
    /// C# `UploadStatsUpdated`.
    UploadStatsUpdated { stats: UploadStatsSnapshot },
    /// C# `ResumableSessionUriSet`.
    ResumableSessionUriSet { upload_guid: Uuid },
}

/// Sink for runner events. Implementations must not abort the
/// session: the runner isolates panicking sinks exactly like C#'s
/// event raisers (H-4 subscriber isolation).
pub trait UploadEventSink: Send + Sync {
    fn emit(&self, event: UploadEvent);
}

/// Per-session parameters (the C# `UploadAsync` arguments plus the
/// credentials the caller's single settings snapshot resolved).
pub struct UploadSessionParams {
    pub resume_uploads: bool,
    pub use_custom_youtube_api_credentials: bool,
    pub credentials: (String, String),
}

impl std::fmt::Debug for UploadSessionParams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UploadSessionParams")
            .field("resume_uploads", &self.resume_uploads)
            .field(
                "use_custom_youtube_api_credentials",
                &self.use_custom_youtube_api_credentials,
            )
            .field("credentials", &"<redacted>")
            .finish()
    }
}

#[derive(Debug, Clone)]
pub(crate) struct UploadEndpoints {
    upload: String,
    thumbnail: String,
    playlist_items: String,
}

impl Default for UploadEndpoints {
    fn default() -> Self {
        Self {
            upload: crate::youtube::upload::UPLOAD_VIDEOS_ENDPOINT.to_string(),
            thumbnail: crate::youtube::thumbnail::THUMBNAILS_SET_ENDPOINT.to_string(),
            playlist_items: crate::youtube::playlists::PLAYLIST_ITEMS_ENDPOINT.to_string(),
        }
    }
}

/// Sequential upload queue over a [`ContentStore`], porting C#
/// `Uploader`. One session runs at a time per runner; [`stop`] only
/// cancels the current session's token.
pub struct UploadRunner {
    store: Arc<ContentStore>,
    token_service: Arc<TokenService>,
    throttle: Arc<Throttle>,
    sink: Arc<dyn UploadEventSink>,
    endpoints: UploadEndpoints,
    session_token: Mutex<Option<CancellationToken>>,
    upload_stopped: AtomicBool,
}

impl UploadRunner {
    pub fn new(
        store: Arc<ContentStore>,
        token_service: Arc<TokenService>,
        throttle: Arc<Throttle>,
        sink: Arc<dyn UploadEventSink>,
    ) -> Self {
        Self::new_with_endpoints(
            store,
            token_service,
            throttle,
            sink,
            UploadEndpoints::default(),
        )
    }

    pub(crate) fn new_with_endpoints(
        store: Arc<ContentStore>,
        token_service: Arc<TokenService>,
        throttle: Arc<Throttle>,
        sink: Arc<dyn UploadEventSink>,
        endpoints: UploadEndpoints,
    ) -> Self {
        Self {
            store,
            token_service,
            throttle,
            sink,
            endpoints,
            session_token: Mutex::new(None),
            upload_stopped: AtomicBool::new(false),
        }
    }

    /// The shared throttle (its limit handle is how the caller
    /// changes the max upload speed mid-session, C# parity).
    pub fn throttle(&self) -> Arc<Throttle> {
        Arc::clone(&self.throttle)
    }

    /// C# `StopUpload`: cancels the current session's token only.
    /// Safe to call with no session running.
    pub fn stop(&self) {
        let token = self
            .session_token
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if let Some(token) = token {
            token.cancel();
        }
    }

    /// C# `UploadStopped`: whether the last session ended via stop.
    pub fn upload_stopped(&self) -> bool {
        self.upload_stopped
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Runs one queue session (C# `UploadAsync`).
    pub async fn run(
        &self,
        params: &UploadSessionParams,
    ) -> Result<UploaderResult, UploadRunnerError> {
        self.run_impl(params, STATS_TICK_INTERVAL, UPLOAD_PROGRESS_INTERVAL)
            .await
    }

    async fn run_impl(
        &self,
        params: &UploadSessionParams,
        stats_interval: Duration,
        progress_interval: Duration,
    ) -> Result<UploaderResult, UploadRunnerError> {
        // Fresh token per session (BUG-09); a concurrent session is
        // rejected rather than orphaning the running one's token.
        let cancel = {
            let mut slot = self
                .session_token
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if slot.is_some() {
                return Err(UploadRunnerError::AlreadyRunning);
            }
            let token = CancellationToken::new();
            *slot = Some(token.clone());
            token
        };
        self.upload_stopped.store(false, Ordering::SeqCst);

        let result = self
            .run_session(params, &cancel, stats_interval, progress_interval)
            .await;

        {
            let mut slot = self
                .session_token
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *slot = None;
        }
        result
    }

    /// C# `UploadAsync` body (the predicates, loop, quota/stop
    /// breaks, unexpected-error catch, session-end schedule update).
    async fn run_session(
        &self,
        params: &UploadSessionParams,
        cancel: &CancellationToken,
        stats_interval: Duration,
        progress_interval: Duration,
    ) -> Result<UploaderResult, UploadRunnerError> {
        let stats = Arc::new(UploadStats::new());
        let ctx = Arc::new(SessionContext {
            stats: Arc::clone(&stats),
            progress: Mutex::new(ProgressState {
                current_guid: None,
                bytes_sent: 0,
                last_serialize: Instant::now(),
            }),
        });

        let graph = self.store.graph_snapshot();
        let views = build_views(&graph, params.use_custom_youtube_api_credentials);
        stats.initialize(&views, params.resume_uploads);

        let mut visited: HashSet<Uuid> = HashSet::new();
        let mut next = select_next(&graph, params.resume_uploads, &visited);
        if next.is_none() {
            // C# returns NothingDone before the timer starts and
            // before UploadFinished is set on the stats.
            return Ok(UploaderResult::NothingDone);
        }

        // The 2 s stats timer (C# Timer dueTime 0, period 2000 ms).
        let stats_handle = {
            let ctx = Arc::clone(&ctx);
            let store = Arc::clone(&self.store);
            let sink = Arc::clone(&self.sink);
            let throttle = Arc::clone(&self.throttle);
            let use_custom = params.use_custom_youtube_api_credentials;
            tokio::spawn(async move {
                let mut interval = tokio::time::interval(stats_interval);
                loop {
                    interval.tick().await;
                    let ctx = Arc::clone(&ctx);
                    let store = Arc::clone(&store);
                    let sink = Arc::clone(&sink);
                    let throttle = Arc::clone(&throttle);
                    // Timer isolation (H-4): a tick failure never
                    // escapes into the session.
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                        stats_tick(
                            &ctx,
                            &store,
                            &sink,
                            &throttle,
                            use_custom,
                            progress_interval,
                        );
                    }));
                }
            })
        };

        let mut uploads_of_session: Vec<Uuid> = Vec::new();
        let mut data_sent = false;

        while let Some(snapshot) = next.take() {
            let guid = snapshot.guid;
            visited.insert(guid);
            uploads_of_session.push(guid);

            let file_length = file_length_of(&snapshot.file_path);
            let now = now_local();
            let upload_now = self.store.with_graph_mut(|graph| {
                graph
                    .uploads_all
                    .iter_mut()
                    .find(|upload| upload.guid == guid)
                    .map(|upload| {
                        apply_status(upload, UplStatus::Uploading, now, file_length);
                        upload.clone()
                    })
            });
            let Some(upload_now) = upload_now else {
                // Vanished mid-session: mirror the unexpected catch
                // minus the event/serialize (there is nothing left
                // to mark); the session ends.
                break;
            };

            // Keep the previous upload's final bytes in the stats
            // before the rollover reads them (C# live-object reads).
            if let Some(previous) = ctx.progress_snapshot().and_then(|(previous_guid, _)| {
                self.store
                    .graph_snapshot()
                    .upload_by_id(&previous_guid)
                    .map(|upload| upload.bytes_sent)
            }) {
                stats.update_current_bytes_sent(previous);
            }
            stats.new_upload(view_of(
                &upload_now,
                &self.store.graph_snapshot(),
                params.use_custom_youtube_api_credentials,
            ));
            ctx.set_current(guid, upload_now.bytes_sent);
            self.emit(UploadEvent::UploadStarting { upload_guid: guid });

            let account = self
                .store
                .graph_snapshot()
                .account_by_id(&upload_now.youtube_account_id)
                .cloned();

            let mut stop_session = false;
            match account {
                None => {
                    // C# dereferenced the account in the loop head;
                    // a missing account lands in the unexpected catch.
                    stop_session = true;
                    self.unexpected_catch(guid, file_length);
                }
                Some(account)
                    if !account.is_authenticated(params.use_custom_youtube_api_credentials) =>
                {
                    self.store.with_graph_mut(|graph| {
                        if let Some(upload) = graph.uploads_all.iter_mut().find(|u| u.guid == guid) {
                            upload.status_information.push(plain_record(
                                "ERR0017",
                                "Account is not signed in. Sign in at Settings->YouTube Account->Kebab Menu.",
                                StatusInformationType::AuthenticationError,
                            ));
                            apply_status(upload, UplStatus::Failed, now_local(), file_length);
                        }
                    });
                    self.emit(UploadEvent::UploadFinished { upload_guid: guid });
                }
                Some(account) => {
                    let refresh_token = account
                        .active_refresh_token(params.use_custom_youtube_api_credentials)
                        .map(str::to_string);
                    match self
                        .upload_one(
                            params,
                            &ctx,
                            guid,
                            &account,
                            refresh_token.as_deref(),
                            cancel,
                        )
                        .await
                    {
                        Ok(result) => {
                            let _ = self.store.serialize_all_uploads();
                            self.emit(UploadEvent::UploadFinished { upload_guid: guid });

                            if result == UploadResult::Finished {
                                data_sent = true;
                                self.post_process(
                                    params,
                                    &account,
                                    refresh_token.as_deref(),
                                    guid,
                                    cancel,
                                )
                                .await;
                            }
                            if matches!(
                                result,
                                UploadResult::FailedWithDataSent
                                    | UploadResult::StoppedWithDataSent
                            ) {
                                data_sent = true;
                            }
                            if matches!(
                                result,
                                UploadResult::StoppedWithDataSent
                                    | UploadResult::StoppedWithoutDataSent
                            ) {
                                self.upload_stopped.store(true, Ordering::SeqCst);
                                stop_session = true;
                            } else if cancel.is_cancelled() {
                                // A stop during thumbnail/playlist (or
                                // right after the final PUT) ends the
                                // session here instead of trying every
                                // remaining upload (C-1).
                                self.upload_stopped.store(true, Ordering::SeqCst);
                                stop_session = true;
                            }
                        }
                        Err(_unexpected) => {
                            stop_session = true;
                            self.unexpected_catch(guid, file_length);
                        }
                    }
                }
            }

            // Refresh the stats' current bytes from the graph so the
            // next NewUpload rollover sees the final value.
            if let Some(upload) = self.store.graph_snapshot().upload_by_id(&guid) {
                stats.update_current_bytes_sent(upload.bytes_sent);
            }

            if stop_session {
                break;
            }

            let quota = self
                .store
                .graph_snapshot()
                .upload_by_id(&guid)
                .is_some_and(|upload| {
                    upload
                        .status_information
                        .iter()
                        .any(StatusInformation::is_quota_error)
                });
            if quota {
                break;
            }

            next = select_next(
                &self.store.graph_snapshot(),
                params.resume_uploads,
                &visited,
            );
        }

        stats_handle.abort();
        let _ = stats_handle.await;

        if data_sent {
            self.update_schedules(&uploads_of_session);
            let _ = self.store.serialize_template_list();
        }

        stats.set_upload_finished(true);
        Ok(if data_sent {
            UploaderResult::DataSent
        } else {
            UploaderResult::NoDataSent
        })
    }

    /// C#'s unexpected-exception catch: mark `Failed` only if still
    /// `Uploading`, persist best-effort, emit `Finished`; the caller
    /// ends the session.
    fn unexpected_catch(&self, guid: Uuid, file_length: u64) {
        self.store.with_graph_mut(|graph| {
            if let Some(upload) = graph.uploads_all.iter_mut().find(|u| u.guid == guid)
                && upload.status == UplStatus::Uploading
            {
                apply_status(upload, UplStatus::Failed, now_local(), file_length);
            }
        });
        let _ = self.store.serialize_all_uploads();
        self.emit(UploadEvent::UploadFinished { upload_guid: guid });
    }

    /// Per-upload engine: the C# `YoutubeVideoUploadService.UploadAsync`
    /// flow over the Task 9 primitives. Returns `Err` only for the
    /// unexpected failures handled by [`Self::unexpected_catch`].
    async fn upload_one(
        &self,
        params: &UploadSessionParams,
        ctx: &Arc<SessionContext>,
        guid: Uuid,
        account: &YoutubeAccount,
        refresh_token: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<UploadResult, String> {
        let upload = self
            .store
            .graph_snapshot()
            .upload_by_id(&guid)
            .cloned()
            .ok_or_else(|| format!("upload {guid} vanished from the graph"))?;

        if !Path::new(&upload.file_path).exists() {
            // C# ERR0020 (the queue predicates already require the
            // file; this covers a deletion after selection).
            let file_length = file_length_of(&upload.file_path);
            self.store.with_graph_mut(|graph| {
                if let Some(current) = graph.uploads_all.iter_mut().find(|u| u.guid == guid) {
                    current.status_information.push(plain_record(
                        "ERR0020",
                        "File does not exist.",
                        StatusInformationType::Other,
                    ));
                    apply_status(current, UplStatus::Failed, now_local(), file_length);
                }
            });
            return Ok(UploadResult::FailedWithoutDataSent);
        }

        let file_length = std::fs::metadata(&upload.file_path)
            .map(|metadata| metadata.len())
            .map_err(|e| format!("could not stat {}: {e}", upload.file_path))?;
        let initial_before_init = upload.bytes_sent.max(0) as u64;
        let credentials = (params.credentials.0.as_str(), params.credentials.1.as_str());

        let session_uri = match upload
            .resumable_session_uri
            .as_deref()
            .filter(|uri| !uri.trim().is_empty())
        {
            None => {
                let view = UploadSessionView::from_upload(&upload);
                let mime = mime_guess::from_path(&upload.file_path)
                    .first_or_octet_stream()
                    .to_string();
                match initiate_session_with_endpoint(
                    &self.token_service,
                    account.guid,
                    refresh_token,
                    credentials,
                    &view,
                    file_length,
                    &mime,
                    &self.endpoints.upload,
                    cancel.clone(),
                )
                .await
                {
                    Ok(uri) => {
                        self.store.with_graph_mut(|graph| {
                            if let Some(current) =
                                graph.uploads_all.iter_mut().find(|u| u.guid == guid)
                            {
                                current.resumable_session_uri = Some(uri.clone());
                                current.last_modified = now_local();
                            }
                        });
                        self.emit(UploadEvent::ResumableSessionUriSet { upload_guid: guid });
                        uri
                    }
                    Err(failure) => {
                        return Ok(self.apply_init_failure(
                            guid,
                            failure,
                            initial_before_init,
                            file_length,
                        ));
                    }
                }
            }
            Some(uri) => {
                match query_resume_position(
                    &self.token_service,
                    account.guid,
                    refresh_token,
                    credentials,
                    uri,
                    file_length,
                    cancel.clone(),
                )
                .await
                {
                    Ok(ResumeOutcome::Completed { video_id }) => {
                        self.store.with_graph_mut(|graph| {
                            if let Some(current) =
                                graph.uploads_all.iter_mut().find(|u| u.guid == guid)
                            {
                                current.bytes_sent = i64::try_from(file_length).unwrap_or(i64::MAX);
                                current.video_id = Some(video_id);
                                apply_status(
                                    current,
                                    UplStatus::Finished,
                                    now_local(),
                                    file_length,
                                );
                            }
                        });
                        let _ = self.store.serialize_all_uploads();
                        return Ok(UploadResult::Finished);
                    }
                    Ok(ResumeOutcome::Resume { bytes_sent }) => {
                        self.store.with_graph_mut(|graph| {
                            if let Some(current) =
                                graph.uploads_all.iter_mut().find(|u| u.guid == guid)
                            {
                                current.bytes_sent =
                                    i64::try_from(bytes_sent.min(file_length)).unwrap_or(i64::MAX);
                                current.last_modified = now_local();
                            }
                        });
                        uri.to_string()
                    }
                    Err(failure) => {
                        return Ok(self.apply_init_failure(
                            guid,
                            failure,
                            initial_before_init,
                            file_length,
                        ));
                    }
                }
            }
        };

        // C#: SerializeAllUploads after initialization, before the
        // first chunk (persists the session URI / resume offset).
        let _ = self.store.serialize_all_uploads();

        let initial = self
            .store
            .graph_snapshot()
            .upload_by_id(&guid)
            .map(|current| current.bytes_sent.max(0) as u64)
            .unwrap_or(0);
        ctx.set_bytes(guid, initial as i64);

        let progress_ctx = Arc::clone(ctx);
        let mut on_progress = move |bytes_sent: u64| {
            progress_ctx.set_bytes(guid, i64::try_from(bytes_sent).unwrap_or(i64::MAX));
            progress_ctx
                .stats
                .update_current_bytes_sent(i64::try_from(bytes_sent).unwrap_or(i64::MAX));
        };

        let outcome = send_chunks(
            &self.token_service,
            account.guid,
            refresh_token,
            credentials,
            &session_uri,
            Path::new(&upload.file_path),
            file_length,
            initial,
            &self.throttle,
            cancel.clone(),
            &mut on_progress,
        )
        .await;

        let target_status = match outcome.result {
            UploadResult::Finished => UplStatus::Finished,
            UploadResult::FailedWithoutDataSent | UploadResult::FailedWithDataSent => {
                UplStatus::Failed
            }
            UploadResult::StoppedWithoutDataSent | UploadResult::StoppedWithDataSent => {
                UplStatus::Stopped
            }
        };
        let outcome_bytes = outcome.bytes_sent;
        let outcome_video_id = outcome.video_id.clone();
        let outcome_records = outcome.records.clone();
        self.store.with_graph_mut(|graph| {
            if let Some(current) = graph.uploads_all.iter_mut().find(|u| u.guid == guid) {
                // Records first, terminal status second — exactly
                // the C# order, so the Stopped set clears them.
                current.status_information.extend(outcome_records);
                current.bytes_sent = i64::try_from(outcome_bytes).unwrap_or(i64::MAX);
                if let Some(video_id) = outcome_video_id {
                    current.video_id = Some(video_id);
                }
                apply_status(current, target_status, now_local(), file_length);
            }
        });
        ctx.set_bytes(guid, i64::try_from(outcome_bytes).unwrap_or(i64::MAX));
        ctx.stats
            .update_current_bytes_sent(i64::try_from(outcome_bytes).unwrap_or(i64::MAX));
        Ok(outcome.result)
    }

    /// Applies an initiation/resume-query failure (C#'s
    /// `stoppedAsync` / Failed sets inside those helpers): records
    /// are appended, then the status set decides whether they stay.
    fn apply_init_failure(
        &self,
        guid: Uuid,
        failure: UploadFailure,
        initial_before_init: u64,
        file_length: u64,
    ) -> UploadResult {
        let stopped = failure.kind == UploadFailureKind::Stopped;
        let target = if stopped {
            UplStatus::Stopped
        } else {
            UplStatus::Failed
        };
        let records = failure.records;
        self.store.with_graph_mut(|graph| {
            if let Some(current) = graph.uploads_all.iter_mut().find(|u| u.guid == guid) {
                current.status_information.extend(records);
                apply_status(current, target, now_local(), file_length);
            }
        });
        if stopped {
            let bytes_now = self
                .store
                .graph_snapshot()
                .upload_by_id(&guid)
                .map(|current| current.bytes_sent.max(0) as u64)
                .unwrap_or(initial_before_init);
            get_result(bytes_now, initial_before_init, true)
        } else {
            UploadResult::FailedWithoutDataSent
        }
    }

    /// Finished-only post-processing (C# order): thumbnail, then
    /// playlist; both append their records to the graph upload.
    async fn post_process(
        &self,
        params: &UploadSessionParams,
        account: &YoutubeAccount,
        refresh_token: Option<&str>,
        guid: Uuid,
        cancel: &CancellationToken,
    ) {
        let Some(upload) = self.store.graph_snapshot().upload_by_id(&guid).cloned() else {
            return;
        };
        let credentials = (params.credentials.0.as_str(), params.credentials.1.as_str());

        let thumbnail_data = build_thumbnail_data(upload.thumbnail_file_path.as_deref());
        let thumbnail = crate::youtube::thumbnail::add_thumbnail_with_endpoint(
            &self.token_service,
            account.guid,
            refresh_token,
            credentials,
            upload.video_id.as_deref(),
            upload.thumbnail_file_path.as_deref(),
            thumbnail_data,
            &self.endpoints.thumbnail,
            cancel.clone(),
        )
        .await;
        self.append_records(guid, thumbnail.upload_records);

        let playlist = crate::youtube::playlists::add_to_playlist_with_endpoint(
            &self.token_service,
            account.guid,
            refresh_token,
            credentials,
            upload.video_id.as_deref(),
            upload.playlist_id.as_deref(),
            &self.endpoints.playlist_items,
            cancel.clone(),
        )
        .await;
        self.append_records(guid, playlist.upload_records);
    }

    fn append_records(&self, guid: Uuid, records: Vec<StatusInformation>) {
        if records.is_empty() {
            return;
        }
        self.store.with_graph_mut(|graph| {
            if let Some(upload) = graph.uploads_all.iter_mut().find(|u| u.guid == guid) {
                upload.status_information.extend(records);
            }
        });
    }

    /// C# `updateSchedules`: distinct templates of the session
    /// uploads advance over their finished uploads' schedule slots.
    fn update_schedules(&self, uploads_of_session: &[Uuid]) {
        let graph = self.store.graph_snapshot();
        let mut template_ids: Vec<Uuid> = Vec::new();
        for guid in uploads_of_session {
            if let Some(template_id) = graph
                .upload_by_id(guid)
                .and_then(|upload| upload.template_id)
                && !template_ids.contains(&template_id)
            {
                template_ids.push(template_id);
            }
        }

        for template_id in template_ids {
            let Some(template) = graph.template_by_id(&template_id) else {
                continue;
            };
            let Some(schedule) = &template.publish_at_schedule else {
                continue;
            };
            let ignore_before = schedule.ignore_uploads_before;
            // C# Template.SetScheduleProgress pre-filter, with
            // lifted-comparison semantics (see template.rs docs):
            // start may be null, or strictly after IgnoreUploadsBefore
            // when that bound is set.
            let finished_publish_ats: Vec<NaiveDateTime> = template
                .upload_ids
                .iter()
                .filter_map(|id| graph.upload_by_id(id))
                .filter(|upload| upload.status == UplStatus::Finished)
                .filter(|upload| {
                    upload.upload_start.is_none()
                        || matches!(
                            (upload.upload_start, ignore_before),
                            (Some(start), Some(bound)) if start > bound
                        )
                })
                .filter_map(|upload| upload.publish_at)
                .collect();
            let now = now_local();
            self.store.with_graph_mut(|graph| {
                if let Some(template) = graph.templates.iter_mut().find(|t| t.guid == template_id) {
                    let _ = template.set_schedule_progress_with_now(&finished_publish_ats, now);
                }
            });
        }
    }

    /// Emits one event, isolating panicking sinks (C# H-4 policy).
    fn emit(&self, event: UploadEvent) {
        emit_event(&self.sink, event);
    }
}

/// Shared per-session state between the upload loop, the sender's
/// progress callback, and the stats task.
struct SessionContext {
    stats: Arc<UploadStats>,
    progress: Mutex<ProgressState>,
}

struct ProgressState {
    current_guid: Option<Uuid>,
    bytes_sent: i64,
    last_serialize: Instant,
}

impl SessionContext {
    fn lock_progress(&self) -> std::sync::MutexGuard<'_, ProgressState> {
        self.progress
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Marks a new current upload; resets the persist clock like
    /// C#'s per-upload `lastSerialization = DateTime.Now`.
    fn set_current(&self, guid: Uuid, bytes_sent: i64) {
        let mut state = self.lock_progress();
        state.current_guid = Some(guid);
        state.bytes_sent = bytes_sent;
        state.last_serialize = Instant::now();
    }

    fn set_bytes(&self, guid: Uuid, bytes_sent: i64) {
        let mut state = self.lock_progress();
        if state.current_guid == Some(guid) {
            state.bytes_sent = bytes_sent;
        }
    }

    fn progress_snapshot(&self) -> Option<(Uuid, i64)> {
        let state = self.lock_progress();
        state.current_guid.map(|guid| (guid, state.bytes_sent))
    }

    /// Returns the progress to persist if at least `interval`
    /// elapsed since the last persist, stamping the clock.
    fn take_persist_if_due(&self, interval: Duration) -> Option<(Uuid, i64)> {
        let mut state = self.lock_progress();
        let guid = state.current_guid?;
        if state.last_serialize.elapsed() >= interval {
            state.last_serialize = Instant::now();
            Some((guid, state.bytes_sent))
        } else {
            None
        }
    }
}

/// One stats-timer tick (C# `timerElapsed`): refresh the graph's
/// bytes-sent, run the stats update with the throttle's current
/// speed, emit both events, then persist progress when due.
fn stats_tick(
    ctx: &SessionContext,
    store: &ContentStore,
    sink: &Arc<dyn UploadEventSink>,
    throttle: &Throttle,
    use_custom: bool,
    progress_interval: Duration,
) {
    let Some((guid, bytes_sent)) = ctx.progress_snapshot() else {
        return;
    };

    store.with_graph_mut(|graph| {
        if let Some(upload) = graph.uploads_all.iter_mut().find(|u| u.guid == guid) {
            upload.bytes_sent = bytes_sent;
            upload.last_modified = now_local();
        }
    });

    emit_event(
        sink,
        UploadEvent::UploadBytesSent {
            upload_guid: guid,
            bytes_sent: bytes_sent.max(0) as u64,
        },
    );

    let graph = store.graph_snapshot();
    let views = build_views(&graph, use_custom);
    ctx.stats.update(&views);
    ctx.stats.set_current_speed_in_bytes_per_second(
        i64::try_from(throttle.current_speed()).unwrap_or(i64::MAX),
    );
    emit_event(
        sink,
        UploadEvent::UploadStatsUpdated {
            stats: ctx.stats.snapshot(),
        },
    );

    if let Some((guid, bytes_sent)) = ctx.take_persist_if_due(progress_interval) {
        let _ = store.serialize_upload_progress(&UploadProgressRaw {
            upload_guid: guid,
            bytes_sent,
        });
    }
}

/// Emits one event, isolating panicking sinks (C# H-4 policy).
fn emit_event(sink: &Arc<dyn UploadEventSink>, event: UploadEvent) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sink.emit(event)));
}

fn now_local() -> NaiveDateTime {
    chrono::Local::now().naive_local()
}

/// A no-exception `StatusInformation` (C#
/// `StatusInformationCreator.Create(code, message)`): the message
/// verbatim with the given flags.
fn plain_record(code: &str, message: &str, kind: StatusInformationType) -> StatusInformation {
    StatusInformation {
        date_time: now_local(),
        code: code.to_string(),
        message: message.to_string(),
        status_information_type: kind,
    }
}

/// Applies a status transition through the domain setter (with its
/// verification gate and side effects); if verification rejects
/// the transition, falls back to the setter's own side effects
/// applied directly — the documented deviation for uploads that
/// no longer verify (C# threw out of the setter).
fn apply_status(upload: &mut Upload, status: UplStatus, now: NaiveDateTime, file_length: u64) {
    if upload
        .set_status_with_length(status, now, file_length)
        .is_ok()
    {
        return;
    }
    upload.status = status;
    match status {
        UplStatus::ReadyForUpload => {
            upload.resumable_session_uri = None;
            upload.bytes_sent = 0;
            upload.upload_start = None;
            upload.upload_end = None;
            upload.status_information.clear();
        }
        UplStatus::Uploading => {
            if upload.upload_start.is_none() {
                upload.upload_start = Some(now);
            }
            upload.status_information.clear();
        }
        UplStatus::Finished => {
            upload.upload_end = Some(now);
        }
        UplStatus::Stopped => {
            upload.status_information.clear();
        }
        UplStatus::Paused | UplStatus::Failed => {}
    }
    upload.last_modified = now;
}

fn file_length_of(file_path: &str) -> u64 {
    std::fs::metadata(file_path)
        .map(|metadata| metadata.len())
        .unwrap_or(0)
}

/// The next upload matching the session predicates (C#
/// `GetUpload(PredicateOr(predicates))`): Ready always;
/// Failed/Stopped only with the resume flag; the file must exist;
/// session uploads are excluded.
fn select_next(
    graph: &ContentGraph,
    resume_uploads: bool,
    visited: &HashSet<Uuid>,
) -> Option<Upload> {
    graph.upload_list_uploads().into_iter().find(|upload| {
        !visited.contains(&upload.guid)
            && (upload.status == UplStatus::ReadyForUpload
                || (resume_uploads
                    && matches!(upload.status, UplStatus::Failed | UplStatus::Stopped)))
            && Path::new(&upload.file_path).exists()
    })
}

fn build_views(graph: &ContentGraph, use_custom: bool) -> Vec<UploadStatView> {
    graph
        .upload_list_uploads()
        .iter()
        .map(|upload| view_of(upload, graph, use_custom))
        .collect()
}

fn view_of(upload: &Upload, graph: &ContentGraph, use_custom: bool) -> UploadStatView {
    let file_length = file_length_of(&upload.file_path);
    UploadStatView {
        guid: upload.guid,
        status: upload.status,
        file_length: i64::try_from(file_length).unwrap_or(i64::MAX),
        bytes_sent: upload.bytes_sent,
        is_authenticated: graph
            .account_by_id(&upload.youtube_account_id)
            .is_some_and(|account| account.is_authenticated(use_custom)),
        file_exists: Path::new(&upload.file_path).exists(),
    }
}

/// Resolves the thumbnail payload (see [`ThumbnailData`]): a blank
/// or nonexistent path is `Missing`, a read failure after the
/// exists check is `ReadFailed`, otherwise `Ready(bytes)`.
fn build_thumbnail_data(thumbnail_path: Option<&str>) -> ThumbnailData {
    let Some(path) = thumbnail_path.filter(|path| !path.trim().is_empty()) else {
        return ThumbnailData::Missing;
    };
    if !Path::new(path).exists() {
        return ThumbnailData::Missing;
    }
    match std::fs::read(path) {
        Ok(bytes) => ThumbnailData::Ready(bytes),
        Err(error) => ThumbnailData::ReadFailed(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::enums::{TemplateMode, UplStatus, Visibility};
    use crate::domain::status_information::StatusInformation;
    use crate::domain::template::Template;
    use crate::domain::upload::Upload;
    use crate::domain::{Playlist, YoutubeAccount};
    use crate::persistence::ContentGraph;
    use crate::persistence::paths::StoragePaths;
    use crate::persistence::raw::progress::UploadProgressRaw;
    use chrono::NaiveDate;
    use std::sync::atomic::AtomicU64;
    use std::time::Duration as StdDuration;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    const ACCOUNT: &str = "8aa4ba25-5c5e-4206-86f1-9de211b34bd0";
    const ACCOUNT2: &str = "8aa4ba25-5c5e-4206-86f1-9de211b34bd1";
    const T1: &str = "61ed37cf-2e7c-4f98-8348-9b469a76fc66";
    const U1: &str = "11111111-2222-3333-4444-555555555555";
    const U2: &str = "22222222-3333-4444-5555-666666666666";
    const CREDS: (&str, &str) = ("test-client-id", "test-client-secret");
    const INITIATION_PATH: &str = "/upload/youtube/v3/videos";
    const SESSION_PATH: &str = "/upload-session/run1";
    const THUMBNAIL_PATH: &str = "/upload/youtube/v3/thumbnails/set";
    const PLAYLIST_ITEMS_PATH: &str = "/youtube/v3/playlistItems";
    const QUOTA_BODY: &str = "{\"error\":{\"message\":\"quotaExceeded\"}}";
    const MIB: u64 = 1024 * 1024;

    fn uid(value: &str) -> Uuid {
        Uuid::parse_str(value).unwrap()
    }

    fn stamp() -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(2022, 3, 4)
            .unwrap()
            .and_hms_opt(5, 6, 7)
            .unwrap()
    }

    #[derive(Default)]
    struct CollectSink {
        events: Mutex<Vec<UploadEvent>>,
    }

    impl CollectSink {
        fn snapshot(&self) -> Vec<UploadEvent> {
            self.events.lock().unwrap().clone()
        }

        fn starting_guids(&self) -> Vec<Uuid> {
            self.events
                .lock()
                .unwrap()
                .iter()
                .filter_map(|event| match event {
                    UploadEvent::UploadStarting { upload_guid } => Some(*upload_guid),
                    _ => None,
                })
                .collect()
        }

        fn index_of(&self, predicate: impl Fn(&UploadEvent) -> bool) -> Option<usize> {
            self.events
                .lock()
                .unwrap()
                .iter()
                .position(predicate)
        }
    }

    impl UploadEventSink for CollectSink {
        fn emit(&self, event: UploadEvent) {
            self.events.lock().unwrap().push(event);
        }
    }

    fn account(guid: &str, refresh_token: Option<&str>) -> YoutubeAccount {
        YoutubeAccount {
            guid: uid(guid),
            name: "DefaultAccount".to_string(),
            refresh_token: refresh_token.map(str::to_string),
            refresh_token_custom_api_credentials: None,
        }
    }

    fn upload(guid: &str, file_path: &std::path::Path, account_id: &str) -> Upload {
        Upload {
            guid: uid(guid),
            created: stamp(),
            last_modified: stamp(),
            upload_start: None,
            upload_end: None,
            file_path: file_path.to_string_lossy().into_owned(),
            thumbnail_file_path: None,
            playlist_id: None,
            template_id: None,
            status: UplStatus::ReadyForUpload,
            status_on_deserialization: None,
            publish_at: None,
            status_information: Vec::new(),
            title: "t".to_string(),
            description: None,
            tags: Vec::new(),
            visibility: Visibility::Private,
            resumable_session_uri: None,
            bytes_sent: 0,
            video_id: None,
            not_exists_on_youtube: false,
            video_language: None,
            description_language: None,
            category_id: None,
            youtube_account_id: uid(account_id),
        }
    }

    fn template(guid: &str, upload_ids: Vec<Uuid>) -> Template {
        Template {
            guid: uid(guid),
            created: stamp(),
            last_modified: stamp(),
            name: "T".to_string(),
            title: None,
            description: None,
            tags: Vec::new(),
            visibility: Visibility::Private,
            upload_ids,
            image_file_path: None,
            template_mode: TemplateMode::FolderBased,
            root_folder_path: None,
            part_of_file_name: None,
            thumbnail_folder_path: None,
            thumbnail_fallback_file_path: None,
            is_default: false,
            placeholder_folder_path: None,
            playlist_id: None,
            use_publish_at_schedule: false,
            publish_at_schedule: None,
            set_playlist_after_publication: false,
            video_language: None,
            description_language: None,
            category_id: None,
            youtube_account_id: uid(ACCOUNT),
            enable_automation: false,
            automation_settings: None,
        }
    }

    fn store_with(dir: &tempfile::TempDir, graph: ContentGraph) -> Arc<ContentStore> {
        let store = Arc::new(ContentStore::new(StoragePaths::from_dir(
            dir.path().to_path_buf(),
        )));
        store.replace_graph(graph);
        store
    }

    fn write_file(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn params(resume_uploads: bool) -> UploadSessionParams {
        UploadSessionParams {
            resume_uploads,
            use_custom_youtube_api_credentials: false,
            credentials: (CREDS.0.to_string(), CREDS.1.to_string()),
        }
    }

    fn runner_for(
        store: Arc<ContentStore>,
        server: &MockServer,
        sink: Arc<CollectSink>,
    ) -> Arc<UploadRunner> {
        let sink_dyn: Arc<dyn UploadEventSink> = sink;
        Arc::new(UploadRunner::new_with_endpoints(
            store,
            Arc::new(TokenService::with_token_endpoint(format!(
                "{}/token",
                server.uri()
            ))),
            Arc::new(Throttle::new(Arc::new(AtomicU64::new(0)))),
            sink_dyn,
            UploadEndpoints {
                upload: format!("{}{INITIATION_PATH}", server.uri()),
                thumbnail: format!("{}{THUMBNAIL_PATH}", server.uri()),
                playlist_items: format!("{}{PLAYLIST_ITEMS_PATH}", server.uri()),
            },
        ))
    }

    fn session_uri(server: &MockServer) -> String {
        format!("{}{SESSION_PATH}", server.uri())
    }

    async fn mount_token(server: &MockServer) {
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "ya29.queue-token",
                "expires_in": 3600,
                "token_type": "Bearer"
            })))
            .mount(server)
            .await;
    }

    async fn mount_initiation(server: &MockServer) {
        Mock::given(method("POST"))
            .and(path(INITIATION_PATH))
            .respond_with(
                ResponseTemplate::new(200).insert_header("location", session_uri(server).as_str()),
            )
            .mount(server)
            .await;
    }

    async fn mount_range(server: &MockServer, range: &str, response: ResponseTemplate) {
        Mock::given(method("PUT"))
            .and(path(SESSION_PATH))
            .and(header("content-range", range))
            .respond_with(response)
            .mount(server)
            .await;
    }

    async fn requests_to(server: &MockServer, request_path: &str) -> Vec<Request> {
        server
            .received_requests()
            .await
            .expect("wiremock received requests")
            .into_iter()
            .filter(|request| request.url.path() == request_path)
            .collect()
    }

    fn header_value(request: &Request, name: &str) -> Option<String> {
        request
            .headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
    }

    async fn wait_until<F: Fn() -> bool>(timeout: StdDuration, what: &str, predicate: F) {
        let deadline = std::time::Instant::now() + timeout;
        while std::time::Instant::now() < deadline {
            if predicate() {
                return;
            }
            tokio::time::sleep(StdDuration::from_millis(10)).await;
        }
        panic!("timed out waiting for {what}");
    }

    fn graph_upload(store: &ContentStore, guid: &str) -> Upload {
        store
            .graph_snapshot()
            .upload_by_id(&uid(guid))
            .cloned()
            .unwrap_or_else(|| panic!("upload {guid} must be in the graph"))
    }

    fn record_codes(upload: &Upload) -> Vec<String> {
        upload
            .status_information
            .iter()
            .map(|record: &StatusInformation| record.code.clone())
            .collect()
    }

    #[tokio::test]
    async fn end_to_end_initiation_chunks_thumbnail_playlist_persisted() {
        let dir = tempfile::tempdir().unwrap();
        let total = 2 * MIB + 5;
        let file = write_file(&dir, "video.bin", &vec![7u8; total as usize]);
        let thumb = write_file(&dir, "thumb.png", b"fake-png-bytes");
        let mut up = upload(U1, &file, ACCOUNT);
        up.template_id = Some(uid(T1));
        up.playlist_id = Some("PL-test".to_string());
        up.thumbnail_file_path = Some(thumb.to_string_lossy().into_owned());
        let graph = ContentGraph {
            accounts: vec![account(ACCOUNT, Some("test-refresh-token"))],
            playlists: vec![Playlist {
                playlist_id: "PL-test".to_string(),
                title: "Test Playlist".to_string(),
                created: stamp(),
                last_modified: stamp(),
                not_exists_on_youtube: false,
                youtube_account_id: uid(ACCOUNT),
            }],
            templates: vec![template(T1, vec![uid(U1)])],
            uploads_all: vec![up],
            upload_list_order: vec![uid(U1)],
        };
        let store = store_with(&dir, graph);

        let server = MockServer::start().await;
        mount_token(&server).await;
        mount_initiation(&server).await;
        mount_range(
            &server,
            "bytes 0-1048575/2097157",
            ResponseTemplate::new(308).insert_header("range", "bytes=0-1048575"),
        )
        .await;
        mount_range(
            &server,
            "bytes 1048576-2097151/2097157",
            ResponseTemplate::new(308).insert_header("range", "bytes=0-2097151"),
        )
        .await;
        mount_range(
            &server,
            "bytes 2097152-2097156/2097157",
            ResponseTemplate::new(201).set_body_json(serde_json::json!({"id": "vid-happy"})),
        )
        .await;
        Mock::given(method("POST"))
            .and(path(THUMBNAIL_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path(PLAYLIST_ITEMS_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
            .mount(&server)
            .await;

        let sink = Arc::new(CollectSink::default());
        let runner = runner_for(Arc::clone(&store), &server, Arc::clone(&sink));

        let result = tokio::time::timeout(StdDuration::from_secs(10), runner.run(&params(false)))
            .await
            .expect("run must complete promptly")
            .expect("run must start");
        assert_eq!(result, UploaderResult::DataSent);

        let finished = graph_upload(&store, U1);
        assert_eq!(finished.status, UplStatus::Finished);
        assert_eq!(finished.video_id.as_deref(), Some("vid-happy"));
        assert_eq!(finished.bytes_sent, total as i64);
        assert!(finished.status_information.is_empty(), "{finished:?}");
        assert!(!runner.upload_stopped());

        // Persisted: uploads.json carries Finished+videoId, and the
        // session-end template serialize wrote templatelist.json.
        let uploads_text = std::fs::read_to_string(&store.paths().uploads).unwrap();
        let uploads: serde_json::Value = serde_json::from_str(&uploads_text).unwrap();
        let entry = uploads
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["guid"] == serde_json::json!(U1))
            .expect("uploads.json must contain the upload");
        assert_eq!(entry["uploadStatus"], "Finished");
        assert_eq!(entry["videoId"], "vid-happy");
        assert!(store.paths().template_list.exists());

        // Wire: one initiation, three chunk PUTs, thumbnail, playlist.
        let initiations = requests_to(&server, INITIATION_PATH).await;
        assert_eq!(initiations.len(), 1);
        assert_eq!(
            header_value(&initiations[0], "slug").as_deref(),
            Some("video.bin")
        );
        let chunks = requests_to(&server, SESSION_PATH).await;
        let ranges: Vec<Option<String>> = chunks
            .iter()
            .map(|request| header_value(request, "content-range"))
            .collect();
        assert_eq!(
            ranges,
            vec![
                Some("bytes 0-1048575/2097157".to_string()),
                Some("bytes 1048576-2097151/2097157".to_string()),
                Some("bytes 2097152-2097156/2097157".to_string()),
            ]
        );
        let thumbnails = requests_to(&server, THUMBNAIL_PATH).await;
        assert_eq!(thumbnails.len(), 1);
        assert_eq!(thumbnails[0].body, b"fake-png-bytes");
        assert!(
            thumbnails[0]
                .url
                .query()
                .unwrap_or_default()
                .contains("videoId=vid-happy"),
            "{}",
            thumbnails[0].url
        );
        let playlists = requests_to(&server, PLAYLIST_ITEMS_PATH).await;
        assert_eq!(playlists.len(), 1);
        let playlist_body = String::from_utf8(playlists[0].body.clone()).unwrap();
        assert!(playlist_body.contains("PL-test"), "{playlist_body}");
        assert!(playlist_body.contains("vid-happy"), "{playlist_body}");

        // Events: Starting -> ResumableSessionUriSet -> Finished.
        let guid = uid(U1);
        let starting = sink
            .index_of(|event| matches!(event, UploadEvent::UploadStarting { upload_guid } if *upload_guid == guid))
            .expect("starting event");
        let uri_set = sink
            .index_of(|event| matches!(event, UploadEvent::ResumableSessionUriSet { upload_guid } if *upload_guid == guid))
            .expect("session uri event");
        let finished_at = sink
            .index_of(|event| matches!(event, UploadEvent::UploadFinished { upload_guid } if *upload_guid == guid))
            .expect("finished event");
        assert!(starting < uri_set && uri_set < finished_at);
    }

    #[tokio::test]
    async fn quota_on_first_upload_leaves_second_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let file_a = write_file(&dir, "a.bin", &vec![1u8; 1000]);
        let file_b = write_file(&dir, "b.bin", &vec![2u8; 1000]);
        let graph = ContentGraph {
            accounts: vec![account(ACCOUNT, Some("test-refresh-token"))],
            playlists: Vec::new(),
            templates: Vec::new(),
            uploads_all: vec![upload(U1, &file_a, ACCOUNT), upload(U2, &file_b, ACCOUNT)],
            upload_list_order: vec![uid(U1), uid(U2)],
        };
        let store = store_with(&dir, graph);

        let server = MockServer::start().await;
        mount_token(&server).await;
        Mock::given(method("POST"))
            .and(path(INITIATION_PATH))
            .respond_with(ResponseTemplate::new(403).set_body_string(QUOTA_BODY))
            .mount(&server)
            .await;

        let sink = Arc::new(CollectSink::default());
        let runner = runner_for(Arc::clone(&store), &server, Arc::clone(&sink));

        let result = runner.run(&params(false)).await.expect("run must start");
        assert_eq!(result, UploaderResult::NoDataSent);

        let first = graph_upload(&store, U1);
        assert_eq!(first.status, UplStatus::Failed);
        assert_eq!(record_codes(&first), vec!["ERR0031".to_string()]);
        assert!(first.status_information[0].is_quota_error());

        let second = graph_upload(&store, U2);
        assert_eq!(second.status, UplStatus::ReadyForUpload);
        assert!(second.status_information.is_empty());

        assert_eq!(requests_to(&server, INITIATION_PATH).await.len(), 1);
        assert_eq!(requests_to(&server, SESSION_PATH).await.len(), 0);
        assert_eq!(sink.starting_guids(), vec![uid(U1)]);
    }

    #[tokio::test]
    async fn stop_mid_send_then_resume_continues_from_server_range() {
        let dir = tempfile::tempdir().unwrap();
        let total = 2 * MIB;
        let file = write_file(&dir, "video.bin", &vec![7u8; total as usize]);
        let graph = ContentGraph {
            accounts: vec![account(ACCOUNT, Some("test-refresh-token"))],
            playlists: Vec::new(),
            templates: Vec::new(),
            uploads_all: vec![upload(U1, &file, ACCOUNT)],
            upload_list_order: vec![uid(U1)],
        };
        let store = store_with(&dir, graph);

        let server = MockServer::start().await;
        mount_token(&server).await;
        mount_initiation(&server).await;
        mount_range(
            &server,
            "bytes 0-1048575/2097152",
            ResponseTemplate::new(308).insert_header("range", "bytes=0-1048575"),
        )
        .await;
        // Second chunk is held back so stop() lands mid-send.
        mount_range(
            &server,
            "bytes 1048576-2097151/2097152",
            ResponseTemplate::new(308)
                .insert_header("range", "bytes=0-2097151")
                .set_delay(StdDuration::from_secs(10)),
        )
        .await;

        let sink = Arc::new(CollectSink::default());
        let runner = runner_for(Arc::clone(&store), &server, Arc::clone(&sink));
        let run_params = params(false);
        let spawned_runner = Arc::clone(&runner);
        let handle = tokio::spawn(async move { spawned_runner.run(&run_params).await });

        // Poll (lower bound only): the second chunk PUT reached the
        // server, so the sender is inside the delayed response.
        let server_ref = &server;
        let reached = {
            let server = server_ref;
            async move {
                let deadline = std::time::Instant::now() + StdDuration::from_secs(10);
                while std::time::Instant::now() < deadline {
                    if requests_to(server, SESSION_PATH).await.len() >= 2 {
                        return true;
                    }
                    tokio::time::sleep(StdDuration::from_millis(10)).await;
                }
                false
            }
        };
        assert!(
            tokio::time::timeout(StdDuration::from_secs(15), reached)
                .await
                .expect("poll must complete"),
            "second chunk must reach the server"
        );
        runner.stop();

        let result = tokio::time::timeout(StdDuration::from_secs(10), handle)
            .await
            .expect("stopped run must return promptly")
            .expect("run task must not panic")
            .expect("run must start");
        // Exactly 1 MiB confirmed: not > 1 MiB, so no data-sent flag.
        assert_eq!(result, UploaderResult::NoDataSent);
        assert!(runner.upload_stopped());

        let stopped = graph_upload(&store, U1);
        assert_eq!(stopped.status, UplStatus::Stopped);
        assert_eq!(stopped.bytes_sent, MIB as i64);
        assert!(stopped.resumable_session_uri.is_some());
        assert_eq!(requests_to(&server, INITIATION_PATH).await.len(), 1);

        // Resume phase: fresh mocks (the delayed one is discarded).
        server.reset().await;
        mount_token(&server).await;
        mount_range(
            &server,
            "bytes */2097152",
            ResponseTemplate::new(308).insert_header("range", "bytes=0-1048575"),
        )
        .await;
        mount_range(
            &server,
            "bytes 1048576-2097151/2097152",
            ResponseTemplate::new(201).set_body_json(serde_json::json!({"id": "vid-resumed"})),
        )
        .await;

        let result = tokio::time::timeout(StdDuration::from_secs(10), runner.run(&params(true)))
            .await
            .expect("resume run must complete promptly")
            .expect("resume run must start");
        assert_eq!(result, UploaderResult::DataSent);
        assert!(!runner.upload_stopped(), "fresh session resets the flag");

        let finished = graph_upload(&store, U1);
        assert_eq!(finished.status, UplStatus::Finished);
        assert_eq!(finished.video_id.as_deref(), Some("vid-resumed"));
        assert_eq!(finished.bytes_sent, total as i64);

        // No new initiation; the resume query answered 1 MiB and the
        // next PUT continued exactly there.
        assert_eq!(requests_to(&server, INITIATION_PATH).await.len(), 0);
        let session_requests = requests_to(&server, SESSION_PATH).await;
        let ranges: Vec<Option<String>> = session_requests
            .iter()
            .map(|request| header_value(request, "content-range"))
            .collect();
        assert_eq!(
            ranges,
            vec![
                Some("bytes */2097152".to_string()),
                Some("bytes 1048576-2097151/2097152".to_string()),
            ]
        );
    }

    #[tokio::test]
    async fn unauthenticated_upload_err0017_and_session_continues() {
        let dir = tempfile::tempdir().unwrap();
        let file_a = write_file(&dir, "a.bin", &vec![1u8; 1000]);
        let file_b = write_file(&dir, "b.bin", &vec![2u8; 1000]);
        let graph = ContentGraph {
            accounts: vec![
                account(ACCOUNT, None),
                account(ACCOUNT2, Some("test-refresh-token")),
            ],
            playlists: Vec::new(),
            templates: Vec::new(),
            uploads_all: vec![upload(U1, &file_a, ACCOUNT), upload(U2, &file_b, ACCOUNT2)],
            upload_list_order: vec![uid(U1), uid(U2)],
        };
        let store = store_with(&dir, graph);

        let server = MockServer::start().await;
        mount_token(&server).await;
        mount_initiation(&server).await;
        mount_range(
            &server,
            "bytes 0-999/1000",
            ResponseTemplate::new(201).set_body_json(serde_json::json!({"id": "vid-second"})),
        )
        .await;

        let sink = Arc::new(CollectSink::default());
        let runner = runner_for(Arc::clone(&store), &server, Arc::clone(&sink));

        let result = runner.run(&params(false)).await.expect("run must start");
        assert_eq!(result, UploaderResult::DataSent);

        let first = graph_upload(&store, U1);
        assert_eq!(first.status, UplStatus::Failed);
        assert_eq!(record_codes(&first), vec!["ERR0017".to_string()]);
        assert!(first.status_information[0].is_authentication_error());
        assert_eq!(first.video_id, None);

        let second = graph_upload(&store, U2);
        assert_eq!(second.status, UplStatus::Finished);
        assert_eq!(second.video_id.as_deref(), Some("vid-second"));

        // Only the authenticated upload reached the network.
        assert_eq!(requests_to(&server, INITIATION_PATH).await.len(), 1);
        assert!(
            sink.events
                .lock()
                .unwrap()
                .contains(&UploadEvent::UploadFinished {
                    upload_guid: uid(U1)
                })
        );
    }

    #[tokio::test]
    async fn stats_tick_emits_bytes_and_stats_and_persists_progress() {
        let dir = tempfile::tempdir().unwrap();
        let file = write_file(&dir, "video.bin", &vec![7u8; 1000]);
        let graph = ContentGraph {
            accounts: vec![account(ACCOUNT, Some("test-refresh-token"))],
            playlists: Vec::new(),
            templates: Vec::new(),
            uploads_all: vec![upload(U1, &file, ACCOUNT)],
            upload_list_order: vec![uid(U1)],
        };
        let store = store_with(&dir, graph);

        let server = MockServer::start().await;
        mount_token(&server).await;
        mount_initiation(&server).await;
        // Single chunk held back: the sender stays in flight while
        // the (shrunk, test-seam) stats ticks fire.
        mount_range(
            &server,
            "bytes 0-999/1000",
            ResponseTemplate::new(201)
                .set_body_json(serde_json::json!({"id": "vid-held"}))
                .set_delay(StdDuration::from_secs(10)),
        )
        .await;

        let sink = Arc::new(CollectSink::default());
        let runner = runner_for(Arc::clone(&store), &server, Arc::clone(&sink));
        let run_params = params(false);
        let spawned_runner = Arc::clone(&runner);
        let handle = tokio::spawn(async move {
            spawned_runner
                .run_impl(
                    &run_params,
                    StdDuration::from_millis(25),
                    StdDuration::from_millis(60),
                )
                .await
        });

        // Lower-bound polling: a stats event must appear while the
        // chunk is held, and the progress file must be persisted
        // once the (test) interval has elapsed since upload start.
        let sink_poll = Arc::clone(&sink);
        wait_until(StdDuration::from_secs(5), "stats event", move || {
            sink_poll
                .events
                .lock()
                .unwrap()
                .iter()
                .any(|event| matches!(event, UploadEvent::UploadStatsUpdated { .. }))
        })
        .await;
        let progress_path = store.paths().upload_progress.clone();
        wait_until(StdDuration::from_secs(5), "progress persist", move || {
            progress_path.exists()
        })
        .await;

        let progress: UploadProgressRaw =
            serde_json::from_str(&std::fs::read_to_string(&store.paths().upload_progress).unwrap())
                .unwrap();
        assert_eq!(progress.upload_guid, uid(U1));
        // Nothing was server-confirmed yet (the chunk is held).
        assert_eq!(progress.bytes_sent, 0);
        assert!(sink.events.lock().unwrap().iter().any(|event| matches!(
            event,
            UploadEvent::UploadBytesSent { upload_guid, bytes_sent: 0 } if *upload_guid == uid(U1)
        )));

        runner.stop();
        let result = tokio::time::timeout(StdDuration::from_secs(10), handle)
            .await
            .expect("stopped run must return promptly")
            .expect("run task must not panic")
            .expect("run must start");
        assert_eq!(result, UploaderResult::NoDataSent);
        assert_eq!(graph_upload(&store, U1).status, UplStatus::Stopped);
    }

    #[tokio::test]
    async fn nothing_done_when_no_upload_matches() {
        let dir = tempfile::tempdir().unwrap();
        let file = write_file(&dir, "video.bin", &vec![7u8; 1000]);
        let mut paused = upload(U1, &file, ACCOUNT);
        paused.status = UplStatus::Paused;
        let graph = ContentGraph {
            accounts: vec![account(ACCOUNT, Some("test-refresh-token"))],
            playlists: Vec::new(),
            templates: Vec::new(),
            uploads_all: vec![paused],
            upload_list_order: vec![uid(U1)],
        };
        let store = store_with(&dir, graph);
        let server = MockServer::start().await;
        let sink = Arc::new(CollectSink::default());
        let runner = runner_for(Arc::clone(&store), &server, Arc::clone(&sink));

        runner.stop(); // no session: must be a harmless no-op

        let result = runner.run(&params(true)).await.expect("run must start");
        assert_eq!(result, UploaderResult::NothingDone);
        assert!(sink.snapshot().is_empty());
        assert_eq!(server.received_requests().await.unwrap().len(), 0);
    }
}
