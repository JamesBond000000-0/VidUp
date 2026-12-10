//! Banner image rendering for uploads and templates (Task 4).
//!
//! Mirrors the C# display path: `UploadViewModel.ImageBitmap` and
//! `TemplateViewModel.ImageBitmap` decode with WPF
//! `DecodePixelWidth = 1240` (banner ~620px wide, 2x for high DPI).
//! WPF turns the source into a display bitmap, so no source format is
//! preserved on the C# side either. This module therefore always
//! encodes PNG output (see [`PNG_MIME`]); the wire carries raw bytes
//! only and the frontend blobs them as `image/png`.
//!
//! Resolution mirrors the C# image properties plus the Phase 4
//! controller ruling:
//! - upload: `thumbnail_file_path` -> its template's banner
//!   (`template.image_file_path` via `upload.template_id`) -> bundled
//!   default;
//! - template: `image_file_path` -> bundled default;
//! - a missing/undecodable file (or unknown GUID) falls back to the
//!   bundled default image, never an error;
//! - explicit path targets (pre-save previews) are guarded: extension
//!   whitelist `png`/`jpg`/`jpeg`, must exist and be a file, at most
//!   32 MiB; guard failures are errors. A whitelisted existing file
//!   that cannot be decoded yields the default image bytes.
//!
//! Rendered results are cached by `(path, mtime)`; the cache is
//! bounded by clearing it once it grows past [`CACHE_MAX_ENTRIES`].

use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Target width in pixels, matching WPF `DecodePixelWidth = 1240`.
pub const RENDER_WIDTH: u32 = 1240;

/// Maximum file size accepted for explicit path targets.
pub const MAX_PATH_IMAGE_BYTES: u64 = 32 * 1024 * 1024;

/// Cache entry cap; the cache is cleared when it grows past this.
pub const CACHE_MAX_ENTRIES: usize = 64;

/// Mime of every rendered result: output is always encoded PNG.
pub const PNG_MIME: &str = "image/png";

/// Bundled fallback image, copied from `VidUp.UI/Images/defaultupload.png`.
pub const DEFAULT_IMAGE_BYTES: &[u8] = include_bytes!("../assets/defaultupload.png");

/// One rendered image. `mime` always describes `bytes` (always PNG).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RenderedImage {
    pub mime: String,
    pub bytes: Vec<u8>,
}

impl RenderedImage {
    /// The bundled default image as a rendered result.
    pub fn default_image() -> Self {
        Self {
            mime: PNG_MIME.to_string(),
            bytes: DEFAULT_IMAGE_BYTES.to_vec(),
        }
    }
}

/// `(path, mtime in nanos since the Unix epoch)` -> rendered bytes.
pub type ImageCache = Mutex<HashMap<(PathBuf, u128), RenderedImage>>;

/// An empty image cache (stored on `AppState`).
pub fn new_image_cache() -> ImageCache {
    Mutex::new(HashMap::new())
}

/// Entity selector half of the wire target: `{kind, guid}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntityKind {
    Template,
    Upload,
}

/// `{kind: "template"|"upload", guid}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntityTarget {
    pub kind: EntityKind,
    pub guid: uuid::Uuid,
}

/// `{path}`: an explicit image path (pre-save preview).
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathTarget {
    pub path: String,
}

/// Wire target: exactly one of `{kind, guid}` or `{path}`.
/// Mixed or ambiguous objects fail to deserialize.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(untagged)]
pub enum ImageTarget {
    Entity(EntityTarget),
    Path(PathTarget),
}

fn lock_cache(
    cache: &ImageCache,
) -> std::sync::MutexGuard<'_, HashMap<(PathBuf, u128), RenderedImage>> {
    cache.lock().unwrap_or_else(|error| error.into_inner())
}

fn cache_lookup(cache: &ImageCache, path: &Path, mtime: u128) -> Option<RenderedImage> {
    lock_cache(cache).get(&(path.to_path_buf(), mtime)).cloned()
}

