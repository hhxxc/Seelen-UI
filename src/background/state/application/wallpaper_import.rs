//! Auto-imports wallpapers downloaded into user watched folders.
//!
//! The folders are listed in `wallpaper-import-folders.txt` inside the app data directory
//! (one path per line, `#` for comments). Every new image/video supported as a wallpaper
//! is copied into the wallpaper library (the source file is left untouched), added to the
//! visible wallpaper collections and recorded in `wallpaper-import-state.json` so the same
//! source file is not imported twice. Files already present in the library (same file name
//! and size) are only recorded, so existing collections are not duplicated on first run.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, UNIX_EPOCH},
};

use notify_debouncer_full::{
    DebounceEventResult, Debouncer, RecommendedCache, new_debouncer,
    notify::{RecommendedWatcher, RecursiveMode},
};
use seelen_core::{
    resource::{ResourceText, SluResource},
    state::Wallpaper,
};
use serde::{Deserialize, Serialize};

use crate::{
    error::{Result, ResultLogExt},
    resources::{RESOURCES, thumbnails},
    state::FULL_STATE,
    utils::{constants::SEELEN_COMMON, date_based_hex_id},
};

const FOLDERS_FILE: &str = "wallpaper-import-folders.txt";
const STATE_FILE: &str = "wallpaper-import-state.json";
/// Quiet time after the last write before a file is considered finished downloading.
const DEBOUNCE_MS: u64 = 1200;
/// Interval between size/modified-time checks while waiting for the file to settle.
const SETTLE_INTERVAL_MS: u64 = 700;
/// Consecutive unchanged checks required before importing.
const SETTLE_CHECKS: u8 = 2;
/// Give up after ~28s of continuous writes (the next event will pick the file up again).
const SETTLE_MAX_TRIES: u8 = 40;

const FOLDERS_FILE_TEMPLATE: &str = "\
# Folders watched for new wallpapers (Seelen UI)
# One folder path per line. Supported image/video files found there are copied into the
# wallpaper library automatically; the source files are left untouched.
# Lines starting with # are ignored.
";

static FOLDERS_WATCHERS: OnceLock<Vec<Debouncer<RecommendedWatcher, RecommendedCache>>> =
    OnceLock::new();

/// Serializes imports so two events for the same file can not both import it.
static IMPORT_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct SourceStamp {
    size: u64,
    modified_ms: u64,
}

type ImportState = HashMap<String, SourceStamp>;

fn folders_file_path() -> PathBuf {
    SEELEN_COMMON.app_data_dir().join(FOLDERS_FILE)
}

fn state_file_path() -> PathBuf {
    SEELEN_COMMON.app_data_dir().join(STATE_FILE)
}

fn load_folders() -> Vec<PathBuf> {
    let path = folders_file_path();
    let Ok(content) = std::fs::read_to_string(&path) else {
        if !path.exists() {
            let _ = std::fs::write(&path, FOLDERS_FILE_TEMPLATE);
        }
        return vec![];
    };
    content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(PathBuf::from)
        .filter(|folder| {
            let is_dir = folder.is_dir();
            if !is_dir {
                log::warn!(
                    "Wallpaper import folder does not exist: {}",
                    folder.display()
                );
            }
            is_dir
        })
        .collect()
}

fn load_import_state() -> ImportState {
    std::fs::read_to_string(state_file_path())
        .ok()
        .and_then(|content| serde_json::from_str(&content).ok())
        .unwrap_or_default()
}

fn save_import_state(state: &ImportState) -> Result<()> {
    let content = serde_json::to_string_pretty(state)?;
    std::fs::write(state_file_path(), content)?;
    Ok(())
}

fn state_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn is_supported(path: &Path) -> bool {
    let Some(ext) = path.extension() else {
        return false;
    };
    let ext = ext.to_string_lossy().to_lowercase();
    Wallpaper::SUPPORTED_IMAGES.contains(&ext.as_str())
        || Wallpaper::SUPPORTED_VIDEOS.contains(&ext.as_str())
}

/// Friendly display name: file name without extension and without a leading `【source】` tag.
fn display_name_from(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let cleaned = if let Some(rest) = stem.strip_prefix('【') {
        match rest.split_once('】') {
            Some((_, tail)) if !tail.trim().is_empty() => tail.trim().to_string(),
            _ => stem.clone(),
        }
    } else {
        stem.clone()
    };
    if cleaned.is_empty() { stem } else { cleaned }
}

fn list_candidates(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return vec![];
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && is_supported(path))
        .collect()
}

/// Whether the library already holds a wallpaper with the same file name and size.
fn library_already_has(path: &Path, size: u64) -> bool {
    let Some(file_name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
        return false;
    };
    let mut found = false;
    RESOURCES.wallpapers.iter_sync(|_, wallpaper| {
        if wallpaper.filename.as_deref() != Some(file_name.as_str()) {
            return true;
        }
        if let Ok(directory) = wallpaper.metadata.directory()
            && let Ok(meta) = std::fs::metadata(directory.join(&file_name))
            && meta.len() == size
        {
            found = true;
            return false;
        }
        true
    });
    found
}

