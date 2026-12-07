import { invoke, SeelenCommand, SeelenEvent, subscribe, type UnSubscriber } from "../handlers/mod.ts";
import type { UIColors as IUIColors } from "@seelen-ui/types";

/**
 * The accent color extracted from the current wallpaper, with its generated palette.
 *
 * It is applied to Seelen's own widgets only. The Windows accent is left untouched on purpose:
 * writing it broadcasts a system wide setting change that makes explorer, the dwm and every app
 * repaint (measured 50-300 ms of dropped frames, mouse included).
 */
export class WallpaperAccent {
  constructor(public inner: IUIColors | null) {}

  static getAsync(): Promise<WallpaperAccent> {
    return invoke(SeelenCommand.SystemGetWallpaperAccentColor).then(
      (inner) => new WallpaperAccent(inner ?? null),
    );
  }

  static onChange(cb: (payload: WallpaperAccent) => void): Promise<UnSubscriber> {
    return subscribe(SeelenEvent.WallpaperAccentChanged, (event) => {
      cb(new WallpaperAccent((event.payload as IUIColors | null) ?? null));
    });
  }
}
