//! All the work runs on a single worker thread: it owns the native layer and the saved state,
//! so requests are serialized without locks.

#[cfg(windows)]
mod windows;

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::LazyLock,
};

use crossbeam_channel::{Sender, bounded, unbounded};

use crate::{error::Result, platform};

use super::domain::{
    NativeWallpaperSystem, OriginalWallpaper, SavedState, black_bmp, is_seelen_owned, paths_eq,
};

#[cfg(windows)]
type Platform = windows::WindowsNativeWallpaper;

const STATE_FILENAME: &str = "state.json";
const BLACK_FILENAME: &str = "black.bmp";
/// Folder with the monitor-sized copies handed over to the shell.
const CACHE_FOLDER: &str = "cache";
/// Formats `image` can re-encode to jpeg. Anything else is passed to the shell untouched.
const SUPPORTED_SOURCES: [&str; 7] = ["jpg", "jpeg", "png", "bmp", "webp", "tif", "tiff"];
const JPEG_QUALITY: u8 = 90;
/// Monitor-sized copies kept in the cache, so switching back to a wallpaper is instant.
const CACHE_KEEP_FILES: usize = 16;

/// Drops the oldest cached copies once there are more than `max_files`.
fn prune_cache(folder: &Path, keep: &Path, max_files: usize) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut others: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.path() != keep)
        .filter_map(|entry| {
            let metadata = entry.metadata().ok()?;
            if !metadata.is_file() {
                return None;
            }
            let modified = metadata.modified().unwrap_or(std::time::UNIX_EPOCH);
            Some((modified, entry.path()))
        })
        .collect();

    if others.len() < max_files {
        return;
    }

    others.sort_by_key(|(modified, _)| *modified);
    let excess = others.len() + 1 - max_files;
    for (_, path) in others.into_iter().take(excess) {
        let _ = std::fs::remove_file(path);
    }
}

pub struct NativeWallpaperManager {
    worker: Sender<Request>,
}

impl NativeWallpaperManager {
    pub fn instance() -> &'static Self {
        static MANAGER: LazyLock<NativeWallpaperManager> =
            LazyLock::new(NativeWallpaperManager::create);
        &MANAGER
    }

    fn create() -> Self {
        Self {
            worker: spawn_worker(),
        }
    }

    /// Sets the native wallpaper, `None` means black. Blocks until applied.
    pub fn set(&self, path: Option<PathBuf>) -> Result<()> {
        self.request(Job::Set(path))
    }

    /// Restores the user's original wallpaper, no-op if it was never changed. Blocks until restored.
    pub fn restore(&self) -> Result<()> {
        self.request(Job::Restore)
    }

    fn request(&self, job: Job) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.worker
            .send((job, tx))
            .map_err(|_| "Native wallpaper worker is not running")?;
        rx.recv()?
    }
}

enum Job {
    Set(Option<PathBuf>),
    Restore,
}

type Request = (Job, Sender<Result<()>>);

struct Worker {
    platform: Platform,
    folder: Option<PathBuf>,
    /// `Some` while the native wallpaper is managed by us.
    state: Option<SavedState>,
}

impl Worker {
    fn load(platform: Platform) -> Self {
        let folder = platform::local_data_dir()
            .map(|dir| dir.join("native-wallpaper"))
            .inspect_err(|err| log::error!("Native wallpaper folder unavailable: {err:?}"))
            .ok();
        let state = folder.as_ref().and_then(|folder| {
            let content = std::fs::read(folder.join(STATE_FILENAME)).ok()?;
            match serde_json::from_slice::<SavedState>(&content) {
                Ok(state) => {
                    log::info!("Found the user's wallpaper saved by a previous session");
                    Some(state)
                }
                Err(err) => {
                    log::error!("Invalid saved native wallpaper state: {err:?}");
                    None
                }
            }
        });
        Self {
            platform,
            folder,
            state,
        }
    }

