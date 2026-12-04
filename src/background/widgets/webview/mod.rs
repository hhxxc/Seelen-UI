#[cfg(windows)]
mod windows;

#[cfg(windows)]
use self::windows as imp;

use std::path::PathBuf;

use base64::Engine;
use seelen_core::{
    Rect,
    resource::WidgetId,
    state::{Widget, WidgetLoader, WidgetPreset},
    system_state::{AppBarEdge, MonitorId, WindowHandle},
};

use tauri::Manager;

use crate::{
    app::get_app_handle,
    error::{Result, ResultLogExt},
    platform::{shell, window::Window},
    state::FULL_STATE,
    utils::constants::SEELEN_COMMON,
};

pub struct WidgetWebview(pub tauri::WebviewWindow);

/// Custom URI scheme used to serve an unpacked `dist/` folder to the widgets.
///
/// Its root is the `dist/` directory itself, not the drive: the widget pages reference their shared
/// entry point with an absolute path (`/vanilla/entry-point/index.js`), so a protocol rooted at the
/// frontend copy keeps those URLs valid. Tauri also treats `http://dist.localhost` as a local
/// origin, which is what makes IPC work for those pages without granting a remote capability.
pub const DIST_SCHEME: &str = "dist";

/// Resolves a widget's entry point.
///
/// The frontend ships inside the executable, but an unpacked `dist/` next to it wins when present:
/// that copy is served through [`DIST_SCHEME`], so a UI change means replacing files and restarting
/// instead of a full rebuild. Missing files fall back to the embedded copy, which keeps
/// installations that predate this folder working unchanged.
fn widget_url(path: &str) -> tauri::WebviewUrl {
    if let Some(url) = unpacked_widget_url(path) {
        return tauri::WebviewUrl::External(url);
    }
    tauri::WebviewUrl::App(path.into())
}

/// The URL of a widget entry point found in the unpacked `dist/`, if there is one.
fn unpacked_widget_url(path: &str) -> Option<tauri::Url> {
    if tauri::is_dev() {
        return None;
    }
    let dir = get_app_handle().path().resource_dir().ok()?.join("dist");
    if !dir.join(path).is_file() {
        return None;
    }
    format!("http://{DIST_SCHEME}.localhost/{path}")
        .parse()
        .ok()
}

/// Serves the unpacked `dist/` folder; see [`DIST_SCHEME`].
pub fn serve_unpacked_dist(
    ctx: tauri::UriSchemeContext<'_, tauri::Wry>,
    request: tauri::http::Request<Vec<u8>>,
) -> tauri::http::Response<Vec<u8>> {
    use tauri::http::{Response, StatusCode, header};

    let error = |status: StatusCode| {
        Response::builder()
            .status(status)
            .body(Vec::new())
            .expect("empty response is always valid")
    };

    let Ok(resources) = ctx.app_handle().path().resource_dir() else {
        return error(StatusCode::NOT_FOUND);
    };

    let Ok(decoded) = urlencoding::decode(request.uri().path()) else {
        return error(StatusCode::BAD_REQUEST);
    };
    let relative = decoded.trim_start_matches('/');
    // never escape the frontend folder
    if relative.is_empty() || relative.split(['/', '\\']).any(|part| part == "..") {
        return error(StatusCode::NOT_FOUND);
    }

    let file = resources.join("dist").join(relative);
    let Ok(body) = std::fs::read(&file) else {
        return error(StatusCode::NOT_FOUND);
    };

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime_type(&file))
        .header(header::CONTENT_LENGTH, body.len())
        // the whole point of this folder is replacing files in place, so never serve a stale copy
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(body)
        .expect("asset response is always valid")
}

/// Minimal extension to content-type mapping for the files a built widget ships.
fn mime_type(file: &std::path::Path) -> &'static str {
    let extension = file
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "html" => "text/html",
        "js" | "mjs" => "text/javascript",
        "css" => "text/css",
        "json" | "map" => "application/json",
        "yml" | "yaml" => "text/yaml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "webp" => "image/webp",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/vnd.microsoft.icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

