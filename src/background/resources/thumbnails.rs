//! Real thumbnails for image wallpapers.
//!
//! Image wallpapers are imported with their own file as `thumbnailFilename`, so the resource
//! gallery and the settings previews decoded a full 4K/7K image for every card. Generating a
//! small thumbnail keeps those views cheap without touching the wallpaper itself.

use std::{io::BufWriter, path::Path, sync::Arc};

use seelen_core::{
    resource::SluResource,
    state::{Wallpaper, WallpaperKind},
};

use crate::{
    error::{Result, ResultLogExt},
    utils::date_based_hex_id,
};

use super::RESOURCES;

/// Longest edge of the generated thumbnail, enough for the resource cards and previews.
const THUMBNAIL_MAX_EDGE: u32 = 640;
const THUMBNAIL_QUALITY: u8 = 85;
/// The backfill competes with the app startup, give the rest of the app room to come up first.
const BACKFILL_DELAY_SECS: u64 = 5;

/// Generates the thumbnails of the already loaded wallpapers that don't have a real one.
pub fn spawn_missing_thumbnails() {
    crate::get_tokio_handle().spawn(async {
        tokio::time::sleep(std::time::Duration::from_secs(BACKFILL_DELAY_SECS)).await;

        // snapshot the wallpapers up front: saving a thumbnail rewrites a resource file, the
        // watcher then reloads and the resource manager empties itself for a moment, so reading
        // the map again mid-loop silently skipped every wallpaper left (it used to stop at one).
        let mut targets = Vec::new();
        RESOURCES.wallpapers.iter_sync(|_, wallpaper| {
            if needs_thumbnail(wallpaper) {
                targets.push(Wallpaper::clone(wallpaper));
            }
            true
        });

        log::debug!("Generating {} wallpaper thumbnails", targets.len());
        for wallpaper in targets {
            if let Err(err) = ensure_thumbnail(wallpaper).await {
                log::error!("Failed to generate a wallpaper thumbnail: {err:?}");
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

/// Same as [`ensure_thumbnail`] but logging the error instead of returning it.
pub async fn ensure_thumbnail_logged(wallpaper: Wallpaper) {
    ensure_thumbnail(wallpaper).await.log_error();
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
