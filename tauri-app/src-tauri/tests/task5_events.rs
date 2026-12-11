use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tauri_app_lib::commands::{
    ALREADY_RUNNING_ERROR_PREFIX, SessionClaimGuard, SessionEventSink, SignInRegistration,
    StartUploadsAck, UPLOAD_BYTES_SENT_EVENT, UPLOAD_FINISHED_EVENT,
    UPLOAD_RESUMABLE_SESSION_URI_SET_EVENT, UPLOAD_SESSION_FINISHED_EVENT,
    UPLOAD_SESSION_STARTED_EVENT, UPLOAD_STARTING_EVENT, UPLOAD_STATS_UPDATED_EVENT,
    UploaderResultDto, UploaderResultKind, clamp_max_upload_kbps, run_upload_session_with,
    session_finished_for_runner_error, session_finished_for_runner_result, start_uploads_with,
    upload_event_to_emission, validate_accounts_google_auth_url,
};
use tauri_app_lib::dto::UploadStatsDto;
use tauri_app_lib::youtube::queue::{UploadEvent, UploadRunnerError};
use tauri_app_lib::youtube::stats::UploadStatsSnapshot;
use tauri_app_lib::youtube::{UploadEventSink, UploaderResult};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

const FORBIDDEN_KEYS: &[&str] = &[
    "session_uri",
    "sessionUri",
    "resumable_session_uri",
    "resumableSessionUri",
    "refresh_token",
    "refreshToken",
    "client_secret",
    "clientSecret",
    "access_token",
    "accessToken",
];
const SENTINELS: &[&str] = &[
    "SENTINEL_SESSION_URI",
    "SENTINEL_REFRESH_TOKEN",
    "SENTINEL_REFRESH_TOKEN_CUSTOM",
    "SENTINEL_CLIENT_SECRET",
];

fn assert_secret_free(label: &str, value: &Value) {
    let rendered = serde_json::to_string(value).unwrap();
    for key in FORBIDDEN_KEYS {
        assert!(
            !rendered.contains(key),
            "{label} leaked key {key}: {rendered}"
        );
    }
    for sentinel in SENTINELS {
        assert!(
            !rendered.contains(sentinel),
            "{label} leaked sentinel {sentinel}: {rendered}"
        );
    }
}

#[test]
fn runner_event_names_payloads_and_no_secrets() {
    let upload_guid = Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap();

    let cases = vec![
        (
            UploadEvent::UploadStarting { upload_guid },
            UPLOAD_STARTING_EVENT,
            json!({"upload_guid": upload_guid}),
        ),
        (
            UploadEvent::UploadFinished { upload_guid },
            UPLOAD_FINISHED_EVENT,
            json!({"upload_guid": upload_guid}),
        ),
        (
            UploadEvent::UploadBytesSent {
                upload_guid,
                bytes_sent: 123_456,
            },
            UPLOAD_BYTES_SENT_EVENT,
            json!({"upload_guid": upload_guid, "bytes_sent": 123_456}),
        ),
        (
            UploadEvent::UploadStatsUpdated {
                stats: UploadStatsSnapshot {
                    total_progress_percentage: 42.5,
                    current_file_percent: 37,
                    current_file_mb_left: 12,
                    current_file_time_left: Some(chrono::Duration::milliseconds(1500)),
                    total_mb_left: 34,
                    total_time_left: Some(chrono::Duration::milliseconds(2500)),
                    current_speed_in_bytes_per_second: 1024,
                    current_speed_in_kilo_bytes_per_second: 1,
                },
            },
            UPLOAD_STATS_UPDATED_EVENT,
            json!({
                "total_progress_percentage": 42.5,
                "current_file_percent": 37,
                "current_file_mb_left": 12,
                "current_file_time_left": 1.5,
                "total_mb_left": 34,
                "total_time_left": 2.5,
                "current_speed_in_bytes_per_second": 1024,
                "current_speed_in_kilo_bytes_per_second": 1,
            }),
        ),
        (
            UploadEvent::ResumableSessionUriSet { upload_guid },
            UPLOAD_RESUMABLE_SESSION_URI_SET_EVENT,
            json!({"upload_guid": upload_guid}),
        ),
    ];

    for (event, expected_name, expected_payload) in cases {
        let (name, payload) = upload_event_to_emission(&event);
        assert_eq!(name, expected_name);
        assert_eq!(payload, expected_payload, "{name}");
        assert_secret_free(name, &payload);
    }
}

