import type { AppOrFileWegItem } from "../types";
import { convertFileSrc } from "@tauri-apps/api/core";
import { notifications } from "./getters.svelte";
import { type AppNotification, BadgeGlyph, type UserAppWindow, WindowAttention } from "@seelen-ui/lib/types";
import type { IconName } from "libs/ui/icons";

/**
 * Apps whose Chinese display name does not match the name in the executable / toast AUMID.
 * Without this, a toast from 微信 would not be linked to an item pinned as `Weixin.exe`.
 */
const NAME_ALIASES: Record<string, string> = {
  "微信": "weixin",
  "wechat": "weixin",
  "weixin": "weixin",
};

function nameKey(value: string | null | undefined): string | null {
  if (!value) return null;
  const name = value.trim().toLowerCase();
  return name ? `name:${NAME_ALIASES[name] ?? name}` : null;
}

/** `{GUID}\D:\...\Weixin.exe` → `exe:weixin.exe`, also works on a plain path */
function exeKey(value: string | null | undefined): string | null {
  const match = value?.match(/([^\\/]+\.exe)\b/i);
  return match ? `exe:${match[1]!.toLowerCase()}` : null;
}

function umidKey(value: string | null | undefined): string | null {
  return value ? `umid:${value.trim().toLowerCase()}` : null;
}

function collectKeys(...maybeKeys: (string | null)[]): Set<string> {
  const keys = new Set<string>();
  for (const key of maybeKeys) {
    if (key) keys.add(key);
  }
  return keys;
}

function itemKeys(item: AppOrFileWegItem): Set<string> {
  return collectKeys(
    exeKey(item.relaunch?.command) ?? exeKey(item.path),
    umidKey(item.umid),
    nameKey(item.displayName),
  );
}

function notificationKeys(notification: AppNotification): Set<string> {
  return collectKeys(
    exeKey(notification.appUmid),
    umidKey(notification.appUmid),
    nameKey(notification.appName),
  );
}

function windowKeys(window: UserAppWindow): Set<string> {
  return collectKeys(
    exeKey(window.process.path),
    umidKey(window.umid),
    nameKey(window.appName),
  );
}

function overlaps(a: Set<string>, b: Set<string>): boolean {
  for (const key of a) {
    if (b.has(key)) return true;
  }
  return false;
}

/**
 * Whether the app behind this dock item has a message the user has not opened yet.
 *
 * Both ways an app asks for attention are covered: `FlashWindowEx` (what WeChat uses, it never
 * reaches the action center) and a toast still in the action center. This deliberately does NOT
 * use the `windows` grouped for the item: `getWindowsForItem` matches by AUMID, so items pinned
 * by path with `umid: null` get no windows at all and would never blink. The executable file name
 * is the one identity a toast AUMID, a window process path and an item path all carry.
 *
 * `readAt` is the moment the user last opened the app; older toasts have already been seen.
 */
export function hasUnreadMessage(
  item: AppOrFileWegItem,
  windows: UserAppWindow[],
  unreadNotifications: AppNotification[],
  readAt: number,
): boolean {
  const keys = itemKeys(item);
  if (
    windows.some((window) =>
      window.attention != null && window.attention !== WindowAttention.None &&
      overlaps(keys, windowKeys(window))
    )
  ) {
    return true;
  }
  return unreadNotifications.some((n) => n.date > readAt && overlaps(keys, notificationKeys(n)));
}

function getGlyphIconName(glyph: BadgeGlyph) {
  switch (glyph) {
    case BadgeGlyph.Activity:
      return "TbRefresh";
    case BadgeGlyph.Alarm:
      return "IoAlarm";
    case BadgeGlyph.Alert:
    case BadgeGlyph.Attention:
      return "IoAlert";
    case BadgeGlyph.Available:
      return "var(--color-green-400)";
    case BadgeGlyph.Away:
      return "var(--color-orange-400)";
    case BadgeGlyph.Busy:
      return "var(--color-red-400)";
    case BadgeGlyph.Error:
      return "IoClose";
    case BadgeGlyph.NewMessage:
      return "IoMail";
    case BadgeGlyph.Paused:
      return "IoPause";
    case BadgeGlyph.Playing:
      return "IoPlay";
    case BadgeGlyph.Unavailable:
      return "IoBan";
    case BadgeGlyph.None:
    case BadgeGlyph.Unknown:
      return "";
  }
}

type Badge =
  | { type: "count"; count: number }
  | { type: "color"; color: string }
  | { type: "icon"; name: IconName }
  | { type: "image"; src: string };

export function getBadge(item: AppOrFileWegItem, windows: UserAppWindow[]): Badge | null {
  const badgeValue = windows.find((w) => w.badgeValue)?.badgeValue;
  if (badgeValue) {
    if (typeof badgeValue === "number") {
      return { type: "count", count: Math.min(badgeValue, 99) };
    }

    const iconName = getGlyphIconName(badgeValue);
    if (iconName) {
      if (iconName.startsWith("var")) {
        return { type: "color", color: iconName };
      }
      return { type: "icon", name: iconName as IconName };
    }
  }

  const winWithBadge = windows
    .toSorted((a, b) => b.badgeUpdatedAt - a.badgeUpdatedAt)
    .find((a) => a.badgeIconPath);
  if (winWithBadge && winWithBadge.badgeIconPath && winWithBadge.badgeUpdatedAt) {
    return {
      type: "image",
      src: convertFileSrc(winWithBadge.badgeIconPath) + `?v=${winWithBadge.badgeUpdatedAt}`,
    };
  }

  const notificationsCount = notifications.value.filter((n) => n.appUmid === item.umid).length;
  if (notificationsCount) {
    return { type: "count", count: Math.min(notificationsCount, 99) };
  }

  return null;
}