    fn folder(&self) -> Result<&Path> {
        Ok(self
            .folder
            .as_deref()
            .ok_or("Native wallpaper folder unavailable")?)
    }

    fn set(&mut self, path: Option<PathBuf>) -> Result<()> {
        let target = match path {
            Some(path) if path.is_file() => path,
            _ => self.black_wallpaper()?,
        };
        // the shell transcodes whatever it is given to the monitor size on every call, which is
        // what made a wallpaper switch freeze the whole desktop on 4K/7K images: hand over an
        // already monitor-sized copy instead, so that step becomes a cheap copy.
        let target = match self.shell_ready(&target) {
            Ok(prepared) => prepared,
            Err(err) => {
                log::warn!("Native wallpaper keeps the original file: {err:?}");
                target
            }
        };
        let target_str = target.to_string_lossy().to_string();

        let current = self.platform.wallpapers()?;

        match &mut self.state {
            None => {
                self.state = Some(SavedState {
                    original: self.platform.snapshot(current.clone())?,
                    applied: None,
                });
            }
            Some(state) => {
                // the user (or another app) changed the wallpaper while we managed it,
                // that one is now the wallpaper to restore.
                let changed_externally = current.iter().any(|(_, wallpaper)| {
                    !state.is_applied(wallpaper) && !is_seelen_owned(wallpaper)
                });
                if changed_externally {
                    log::info!(
                        "Native wallpaper was changed externally, saving it as the original"
                    );
                    state.original = self.platform.snapshot(current.clone())?;
                    state.applied = None;
                }
            }
        }

        let state = self.state.as_mut().expect("state was set above");
        let already_applied = state.is_applied(&target_str)
            && current
                .iter()
                .all(|(_, wallpaper)| paths_eq(wallpaper, &target_str));
        if already_applied {
            return Ok(());
        }

        // persisted before touching the wallpaper, so a crash never loses the original one
        state.applied = Some(target_str.clone());
        self.save()?;

        log::debug!("Setting native wallpaper: {target_str}");
        let started = std::time::Instant::now();
        let result = self.platform.set_filled_wallpaper(&target_str);
        log::debug!(
            "Native wallpaper applied in {}ms",
            started.elapsed().as_millis()
        );
        result
    }

    /// Monitor-sized jpeg copy of `source`, cached between runs.
    ///
    /// `IDesktopWallpaper::SetWallpaper` makes the shell decode, downscale and re-encode the
    /// image for every monitor, synchronously. With a 4K/7K original that blocks the desktop for
    /// hundreds of milliseconds on each wallpaper change, even though the image is painted by
    /// our webviews and this native copy is never actually seen.
    fn shell_ready(&self, source: &Path) -> Result<PathBuf> {
        let extension = source
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .unwrap_or_default();
        if !SUPPORTED_SOURCES.contains(&extension.as_str()) {
            return Ok(source.to_path_buf());
        }

        let Some((max_width, max_height)) = self.platform.largest_monitor_size()? else {
            return Ok(source.to_path_buf());
        };

        // header only, no pixel decoding
        let (width, height) = image::ImageReader::open(source)?
            .with_guessed_format()?
            .into_dimensions()?;
        if width <= max_width && height <= max_height {
            return Ok(source.to_path_buf());
        }

        let folder = self.folder()?.join(CACHE_FOLDER);
        std::fs::create_dir_all(&folder)?;

        let mut hasher = DefaultHasher::new();
        source.hash(&mut hasher);
        std::fs::metadata(source)?.modified().ok().hash(&mut hasher);
        let name = format!("{:016x}-{max_width}x{max_height}.jpg", hasher.finish());
        let cached = folder.join(name);
        if cached.is_file() {
            return Ok(cached);
        }

        log::debug!("Preparing the native wallpaper: {source:?} -> {cached:?}");
        // fit inside instead of cropping: the fill position and any other monitor aspect are
        // still handled by the shell, which now only has to scale a small image
        let started = std::time::Instant::now();
        let resized = image::open(source)?.resize(
            max_width,
            max_height,
            image::imageops::FilterType::Triangle,
        );
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(
            std::fs::File::create(&cached)?,
            JPEG_QUALITY,
        );
        encoder.encode_image(&resized.to_rgb8())?;
        log::debug!(
            "Prepared the native wallpaper in {}ms ({}x{} -> {}x{})",
            started.elapsed().as_millis(),
            resized.width(),
            resized.height(),
            max_width,
            max_height
        );

        // keep a few copies around: alternating between wallpapers must not re-encode the
        // original every single time, so only the oldest ones are dropped
        prune_cache(&folder, &cached, CACHE_KEEP_FILES);

        Ok(cached)
    }

