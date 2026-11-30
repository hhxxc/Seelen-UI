<script lang="ts">
  import { invoke, SeelenCommand, SeelenEvent, subscribe, Widget } from "@seelen-ui/lib";
  import type { UserAppWindow } from "@seelen-ui/lib/types";
  import FileIcon from "libs/ui/svelte/components/Icon/FileIcon.svelte";
  import { activate, activeNotification, dismissActiveNotification, summarize } from "./state/notifications.svelte.ts";
  import { islandCursor, islandMonitor, islandRect, placeIsland } from "./state/geometry.svelte.ts";

  /** padding around the pill that still counts as "the cursor is on it" (physical pixels) */
  const HOVER_PADDING = 12;
  /** how long the pill stays after the cursor left */
  const HIDE_DELAY_MS = 600;

  const notification = $derived(activeNotification.value);
  const summary = $derived(notification ? summarize(notification) : null);

  let pill = $state<HTMLDivElement | null>(null);
  let clock = $state("");
  let windows = $state.raw<UserAppWindow[]>([]);

  /** a fullscreen window (video, game) should not have a pill on top of it */
  const isFullscreen = $derived(windows.some((w) => w.isFullscreen && !w.isIconic));

  /** the island only exists on demand: an idle pill would just be another taskbar */
  const isHovered = $derived.by(() => {
    const rect = islandRect.value;
    if (!rect) {
      return false;
    }
    const { x, y } = islandCursor.value;
    return x >= rect.left - HOVER_PADDING && x <= rect.right + HOVER_PADDING &&
      y >= rect.top - HOVER_PADDING && y <= rect.bottom + HOVER_PADDING;
  });

  let visible = $state(false);
  let hideTimer: ReturnType<typeof setTimeout> | null = null;

  function updateClock() {
    const now = new Date();
    clock = `${now.getHours().toString().padStart(2, "0")}:${now.getMinutes().toString().padStart(2, "0")}`;
  }

  async function fit(): Promise<void> {
    const element = pill;
    if (!element) {
      return;
    }
    const rect = element.getBoundingClientRect();
    await placeIsland(rect.width, rect.height);
  }

  subscribe(SeelenEvent.UserAppWindowsChanged, ({ payload }) => {
    windows = payload;
  });
  invoke(SeelenCommand.GetUserAppWindows).then((list) => {
    windows = list;
  });

  $effect(() => {
    // keep the pill on the monitor the cursor moved to
    islandMonitor.value;
    fit();
  });

  $effect(() => {
    const element = pill;
    if (!element) {
      return;
    }
    const observer = new ResizeObserver(() => void fit());
    observer.observe(element);
    return () => observer.disconnect();
  });

  // show for a notification or while the cursor is on the pill, hide otherwise
  $effect(() => {
    const wanted = !isFullscreen && (!!notification || isHovered);

    if (hideTimer) {
      clearTimeout(hideTimer);
      hideTimer = null;
    }

    if (wanted) {
      visible = true;
      return;
    }

    hideTimer = setTimeout(() => {
      hideTimer = null;
      visible = false;
    }, HIDE_DELAY_MS);
  });

  $effect(() => {
    if (visible) {
      Widget.self.show();
    } else {
      Widget.self.hide();
    }
  });

  $effect(() => {
    void Widget.self.ready();
    updateClock();
    const id = setInterval(updateClock, 10_000);
    return () => clearInterval(id);
  });
</script>

{#if visible}
  <div
    class="island"
    class:island-notification={!!notification}
    bind:this={pill}
    role="button"
    tabindex="0"
    onclick={() => notification && void activate(notification)}
    onkeydown={(e) => {
      if (notification && (e.key === "Enter" || e.key === " ")) {
        void activate(notification);
      }
    }}
  >
    {#if notification && summary}
      <div class="island-app-icon">
        {#if summary.logo}
          <img src={summary.logo} alt="" />
        {:else}
          <FileIcon umid={notification.appUmid} />
        {/if}
      </div>

      <div class="island-text">
        <div class="island-app-name">{notification.appName}</div>
        <div class="island-title">{summary.title}</div>
        {#if summary.body}
          <div class="island-subtitle">{summary.body}</div>
        {/if}
      </div>

      <button
        class="island-close"
        title="Dismiss"
        onclick={(e) => {
          e.stopPropagation();
          dismissActiveNotification();
        }}
      >
        ×
      </button>
    {:else}
      <span class="island-clock">{clock}</span>
    {/if}
  </div>
{/if}