#[test]
fn stats_conversion_durations_are_optional_seconds_f64() {
    let empty = UploadStatsSnapshot {
        total_progress_percentage: 0.0,
        current_file_percent: 0,
        current_file_mb_left: 0,
        current_file_time_left: None,
        total_mb_left: 0,
        total_time_left: None,
        current_speed_in_bytes_per_second: 0,
        current_speed_in_kilo_bytes_per_second: 0,
    };
    let dto = UploadStatsDto::from_snapshot(&empty);
    let json = serde_json::to_value(dto).unwrap();
    assert_eq!(json["current_file_time_left"], Value::Null);
    assert_eq!(json["total_time_left"], Value::Null);
    assert_secret_free("stats", &json);

    let value = UploadStatsDto::from_snapshot(&UploadStatsSnapshot {
        current_file_time_left: Some(chrono::Duration::milliseconds(1250)),
        total_time_left: Some(chrono::Duration::milliseconds(3000)),
        ..empty
    });
    assert_eq!(value.current_file_time_left, Some(1.25));
    assert_eq!(value.total_time_left, Some(3.0));
}

#[test]
fn session_events_payload_shapes_and_exactly_once_ordering() {
    #[derive(Clone, Default)]
    struct RecordingSessions(Arc<Mutex<Vec<(String, Value)>>>);

    impl SessionEventSink for RecordingSessions {
        fn session_started(&self) {
            self.0
                .lock()
                .unwrap()
                .push((UPLOAD_SESSION_STARTED_EVENT.to_string(), json!({})));
        }

        fn session_finished(&self, payload: UploaderResultDto) {
            self.0.lock().unwrap().push((
                UPLOAD_SESSION_FINISHED_EVENT.to_string(),
                serde_json::to_value(payload).unwrap(),
            ));
        }
    }

    let recorder = RecordingSessions::default();
    let claim = Arc::new(AtomicBool::new(false));
    let claim_guard = SessionClaimGuard::try_acquire(Arc::clone(&claim)).unwrap();
    let recorder_clone = recorder.clone();
    let recorder_for_run = recorder.clone();

    let payload = tokio_test_block_on(run_upload_session_with(
        &recorder_clone,
        claim_guard,
        move || async move {
            recorder_for_run
                .0
                .lock()
                .unwrap()
                .push(("runner-called".to_string(), json!({})));
            Err(UploadRunnerError::AlreadyRunning)
        },
        || false,
        None,
    ));

    assert_eq!(payload.result, UploaderResultKind::NoDataSent);
    assert!(!payload.data_sent);
    assert!(!payload.upload_stopped);
    assert!(!claim.load(Ordering::SeqCst));

    let events = recorder.0.lock().unwrap().clone();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].0, UPLOAD_SESSION_STARTED_EVENT);
    assert_eq!(events[0].1, json!({}));
    assert_eq!(events[1].0, "runner-called");
    assert_eq!(events[2].0, UPLOAD_SESSION_FINISHED_EVENT);
    assert_eq!(
        events[2].1,
        json!({
            "result": "NoDataSent",
            "data_sent": false,
            "upload_stopped": false,
        })
    );
    assert_secret_free("session-started", &events[0].1);
    assert_secret_free("session-finished", &events[2].1);
    assert_eq!(
        serde_json::to_value(StartUploadsAck { accepted: true }).unwrap(),
        json!({"accepted": true})
    );
}

#[test]
fn claim_held_rejection_emits_nothing_and_requires_already_running_prefix() {
    let claim = Arc::new(AtomicBool::new(true));
    let called = Arc::new(Mutex::new(Vec::new()));

    let called_in_start = Arc::clone(&called);
    let result = start_uploads_with(&claim, move |_claim_guard| {
        called_in_start.lock().unwrap().push("session-started");
        called_in_start.lock().unwrap().push("session-finished");
    });

    let error = result.unwrap_err();
    assert!(error.starts_with(ALREADY_RUNNING_ERROR_PREFIX), "{error}");
    assert_eq!(ALREADY_RUNNING_ERROR_PREFIX, "already-running");
    assert!(called.lock().unwrap().is_empty());
    assert!(claim.load(Ordering::SeqCst));
}

#[test]
fn runner_result_and_error_mapping_is_total_and_honest() {
    assert_eq!(
        session_finished_for_runner_result(UploaderResult::NothingDone, false),
        UploaderResultDto {
            result: UploaderResultKind::NothingDone,
            data_sent: false,
            upload_stopped: false,
        }
    );
    assert_eq!(
        session_finished_for_runner_result(UploaderResult::NoDataSent, true),
        UploaderResultDto {
            result: UploaderResultKind::NoDataSent,
            data_sent: false,
            upload_stopped: true,
        }
    );
    assert_eq!(
        session_finished_for_runner_result(UploaderResult::DataSent, false),
        UploaderResultDto {
            result: UploaderResultKind::DataSent,
            data_sent: true,
            upload_stopped: false,
        }
    );

    let already_running =
        session_finished_for_runner_error(&UploadRunnerError::AlreadyRunning, false);
    assert_eq!(already_running.result, UploaderResultKind::NoDataSent);
    assert!(!already_running.data_sent);
    assert!(!already_running.upload_stopped);

    let persist_failed = session_finished_for_runner_error(
        &UploadRunnerError::PersistFailed(
            tauri_app_lib::persistence::PersistenceError::InvalidInput("x".to_string()),
        ),
        true,
    );
    assert_eq!(persist_failed.result, UploaderResultKind::DataSent);
    assert!(persist_failed.data_sent);
    assert!(persist_failed.upload_stopped);
}

