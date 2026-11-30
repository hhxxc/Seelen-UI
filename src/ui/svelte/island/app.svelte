<script lang="ts">
  import { invoke, SeelenCommand, SeelenEvent, subscribe, Widget } from "@seelen-ui/lib";
  import type { UserAppWindow } from "@seelen-ui/lib/types";
  import FileIcon from "libs/ui/svelte/components/Icon/FileIcon.svelte";
  import { activate, activeNotification, dismissActiveNotification, summarize } from "./state/notifications.svelte.ts";
  import { islandMonitor, placeIsland } from "./state/geometry.svelte.ts";

  const notification = $derived(activeNotification.value);
  const summary = $derived(notification ? summarize(notification) : null);

  let pill = $state<HTMLDivElement | null>(null);
  let windows = $state.raw<UserAppWindow[]>([]);

  /** a fullscreen window (video, game) should not have an announcement on top of it */
  const isFullscreen = $derived(windows.some((w) => w.isFullscreen && !w.isIconic));

  /** the island exists only while there is something to announce */
  const visible = $derived(!!notification && !isFullscreen);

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

  $effect(() => {
    if (visible) {
      Widget.self.show();
    } else {
      Widget.self.hide();
    }
  });

  $effect(() => {
    void Widget.self.ready();
  });
</script>

{#if visible && notification && summary}
  <div
    class="island"
    bind:this={pill}
    role="button"
    tabindex="0"
    onclick={() => void activate(notification)}
    onkeydown={(e) => {
      if (e.key === "Enter" || e.key === " ") {
        void activate(notification);
      }
    }}
  >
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
  </div>
{/if}