/// Starts watching the configured folders and imports files downloaded while the app was off.
pub fn initialize_wallpaper_import() {
    let folders = load_folders();

    let mut debouncers = Vec::new();
    for folder in &folders {
        let mut debouncer = match new_debouncer(
            Duration::from_millis(DEBOUNCE_MS),
            None,
            |result: DebounceEventResult| match result {
                Ok(events) => {
                    let mut candidates = Vec::new();
                    for event in events {
                        for path in event.event.paths {
                            if is_supported(&path) {
                                candidates.push(path);
                            }
                        }
                    }
                    if !candidates.is_empty() {
                        crate::get_tokio_handle().spawn(async move {
                            import_files(candidates).await.log_error();
                        });
                    }
                }
                Err(errors) => errors
                    .iter()
                    .for_each(|e| log::error!("Wallpaper import watcher error: {e:?}")),
            },
        ) {
            Ok(debouncer) => debouncer,
            Err(err) => {
                log::error!("Failed to create wallpaper import watcher: {err:?}");
                continue;
            }
        };
        if let Err(err) = debouncer.watch(folder, RecursiveMode::NonRecursive) {
            log::error!(
                "Failed to watch wallpaper import folder {}: {err:?}",
                folder.display()
            );
            continue;
        }
        log::info!(
            "Auto-importing wallpapers downloaded into {}",
            folder.display()
        );
        debouncers.push(debouncer);
    }
    if !debouncers.is_empty() {
        let _ = FOLDERS_WATCHERS.set(debouncers);
    }

    let existing: Vec<PathBuf> = folders.iter().flat_map(|f| list_candidates(f)).collect();
    if !existing.is_empty() {
        crate::get_tokio_handle().spawn(async move {
            import_files(existing).await.log_error();
        });
    }
}

async fn import_files(paths: Vec<PathBuf>) -> Result<()> {
    let _guard = IMPORT_LOCK.lock().await;
    let mut state = load_import_state();
    for path in paths {
        match import_one(&path, &mut state).await {
            Ok(true) => {
                if let Err(err) = save_import_state(&state) {
                    log::error!("Failed to save wallpaper import state: {err:?}");
                }
            }
            Ok(false) => {}
            Err(err) => log::error!(
                "Failed to auto-import wallpaper {}: {err:?}",
                path.display()
            ),
        }
    }
    Ok(())
}

/// Waits until the file stops changing and returns its stamp, or `None` if it vanished.
async fn wait_until_stable(path: &Path) -> Option<SourceStamp> {
    let mut last: Option<SourceStamp> = None;
    let mut stable = 0u8;
    for _ in 0..SETTLE_MAX_TRIES {
        let meta = tokio::fs::metadata(path).await.ok()?;
        if !meta.is_file() {
            return None;
        }
        let modified = meta.modified().ok()?;
        let stamp = SourceStamp {
            size: meta.len(),
            modified_ms: modified
                .duration_since(UNIX_EPOCH)
                .ok()
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
        };
        if last == Some(stamp) {
            stable += 1;
            if stable >= SETTLE_CHECKS {
                return Some(stamp);
            }
        } else {
            stable = 0;
            last = Some(stamp);
        }
        tokio::time::sleep(Duration::from_millis(SETTLE_INTERVAL_MS)).await;
    }
    log::warn!(
        "Skipping wallpaper import, file is still being written: {}",
        path.display()
    );
    None
}

/// Returns `true` when the import state was updated (a new wallpaper was imported or an
/// already existing library entry was recorded).
async fn import_one(path: &Path, state: &mut ImportState) -> Result<bool> {
    if !is_supported(path) {
        return Ok(false);
    }
    let Some(stamp) = wait_until_stable(path).await else {
        return Ok(false);
    };
    let key = state_key(path);
    if state.get(&key) == Some(&stamp) {
        return Ok(false);
    }

    // files that are already in the library (added manually before the folder was configured)
    // are only recorded so they are not imported a second time
    if library_already_has(path, stamp.size) {
        state.insert(key, stamp);
        return Ok(true);
    }

    let folder = SEELEN_COMMON
        .user_wallpapers_path()
        .join(date_based_hex_id());
    let mut wallpaper = Wallpaper::create_from_file(path, &folder, true).await?;
    let display_name = display_name_from(path);
    wallpaper.metadata.display_name = ResourceText::En(display_name.clone());
    wallpaper.save().await?;

    // generates and persists the thumbnail for images (and upserts the updated resource)
    thumbnails::ensure_thumbnail(wallpaper.clone())
        .await
        .ok_logged();

    // keep every visible collection complete so new downloads join the rotation too
    let id = wallpaper.id.clone();
    let changed = Arc::new(AtomicBool::new(false));
    FULL_STATE.rcu(|state| {
        let mut state = state.cloned();
        for collection in &mut state.settings.wallpaper_collections {
            if collection.hidden || collection.wallpapers.contains(&id) {
                continue;
            }
            collection.wallpapers.push(id.clone());
            changed.store(true, Ordering::Relaxed);
        }
        state
    });
    if changed.load(Ordering::Relaxed) {
        FULL_STATE.load().write_settings().log_error();
    }

    state.insert(key, stamp);
    log::info!(
        "Auto-imported wallpaper \"{display_name}\" from {}",
        path.display()
    );
    Ok(true)
}
