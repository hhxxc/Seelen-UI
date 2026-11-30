<script lang="ts">
  import { invoke, SeelenCommand, SeelenEvent, subscribe, Widget } from "@seelen-ui/lib";
  import type { UserAppWindow } from "@seelen-ui/lib/types";
  import Icon from "libs/ui/svelte/components/Icon/Icon.svelte";
  import { currentPlayer, next, playbackProgress, previous, togglePlayPause } from "./state/media.svelte.ts";
  import { islandCursor, islandMonitor, islandRect, placeIsland } from "./state/geometry.svelte.ts";

  /** padding around the pill that still counts as "the cursor is on it" (physical pixels) */
  const HOVER_PADDING = 12;
  /** how long the pill stays after the cursor left or the playback stopped */
  const HIDE_DELAY_MS = 600;

  const player = $derived(currentPlayer.value);
  const progress = $derived(`${(playbackProgress.value * 100).toFixed(1)}%`);

  let pill = $state<HTMLDivElement | null>(null);
  let clock = $state("");
  let windows = $state.raw<UserAppWindow[]>([]);

  /** a fullscreen window (video, game) should not have a pill on top of it */
  const isFullscreen = $derived(windows.some((w) => w.isFullscreen && !w.isIconic));
  const isPlaying = $derived(!!player?.playing);

  /** the pill only shows while the cursor is on it: an idle pill would just be another taskbar */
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

  // show while something plays or while the cursor is on the pill, hide otherwise
  $effect(() => {
    const wanted = !isFullscreen && (isPlaying || isHovered);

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
  <div class="island" class:island-media={!!player} bind:this={pill}>
    {#if player}
      {#if player.thumbnail}
        <img class="island-cover" src={player.thumbnail} alt="" />
      {:else}
        <div class="island-cover island-cover-empty">
          <Icon name="BiMusic" />
        </div>
      {/if}

      <div class="island-text">
        <div class="island-title">{player.title || "—"}</div>
        <div class="island-subtitle">{player.author}</div>
      </div>

      <div class="island-controls">
        <button class="island-button" title="Previous" onclick={() => void previous()}>
          <Icon name="BiSkipPrevious" />
        </button>
        <button class="island-button" title="Play/Pause" onclick={() => void togglePlayPause()}>
          <Icon name={player.playing ? "BiPause" : "BiPlay"} />
        </button>
        <button class="island-button" title="Next" onclick={() => void next()}>
          <Icon name="BiSkipNext" />
        </button>
      </div>

      <div class="island-progress" style:--island-progress={progress}></div>
    {:else}
      <span class="island-clock">{clock}</span>
    {/if}
  </div>
{/if}
