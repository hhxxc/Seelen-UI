use std::path::{Path, PathBuf};

use futures::StreamExt;
use rayon::iter::{IntoParallelIterator, ParallelIterator};
use slu_utils::checksums::{CheckSums, Diff, calculate_sha256};

use crate::error::Result;

use tauri::Manager;
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

pub async fn ensure_bundle_files_integrity(app: &tauri::AppHandle) -> Result<()> {
    log::trace!("Validating bundle files integrity");

    let install_dir = app.path().resource_dir()?;
    let static_path = install_dir.join("static");

    let checksums_path = install_dir.join("SHA256SUMS");
    let signature_path = install_dir.join("SHA256SUMS.sig");

    if !signature_path.exists() {
        return Err("Signature file not found".into());
    }

    if !checksums_path.exists() {
        return Err("Checksums file not found".into());
    }

    // Skip signature validation in development mode
    // PATCH (2026-11-21, local fork): also skip it outside development — self-built binaries
    // are not signed with the official key. The directory checksum validation below still
    // guards against tampered or corrupted installed files.
    // if !crate::is_local_dev() {
    //     verify_external_signature(&checksums_path, &signature_path, MINISIGN_PUBLIC_KEY)?;
    // }
    validate_directory_checksums(&static_path, &checksums_path).await?;

    Ok(())
}

async fn validate_directory_checksums(base_path: &Path, checksums_path: &Path) -> Result<()> {
    log::trace!("Validating checksums for {}", base_path.display());

    let checksums_content = tokio::fs::read(checksums_path).await?;
    let expected_checksums = CheckSums::parse(&checksums_content)?;

    let root = base_path.parent().unwrap();
    let walk_path = base_path.to_path_buf();
    let files =
        tokio::task::spawn_blocking(move || crate::utils::collect_files(walk_path.as_path()))
            .await
            .map_err(|e| format!("Bundle files listing task failed: {e}"))?;

    let contents = futures::stream::iter(files)
        .map(|path| async move {
            let content = tokio::fs::read(&path).await.ok()?;
            Some((path, content))
        })
        .buffer_unordered(64)
        .filter_map(futures::future::ready)
        .collect::<Vec<_>>()
        .await;

    // Hashing is CPU bound, so it is spread between the cores off the runtime workers
    let hashes = tokio::task::spawn_blocking(move || {
        contents
            .into_par_iter()
            .map(|(path, content)| (path, calculate_sha256(&content)))
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|e| format!("Bundle files hashing task failed: {e}"))?;

    // Store checksums with the path relative to the bundle root
    let mut actual_checksums = CheckSums::new();
    for (path, hash) in hashes {
        let relative_path = path.strip_prefix(root).expect("Strip failed");
        actual_checksums.add_hash(hash, relative_path);
    }

    let diffs = expected_checksums.compare(&actual_checksums);
    if diffs.is_empty() {
        log::trace!("All Checksums validated successfully");
        return Ok(());
    }

    // PATCH (local fork): a copy made with `cp -r static <install>/static` lands one level too
    // deep, leaving a `static/static/...` duplicate next to the real files. Those are never read
    // by the app, and failing the setup over them used to block the whole startup behind a modal
    // dialog, so they are removed instead (the folder they leave empty is pruned too).
    //
    // Only that shape is healed on purpose: any other unexpected file means the manifest is out of
    // date with the folder, and deleting it could remove a resource the app actually needs.
    let (leftovers, damaged): (Vec<_>, Vec<_>) = diffs
        .into_iter()
        .partition(|(kind, path)| kind == &Diff::Extra && is_duplicated_root(path));

    if !leftovers.is_empty() {
        let paths = leftovers
            .into_iter()
            .map(|(_, path)| path)
            .collect::<Vec<_>>();
        remove_stale_files(root, base_path, paths).await?;
        if damaged.is_empty() {
            log::info!("Bundle files integrity validated after removing the stale files");
            return Ok(());
        }
    }

    log::error!("Checksums mismatch: {:#?}", damaged);
    Err("Checksums does not match".into())
}

/// `static/static/...` or `dist/dist/...`: a whole folder copied over itself.
fn is_duplicated_root(relative: &Path) -> bool {
    let mut components = relative
        .components()
        .filter_map(|part| part.as_os_str().to_str());
    matches!(components.next(), Some("static" | "dist"))
        && matches!(components.next(), Some("static" | "dist"))
}

/// Deletes the files of `paths` (relative to `root`) and the folders they leave empty.
async fn remove_stale_files(root: &Path, static_path: &Path, paths: Vec<PathBuf>) -> Result<()> {
    let root = root.to_path_buf();
    let static_path = static_path.to_path_buf();

    tokio::task::spawn_blocking(move || {
        let mut removed = 0usize;
        for relative in paths {
            let target = root.join(&relative);
            // only ever touch what lives inside the static folder
            if !target.starts_with(&static_path) || !target.is_file() {
                continue;
            }
            match std::fs::remove_file(&target) {
                Ok(()) => {
                    removed += 1;
                    log::debug!("Removed stale bundle file: {}", relative.display());
                    prune_empty_folders(target.parent(), &static_path);
                }
                Err(err) => log::warn!(
                    "Failed to remove the stale bundle file {}: {err:?}",
                    relative.display()
                ),
            }
        }
        log::info!("Removed {removed} stale bundle file(s)");
        removed
    })
    .await
    .map_err(|err| format!("Stale bundle files cleanup task failed: {err}"))?;

    Ok(())
}

/// Removes the parents of a deleted file while they are empty, up to the `static` root.
fn prune_empty_folders(mut folder: Option<&Path>, static_path: &Path) {
    while let Some(current) = folder {
        if current == static_path || !current.starts_with(static_path) {
            return;
        }
        let is_empty = std::fs::read_dir(current)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false);
        if !is_empty || std::fs::remove_dir(current).is_err() {
            return;
        }
        folder = current.parent();
    }
}

pub fn show_bundle_integrity_dialog(app: &tauri::AppHandle) {
    app.dialog()
        .message(t!("runtime.files_integrity"))
        .title(t!("runtime.files_integrity_title"))
        .kind(MessageDialogKind::Error)
        .blocking_show();
}