    fn restore(&mut self) -> Result<()> {
        let Some(state) = self.state.take() else {
            return Ok(());
        };

        log::info!("Restoring the user's native wallpaper");
        if let Err(err) = self.apply_original(&state.original) {
            // keep it to try again on the next restore
            self.state = Some(state);
            return Err(err);
        }

        if let Ok(folder) = self.folder() {
            let _ = std::fs::remove_file(folder.join(STATE_FILENAME));
        }
        Ok(())
    }

    fn apply_original(&self, original: &OriginalWallpaper) -> Result<()> {
        self.platform.set_style(original)?;

        if let Some(slideshow) = &original.slideshow {
            match self.platform.set_slideshow(slideshow) {
                Ok(()) => return Ok(()),
                // e.g. its folder was deleted, the static wallpapers are restored instead
                Err(err) => log::error!("Failed to restore the slideshow: {err:?}"),
            }
        }

        let fallback = original
            .by_monitor
            .first()
            .map(|(_, wallpaper)| wallpaper.as_str())
            .unwrap_or_default();
        let same_for_all = original
            .by_monitor
            .iter()
            .all(|(_, wallpaper)| paths_eq(wallpaper, fallback));

        if same_for_all {
            return self.platform.set_wallpaper(None, fallback);
        }

        for (monitor, _) in self.platform.wallpapers()? {
            let wallpaper = original
                .by_monitor
                .iter()
                .find(|(saved, _)| saved.eq_ignore_ascii_case(&monitor))
                .map(|(_, wallpaper)| wallpaper.as_str())
                .unwrap_or(fallback);
            if let Err(err) = self.platform.set_wallpaper(Some(&monitor), wallpaper) {
                log::error!("Failed to restore the wallpaper of monitor {monitor}: {err:?}");
            }
        }
        Ok(())
    }

    fn save(&self) -> Result<()> {
        let folder = self.folder()?;
        std::fs::create_dir_all(folder)?;
        std::fs::write(
            folder.join(STATE_FILENAME),
            serde_json::to_vec_pretty(&self.state)?,
        )?;
        Ok(())
    }

    /// Solid black image, stretched by the `Fill` position.
    fn black_wallpaper(&self) -> Result<PathBuf> {
        let folder = self.folder()?;
        let path = folder.join(BLACK_FILENAME);
        if !path.is_file() {
            std::fs::create_dir_all(folder)?;
            std::fs::write(&path, black_bmp())?;
        }
        Ok(path)
    }
}

fn spawn_worker() -> Sender<Request> {
    let (tx, rx) = unbounded::<Request>();
    let spawned = std::thread::Builder::new()
        .name("Native Wallpaper".to_string())
        .spawn(move || {
            let mut platform = Platform::create();
            if let Err(err) = platform.init() {
                log::error!("Native wallpaper worker could not be initialized: {err:?}");
            }
            let mut worker = Worker::load(platform);
            for (job, response) in rx {
                let result = match job {
                    Job::Set(path) => worker.set(path),
                    Job::Restore => worker.restore(),
                };
                let _ = response.send(result);
            }
        });
    if let Err(err) = spawned {
        log::error!("Failed to spawn the native wallpaper worker: {err:?}");
    }
    tx
}