impl WidgetWebview {
    pub fn create(
        widget: &Widget,
        label: &WidgetWebviewLabel,
        owner_hwnd: Option<WindowHandle>,
    ) -> Result<Self> {
        let state = FULL_STATE.load();
        let title = widget.metadata.display_name.get(state.locale());

        let args = WebviewArgs::create(
            state.settings.hardware_acceleration || widget.force_hardware_acceleration,
            state.settings.unstable_optimizations,
        );

        let url = match widget.loader {
            WidgetLoader::Legacy => {
                return Err("Legacy widgets are not supported by the new widget loader".into());
            }
            WidgetLoader::InternalReact => {
                let resource_name = widget
                    .id
                    .resource_name()
                    .ok_or("Can't get internal resource path")?;
                widget_url(&format!("react/{resource_name}/index.html"))
            }
            WidgetLoader::Internal => {
                let resource_name = widget
                    .id
                    .resource_name()
                    .ok_or("Can't get internal resource path")?;
                widget_url(&format!("svelte/{resource_name}/index.html"))
            }
            WidgetLoader::ThirdParty => widget_url("vanilla/third_party/index.html"),
        };

        let mut builder = tauri::WebviewWindowBuilder::new(get_app_handle(), &label.raw, url)
            .title(title)
            .transparent(true)
            .visible(false);

        if matches!(
            widget.preset,
            WidgetPreset::Desktop | WidgetPreset::Overlay | WidgetPreset::Popup
        ) {
            builder = builder
                .decorations(false)
                .shadow(false)
                .skip_taskbar(true)
                .minimizable(false)
                .maximizable(false)
                .closable(false);
        }

        if matches!(widget.preset, WidgetPreset::Desktop | WidgetPreset::Overlay) {
            builder = builder.focusable(false).focused(false);
        }

        match widget.preset {
            WidgetPreset::Desktop => {
                builder = builder.always_on_bottom(true);
            }
            WidgetPreset::Overlay | WidgetPreset::Popup => {
                // the window manager overlay is not topmost, its z-order is handled by the wm hook
                let always_on_top = widget.id != WidgetId::known_wm();
                builder = builder.always_on_top(always_on_top).resizable(false);
            }
            _ => {}
        }

        if let Some(owner) = owner_hwnd {
            builder = imp::set_owner(builder, &Window::from(owner));
        }

        let window = builder
            // wry silently denies new windows if no handler is set, so `target="_blank"` links
            // and `window.open` did nothing (tauri-plugin-shell used to intercept these clicks).
            // External links are opened on the default handler instead.
            .on_new_window(|url, _features| {
                if matches!(url.scheme(), "http" | "https" | "mailto" | "tel") {
                    shell::open(url.as_str()).log_error();
                }
                tauri::webview::NewWindowResponse::Deny
            })
            .data_directory(args.data_directory())
            .additional_browser_args(&args.to_string())
            .build()?;

        // Widgets handle their own show/hide animations, avoid the ones from the system.
        imp::disable_system_transitions(&window).log_error();
        Ok(Self(window))
    }

    pub fn reload(&self) {
        self.0.reload().log_error();
    }

    /// Handle to the underlying webview, cheap to clone, safe to hold outside
    /// this struct's lifetime (unlike `WidgetWebview` itself, which destroys the
    /// native window on drop).
    pub fn handle(&self) -> tauri::WebviewWindow {
        self.0.clone()
    }
}

/// Starts the OS workarounds that keep the widgets z-order healthy (e.g. always-on-top widgets
/// losing their topmost effect because of third-party apps).
pub fn start_z_order_guard() {
    imp::start_topmost_guard();
}

/// Native window of a webview, to use the generic window operations on it.
pub fn native_window(webview: &tauri::WebviewWindow) -> Result<Window> {
    imp::native_window(webview)
}

