<script lang="ts">
  import { IconPackManager, invoke, SeelenCommand, SeelenEvent, subscribe, Widget } from "@seelen-ui/lib";
  import type { UserAppWindow } from "@seelen-ui/lib/types";
  import FileIcon from "libs/ui/svelte/components/Icon/FileIcon.svelte";
  import { iconPackManager } from "libs/ui/svelte/components/Icon/common.svelte.ts";
  import {
    activate,
    activeNotification,
    dismissActiveNotification,
    executableFromUmid,
    summarize,
  } from "./state/notifications.svelte.ts";
  import { islandMonitor, placeIsland } from "./state/geometry.svelte.ts";

  const notification = $derived(activeNotification.value);
  const summary = $derived(notification ? summarize(notification) : null);

  let pill = $state<HTMLDivElement | null>(null);
  let windows = $state.raw<UserAppWindow[]>([]);

  /**
   * Executable behind the notification: the AUMID embeds it on most apps, otherwise the running
   * window of that app (if any) tells us, and the icon pack resolves icons by file name.
   */
  const appPath = $derived.by(() => {
    const current = notification;
    if (!current) {
      return null;
    }
    const fromUmid = executableFromUmid(current.appUmid);
    if (fromUmid) {
      return fromUmid;
    }
    const window = windows.find((w) => w.umid === current.appUmid) ??
      windows.find((w) => w.appName === current.appName);
    return window?.process.path ?? null;
  });

  /** the icon the theme/icon pack has for this app, null while unknown */
  const packIcon = $derived.by(() => {
    iconPackManager._version;
    if (!notification) {
      return null;
    }
    return iconPackManager.value.getIcon({
      umid: notification.appUmid,
      path: appPath ?? undefined,
    }) ?? null;
  });

  /** first letter of the app name, the last resort instead of the "missing icon" placeholder */
  const badge = $derived.by(() => ([...(notification?.appName.trim() ?? "")][0] ?? "?").toUpperCase());

  let logoFailed = $state(false);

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

  // ask for the app icon as soon as a notification arrives, the component that renders it is not
  // always mounted (the badge is shown until the pack knows the app)
  $effect(() => {
    const current = notification;
    if (current) {
      IconPackManager.requestIconExtraction({ umid: current.appUmid, path: appPath ?? undefined });
      logoFailed = false;
    }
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
      {#if summary.logo && !logoFailed}
        <img src={summary.logo} alt="" onerror={() => (logoFailed = true)} />
      {:else if packIcon}
        <FileIcon umid={notification.appUmid} path={appPath} />
      {:else}
        <span class="island-app-badge">{badge}</span>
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
