<script lang="ts">
  import { invoke, SeelenCommand, SeelenEvent, subscribe, Widget } from "@seelen-ui/lib";
  import type { UserAppWindow } from "@seelen-ui/lib/types";
  import Icon from "libs/ui/svelte/components/Icon/Icon.svelte";
  import { currentPlayer, next, playbackProgress, previous, togglePlayPause } from "./state/media.svelte.ts";
  import { islandMonitor, placeIsland } from "./state/geometry.svelte.ts";

  const player = $derived(currentPlayer.value);
  const progress = $derived(`${(playbackProgress.value * 100).toFixed(1)}%`);

  let pill = $state<HTMLDivElement | null>(null);
  let clock = $state("");
  let windows = $state.raw<UserAppWindow[]>([]);

  /** a fullscreen window (video, game) should not have a pill on top of it */
  const isFullscreen = $derived(windows.some((w) => w.isFullscreen && !w.isIconic));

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

  $effect(() => {
    if (isFullscreen) {
      Widget.self.hide();
    } else {
      Widget.self.show();
    }
  });

  $effect(() => {
    void Widget.self.ready();
    updateClock();
    const id = setInterval(updateClock, 10_000);
    return () => clearInterval(id);
  });
</script>

{#if !isFullscreen}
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