fn cache_store(cache: &ImageCache, path: &Path, mtime: u128, rendered: RenderedImage) {
    let mut entries = lock_cache(cache);
    entries.insert((path.to_path_buf(), mtime), rendered);
    if entries.len() > CACHE_MAX_ENTRIES {
        entries.clear();
    }
}

fn mtime_nanos(metadata: &std::fs::Metadata) -> u128 {
    metadata
        .modified()
        .ok()
        .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0)
}

/// Shrinks to [`RENDER_WIDTH`] keeping aspect; never enlarges.
fn fit_to_banner_width(image: image::DynamicImage) -> image::DynamicImage {
    if image.width() <= RENDER_WIDTH {
        return image;
    }
    let height = (image.height() as f64 * RENDER_WIDTH as f64 / image.width() as f64)
        .round()
        .max(1.0) as u32;
    image.resize_exact(RENDER_WIDTH, height, image::imageops::FilterType::Lanczos3)
}

/// Decodes any supported source (PNG/JPEG) and re-encodes it as PNG at
/// banner width. `None` when the bytes are not a decodable image.
pub fn render_image_bytes(source: &[u8]) -> Option<RenderedImage> {
    let image = fit_to_banner_width(image::load_from_memory(source).ok()?);
    let mut bytes = Vec::new();
    image
        .write_to(std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
        .ok()?;
    Some(RenderedImage {
        mime: PNG_MIME.to_string(),
        bytes,
    })
}

/// Reads and renders a file through the `(path, mtime)` cache.
/// `None` when the file is missing, not a regular file, too large, or
/// not a decodable image.
fn render_file_cached(cache: &ImageCache, path: &Path) -> Option<RenderedImage> {
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_PATH_IMAGE_BYTES {
        return None;
    }
    let mtime = mtime_nanos(&metadata);
    if let Some(rendered) = cache_lookup(cache, path, mtime) {
        return Some(rendered);
    }
    let rendered = render_image_bytes(&std::fs::read(path).ok()?)?;
    cache_store(cache, path, mtime, rendered.clone());
    Some(rendered)
}

fn allowed_extension(path: &Path) -> bool {
    path.extension()
        .map(|extension| {
            matches!(
                extension.to_string_lossy().to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg"
            )
        })
        .unwrap_or(false)
}

fn non_empty_path(path: Option<&str>) -> Option<PathBuf> {
    path.map(str::trim)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

/// Candidate image paths for an entity, in fallback order:
/// template banner for templates; upload thumbnail then its template
/// banner for uploads.
fn entity_candidate_paths(
    graph: &crate::persistence::save::ContentGraph,
    kind: EntityKind,
    guid: uuid::Uuid,
) -> Vec<PathBuf> {
    match kind {
        EntityKind::Template => graph
            .template_by_id(&guid)
            .and_then(|template| non_empty_path(template.image_file_path.as_deref()))
            .into_iter()
            .collect(),
        EntityKind::Upload => {
            let Some(upload) = graph.upload_by_id(&guid) else {
                return Vec::new();
            };
            let mut paths = Vec::new();
            if let Some(path) = non_empty_path(upload.thumbnail_file_path.as_deref()) {
                paths.push(path);
            }
            if let Some(path) = upload
                .template_id
                .and_then(|template_id| graph.template_by_id(&template_id))
                .and_then(|template| non_empty_path(template.image_file_path.as_deref()))
            {
                paths.push(path);
            }
            paths
        }
    }
}

fn render_entity_target(
    graph: &crate::persistence::save::ContentGraph,
    cache: &ImageCache,
    kind: EntityKind,
    guid: uuid::Uuid,
) -> RenderedImage {
    entity_candidate_paths(graph, kind, guid)
        .iter()
        .find_map(|path| render_file_cached(cache, path))
        .unwrap_or_else(RenderedImage::default_image)
}

/// Path target guards: extension whitelist, exists, regular file,
/// at most [`MAX_PATH_IMAGE_BYTES`]. Guard failures are errors; a
/// guarded but undecodable file yields the default image.
fn render_path_target(cache: &ImageCache, path: &str) -> Result<RenderedImage, String> {
    let path = Path::new(path);
    if !allowed_extension(path) {
        return Err("Image path must be a .png, .jpg or .jpeg file.".to_string());
    }
    let metadata = std::fs::metadata(path).map_err(|_| "Image file not found.".to_string())?;
    if !metadata.is_file() {
        return Err("Image path is not a file.".to_string());
    }
    if metadata.len() > MAX_PATH_IMAGE_BYTES {
        return Err(format!(
            "Image file is too large (maximum {} MiB).",
            MAX_PATH_IMAGE_BYTES / (1024 * 1024)
        ));
    }
    Ok(render_file_cached(cache, path).unwrap_or_else(RenderedImage::default_image))
}

/// Renders one target against the given graph and cache.
///
/// Entity targets never fail (unknown GUIDs / missing images yield the
/// default image); path targets fail only on the guard checks.
pub fn render_for_target(
    graph: &crate::persistence::save::ContentGraph,
    cache: &ImageCache,
    target: ImageTarget,
) -> Result<RenderedImage, String> {
    match target {
        ImageTarget::Entity(entity) => {
            Ok(render_entity_target(graph, cache, entity.kind, entity.guid))
        }
        ImageTarget::Path(path) => render_path_target(cache, &path.path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::enums::{TemplateMode, UplStatus, Visibility};
    use crate::domain::template::Template;
    use crate::domain::upload::Upload;
    use crate::persistence::save::ContentGraph;
    use chrono::NaiveDateTime;
    use image::ImageFormat;
    use std::io::Cursor;
    use uuid::Uuid;

    fn stamp() -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2022, 3, 4)
            .unwrap()
            .and_hms_opt(5, 6, 7)
            .unwrap()
    }

    fn template(guid: Uuid, image: Option<&Path>) -> Template {
        Template {
            guid,
            created: stamp(),
            last_modified: stamp(),
            name: "Template".to_string(),
            title: None,
            description: None,
            tags: Vec::new(),
            visibility: Visibility::Private,
            upload_ids: Vec::new(),
            image_file_path: image.map(|path| path.to_string_lossy().into_owned()),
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
            youtube_account_id: Uuid::nil(),
            enable_automation: false,
            automation_settings: None,
        }
    }

    fn upload(guid: Uuid, thumbnail: Option<&Path>, template_id: Option<Uuid>) -> Upload {
        Upload {
            guid,
            created: stamp(),
            last_modified: stamp(),
            upload_start: None,
            upload_end: None,
            file_path: r"C:\Videos\first.mkv".to_string(),
            thumbnail_file_path: thumbnail.map(|path| path.to_string_lossy().into_owned()),
            playlist_id: None,
            template_id,
            status: UplStatus::ReadyForUpload,
            status_on_deserialization: None,
            publish_at: None,
            status_information: Vec::new(),
            title: "Upload".to_string(),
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
            youtube_account_id: Uuid::nil(),
        }
    }

    fn encode(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let buffer = image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([(x % 251) as u8, (y % 241) as u8, 128])
        });
        let dynamic = image::DynamicImage::ImageRgb8(buffer);
        let mut bytes = Vec::new();
        dynamic.write_to(Cursor::new(&mut bytes), format).unwrap();
        bytes
    }

    fn write_file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn temp_dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn decoded_width(rendered: &RenderedImage) -> u32 {
        image::load_from_memory(&rendered.bytes).unwrap().width()
    }

    fn assert_mime_matches_bytes(rendered: &RenderedImage) {
        assert_eq!(rendered.mime, PNG_MIME);
        assert_eq!(
            image::guess_format(&rendered.bytes).unwrap(),
            ImageFormat::Png,
            "mime must describe the actual encoded bytes"
        );
    }

    fn empty_graph() -> ContentGraph {
        ContentGraph::default()
    }

    #[test]
    fn large_png_is_shrunk_to_1240_banner_width() {
        let dir = temp_dir();
        let path = write_file(
            dir.path(),
            "large.png",
            &encode(2000, 1000, ImageFormat::Png),
        );
        let cache = new_image_cache();
        let rendered = render_for_target(
            &empty_graph(),
            &cache,
            ImageTarget::Path(PathTarget {
                path: path.to_string_lossy().into_owned(),
            }),
        )
        .unwrap();
        assert_mime_matches_bytes(&rendered);
        let image = image::load_from_memory(&rendered.bytes).unwrap();
        assert_eq!(image.width(), RENDER_WIDTH);
        assert_eq!(image.height(), 620, "aspect ratio must be kept");
    }

    #[test]
    fn small_image_is_not_upscaled() {
        let dir = temp_dir();
        let path = write_file(dir.path(), "small.png", &encode(100, 50, ImageFormat::Png));
        let cache = new_image_cache();
        let rendered = render_for_target(
            &empty_graph(),
            &cache,
            ImageTarget::Path(PathTarget {
                path: path.to_string_lossy().into_owned(),
            }),
        )
        .unwrap();
        assert_mime_matches_bytes(&rendered);
        assert_eq!(
            decoded_width(&rendered),
            100,
            "small images are never enlarged"
        );
    }

    #[test]
    fn jpeg_input_is_decoded_and_returned_as_png() {
        let dir = temp_dir();
        let path = write_file(
            dir.path(),
            "large.jpg",
            &encode(2000, 1000, ImageFormat::Jpeg),
        );
        let cache = new_image_cache();
        let rendered = render_for_target(
            &empty_graph(),
            &cache,
            ImageTarget::Path(PathTarget {
                path: path.to_string_lossy().into_owned(),
            }),
        )
        .unwrap();
        assert_mime_matches_bytes(&rendered);
        assert_eq!(decoded_width(&rendered), RENDER_WIDTH);
    }

    #[test]
    fn default_image_is_png() {
        assert_mime_matches_bytes(&RenderedImage::default_image());
    }

    #[test]
    fn unknown_guid_falls_back_to_default_image() {
        let cache = new_image_cache();
        let rendered = render_for_target(
            &empty_graph(),
            &cache,
            ImageTarget::Entity(EntityTarget {
                kind: EntityKind::Upload,
                guid: Uuid::new_v4(),
            }),
        )
        .unwrap();
        assert_eq!(rendered, RenderedImage::default_image());
    }

    #[test]
    fn template_guid_uses_image_file_path() {
        let dir = temp_dir();
        let path = write_file(
            dir.path(),
            "banner.png",
            &encode(2000, 500, ImageFormat::Png),
        );
        let template_guid = Uuid::new_v4();
        let mut graph = empty_graph();
        graph.templates.push(template(template_guid, Some(&path)));
        let cache = new_image_cache();
        let rendered = render_for_target(
            &graph,
            &cache,
            ImageTarget::Entity(EntityTarget {
                kind: EntityKind::Template,
                guid: template_guid,
            }),
        )
        .unwrap();
        assert_mime_matches_bytes(&rendered);
        assert_eq!(decoded_width(&rendered), RENDER_WIDTH);
    }

    #[test]
    fn template_guid_without_image_falls_back_to_default() {
        let template_guid = Uuid::new_v4();
        let mut graph = empty_graph();
        graph.templates.push(template(template_guid, None));
        let cache = new_image_cache();
        let rendered = render_for_target(
            &graph,
            &cache,
            ImageTarget::Entity(EntityTarget {
                kind: EntityKind::Template,
                guid: template_guid,
            }),
        )
        .unwrap();
        assert_eq!(rendered, RenderedImage::default_image());
    }

    #[test]
    fn upload_guid_prefers_thumbnail_over_template_banner() {
        let dir = temp_dir();
        let thumbnail = write_file(
            dir.path(),
            "thumb.png",
            &encode(2000, 800, ImageFormat::Png),
        );
        let banner = write_file(
            dir.path(),
            "banner.png",
            &encode(300, 100, ImageFormat::Png),
        );
        let template_guid = Uuid::new_v4();
        let upload_guid = Uuid::new_v4();
        let mut graph = empty_graph();
        graph.templates.push(template(template_guid, Some(&banner)));
        graph
            .uploads_all
            .push(upload(upload_guid, Some(&thumbnail), Some(template_guid)));
        let cache = new_image_cache();
        let rendered = render_for_target(
            &graph,
            &cache,
            ImageTarget::Entity(EntityTarget {
                kind: EntityKind::Upload,
                guid: upload_guid,
            }),
        )
        .unwrap();
        assert_eq!(decoded_width(&rendered), RENDER_WIDTH);
    }

    #[test]
    fn upload_guid_falls_back_from_missing_thumbnail_to_template_banner() {
        let dir = temp_dir();
        let missing = dir.path().join("missing.png");
        let banner = write_file(
            dir.path(),
            "banner.png",
            &encode(2000, 500, ImageFormat::Png),
        );
        let template_guid = Uuid::new_v4();
        let upload_guid = Uuid::new_v4();
        let mut graph = empty_graph();
        graph.templates.push(template(template_guid, Some(&banner)));
        graph
            .uploads_all
            .push(upload(upload_guid, Some(&missing), Some(template_guid)));
        let cache = new_image_cache();
        let rendered = render_for_target(
            &graph,
            &cache,
            ImageTarget::Entity(EntityTarget {
                kind: EntityKind::Upload,
                guid: upload_guid,
            }),
        )
        .unwrap();
        assert_eq!(decoded_width(&rendered), RENDER_WIDTH);
    }

    #[test]
    fn upload_guid_without_thumbnail_or_template_falls_back_to_default() {
        let upload_guid = Uuid::new_v4();
        let mut graph = empty_graph();
        graph.uploads_all.push(upload(upload_guid, None, None));
        let cache = new_image_cache();
        let rendered = render_for_target(
            &graph,
            &cache,
            ImageTarget::Entity(EntityTarget {
                kind: EntityKind::Upload,
                guid: upload_guid,
            }),
        )
        .unwrap();
        assert_eq!(rendered, RenderedImage::default_image());
    }

    #[test]
    fn path_target_rejects_extension_outside_whitelist() {
        let dir = temp_dir();
        let path = write_file(
            dir.path(),
            "not_an_image.gif",
            &encode(10, 10, ImageFormat::Png),
        );
        let cache = new_image_cache();
        let result = render_for_target(
            &empty_graph(),
            &cache,
            ImageTarget::Path(PathTarget {
                path: path.to_string_lossy().into_owned(),
            }),
        );
        assert!(result.is_err());
    }

    #[test]
    fn path_target_rejects_missing_file() {
        let dir = temp_dir();
        let path = dir.path().join("does-not-exist.png");
        let cache = new_image_cache();
        let result = render_for_target(
            &empty_graph(),
            &cache,
            ImageTarget::Path(PathTarget {
                path: path.to_string_lossy().into_owned(),
            }),
        );
        assert!(result.is_err());
    }

    #[test]
    fn path_target_rejects_oversized_file() {
        let dir = temp_dir();
        let path = dir.path().join("huge.png");
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(MAX_PATH_IMAGE_BYTES + 1).unwrap();
        let cache = new_image_cache();
        let result = render_for_target(
            &empty_graph(),
            &cache,
            ImageTarget::Path(PathTarget {
                path: path.to_string_lossy().into_owned(),
            }),
        );
        assert!(result.is_err());
    }

    #[test]
    fn path_target_rejects_directory() {
        let dir = temp_dir();
        let path = dir.path().join("folder.png");
        std::fs::create_dir(&path).unwrap();
        let cache = new_image_cache();
        let result = render_for_target(
            &empty_graph(),
            &cache,
            ImageTarget::Path(PathTarget {
                path: path.to_string_lossy().into_owned(),
            }),
        );
        assert!(result.is_err());
    }

    #[test]
    fn path_target_accepts_uppercase_extension() {
        let dir = temp_dir();
        let path = write_file(
            dir.path(),
            "photo.JPG",
            &encode(2000, 1000, ImageFormat::Jpeg),
        );
        let cache = new_image_cache();
        let rendered = render_for_target(
            &empty_graph(),
            &cache,
            ImageTarget::Path(PathTarget {
                path: path.to_string_lossy().into_owned(),
            }),
        )
        .unwrap();
        assert_eq!(decoded_width(&rendered), RENDER_WIDTH);
    }

    #[test]
    fn path_target_undecodable_file_yields_default_image() {
        let dir = temp_dir();
        let path = write_file(dir.path(), "broken.png", b"this is not an image");
        let cache = new_image_cache();
        let rendered = render_for_target(
            &empty_graph(),
            &cache,
            ImageTarget::Path(PathTarget {
                path: path.to_string_lossy().into_owned(),
            }),
        )
        .unwrap();
        assert_eq!(rendered, RenderedImage::default_image());
    }

    #[test]
    fn cache_hit_returns_same_bytes_until_mtime_changes() {
        let dir = temp_dir();
        let path = write_file(
            dir.path(),
            "cached.png",
            &encode(2000, 1000, ImageFormat::Png),
        );
        let cache = new_image_cache();
        let target = || {
            ImageTarget::Path(PathTarget {
                path: path.to_string_lossy().into_owned(),
            })
        };

        let first = render_for_target(&empty_graph(), &cache, target()).unwrap();
        assert_eq!(lock_cache(&cache).len(), 1);
        let second = render_for_target(&empty_graph(), &cache, target()).unwrap();
        assert_eq!(first, second);
        assert_eq!(
            lock_cache(&cache).len(),
            1,
            "unchanged mtime must hit the cache"
        );

        let old_mtime = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::fs::write(&path, encode(100, 50, ImageFormat::Png)).unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(old_mtime + std::time::Duration::from_secs(10))
            .unwrap();

        let third = render_for_target(&empty_graph(), &cache, target()).unwrap();
        assert_ne!(
            first.bytes, third.bytes,
            "a new mtime must re-render, not serve stale bytes"
        );
        assert_eq!(decoded_width(&third), 100);
        assert_eq!(lock_cache(&cache).len(), 2);
    }

    #[test]
    fn cache_is_bounded_by_clearing_past_64_entries() {
        let cache = new_image_cache();
        for index in 0..CACHE_MAX_ENTRIES {
            cache_store(
                &cache,
                Path::new(&format!("file-{index}.png")),
                index as u128,
                RenderedImage::default_image(),
            );
        }
        assert_eq!(lock_cache(&cache).len(), CACHE_MAX_ENTRIES);
        cache_store(
            &cache,
            Path::new("one-too-many.png"),
            0,
            RenderedImage::default_image(),
        );
        assert_eq!(
            lock_cache(&cache).len(),
            0,
            "cache clears once over the cap"
        );
    }

    fn parse(json: &str) -> Result<ImageTarget, serde_json::Error> {
        serde_json::from_str(json)
    }

    #[test]
    fn wire_target_accepts_guid_and_path_shapes() {
        let guid = "11111111-2222-3333-4444-555555555555";
        assert_eq!(
            parse(&format!(r#"{{"kind":"upload","guid":"{guid}"}}"#)).unwrap(),
            ImageTarget::Entity(EntityTarget {
                kind: EntityKind::Upload,
                guid: Uuid::parse_str(guid).unwrap(),
            })
        );
        assert_eq!(
            parse(&format!(r#"{{"kind":"template","guid":"{guid}"}}"#)).unwrap(),
            ImageTarget::Entity(EntityTarget {
                kind: EntityKind::Template,
                guid: Uuid::parse_str(guid).unwrap(),
            })
        );
        assert_eq!(
            parse(r#"{"path":"C:\\shots\\preview.png"}"#).unwrap(),
            ImageTarget::Path(PathTarget {
                path: r"C:\shots\preview.png".to_string(),
            })
        );
    }

    #[test]
    fn wire_target_rejects_ambiguous_or_invalid_shapes() {
        let guid = "11111111-2222-3333-4444-555555555555";
        assert!(
            parse(&format!(
                r#"{{"kind":"upload","guid":"{guid}","path":"C:\\x.png"}}"#
            ))
            .is_err()
        );
        assert!(parse(&format!(r#"{{"kind":"bogus","guid":"{guid}"}}"#)).is_err());
        assert!(parse(r#"{"guid":"11111111-2222-3333-4444-555555555555"}"#).is_err());
        assert!(parse("{}").is_err());
        assert!(parse(r#"{"path":5}"#).is_err());
    }
}
