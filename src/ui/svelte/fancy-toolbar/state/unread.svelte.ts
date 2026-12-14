import { type SysTrayIcon, WindowAttention } from "@seelen-ui/lib/types";
import { focused, interactables, notifications, trayIcons } from "./getters.svelte.ts";

/**
 * Tray icons and toasts never carry a stable app id, only the executable path or the display
 * name, so WeChat is recognised by any of them (the executable is `Weixin.exe`, the toast may
 * say 微信 or WeChat).
 */
const WEIXIN = /weixin|wechat|微信/i;

function isWeixin(...values: (string | null | undefined)[]): boolean {
  return values.some((value) => !!value && WEIXIN.test(value));
}

function weixinTrayIcon(icons: SysTrayIcon[]): SysTrayIcon | undefined {
  return icons.find((icon) => isWeixin(icon.executablePath, icon.tooltip));
}

/**
 * Toasts already in the action center when the toolbar mounted are old news; only newer ones,
 * or a window actively asking for attention, turn the tray icon on.
 */
let readAt = $state(Date.now());

/**
 * Pixel hash of the WeChat tray icon while there is nothing unread. WeChat is a tray-only app
 * (its windows stay hidden), so it never flashes a window nor posts a toast: the only signal
 * the shell can see is the icon image itself, which switches to a red-dot variant on unread.
 */
let quietTrayHash = $state<string | null>(null);
/** the tray icon is currently showing the unread variant */
let trayUnread = $state(false);

$effect.root(() => {
  $effect(() => {
    const hash = weixinTrayIcon(trayIcons.value)?.iconImageHash ?? null;
    if (!hash) {
      return;
    }
    if (quietTrayHash === null) {
      // first sighting: assume whatever is showing now is the quiet variant
      quietTrayHash = hash;
      return;
    }
    trayUnread = hash !== quietTrayHash;
  });

  $effect(() => {
    const current = focused.value;
    // opening WeChat is reading the messages, the icon stops on the next evaluation
    if (current && isWeixin(current.exe, current.name, current.umid)) {
      readAt = Date.now();
      // WeChat drops the red dot once the messages are read, keep the new image as the quiet one
      const hash = weixinTrayIcon(trayIcons.value)?.iconImageHash ?? null;
      if (hash) {
        quietTrayHash = hash;
      }
      trayUnread = false;
    }
  });
});

/** Whether the WeChat tray icon should blink: an unread message the user has not opened yet. */
export const weixinUnread = {
  get value(): boolean {
    if (trayUnread) {
      return true;
    }
    const askingForAttention = interactables.value.some(
      (window) =>
        window.attention != null &&
        window.attention !== WindowAttention.None &&
        isWeixin(window.appName, window.process?.path, window.umid),
    );
    if (askingForAttention) {
      return true;
    }
    return notifications.value.some(
      (notification) => notification.date > readAt && isWeixin(notification.appName, notification.appUmid),
    );
  },
};
