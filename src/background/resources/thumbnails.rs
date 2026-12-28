//! Real thumbnails for image wallpapers.
//!
//! Image wallpapers are imported with their own file as `thumbnailFilename`, so the resource
//! gallery and the settings previews decoded a full 4K/7K image for every card. Generating a
//! small thumbnail keeps those views cheap without touching the wallpaper itself.

use std::{io::BufWriter, path::Path, sync::Arc};

use seelen_core::{
    resource::{SluResource, Wallpaper, WallpaperKind},
    state::MultimonitorBehaviour,
};

use crate::{
    error::{Result, ResultLogExt},
    state::FULL_STATE,
    system_modules::monitors::MonitorManager,
    utils::date_based_hex_id,
};

use super::RESOURCES;

/// Longest edge of the generated thumbnail, enough for the resource cards and previews.
const THUMBNAIL_MAX_EDGE: u32 = 640;
const THUMBNAIL_QUALITY: u8 = 85;
/// The backfill competes with the app startup, give the rest of the app room to come up first.
const BACKFILL_DELAY_SECS: u64 = 5;
/// Cached copy handed to the wallpaper webviews, sized to the actual desktop so the browser does
/// not decode the full 4K/7K image. Quality is kept high since this is what the user sees.
const DISPLAY_COPY_PREFIX: &str = "render_";
const DISPLAY_COPY_QUALITY: u8 = 90;

/// Generates the thumbnails and display copies of the already loaded wallpapers that are missing.
pub fn spawn_missing_thumbnails() {
    crate::get_tokio_handle().spawn(async {
        tokio::time::sleep(std::time::Duration::from_secs(BACKFILL_DELAY_SECS)).await;

        // display copies need the monitor layout (and the multimonitor setting); on a slow boot
        // monitors can take a while to show up, wait for them instead of skipping the backfill.
        for _ in 0..120 {
            if render_target_size().is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        let target = render_target_size();

        // snapshot the wallpapers up front: saving a thumbnail rewrites a resource file, the
        // watcher then reloads and the resource manager empties itself for a moment, so reading
        // the map again mid-loop silently skipped every wallpaper left (it used to stop at one).
        let mut targets = Vec::new();
        RESOURCES.wallpapers.iter_sync(|_, wallpaper| {
            let needs_copy = target.is_some_and(|t| needs_display_copy(wallpaper, t));
            if needs_thumbnail(wallpaper) || needs_copy {
                targets.push(Wallpaper::clone(wallpaper));
            }
            true
        });

        log::debug!(
            "Generating wallpapers thumbnails/display copies for {} item(s)",
            targets.len()
        );
        for wallpaper in targets {
            if let Err(err) = ensure_thumbnail(wallpaper.clone()).await {
                log::error!("Failed to generate a wallpaper thumbnail: {err:?}");
            }
            if let Err(err) = ensure_display_copy(wallpaper).await {
                log::error!("Failed to generate a wallpaper display copy: {err:?}");
            }
        }
    });
}

/// Generates the thumbnail of `wallpaper` when it doesn't have a real one yet.
pub async fn ensure_thumbnail(wallpaper: Wallpaper) -> Result<()> {
    if !needs_thumbnail(&wallpaper) {
        return Ok(());
    }

    let source = wallpaper.clone();
    let generated = tokio::task::spawn_blocking(move || render(&source))
        .await
        .map_err(|err| format!("Thumbnail task panicked: {err}"))??;

    let Some(filename) = generated else {
        return Ok(());
    };

    let mut updated = wallpaper;
    updated.thumbnail_filename = Some(filename.clone());
    updated.save().await?;

    log::debug!("Generated the wallpaper thumbnail {filename}");
    RESOURCES
        .wallpapers
        .upsert_async(updated.id.clone(), Arc::new(updated))
        .await;
    Ok(())
}

/// Generates both derived files (thumbnail + display copy) of a wallpaper, logging errors.
pub async fn ensure_generated_assets(wallpaper: Wallpaper) {
    ensure_thumbnail(wallpaper.clone()).await.log_error();
    ensure_display_copy(wallpaper).await.log_error();
}

/// Wallpapers whose `thumbnailFilename` is still their own (potentially huge) image file.
fn needs_thumbnail(wallpaper: &Wallpaper) -> bool {
    if wallpaper.r#type != WallpaperKind::Image {
        return false;
    }
    let Some(filename) = &wallpaper.filename else {
        return false;
    };
    match &wallpaper.thumbnail_filename {
        None => true,
        Some(thumbnail) => thumbnail == filename,
    }
}

/// Blocking part: decodes the image and writes `thumbnail_<id>.jpg` next to it.
fn render(wallpaper: &Wallpaper) -> Result<Option<String>> {
    let Some(filename) = wallpaper.filename.as_ref() else {
        return Ok(None);
    };
    let directory = wallpaper.metadata.directory()?;
    let source = directory.join(filename);
    if !source.is_file() {
        return Ok(None);
    }

    // header only, the image is decoded solely when a smaller copy is worth it
    let (width, height) = image::ImageReader::open(&source)?
        .with_guessed_format()?
        .into_dimensions()?;
    if width.max(height) <= THUMBNAIL_MAX_EDGE {
        return Ok(None);
    }

    let thumbnail = image::open(&source)?.thumbnail(THUMBNAIL_MAX_EDGE, THUMBNAIL_MAX_EDGE);
    let name = format!("thumbnail_{}.jpg", date_based_hex_id());
    let target = directory.join(&name);
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(
        BufWriter::new(std::fs::File::create(&target)?),
        THUMBNAIL_QUALITY,
    );
    encoder.encode_image(&thumbnail.to_rgb8())?;

    remove_previous_thumbnails(&directory, &name);
    Ok(Some(name))
}