/// Moves and resizes the webview window, redrawing its content.
pub fn set_position(webview: &tauri::WebviewWindow, rect: &Rect) -> Result<()> {
    imp::set_position(webview, rect)
}

/// Reserves the area of the screen edge occupied by the webview (toolbar, dock), so maximized
/// windows of other apps don't cover it.
pub fn register_app_bar(
    webview: &tauri::WebviewWindow,
    rect: &Rect,
    edge: AppBarEdge,
) -> Result<()> {
    imp::register_app_bar(webview, rect, edge)
}

pub fn unregister_app_bar(webview: &tauri::WebviewWindow) -> Result<()> {
    imp::unregister_app_bar(webview)
}

/// Installs the resume listener that re-applies the app bars; call it once, when the first app bar
/// gets registered.
pub fn watch_for_lost_app_bars() {
    imp::watch_for_lost_app_bars()
}

/// Makes the webview render 1 CSS px = 1 physical px (`devicePixelRatio` = 1) on every monitor.
pub fn lock_rasterization_scale_to_one(webview: &tauri::WebviewWindow) -> Result<()> {
    imp::lock_rasterization_scale_to_one(webview)
}

/// Makes the webview release the memory it is not using, as if the OS was under memory pressure.
pub fn simulate_memory_pressure(webview: &tauri::WebviewWindow) {
    imp::simulate_memory_pressure(webview)
}

impl Drop for WidgetWebview {
    fn drop(&mut self) {
        // Only destroy if Tauri's manager still holds the window. When
        // WindowEvent::Destroyed fires, Tauri has already removed it from the
        // manager (get_webview_window returns None), so calling destroy() again
        // would cause re-entrant ZwUserDestroyWindow → FATAL_USER_CALLBACK_EXCEPTION.
        let label = self.0.label().to_owned();
        if get_app_handle().get_webview_window(&label).is_some() {
            let _ = self.0.destroy();
        }
    }
}

// =============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WidgetWebviewLabel {
    /// this should be used as the real webview label
    pub raw: String,
    /// this is the decoded label, useful for debugging and logging
    pub decoded: String,
    /// widget id from this label was created
    pub widget_id: WidgetId,
    pub monitor_id: Option<MonitorId>,
    pub instance_id: Option<uuid::Uuid>,
}

impl WidgetWebviewLabel {
    pub fn new(
        widget_id: &WidgetId,
        monitor_id: Option<&str>,
        instance_id: Option<&uuid::Uuid>,
    ) -> Self {
        let mut label = widget_id.to_string();
        let with_monitor_id = monitor_id.is_some();
        let with_instance_id = instance_id.is_some();
        if with_monitor_id || with_instance_id {
            label.push('?');
        }

        if let Some(monitor_id) = monitor_id {
            label.push_str(&format!("monitorId={}", urlencoding::encode(monitor_id)));
        }

        if let Some(instance_id) = instance_id {
            if with_monitor_id {
                label.push('&');
            }
            label.push_str(&format!(
                "instanceId={}",
                urlencoding::encode(&instance_id.to_string())
            ));
        }

        Self {
            raw: base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&label),
            decoded: label,
            widget_id: widget_id.clone(),
            monitor_id: monitor_id.map(MonitorId::from),
            instance_id: instance_id.cloned(),
        }
    }

    pub fn try_from_raw(raw: &str) -> Result<Self> {
        let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(raw)?;
        let decoded = String::from_utf8(decoded)?;

        let mut parts = decoded.splitn(2, '?');
        let widget_id = WidgetId::from(parts.next().expect("Invalid label"));

        let mut monitor_id = None;
        let mut instance_id = None;
        if let Some(query) = parts.next() {
            for param in query.split('&') {
                if let Some(value) = param.strip_prefix("monitorId=") {
                    let decoded_value = urlencoding::decode(value).unwrap_or_default();
                    monitor_id = Some(MonitorId::from(decoded_value.as_ref()));
                } else if let Some(value) = param.strip_prefix("instanceId=") {
                    let decoded_value = urlencoding::decode(value).unwrap_or_default();
                    instance_id = decoded_value.parse::<uuid::Uuid>().ok();
                }
            }
        }

        Ok(Self {
            raw: raw.to_string(),
            decoded,
            widget_id,
            monitor_id,
            instance_id,
        })
    }
}

