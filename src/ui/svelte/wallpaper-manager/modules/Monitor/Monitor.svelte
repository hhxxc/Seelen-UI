<script lang="ts">
  import { invoke, SeelenCommand } from "@seelen-ui/lib";
  import { type Color, type PhysicalMonitor, WallpaperKind } from "@seelen-ui/lib/types";
  import { Wallpaper } from "libs/ui/svelte/components/Wallpaper";
  import { gState } from "../../state.svelte.ts";
  import { t } from "../../i18n/index.ts";
  import { extractAccentColorFromSrc, isSameAccentColor } from "../accentExtractor.ts";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { monitors } from "libs/ui/svelte/runes/monitors.svelte.ts";

  let { monitor, extended = false }: { monitor: PhysicalMonitor; extended?: boolean } = $props();

  let currentWasLoaded = $state(false);

  const player = $derived(gState.players.find((p) => p.default));

  const wallpaperId = $derived.by(() => {
    const monitorData = gState.virtualDesktops.monitors[monitor.id];
    if (!monitorData) {
      return null;
    }

    const activeWorkspace = monitorData.workspaces
      .flat()
      .find((ws) => ws.id === monitorData.active_workspace);
    return activeWorkspace?.wallpaper || null;
  });

  // Ping-pong: two slots alternate roles on each wallpaper change.
  // The incoming wallpaper always mounts in the idle slot (never the visible one),
  // so the currently-displayed wallpaper is never remounted — eliminating flicker.
  // After the transition the outgoing slot is fully unmounted to free resources;
  // on the next change it will remount fresh in the idle position, which is fine.
  let activeSlot = $state<"a" | "b">("a");

  // svelte-ignore state_referenced_locally
  let slotAWallpaperId = $state<string | null>(wallpaperId);
  let slotBWallpaperId = $state<string | null>(null);
  let slotAOut = $state(false);
  let slotBOut = $state(false);
  let slotAMounted = $state(true);
  let slotBMounted = $state(false);

  const slotAWallpaper = $derived(gState.findWallpaper(slotAWallpaperId));
  const slotBWallpaper = $derived(gState.findWallpaper(slotBWallpaperId));

  const slotAWallpaperConfig = $derived(
    slotAWallpaper ? gState.settings.byWallpaper[slotAWallpaper.id] : undefined,
  );
  const slotBWallpaperConfig = $derived(
    slotBWallpaper ? gState.settings.byWallpaper[slotBWallpaper.id] : undefined,
  );

  // svelte-ignore state_referenced_locally
  let lastActiveRef: { value: string | null } = { value: wallpaperId };

  $effect(() => {
    if (lastActiveRef.value === wallpaperId) return;
    lastActiveRef.value = wallpaperId;
    currentWasLoaded = false;

    if (activeSlot === "a") {
      slotBWallpaperId = wallpaperId;
      slotBMounted = true;
      slotBOut = false;
      slotAOut = true;
      activeSlot = "b";
    } else {
      slotAWallpaperId = wallpaperId;
      slotAMounted = true;
      slotAOut = false;
      slotBOut = true;
      activeSlot = "a";
    }
  });

  // Unmount the outgoing slot 1s after the new wallpaper finishes loading.
  $effect(() => {
    if (!currentWasLoaded) return;
    const timeoutId = setTimeout(() => {
      if (activeSlot === "b") {
        slotAMounted = false;
      } else {
        slotBMounted = false;
      }
    }, 1000);
    return () => clearTimeout(timeoutId);
  });

  const accentFilename = $derived.by(() => {
    const wallpaper = activeSlot === "a" ? slotAWallpaper : slotBWallpaper;
    if (!wallpaper) return null;

    if (wallpaper.type === WallpaperKind.MediaPlayer) {
      return player?.thumbnail;
    }

    if (wallpaper.type === WallpaperKind.Video && wallpaper.thumbnailFilename) {
      return wallpaper.metadata.path + "\\" + wallpaper.thumbnailFilename;
    }

    if (wallpaper.type === WallpaperKind.Image && wallpaper.filename) {
      return wallpaper.metadata.path + "\\" + wallpaper.filename;
    }

    return null;
  });

  // last color sent to the widgets: re-applying a visually identical one only repaints the
  // widgets for nothing
  let lastAccentColor: Color | null = null;

  /**
   * The extracted color is published to Seelen's own widgets, which use it as their accent.
   *
   * It is deliberately NOT written to the Windows accent: that broadcasts a system wide setting
   * change, which makes explorer, the dwm and every app repaint, freezing the whole desktop
   * (measured 50-300 ms of dropped frames, mouse included) every time a wallpaper was switched.
   *
   * The extraction is memoized per wallpaper and decodes off the UI thread, so switching
   * wallpapers costs nothing but the publish itself.
   */
  $effect(() => {
    const filename = accentFilename;
    const enabled = gState.settings.useAccentColor;

    if (!monitor.isPrimary || !filename || !enabled) {
      // the feature is off (or this is not the primary monitor): the widgets fall back to the
      // Windows accent
      if (lastAccentColor) {
        lastAccentColor = null;
        invoke(SeelenCommand.SystemSetWallpaperAccentColor, { color: null });
      }
      return;
    }

    const source = convertFileSrc(filename);
    let cancelled = false;
    extractAccentColorFromSrc(source).then((color) => {
      if (cancelled || !color || isSameAccentColor(lastAccentColor, color)) return;
      lastAccentColor = color;
      invoke(SeelenCommand.SystemSetWallpaperAccentColor, { color });
    });

    return () => {
      cancelled = true;
    };
  });

  const pausedMessage = $derived(
    gState.settings.showPausedMessage && gState.performanceMode !== "Disabled"
      ? $t("paused_by_performance_mode")
      : undefined,
  );

  const relativeRect = $derived(monitors.calculateDesktopRelativeRect(monitor.rect));
  const left = $derived(extended ? "0" : `${relativeRect.left}px`);
  const top = $derived(extended ? "0" : `${relativeRect.top}px`);
  const width = $derived(
    extended ? "100%" : `${(relativeRect.right - relativeRect.left) / monitor.scaleFactor}px`,
  );
  const height = $derived(
    extended ? "100%" : `${(relativeRect.bottom - relativeRect.top) / monitor.scaleFactor}px`,
  );

  // physical size the wallpaper is rendered at; must match the backend display copy target
  const renderSize = $derived.by<[number, number] | undefined>(() => {
    const all = monitors.all;
    if (all.length === 0) return undefined;
    if (extended) {
      const desktop = monitors.desktopRect;
      return [desktop.right - desktop.left, desktop.bottom - desktop.top];
    }
    const w = Math.max(...all.map((m) => m.rect.right - m.rect.left));
    const h = Math.max(...all.map((m) => m.rect.bottom - m.rect.top));
    return [w, h];
  });

  function onSlotLoad(slot: "a" | "b") {
    if (slot === activeSlot) {
      currentWasLoaded = true;
    }
  }
