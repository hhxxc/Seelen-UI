import { invoke, SeelenCommand, SeelenEvent, Settings, subscribe, Widget } from "@seelen-ui/lib";
import type { PhysicalMonitor } from "@seelen-ui/lib/types";

/** gap between the top of the work area and the pill */
const GAP_PX = 8;

let _monitors = $state.raw<PhysicalMonitor[]>([]);
let _cursor = $state.raw({ x: 0, y: 0 });
let _settings = $state.raw<Awaited<ReturnType<typeof Settings.getAsync>> | null>(null);

subscribe(SeelenEvent.SystemMonitorsChanged, async () => {
  _monitors = await invoke(SeelenCommand.SystemGetMonitors);
});

subscribe(SeelenEvent.GlobalMouseMove, ({ payload: [x, y] }) => {
  _cursor = { x, y };
});

/**
 * The reveal depends on `GlobalMouseMove`, which can stop being delivered while the webview is
 * hidden, so the position is also re-read over IPC. Writing an identical value would wake every
 * consumer for nothing, hence the comparison.
 */
const CURSOR_POLL_MS = 400;
setInterval(async () => {
  try {
    const [x, y] = await invoke(SeelenCommand.GetMousePosition);
    if (_cursor.x !== x || _cursor.y !== y) {
      _cursor = { x, y };
    }
  } catch {
    // IPC unavailable, the next tick retries
  }
}, CURSOR_POLL_MS);

_monitors = await invoke(SeelenCommand.SystemGetMonitors);
{
  const [x, y] = await invoke(SeelenCommand.GetMousePosition);
  _cursor = { x, y };
}
_settings = await Settings.getAsync();
Settings.onChange((value) => {
  _settings = value;
});

/** the island lives on the monitor the cursor is on, like the phone it copies follows you */
const _monitor = $derived(
  _monitors.find((m) =>
    _cursor.x >= m.rect.left && _cursor.x < m.rect.right &&
    _cursor.y >= m.rect.top && _cursor.y < m.rect.bottom
  ) ??
    _monitors.find((m) => m.isPrimary) ??
    _monitors[0] ??
    null,
);

export const islandMonitor = {
  get value() {
    return _monitor;
  },
};

export const islandCursor = {
  get value() {
    return _cursor;
  },
};

/** last rect the window was placed at (physical), used to know if the cursor is on the pill */
let _rect = $state.raw<{ left: number; top: number; right: number; bottom: number } | null>(null);

export const islandRect = {
  get value() {
    return _rect;
  },
};

/**
 * Height the toolbar reserves at the top (the dock does the same to compute its work area), so
 * the pill sits below it instead of on top of it. 0 when there is no toolbar at the top.
 */
function toolbarHeight(monitor: PhysicalMonitor): number {
  const config = (_settings as any)?.byWidget?.["@seelen/fancy-toolbar"];
  if (!config?.enabled || config.position !== "Top") {
    return 0;
  }
  const size = config.itemSize + config.padding * 2 + config.margin * 2;
  return Math.round(size * (monitor.scaleFactor || 1));
}

/**
 * Sizes the island webview to its content and keeps it centered on top of the monitor. The
 * window is exactly as big as the pill, so everything outside of it stays clickable.
 */
export async function placeIsland(cssWidth: number, cssHeight: number): Promise<void> {
  const monitor = _monitor;
  if (!monitor) {
    return;
  }

  const scale = monitor.scaleFactor || 1;
  const width = Math.max(Math.ceil(cssWidth * scale), 1);
  const height = Math.max(Math.ceil(cssHeight * scale), 1);

  const centerX = (monitor.rect.left + monitor.rect.right) / 2;
  const left = Math.round(centerX - width / 2);
  const top = Math.round(monitor.rect.top + toolbarHeight(monitor) + GAP_PX * scale);

  const rect = {
    left,
    top,
    right: left + width,
    bottom: top + height,
  };
  _rect = rect;

  await Widget.self.setPosition(rect);
}
