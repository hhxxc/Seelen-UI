<script lang="ts">
  import { IconPackManager, invoke, SeelenCommand, SeelenEvent, subscribe, Widget } from "@seelen-ui/lib";
  import type { UserAppWindow } from "@seelen-ui/lib/types";
  import SluIconRenderer from "libs/ui/svelte/components/Icon/SluIconRenderer.svelte";
  import { iconPackManager, type IconState } from "libs/ui/svelte/components/Icon/common.svelte.ts";
  import { prefersDarkColorScheme } from "libs/ui/svelte/runes/DarkMode.svelte.ts";
  import { activeAnnouncement, dismissActiveNotification, executableFromUmid } from "./state/notifications.svelte.ts";
  import { islandMonitor, placeIsland, refreshCursor, settingsVersion } from "./state/geometry.svelte.ts";
  import { t } from "./i18n/index.ts";

  const announcement = $derived(activeAnnouncement.value);

  let pill = $state<HTMLDivElement | null>(null);
  let windows = $state.raw<UserAppWindow[]>([]);

  /**
   * Executable behind the announcement: the window it came from knows it, the AUMID embeds it on
   * most apps, otherwise the running window of that app tells us, and the icon pack resolves icons
   * by file name.
   */
  const appPath = $derived.by(() => {
    const current = announcement;
    if (!current) {
      return null;
    }
    if (current.exePath) {
      return current.exePath;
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
    if (!announcement) {
      return null;
    }
    return iconPackManager.value.getIcon({
      umid: announcement.appUmid ?? undefined,
      path: appPath ?? undefined,
    }) ?? null;
  });

  /**
   * The app icon as the renderer needs it. Rendered through `SluIconRenderer` (not `FileIcon`)
   * because that one draws the "missing icon" placeholder when the pack has an entry whose src
   * can not be resolved, and this widget must never show that placeholder.
   */
  const iconState = $derived.by<IconState | null>(() => {
    const icon = packIcon;
    if (!icon) {
      return null;
    }
    const src = (prefersDarkColorScheme.value ? icon.dark : icon.light) || icon.base;
    if (!src) {
      return null;
    }
    return { src, mask: icon.mask ?? null, isAproximatelySquare: !!icon.isAproximatelySquare };
  });

  /** first letter of the app name, the last resort instead of the "missing icon" placeholder */
  const badge = $derived.by(() => ([...(announcement?.appName.trim() ?? "")][0] ?? "?").toUpperCase());

  let logoFailed = $state(false);
  let iconFailed = $state(false);

  /**
   * A fullscreen window (video, game) should not have an announcement on top of it. Only the
   * monitor the island lives on matters: a fullscreen app on another monitor must not silence it.
   */
  const isFullscreen = $derived(
    windows.some((w) => w.isFullscreen && !w.isIconic && w.monitor === islandMonitor.value?.id),
  );

  /** the island exists only while there is something to announce */
  const visible = $derived(!!announcement && !isFullscreen);

  async function fit(): Promise<void> {
    const element = pill;
    if (!element) {
      return;
    }
    try {
      const rect = element.getBoundingClientRect();
      await placeIsland(rect.width, rect.height);
    } catch (error) {
      console.error("Failed to place the island:", error);
    }
  }

  subscribe(SeelenEvent.UserAppWindowsChanged, ({ payload }) => {
    windows = payload;
  });
  invoke(SeelenCommand.GetUserAppWindows).then((list) => {
    windows = list;
  });

  $effect(() => {
    // keep the pill on the monitor the cursor is on, and follow the toolbar when its height changes
    islandMonitor.value;
    settingsVersion.value;
    void fit();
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

  // ask for the app icon as soon as something is announced, the component that renders it is not
  // always mounted (the badge is shown until the pack knows the app)
  $effect(() => {
    const current = announcement;
    if (current) {
      IconPackManager.requestIconExtraction({
        umid: current.appUmid ?? undefined,
        path: appPath ?? undefined,
      });
      // the cursor tells which monitor to pop up on, read it before the pill is measured
      void refreshCursor().then(() => fit());
    }
    logoFailed = false;
    iconFailed = false;
  });

  // the icon pack can hand a src that does not load; probing it keeps the broken image out of the
  // UI (the badge is shown instead)
  $effect(() => {
    const src = iconState?.src ?? null;
    iconFailed = false;
    if (!src) {
      return;
    }
    const probe = new Image();
    probe.onerror = () => {
      iconFailed = true;
    };
    probe.src = src;
    return () => {
      probe.onerror = null;
    };
  });
</script>

<div
  class="island"
  class:island-hidden={!visible}
  bind:this={pill}
  role="button"
  tabindex={visible ? 0 : -1}
  onclick={() => visible && announcement && void announcement.open()}
  onkeydown={(e) => {
    if (visible && announcement && (e.key === "Enter" || e.key === " ")) {
      void announcement.open();
    }
  }}
>
  {#if visible && announcement}
    <!-- keyed so a second announcement replays the entrance instead of mutating the current card -->
    {#key announcement.id}
      <div class="island-content">
        <div class="island-app-icon">
          {#if announcement.logo && !logoFailed}
            <img src={announcement.logo} alt="" onerror={() => (logoFailed = true)} />
          {:else if iconState && !iconFailed}
            <SluIconRenderer state={iconState} />
          {:else}
            <span class="island-app-badge">{badge}</span>
          {/if}
        </div>

        <div class="island-text">
          <div class="island-app-name">{announcement.appName}</div>
          <div class="island-title">{announcement.title}</div>
          {#if announcement.body}
            <div class="island-subtitle">{announcement.body}</div>
          {/if}
        </div>

        <button
          class="island-close"
          title={$t("dismiss")}
          aria-label={$t("dismiss")}
          onclick={(e) => {
            e.stopPropagation();
            dismissActiveNotification();
          }}
        >
          ×
        </button>
      </div>
    {/key}
  {/if}
</div>