/// Leaves a single generated thumbnail on the folder, stale ones are deleted.
fn remove_previous_thumbnails(directory: &Path, keep: &str) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name != keep && name.starts_with("thumbnail_") && name.ends_with(".jpg") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Physical size the wallpaper webviews render at: the combined desktop in extend mode, or the
/// largest monitor in per-monitor mode. Matches the size computed by the wallpaper widget.
fn render_target_size() -> Option<(u32, u32)> {
    let monitors = MonitorManager::instance().get_cached_data();
    if monitors.is_empty() {
        return None;
    }
    let extend = FULL_STATE
        .load()
        .settings
        .by_widget
        .wall
        .multimonitor_behaviour
        == MultimonitorBehaviour::Extend;
    let (width, height) = if extend {
        let left = monitors.iter().map(|m| m.rect.left).min()?;
        let top = monitors.iter().map(|m| m.rect.top).min()?;
        let right = monitors.iter().map(|m| m.rect.right).max()?;
        let bottom = monitors.iter().map(|m| m.rect.bottom).max()?;
        (right - left, bottom - top)
    } else {
        let width = monitors.iter().map(|m| m.rect.right - m.rect.left).max()?;
        let height = monitors.iter().map(|m| m.rect.bottom - m.rect.top).max()?;
        (width, height)
    };
    (width > 0 && height > 0).then_some((width as u32, height as u32))
}

fn display_copy_name(target: (u32, u32)) -> String {
    format!("{DISPLAY_COPY_PREFIX}{}x{}.jpg", target.0, target.1)
}

/// Scale needed so the source still covers `target` without upscaling; `None` when no resize
/// helps (source already small enough or its aspect needs more pixels than it has).
fn display_copy_scale(width: u32, height: u32, target: (u32, u32)) -> Option<f64> {
    if width == 0 || height == 0 {
        return None;
    }
    let scale = (target.0 as f64 / width as f64)
        .max(target.1 as f64 / height as f64)
        .min(1.0);
    (scale < 1.0).then_some(scale)
}

fn needs_display_copy(wallpaper: &Wallpaper, target: (u32, u32)) -> bool {
    if wallpaper.r#type != WallpaperKind::Image {
        return false;
    }
    let Some(filename) = &wallpaper.filename else {
        return false;
    };
    let Ok(directory) = wallpaper.metadata.directory() else {
        return false;
    };
    if directory.join(display_copy_name(target)).is_file() {
        return false;
    }
    let source = directory.join(filename);
    let Ok(reader) = image::ImageReader::open(&source) else {
        return false;
    };
    let Ok(reader) = reader.with_guessed_format() else {
        return false;
    };
    let Ok((width, height)) = reader.into_dimensions() else {
        return false;
    };
    display_copy_scale(width, height, target).is_some()
}

/// Generates the desktop-sized copy used by the wallpaper widget when it doesn't exist yet.
pub async fn ensure_display_copy(wallpaper: Wallpaper) -> Result<()> {
    let Some(target) = render_target_size() else {
        return Ok(());
    };
    if !needs_display_copy(&wallpaper, target) {
        return Ok(());
    }
    let source = wallpaper.clone();
    let generated = tokio::task::spawn_blocking(move || render_display_copy(&source, target))
        .await
        .map_err(|err| format!("Display copy task panicked: {err}"))??;
    if let Some(filename) = generated {
        log::debug!("Generated the wallpaper display copy {filename}");
    }
    Ok(())
}

/// Blocking part: decodes the image and writes `render_<w>x<h>.jpg` next to it.
fn render_display_copy(wallpaper: &Wallpaper, target: (u32, u32)) -> Result<Option<String>> {
    let Some(filename) = wallpaper.filename.as_ref() else {
        return Ok(None);
    };
    let directory = wallpaper.metadata.directory()?;
    let source = directory.join(filename);
    if !source.is_file() {
        return Ok(None);
    }
    let (width, height) = image::ImageReader::open(&source)?
        .with_guessed_format()?
        .into_dimensions()?;
    let Some(scale) = display_copy_scale(width, height, target) else {
        return Ok(None);
    };

    // Keep the aspect ratio and make sure the cached copy still covers the desktop box: the
    // browser then gets the exact same picture as with the original for every `object-fit`.
    let new_width = (width as f64 * scale).ceil().max(1.0) as u32;
    let new_height = (height as f64 * scale).ceil().max(1.0) as u32;
    let resized = image::open(&source)?.resize(
        new_width.min(width),
        new_height.min(height),
        image::imageops::FilterType::CatmullRom,
    );

    let name = display_copy_name(target);
    let path = directory.join(&name);
    let tmp = directory.join(format!("{name}.tmp"));
    {
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(
            BufWriter::new(std::fs::File::create(&tmp)?),
            DISPLAY_COPY_QUALITY,
        );
        encoder.encode_image(&resized.to_rgb8())?;
    }
    std::fs::rename(&tmp, &path)?;
    remove_previous_display_copies(&directory, &name);
    Ok(Some(name))
}

/// Leaves a single generated display copy on the folder (stale monitor sizes are deleted).
fn remove_previous_display_copies(directory: &Path, keep: &str) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name != keep && name.starts_with(DISPLAY_COPY_PREFIX) && name.ends_with(".jpg") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}
