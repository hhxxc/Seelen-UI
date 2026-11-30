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

  // Note: the window is never hidden with `Widget.self.hide()`. WebView2 suspends the renderer of
  // a hidden window, and the island then misses every following notification event. The window is
  // kept alive and shrunk to a pixel instead, the same trick the dock uses with CSS transforms.
  $effect(() => {
    void Widget.self.ready();
  });
</script>

<div
  class="island"
  class:island-hidden={!visible}
  bind:this={pill}
  role="button"
  tabindex={visible ? 0 : -1}
  onclick={() => visible && notification && void activate(notification)}
  onkeydown={(e) => {
    if (visible && notification && (e.key === "Enter" || e.key === " ")) {
      void activate(notification);
    }
  }}
>
  {#if visible && notification && summary}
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
  {/if}
</div>