impl std::fmt::Display for WidgetWebviewLabel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.decoded)
    }
}

// =============================================================================

pub struct WebviewArgs {
    args: Vec<String>,
    with_gpu: bool,
    unstable: bool,
}

impl WebviewArgs {
    const BASE_ARGS: &[&str] = &[
        "--disable-features=translate,msWebOOUI,msPdfOOUI,msSmartScreenProtection,RendererAppContainer,BackForwardCache,InterestCohort,SharedArrayBuffer,CalculateNativeWinOcclusion,OptimizationHints,AutofillServerCommunication,PaintHolding",
        "--no-first-run",
        "--disable-site-isolation-trials",
        "--disk-cache-size=0",
        "--disable-application-cache",
        "--media-cache-size=0",
        "--disable-extensions",
        "--disable-component-extensions-with-background-pages",
        "--disable-ipc-flooding-protection",
        "--disable-breakpad",
        "--disable-crash-reporter",
        "--disable-background-networking",
        "--disable-component-update",
        "--disable-background-timer-throttling",
        "--disable-backgrounding-occluded-windows",
        // prevents the browser from lowering the CPU priority of invisible windows, oposite of what we want
        // "--disable-renderer-backgrounding"
        "--disable-sync",
        "--no-pings",
        // maybe causes more resources than it reduces
        // "--aggressive-cache-discard",
    ];

    const GPU_ARGS: &[&str] = &[
        "--enable-gpu",
        "--enable-accelerated-video-decode",
        "--enable-gpu-rasterization",
        "--enable-zero-copy",
        "--enable-native-gpu-memory-buffers",
        "--enable-oop-rasterization",
        "--use-angle=d3d11", // Media Foundation + DXVA + D3D11 in windows is the most optimized
    ];

    const PERFORMANCE_ARGS: &[&str] = &[
        // unstable flag that causes more issues than it solves
        // "--enable-low-end-device-mode",
        // this completely removes the gpu process
        "--in-process-gpu",
        "--disable-gpu",
        "--disable-gpu-compositing",
        "--disable-gpu-shader-disk-cache",
        "--disable-accelerated-video-encode",
        "--disable-gpu-rasterization",
        "--disable-software-rasterizer",
    ];

    const UNSTABLE_OPTIMIZATIONS: &[&str] = &[
        // this reduces ram usage but if a widget crashes it will crash
        // all widgets with the same loader, so it's not worth it
        "--process-per-site",
    ];

    pub fn create(with_gpu: bool, unstable_optimizations: bool) -> Self {
        let mut args: Vec<String> = Self::BASE_ARGS.iter().map(|s| s.to_string()).collect();

        if with_gpu {
            args.extend(Self::GPU_ARGS.iter().map(|s| s.to_string()));
        } else {
            args.extend(Self::PERFORMANCE_ARGS.iter().map(|s| s.to_string()));
        };

        if unstable_optimizations {
            args.extend(Self::UNSTABLE_OPTIMIZATIONS.iter().map(|s| s.to_string()));
        }

        Self {
            args,
            with_gpu,
            unstable: unstable_optimizations,
        }
    }

    pub fn data_directory(&self) -> PathBuf {
        let foldername = match (self.with_gpu, self.unstable) {
            (true, true) => "gpu-unstable",
            (true, false) => "gpu",
            (false, true) => "no-gpu-unstable",
            (false, false) => "no-gpu",
        };

        SEELEN_COMMON.app_cache_dir().join(foldername)
    }
}

impl std::fmt::Display for WebviewArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.args.join(" "))
    }
}