</script>

<div
  class="monitor"
  style:position="fixed"
  style:left
  style:top
  style:width
  style:height
  style:transform={extended ? "" : `scale(${monitor.scaleFactor})`}
  style:transform-origin="left top"
>
  {#if slotAMounted}
    <div class="slot" style:z-index={activeSlot === "a" ? 2 : 1}>
      <Wallpaper
        definition={slotAWallpaper}
        config={slotAWallpaperConfig}
        {renderSize}
        onLoad={() => onSlotLoad("a")}
        paused={slotAOut || gState.isPaused(monitor.id)}
        muted={slotAOut || gState.muted || !monitor.isPrimary}
        out={slotAOut}
        {pausedMessage}
      />
    </div>
  {/if}

  {#if slotBMounted}
    <div class="slot" style:z-index={activeSlot === "b" ? 2 : 1}>
      <Wallpaper
        definition={slotBWallpaper}
        config={slotBWallpaperConfig}
        {renderSize}
        onLoad={() => onSlotLoad("b")}
        paused={slotBOut || gState.isPaused(monitor.id)}
        muted={slotBOut || gState.muted || !monitor.isPrimary}
        out={slotBOut}
        {pausedMessage}
      />
    </div>
  {/if}
</div>

<style>
  .slot {
    position: absolute;
    inset: 0;
  }
</style>
