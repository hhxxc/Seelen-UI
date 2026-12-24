use std::sync::LazyLock;

use seelen_core::{
    Rect,
    system_state::{AppBarEdge, ZOrder},
};
use slu_utils::windows::AppBarData;
use tauri::Manager;
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{
        RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow,
    },
    UI::WindowsAndMessaging::{
        GW_HWNDNEXT, GWL_EXSTYLE, GWL_STYLE, GetTopWindow, GetWindow, GetWindowLongW, IsWindow,
        PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, RegisterWindowMessageW, SPI_GETWORKAREA,
        SWP_ASYNCWINDOWPOS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK,
    },
};

use crate::{
    app::get_app_handle,
    error::{Result, ResultLogExt},
    platform::{
        hook::{HookManager, WindowEvent},
        window::Window,
    },
    utils::lock_free::TracedMutex,
    windows_api::{WindowsApi, event_window::subscribe_to_background_window},
};

const WINUI_WINDOW_CLASS: &str = "WinUIDesktopWin32WindowClass";

/// Windows already registered as app bars (`ABM_NEW`), with the area each one reserved.
///
/// The rect and edge are kept because a resume from sleep (or an explorer restart) makes the shell
/// forget every app bar while the window keeps drawing: re-registering needs the original area, and
/// the "already registered" shortcut in `register_app_bar` would otherwise skip `ABM_NEW` and leave
/// the reserved edge lost for good.
static REGISTERED_BARS: LazyLock<TracedMutex<Vec<RegisteredAppBar>>> =
    LazyLock::new(|| TracedMutex::new(Vec::new()));

#[derive(Clone)]
struct RegisteredAppBar {
    hwnd: isize,
    rect: Rect,
    edge: AppBarEdge,
}

/// Workaround for microsoft/microsoft-ui-xaml#9990 (Seelen UI #2020).
///
/// Since Windows App SDK 1.6, creating a WinUI 3 window (`WinUIDesktopWin32WindowClass`, e.g.
/// WhatsApp) corrupts the z-order of every always-on-top window of any process: they keep
/// `WS_EX_TOPMOST` but end up below normal windows until they are activated again. Per the
/// WinUI team, it comes from WinUI attaching its `DesktopWindowXamlSource` to the host window
/// during `WM_NCCREATE` instead of `WM_CREATE`. The fix is on its way upstream, but each affected
/// app has to ship the updated runtime.
///
/// The z-order only breaks on the creation of a WinUI 3 window, so on each one this re-asserts
/// topmost on all our visible topmost widgets, keeping their relative order. No detection is done:
/// at creation time the WinUI window is still hidden, so a "normal window above a topmost one"
/// check would miss it.
pub fn start_topmost_guard() {
    HookManager::subscribe(|(event, origin)| {
        if event == WindowEvent::Created && origin.class() == WINUI_WINDOW_CLASS {
            restore_broken_topmost();
        }
    });
}

fn restore_broken_topmost() {
    let mut pending: Vec<HWND> = get_app_handle()
        .webview_windows()
        .values()
        .filter_map(|webview| hwnd(webview).ok())
        .filter(|hwnd| {
            let window = Window::from(*hwnd);
            window.is_visible() && window.is_always_on_top()
        })
        .collect();

    if pending.is_empty() {
        return;
    }

    // Single walk of the z-order from top to bottom, until all our topmost widgets are found.
    let mut ordered = Vec::with_capacity(pending.len());
    let mut current = unsafe { GetTopWindow(None) }.ok();
    while let Some(hwnd) = current {
        if hwnd.is_invalid() {
            break;
        }

        if let Some(idx) = pending.iter().position(|w| *w == hwnd) {
            pending.swap_remove(idx);
            ordered.push(hwnd);
            if pending.is_empty() {
                break;
            }
        }

        current = unsafe { GetWindow(hwnd, GW_HWNDNEXT) }.ok();
    }

    log::debug!("WinUI 3 window created, restoring the topmost widgets");
    // bottom to top, so the originally highest one ends on top again
    for hwnd in ordered.into_iter().rev() {
        Window::from(hwnd).set_z_order(ZOrder::TopMost).log_error();
    }
}

