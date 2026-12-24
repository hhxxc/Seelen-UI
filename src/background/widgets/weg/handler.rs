use std::{collections::HashSet, path::PathBuf, time::Duration};

use seelen_core::{handlers::SeelenEvent, state::WegItemData, system_state::WindowIdentity};

use crate::{
    app::emit_to_webviews,
    error::Result,
    platform::{
        process::Process,
        shell,
        window::{Window, WindowState},
    },
    state::WEG_ITEMS_MANAGER,
    system_modules::start::StartMenuManager,
    widgets::permissions::{WidgetPerm, request_widget_permission},
};

/// Time an app gets to close its windows and exit on its own before being terminated.
const CLOSE_GRACE: Duration = Duration::from_millis(2000);
/// Time the app processes get to disappear after being forcibly terminated.
const KILL_TIMEOUT: Duration = Duration::from_millis(2000);
const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Whether `pid` is still the same live process it was when it was captured.
fn is_process_alive(pid: u32, created_at: u64) -> bool {
    pid != 0 && Process::from_id(pid).is_running_since(created_at)
}

async fn wait_until_processes_exit(processes: &[(u32, u64)], timeout: Duration) -> bool {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if processes
            .iter()
            .all(|(pid, created_at)| !is_process_alive(*pid, *created_at))
        {
            return true;
        }
        if tokio::time::Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

impl crate::tauri_handlers::Handlers {
    pub fn weg_close_app(webview: tauri::WebviewWindow, id: WindowIdentity) -> Result<()> {
        request_widget_permission(&webview, WidgetPerm::ManageAppWindows)?;
        Window::try_from(&id)?.close()
    }

    pub fn weg_kill_app(webview: tauri::WebviewWindow, id: WindowIdentity) -> Result<()> {
        request_widget_permission(&webview, WidgetPerm::KillProcesses)?;
        // validated so a reused handle can't make it kill another process
        Window::try_from(&id)?.process().kill()
    }

    /// Stops every process behind the given windows so the app can be started from scratch:
    /// closes the windows first and only terminates what lingers without a visible window
    /// (e.g. apps hiding in the tray). Returns `false` if a window stayed open (prompt) or a
    /// process could not be stopped, so the caller does not start a second copy.
    pub async fn weg_terminate_app(
        webview: tauri::WebviewWindow,
        windows: Vec<WindowIdentity>,
    ) -> Result<bool> {
        request_widget_permission(&webview, WidgetPerm::KillProcesses)?;

        let mut close_targets: Vec<Window> = Vec::new();
        let mut processes: Vec<(u32, u64)> = Vec::new();
        let mut seen_windows: HashSet<WindowIdentity> = HashSet::new();
        for id in &windows {
            if !seen_windows.insert(*id) {
                continue;
            }
            let Ok(window) = Window::try_from(id) else {
                continue;
            };
            close_targets.push(window);
            let process = window.process();
            let pid = process.id();
            if !processes.iter().any(|(known, _)| *known == pid) {
                processes.push((pid, process.created_at().unwrap_or(0)));
            }
        }

        if processes.is_empty() {
            return Ok(true);
        }

        // 1. ask the app to close its windows, as if the user clicked their close buttons
        for window in &close_targets {
            let _ = window.close();
        }

        // 2. give it time to save and exit gracefully
        if wait_until_processes_exit(&processes, CLOSE_GRACE).await {
            return Ok(true);
        }

        // 3. a visible window still open means a prompt or a refusal: never kill that
        if windows.iter().any(|id| {
            Window::try_from(id)
                .map(|window| window.is_visible())
                .unwrap_or(false)
        }) {
            return Ok(false);
        }

        // 4. only background processes remain (e.g. the app hid in the tray): terminate them
        for (pid, created_at) in &processes {
            if is_process_alive(*pid, *created_at)
                && let Err(err) = Process::from_id(*pid).kill_tree()
            {
                log::warn!("failed to terminate process {pid}: {err}");
            }
        }

        if wait_until_processes_exit(&processes, KILL_TIMEOUT).await {
            Ok(true)
        } else {
            log::warn!("the app could not be fully terminated, skipping its restart");
            Ok(false)
        }
    }

    pub fn weg_toggle_window_state(
        webview: tauri::WebviewWindow,
        id: WindowIdentity,
        was_focused: bool,
    ) -> Result<()> {
        request_widget_permission(&webview, WidgetPerm::ManageAppWindows)?;
        let window = Window::try_from(&id)?;
        // was_focused is intented to know if the window was focused before click on the dock item
        // on click the items makes the dock being focused.
        if was_focused {
            window.set_state_async(WindowState::Minimized)?;
        } else {
            window.unminimize()?;
            window.focus()?;
        }
        Ok(())
    }

    pub fn weg_pin_item(
        webview: tauri::WebviewWindow,
        path: PathBuf,
        umid: Option<String>,
    ) -> Result<()> {
        request_widget_permission(&webview, WidgetPerm::ModifyConfiguration)?;

        // packaged apps have no path, only the umid
        let (umid, display_name) = if path.as_os_str().is_empty() {
            let umid = umid.ok_or("Invalid path")?;
            let display_name = StartMenuManager::instance()
                .get_by_file_umid(&umid)
                .map(|item| item.display_name.clone())
                .unwrap_or_else(|| umid.clone());
            (Some(umid), display_name)
        } else {
            if !path.exists() || path.is_dir() {
                return Err("Invalid path".into());
            }
            let umid = umid.or_else(|| shell::file_app_id(&path).ok());
            let display_name = shell::file_display_name(&path).unwrap_or_else(|_| {
                path.file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Unknown".to_string())
            });
            (umid, display_name)
        };

        let item = WegItemData {
            id: uuid::Uuid::new_v4(),
            display_name,
            umid,
            path,
            pinned: true,
            prevent_pinning: false,
            relaunch: None,
        };

        emit_to_webviews(SeelenEvent::WegAddItem, &item);
        Ok(())
    }

    pub fn weg_import_pinned_taskbar_items(webview: tauri::WebviewWindow) -> Result<usize> {
        request_widget_permission(&webview, WidgetPerm::ModifyConfiguration)?;
        let count = WEG_ITEMS_MANAGER.import_from_windows_taskbar()?;

        // Emit event to notify all webviews about the updated items
        if count > 0 {
            let items = WEG_ITEMS_MANAGER.get();
            emit_to_webviews(SeelenEvent::WegItemsChanged, items);
        }

        Ok(count)
    }
}
