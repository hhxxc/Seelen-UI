import type { Wallpaper, WallpaperInstanceSettings } from "@seelen-ui/lib/types";

export interface BaseProps {
  definition?: Wallpaper;
  config?: WallpaperInstanceSettings;
  onLoad?: () => void;
  out?: boolean;

  muted?: boolean;
  paused?: boolean;
  pausedMessage?: string;
  /** Use the thumbnail of the wallpaper instead of the video */
  static?: boolean;
  /**
   * Physical size the wallpaper is rendered at. When set, image wallpapers prefer the backend's
   * pre-scaled `render_<w>x<h>.jpg` copy and fall back to the original file if it's missing.
   */
  renderSize?: [number, number];
}

export interface DefinedWallProps extends BaseProps {
  definition: Wallpaper;
  config: WallpaperInstanceSettings;
}