pub fn native_window(webview: &tauri::WebviewWindow) -> Result<Window> {
    Ok(Window::from(hwnd(webview)?))
}

pub fn set_owner<'a, R: tauri::Runtime, M: tauri::Manager<R>>(
    builder: tauri::WebviewWindowBuilder<'a, R, M>,
    owner: &Window,
) -> tauri::WebviewWindowBuilder<'a, R, M> {
    // SAFETY: HWND in windows 0.61 (tauri) and 0.62 (ours) share the same memory layout
    #[allow(clippy::missing_transmute_annotations)]
    builder.owner_raw(unsafe { std::mem::transmute(owner.handle()) })
}

pub fn disable_system_transitions(webview: &tauri::WebviewWindow) -> Result<()> {
    WindowsApi::set_system_transitions_disabled(hwnd(webview)?, true)
}

pub fn set_position(webview: &tauri::WebviewWindow, rect: &Rect) -> Result<()> {
    let hwnd = hwnd(webview)?;
    let rect = to_win32_rect(rect);

    // pre set position for resize in case of multiples dpi
    WindowsApi::move_window(hwnd, &rect)?;
    WindowsApi::set_position(hwnd, None, &rect, SWP_ASYNCWINDOWPOS)?;
    // ensure child windows are redrawn
    unsafe {
        let _ = RedrawWindow(
            Some(hwnd),
            None,
            None,
            RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN | RDW_FRAME | RDW_ERASE,
        );
    }
    Ok(())
}

pub fn register_app_bar(
    webview: &tauri::WebviewWindow,
    rect: &Rect,
    edge: AppBarEdge,
) -> Result<()> {
    let app_bar = AppBarData::from_handle(hwnd(webview)?)
        .with_rect(to_win32_rect(rect))
        .with_edge(to_native_edge(edge.clone()));

    let addr = app_bar.hwnd().0 as isize;
    let mut registered = REGISTERED_BARS.lock();
    let is_new = !registered.iter().any(|bar| bar.hwnd == addr);
    match registered.iter_mut().find(|bar| bar.hwnd == addr) {
        Some(bar) => {
            bar.rect = rect.clone();
            bar.edge = edge;
        }
        None => {
            if !app_bar.register() {
                log::error!(
                    "App bar ABM_NEW refused hwnd={addr} rect=({},{},{},{}) edge={edge:?}: {}",
                    rect.left,
                    rect.top,
                    rect.right,
                    rect.bottom,
                    std::io::Error::last_os_error()
                );
                return Err("Failed to register App Bar".into());
            }
            registered.push(RegisteredAppBar {
                hwnd: addr,
                rect: rect.clone(),
                edge,
            });
        }
    }
    let reserved = app_bar.set_pos();
    // the reservation is the whole point: log the work area so a bar that registers but reserves
    // nothing (maximized windows stay underneath it) is visible in the log at a glance
    log::info!(
        "App bar {} hwnd={} rect=({},{},{},{}) set_pos={} work_area={:?} style=0x{:x} ex=0x{:x}",
        if is_new { "registered" } else { "updated" },
        addr,
        rect.left,
        rect.top,
        rect.right,
        rect.bottom,
        reserved,
        current_work_area(),
        unsafe { GetWindowLongW(app_bar.hwnd(), GWL_STYLE) },
        unsafe { GetWindowLongW(app_bar.hwnd(), GWL_EXSTYLE) }
    );
    Ok(())
}

/// `SPI_GETWORKAREA` in the same coordinates the app bars use (the desktop is DPI aware here).
fn current_work_area() -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut rect as *mut _ as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .ok()?;
    Some(rect)
}

