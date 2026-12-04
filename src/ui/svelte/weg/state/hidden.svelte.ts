import { HideMode, WindowAttention } from "@seelen-ui/lib/types";
import { mousePos, refreshMousePos, virtualDesktops } from "./getters.svelte.ts";
import { settingsState } from "./settings.svelte.ts";
import { systemState } from "./system.svelte.ts";
import { windowsState } from "./windows.svelte.ts";
import { isThisWebviewFocused, isTouchPrimary } from "libs/ui/svelte/utils";
import { decideDockHidden, shouldRevealByAttention } from "./hiddenLogic.ts";

/** size of the bottom-right corner hotzone that force hides the dock */
const FORCE_HIDE_CORNER_PX = 60;

/**
 * How often the cursor is re-read while the dock is hidden. The reveal depends on the
 * `GlobalMouseMove` event, which can stop being delivered after a webview reload during a stall
 * (see `refreshMousePos`), leaving the dock hidden with no way to summon it.
 */
const HIDDEN_MOUSE_POLL_MS = 300;

const isSwitchingWorkspace = $derived(virtualDesktops.value.switching);

/**
 * How long a window that ended its flash still highlighted can hold the dock out. The state only
 * clears when the window is activated, so without a cap a notification the user never opens pins
 * the dock on screen for ever (which is what made the dock "stop hiding" over maximized windows).
 */
const HIGHLIGHT_REVEAL_GRACE_MS = 10_000;

const flashingWindows = $derived(
  windowsState.dockWindows.filter((w) => w.attention === WindowAttention.Flashing),
);

const highlightedWindows = $derived(
  windowsState.dockWindows.filter((w) => w.attention === WindowAttention.Highlighted),
);

/** identity of the current highlight, so a new one restarts the grace period */
const highlightKey = $derived(highlightedWindows.map((w) => w.id).join(","));

let _highlightExpired = $state(false);

$effect.root(() => {
  let timer: ReturnType<typeof setTimeout> | null = null;

  $effect(() => {
    const key = highlightKey;
    if (timer) {
      clearTimeout(timer);
      timer = null;
    }
    if (!key) {
      _highlightExpired = false;
      return;
    }
    _highlightExpired = false;
    timer = setTimeout(() => {
      timer = null;
      _highlightExpired = true;
    }, HIGHLIGHT_REVEAL_GRACE_MS);
  });
});

/** a window shown on this dock asks for attention and the user wants to see it */
const isRevealedByAttention = $derived(
  shouldRevealByAttention({
    reveal: settingsState.value.revealOnAttention,
    hasFlashing: flashingWindows.length > 0,
    hasHighlighted: highlightedWindows.length > 0,
    highlightedExpired: _highlightExpired,
  }),
);

let _hiddenByAutohide = $state(false);
let _isDraggingItem = $state(false);

export const dockShouldBeHidden = {
  get value() {
    return _hiddenByAutohide;
  },
};

export function setDockIsDraggingItem(isDragging: boolean): void {
  _isDraggingItem = isDragging;
}

export const dockIsDragging = {
  get value() {
    return _isDraggingItem;
  },
};

/**
 * `onDragEnd` is not emitted when a drag is cancelled (Esc) or aborted, and the flag would then
 * stay true forever, pinning the dock out of auto-hide until the next successful drag. These
 * listeners are the safety net: the drag is over as soon as the pointer is released or aborted.
 */
function releaseDragFlag(): void {
  setDockIsDraggingItem(false);
}

window.addEventListener("pointerup", releaseDragFlag, true);
window.addEventListener("pointercancel", releaseDragFlag, true);
window.addEventListener(
  "keydown",
  (event: KeyboardEvent) => {
    if (event.key === "Escape") releaseDragFlag();
  },
  true,
);

// While hidden, keep the cursor position fresh even if GlobalMouseMove stopped arriving.
// Once the dock is out the cursor is over its own window, so the normal events are enough to
// hide it again and the poll is not needed.
$effect.root(() => {
  $effect(() => {
    if (!_hiddenByAutohide) {
      return;
    }
    const id = setInterval(refreshMousePos, HIDDEN_MOUSE_POLL_MS);
    return () => clearInterval(id);
  });
});

$effect.root(() => {
  let timeout: ReturnType<typeof setTimeout> | null = null;
  /**
   * Last decision applied. The timers are only (re)armed when this changes: the effect depends on
   * `mousePos`, so re-arming on every run would restart the countdown on every mouse move anywhere
   * on the screen, which turns `delayToHide` into "the cursor stood completely still for N ms".
   */
  let wantsHidden: boolean | null = null;

  const cancelPending = () => {
    if (timeout) {
      clearTimeout(timeout);
      timeout = null;
    }
  };

  $effect(() => {
    if (isSwitchingWorkspace) {
      // freeze the dock where it is, the next run re-arms from scratch
      cancelPending();
      wantsHidden = null;
      return;
    }

    const { delayToHide, delayToShow, hideMode, position } = settingsState;
    const cursor = mousePos.value;
    const monitor = systemState.currentMonitor;
    if (!monitor) {
      // no monitor resolved yet, the corner hotzone is meaningless without its rect
      cancelPending();
      wantsHidden = null;
      return;
    }

    const { hidden, flush } = decideDockHidden({
      hideMode,
      isTouchPrimary: isTouchPrimary.value,
      // The focus signal is event-driven, so a single missed GlobalFocusChanged
      // leaves it stuck at true and the dock never hides. document.hasFocus() is
      // the live state of this webview; it is re-evaluated on every mouse move
      // (this effect depends on mousePos), which self-heals the stuck flag.
      isFocused: isThisWebviewFocused.value && document.hasFocus(),
      isMouseOverEdge: systemState.mouseAtEdge === position,
      isOverlapped: hideMode === HideMode.OnOverlap ? windowsState.isDockOverlapped : false,
      isDraggingItem: _isDraggingItem,
      isRevealedByAttention,
      // Mouse parked in the bottom-right corner forces the dock to hide,
      // regardless of focus state or attention reveals.
      inForceHideCorner: cursor.x >= monitor.rect.right - FORCE_HIDE_CORNER_PX &&
        cursor.y >= monitor.rect.bottom - FORCE_HIDE_CORNER_PX,
    });

    if (wantsHidden === hidden) {
      return; // nothing changed, leave a pending countdown running
    }
    wantsHidden = hidden;

    cancelPending();
    if (hidden) {
      timeout = setTimeout(() => {
        timeout = null;
        _hiddenByAutohide = true;
      }, delayToHide);
    } else if (flush) {
      _hiddenByAutohide = false;
    } else {
      timeout = setTimeout(() => {
        timeout = null;
        _hiddenByAutohide = false;
      }, delayToShow);
    }
  });
});
