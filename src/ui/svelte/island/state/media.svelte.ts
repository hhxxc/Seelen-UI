import { invoke, SeelenCommand, SeelenEvent, subscribe } from "@seelen-ui/lib";
import type { MediaPlayer } from "@seelen-ui/lib/types";

/** every player the OS knows about, in the order the backend reports them */
let _players = $state.raw<MediaPlayer[]>([]);

subscribe(SeelenEvent.MediaSessions, ({ payload }) => {
  _players = payload;
});

export const players = {
  get value() {
    return _players;
  },
};

/** the player the island represents: the one marked as default, else whatever is playing */
const _current = $derived(
  _players.find((p) => p.default) ?? _players.find((p) => p.playing) ?? _players[0] ?? null,
);

export const currentPlayer = {
  get value() {
    return _current;
  },
};

/** 0..1 progress of the current item, interpolated locally between backend updates */
let _progress = $state(0);

export const playbackProgress = {
  get value() {
    return _progress;
  },
};

$effect.root(() => {
  $effect(() => {
    const player = _current;
    if (!player) {
      _progress = 0;
      return;
    }

    const { start, end, position } = player.timeline;
    const duration = end - start;
    if (duration <= 0) {
      _progress = 0;
      return;
    }

    // the backend only reports a snapshot, so the elapsed time is measured from the moment it
    // arrived instead of trusting `lastUpdatedTime`, whose unit is not part of the contract
    const anchorPosition = Math.min(Math.max(position - start, 0), duration);
    const anchorTime = Date.now();

    const update = () => {
      const elapsed = player.playing ? Date.now() - anchorTime : 0;
      _progress = Math.min(anchorPosition + elapsed, duration) / duration;
    };

    update();
    if (!player.playing) {
      return;
    }
    const id = setInterval(update, 500);
    return () => clearInterval(id);
  });
});

export async function togglePlayPause(): Promise<void> {
  const player = _current;
  if (!player) {
    return;
  }
  await invoke(SeelenCommand.MediaTogglePlayPause, { id: player.umid });
}

export async function next(): Promise<void> {
  const player = _current;
  if (!player) {
    return;
  }
  await invoke(SeelenCommand.MediaNext, { id: player.umid });
}

export async function previous(): Promise<void> {
  const player = _current;
  if (!player) {
    return;
  }
  await invoke(SeelenCommand.MediaPrev, { id: player.umid });
}

await invoke(SeelenCommand.GetMediaSessions).then((list) => {
  _players = list;
});