pub fn unregister_app_bar(webview: &tauri::WebviewWindow) -> Result<()> {
    let app_bar = AppBarData::from_handle(hwnd(webview)?);
    let addr = app_bar.hwnd().0 as isize;
    let mut registered = REGISTERED_BARS.lock();
    app_bar.remove();
    registered.retain(|bar| bar.hwnd != addr);
    Ok(())
}

/// Re-registers every app bar the shell forgot, using the area each one reserved last time.
///
/// Resuming from sleep (or an explorer restart) drops the app bar registrations while the windows
/// keep drawing, so maximized windows end up underneath the toolbar with their caption buttons out
/// of reach. `ABM_NEW` + `ABM_SETPOS` puts the reservation back.
pub fn reapply_app_bars() {
    let bars: Vec<RegisteredAppBar> = REGISTERED_BARS.lock().clone();
    for bar in bars {
        let hwnd = HWND(bar.hwnd as *mut _);

        // A widget reload creates a new window, so the entry kept for the old one points at a dead
        // hwnd: `ABM_NEW` fails on it and the only thing re-registering it achieves is noise in
        // the log. The live bar registers itself again on its own.
        if unsafe { !IsWindow(Some(hwnd)).as_bool() } {
            REGISTERED_BARS.lock().retain(|b| b.hwnd != bar.hwnd);
            continue;
        }

        let app_bar = AppBarData::from_handle(hwnd)
            .with_rect(to_win32_rect(&bar.rect))
            .with_edge(to_native_edge(bar.edge));

        // ABM_NEW refuses an already-registered hwnd, but ABM_SETPOS is still needed then: the
        // shell can keep the registration while dropping its reserved work area during resume.
        // Conversely, if the registration really was dropped, ABM_NEW restores it before SETPOS.
        let registered = app_bar.register();
        let reserved = app_bar.set_pos();
        log::info!(
            "App bar re-applied after the shell forgot it (hwnd={} register={} set_pos={} work_area={:?})",
            bar.hwnd,
            registered,
            reserved,
            current_work_area(),
        );
    }
}

/// Listens for the events that make the shell forget the app bars, and re-applies them.
///
/// - a resume from sleep (`WM_POWERBROADCAST`), which drops the registrations while the windows
///   keep drawing;
/// - the session unlock that follows a lid resume (`WM_WTSSESSION_CHANGE`). This is a separate,
///   later reset: the last resume retry can succeed before unlock and still leave a full-screen
///   work area afterwards;
/// - an explorer restart (`TaskbarCreated`, broadcast to every top level window). This one matters
///   most on this fork: Seelen hides the native taskbar on startup, the shell restarts right after
///   the toolbar registered, and the reservation was gone before the first maximized window
///   appeared — the toolbar ended up covering every maximized window.
///
/// The subscription is installed once, on the first app bar registration.
pub fn watch_for_lost_app_bars() {
    static WATCH: LazyLock<()> = LazyLock::new(|| {
        let taskbar_created =
            unsafe { RegisterWindowMessageW(windows::core::w!("TaskbarCreated")) };

        fn reapply_after_shell_event(reason: &'static str, settle_delay_secs: u64) {
            log::info!("Re-applying app bars after {reason}");
            reapply_app_bars();
            // The first attempt can land before the shell finished its own resume/unlock work.
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(settle_delay_secs));
                log::info!("Re-applying app bars after {reason} (settled retry)");
                reapply_app_bars();
            });
        }

        subscribe_to_background_window(move |msg, w_param, _| {
            if taskbar_created != 0 && msg == taskbar_created {
                reapply_after_shell_event("explorer restart", 2);
            }

            let is_resume = msg == WM_POWERBROADCAST
                && matches!(
                    w_param as u32,
                    PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND
                );
            if is_resume {
                reapply_after_shell_event("sleep resume", 3);
            }

            if msg == WM_WTSSESSION_CHANGE && w_param as u32 == WTS_SESSION_UNLOCK {
                reapply_after_shell_event("session unlock", 3);
            }
            Ok(())
        });
    });
    LazyLock::force(&WATCH);
}

