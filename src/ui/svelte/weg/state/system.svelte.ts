import { SeelenWegSide } from "@seelen-ui/lib/types";
import type { PhysicalMonitor } from "@seelen-ui/lib/types";
import { currentMonitorId, monitors, mousePos } from "./getters.svelte.ts";

/**
 * The monitor this dock belongs to.
 *
 * The id comes from this webview's URL, and it can stop existing while the dock is alive: the
 * panel is re-enumerated with a new id when it moves between GPUs (hybrid graphics), when a
 * display is docked/undocked or when the virtual display driver changes. Throwing in that case
 * used to break every derived state of the dock at once — the effects stopped running and the
 * dock stayed visible for ever, ignoring the cursor. Falling back to the primary (then to the
 * first) monitor keeps it usable until the backend recreates the webview with the new id.
 */
const _currentMonitor = $derived.by((): PhysicalMonitor | null => {
  const list = monitors.value;
  return (
    list.find((monitor) => monitor.id === currentMonitorId) ??
      list.find((monitor) => monitor.isPrimary) ??
      list[0] ??
      null
  );
});

/** tolerance for the cursor being a couple of pixels outside the monitor */
const THRESHOLD = 2;

/**
 * Thickness of the screen border band that counts as "the cursor is on the edge", in CSS pixels.
 *
 * This used to be a flat `THRESHOLD` of 2 device pixels around the border, which at 150% scaling
 * is barely one CSS pixel: on a 2560x1600 panel only the last 3 device pixels of the screen
 * revealed the dock. A cursor that stops just above them - a touchpad, pointer acceleration, the
 * border of a maximized window whose bottom edge sits on the screen bottom - then never revealed
 * it at all, which reads as "the dock does not come out". The band is measured in CSS pixels so it
 * stays finger-sized on every DPI, and the dock is hidden again after `delayToHide` as soon as the
 * cursor leaves it, so a wider band does not make the dock sticky.
 */
const EDGE_BAND_CSS_PX = 8;

const _mouseAtEdge = $derived.by((): SeelenWegSide | null => {
  const monitor = _currentMonitor;
  const box = monitor?.rect;
  if (!box) {
    return null;
  }
  const band = Math.round(EDGE_BAND_CSS_PX * (monitor.scaleFactor || 1));
  const x = mousePos.value.x;
  const y = mousePos.value.y;

  const isOutHorizontally = x < box.left || x > box.right;
  if (!isOutHorizontally) {
    if (y >= box.top - THRESHOLD && y <= box.top + band) return SeelenWegSide.Top;
    if (y >= box.bottom - 1 - band && y <= box.bottom + THRESHOLD) return SeelenWegSide.Bottom;
  }

  const isOutVertically = y < box.top || y > box.bottom;
  if (!isOutVertically) {
    if (x >= box.left - THRESHOLD && x <= box.left + band) return SeelenWegSide.Left;
    if (x >= box.right - 1 - band && x <= box.right + THRESHOLD) return SeelenWegSide.Right;
  }

  return null;
});

class SystemState {
  get currentMonitor() {
    return _currentMonitor;
  }

  get mouseAtEdge(): SeelenWegSide | null {
    return _mouseAtEdge;
  }
}

export const systemState = new SystemState();
