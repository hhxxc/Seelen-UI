import { WindowAttention } from "@seelen-ui/lib/types";
import type { UserAppWindow } from "@seelen-ui/lib/types";

/** Just what the island needs to announce a window that asks for attention. */
export type AnnouncingWindow = Pick<
  UserAppWindow,
  "id" | "appName" | "title" | "attention" | "umid" | "process"
>;

/**
 * Keeps the attention state of every window up to date and returns the one that just started
 * asking for attention.
 *
 * Only the transition into attention is news: a window that keeps flashing, or one that was already
 * highlighted when the widget started, must not be announced again. The memory is pruned to the
 * windows that still exist, so a long running session does not accumulate dead ids.
 */
export function pickAttentionCandidate(
  last: Map<string, WindowAttention>,
  windows: AnnouncingWindow[],
  /** app whose toast is already on screen, its window request would only talk over it */
  skipAppName?: string | null,
): AnnouncingWindow | null {
  const alive = new Set<string>();
  let candidate: AnnouncingWindow | null = null;

  for (const window of windows) {
    alive.add(window.id);
    const previous = last.get(window.id) ?? WindowAttention.None;
    last.set(window.id, window.attention);
    if (
      previous === WindowAttention.None && window.attention !== WindowAttention.None &&
      window.appName !== skipAppName
    ) {
      candidate ??= window;
    }
  }

  for (const id of last.keys()) {
    if (!alive.has(id)) {
      last.delete(id);
    }
  }

  return candidate;
}