/// Makes the webview render 1 CSS px = 1 physical px (`devicePixelRatio` = 1) on every monitor.
///
/// By default WebView2 tracks the monitor DPI itself (`ShouldDetectMonitorScaleChanges`) and
/// updates its `RasterizationScale` asynchronously after the window crosses monitors, so any
/// zoom-based compensation done from the webview races against it (and against `WM_DPICHANGED`
/// not being delivered to hidden windows). Taking ownership of the scale and pinning it to 1.0
/// removes the race entirely: the scale never changes again, whatever monitor the window is on.
pub fn lock_rasterization_scale_to_one(webview: &tauri::WebviewWindow) -> Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller3;
    use windows_core::Interface;

    webview.with_webview(|platform_webview| {
        let controller = platform_webview.controller();
        let result = (|| unsafe {
            // reset any zoom compensation applied before (zoom persists across reloads)
            controller.SetZoomFactor(1.0)?;
            let controller = controller.cast::<ICoreWebView2Controller3>()?;
            controller.SetShouldDetectMonitorScaleChanges(false)?;
            controller.SetRasterizationScale(1.0)
        })();

        if let Err(err) = result {
            log::error!("Failed to lock webview rasterization scale: {err:?}");
        }
    })?;
    Ok(())
}

/// Forces the WebView2 renderer to react as if the OS was under memory pressure,
/// via the same CDP call DevTools issues internally. Unlike `window.gc()`, this
/// actually makes V8/Blink release freed pages back to the OS, because real pressure
/// almost never reaches an individual background widget when the system overall has
/// plenty of RAM free.
pub fn simulate_memory_pressure(webview: &tauri::WebviewWindow) {
    if webview.is_focused().unwrap_or(false) {
        return;
    }

    webview
        .with_webview(|platform_webview| {
            let controller = platform_webview.controller();
            let core_webview = match unsafe { controller.CoreWebView2() } {
                Ok(core_webview) => core_webview,
                Err(err) => {
                    log::warn!("Failed to get ICoreWebView2 for memory pressure simulation: {err}");
                    return;
                }
            };

            // Can't use our own `WindowsString` here: webview2-com pins its own `windows`
            // crate version (0.61) which is semver-incompatible with the one this project
            // depends on directly (0.62.2), so their `PCWSTR` types don't unify. Must go
            // through webview2-com's own string helper, built against its own `windows`.
            let result =
                webview2_com::CallDevToolsProtocolMethodCompletedHandler::wait_for_async_operation(
                    Box::new(move |handler| unsafe {
                        let method = webview2_com::CoTaskMemPWSTR::from(
                            "Memory.simulatePressureNotification",
                        );
                        let params = webview2_com::CoTaskMemPWSTR::from(r#"{"level":"critical"}"#);
                        core_webview
                            .CallDevToolsProtocolMethod(
                                *method.as_ref().as_pcwstr(),
                                *params.as_ref().as_pcwstr(),
                                &handler,
                            )
                            .map_err(webview2_com::Error::WindowsError)
                    }),
                    Box::new(|error_code, _result| error_code),
                );

            if let Err(err) = result {
                log::warn!("Memory.simulatePressureNotification failed: {err:?}");
            }
        })
        .log_error();
}

// SAFETY: HWND in windows 0.61 (tauri) and 0.62 (ours) share the same memory layout
fn hwnd(webview: &tauri::WebviewWindow) -> Result<HWND> {
    Ok(HWND(webview.hwnd()?.0))
}

fn to_native_edge(edge: AppBarEdge) -> slu_utils::windows::AppBarEdge {
    use slu_utils::windows::AppBarEdge as Native;
    match edge {
        AppBarEdge::Left => Native::Left,
        AppBarEdge::Top => Native::Top,
        AppBarEdge::Right => Native::Right,
        AppBarEdge::Bottom => Native::Bottom,
    }
}

fn to_win32_rect(rect: &Rect) -> RECT {
    RECT {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}