#[test]
fn session_claim_guard_releases_on_drop_and_panic() {
    let claim = Arc::new(AtomicBool::new(false));
    {
        let _guard = SessionClaimGuard::try_acquire(Arc::clone(&claim)).unwrap();
        assert!(claim.load(Ordering::SeqCst));
        assert!(SessionClaimGuard::try_acquire(Arc::clone(&claim)).is_none());
    }
    assert!(!claim.load(Ordering::SeqCst));

    let claim = Arc::new(AtomicBool::new(false));
    let claim_for_panic = Arc::clone(&claim);
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _guard = SessionClaimGuard::try_acquire(claim_for_panic).unwrap();
        panic!("test panic");
    }));
    assert!(!claim.load(Ordering::SeqCst));
}

#[test]
fn opener_accepts_only_parseable_accounts_google_com_urls() {
    let accepted = [
        "https://accounts.google.com/o/oauth2/v2/auth",
        "https://accounts.google.com/o/oauth2/v2/auth?client_id=x&scope=y",
        "https://ACCOUNTS.GOOGLE.COM/o/oauth2/v2/auth",
        "http://accounts.google.com/o/oauth2/v2/auth",
        "https://accounts.google.com:443/o/oauth2/v2/auth",
    ];
    for url in accepted {
        assert!(validate_accounts_google_auth_url(url).is_ok(), "{url}");
    }

    let rejected = [
        "",
        "not a url",
        "accounts.google.com/o/oauth2/v2/auth",
        "https://evil.example/o/oauth2/v2/auth",
        "https://accounts.google.com.evil.example/o/oauth2/v2/auth",
        "https://accounts.google.com@evil.example/o/oauth2/v2/auth",
    ];
    for url in rejected {
        assert!(validate_accounts_google_auth_url(url).is_err(), "{url}");
    }
    // Userinfo does not change the host; acceptance is decided solely by
    // `host == accounts.google.com`, as in the binding rule.
    assert!(
        validate_accounts_google_auth_url(
            "https://evil.example@accounts.google.com/o/oauth2/v2/auth"
        )
        .is_ok()
    );

    let error = validate_accounts_google_auth_url("https://evil.example/secret").unwrap_err();
    assert!(!error.contains("evil.example"), "{error}");
    assert!(!error.contains("secret"), "{error}");
}

#[test]
fn max_upload_kbps_clamp_transcribes_csharp_and_saturates() {
    // C# MainWindowViewModel.MaxUploadInKiloBytesPerSecond:
    // kiloBytesPerSecond * 1024; below 32768 or half NetworkPackageSizeInBytes -> 0.
    assert_eq!(clamp_max_upload_kbps(0, 1_000_000), 0);
    assert_eq!(clamp_max_upload_kbps(31, 1_000_000), 0);
    assert_eq!(clamp_max_upload_kbps(32, 1_000_000), 0);
    assert_eq!(clamp_max_upload_kbps(32, 65_538), 0);
    assert_eq!(clamp_max_upload_kbps(32, 65_536), 32 * 1024);
    assert_eq!(clamp_max_upload_kbps(32, 0), 32 * 1024);
    assert_eq!(clamp_max_upload_kbps(32, -1), 32 * 1024);
    assert_eq!(clamp_max_upload_kbps(32768, 0), 32768 * 1024);
    assert_eq!(clamp_max_upload_kbps(u64::MAX, 0), u64::MAX);
}

#[test]
fn sign_in_registration_rejects_duplicates_and_removes_on_drop() {
    let registry = Mutex::new(HashMap::new());
    let account_guid = Uuid::new_v4();

    let registration =
        SignInRegistration::register(&registry, account_guid, CancellationToken::new()).unwrap();
    assert!(registry.lock().unwrap().contains_key(&account_guid));
    assert!(
        SignInRegistration::register(&registry, account_guid, CancellationToken::new()).is_err()
    );

    drop(registration);
    assert!(!registry.lock().unwrap().contains_key(&account_guid));
}

// Avoid adding a test runtime dependency; the session test above needs a
// tiny current-thread block_on. Tokio is already a dev-dependency in the
// project, but this helper keeps this test module self-contained.
fn tokio_test_block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

// Compile-time check: per-upload runner events use the Phase 3 sink;
// session events are command-layer synthesized separately.
fn _assert_upload_event_sink_is_separate(_sink: Arc<dyn UploadEventSink>) {}
