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

const THRESHOLD = 2;
function inRange(value: number, origin: number) {
  return value >= origin - THRESHOLD && value <= origin + THRESHOLD;
}

const _mouseAtEdge = $derived.by((): SeelenWegSide | null => {
  const box = _currentMonitor?.rect;
  if (!box) {
    return null;
  }
  const x = mousePos.value.x;
  const y = mousePos.value.y;

  const isOutHorizontally = x < box.left || x > box.right;
  if (!isOutHorizontally) {
    if (inRange(y, box.top)) return SeelenWegSide.Top;
    if (inRange(y, box.bottom - 1)) return SeelenWegSide.Bottom;
  }

  const isOutVertically = y < box.top || y > box.bottom;
  if (!isOutVertically) {
    if (inRange(x, box.left)) return SeelenWegSide.Left;
    if (inRange(x, box.right - 1)) return SeelenWegSide.Right;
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
