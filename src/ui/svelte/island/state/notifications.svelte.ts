import { invoke, SeelenCommand, SeelenEvent, subscribe } from "@seelen-ui/lib";
import type { AppNotification, ToastBindingChild, UserAppWindow, WindowAttention } from "@seelen-ui/lib/types";
import { get } from "svelte/store";
import { t } from "../i18n/index.ts";
import { type AnnouncingWindow, pickAttentionCandidate } from "./attention.ts";

/** how long an announcement stays on the island */
const HOLD_MS = 6_000;

/**
 * What the island shows, whatever produced it.
 *
 * Windows notifications are the good case, they carry a title, a body and a logo. Apps that draw
 * their own popup and only ask for attention through `FlashWindowEx` (WeChat does exactly this)
 * never reach the action center, so they are announced from the window instead.
 */
export interface IslandAnnouncement {
  /** changes with every announcement, the card replays its entrance animation when it does */
  id: string;
  appName: string;
  /** AUMID of the app, null when only the process behind the window is known */
  appUmid: string | null;
  /** executable hint for the icon pack, which looks icons up by file name */
  exePath: string | null;
  title: string;
  body: string;
  /** a web image sent by the toast, null when the app icon should be used */
  logo: string | null;
  /** brings the app that asked for the announcement to the front and dismisses the card */
  open: () => Promise<void>;
}

let _active = $state.raw<IslandAnnouncement | null>(null);
let timer: ReturnType<typeof setTimeout> | null = null;

/**
 * Ids present in the action center on the last event. Replaced on every payload instead of being
 * accumulated: the payload is the full list, so the set is always as large as the action center
 * and can not grow forever in a long running session.
 */
let known = new Set<number>();

function show(next: IslandAnnouncement): void {
  _active = next;
  if (timer) {
    clearTimeout(timer);
  }
  timer = setTimeout(() => {
    timer = null;
    _active = null;
  }, HOLD_MS);
}

export function dismissActiveNotification(): void {
  if (timer) {
    clearTimeout(timer);
    timer = null;
  }
  _active = null;
}

export const activeAnnouncement = {
  get value() {
    return _active;
  },
};

export interface NotificationSummary {
  title: string;
  body: string;
  logo: string | null;
}

function collectTexts(children: ToastBindingChild[], out: string[]): void {
  for (const child of children) {
    if ("text" in child) {
      out.push(child.text.$value);
      continue;
    }
    if ("group" in child) {
      for (const subgroup of child.group.subgroup) {
        collectTexts(subgroup.$value as ToastBindingChild[], out);
      }
    }
  }
}

/**
 * The toast image is only usable when the webview can actually load it: senders that use
 * `ms-appx:///` or `ms-resource://` leave a URL that renders as a broken image, and a letter
 * badge looks far better than that.
 */
function isWebImage(src: string): boolean {
  return /^(https?:|data:|blob:|asset:)/i.test(src);
}

/** `{GUID}\C:\path\app.exe` → `C:\path\app.exe`, the icon pack can look icons up by file name */
export function executableFromUmid(umid: string | null): string | null {
  if (!umid) {
    return null;
  }
  const start = umid.search(/[A-Za-z]:\\/);
  if (start < 0) {
    return null;
  }
  const path = umid.slice(start);
  return /\.exe$/i.test(path) ? path : null;
}

/** Flattens the Windows toast payload into the two lines the island can show. */
function summarize(notification: AppNotification): NotificationSummary {
  const texts: string[] = [];
  collectTexts(notification.content.visual.binding.$value, texts);

  let logo: string | null = null;
  for (const child of notification.content.visual.binding.$value) {
    if ("image" in child && child.image["@placement"] === "AppLogoOverride" && child.image["@src"]) {
      if (isWebImage(child.image["@src"])) {
        logo = child.image["@src"];
        break;
      }
    }
  }

  return {
    title: texts[0] ?? notification.appName,
    body: texts.slice(1).join(" ").trim(),
    logo,
  };
}

/** Brings the notification's app to the front, like clicking the toast would. */
export async function activate(notification: AppNotification): Promise<void> {
  try {
    await invoke(SeelenCommand.ActivateNotification, {
      id: notification.id,
      umid: notification.appUmid,
      args: notification.content["@launch"] ?? "",
      activationType: notification.content["@activationType"],
      inputData: {},
    });
  } catch (error) {
    // the app may have exited between the toast and the click, that is not worth a rejection
    console.error("Failed to activate notification:", error);
  } finally {
    dismissActiveNotification();
  }
}

function fromToast(notification: AppNotification): IslandAnnouncement {
  const summary = summarize(notification);
  return {
    id: `toast:${notification.id}`,
    appName: notification.appName,
    appUmid: notification.appUmid,
    exePath: executableFromUmid(notification.appUmid),
    title: summary.title,
    body: summary.body,
    logo: summary.logo,
    open: () => activate(notification),
  };
}

function fromWindow(window: AnnouncingWindow): IslandAnnouncement {
  const title = window.title.trim();
  return {
    id: `window:${window.id}:${Date.now()}`,
    appName: window.appName,
    appUmid: window.umid,
    exePath: window.process.path ?? null,
    // the window title is the app name for single window apps like WeChat, repeating it as the
    // title would only waste the second line
    title: title && title !== window.appName ? title : get(t)("newMessage"),
    body: "",
    logo: null,
    open: async () => {
      try {
        // a window asking for attention is never the focused one, so this only restores it
        await invoke(SeelenCommand.WegToggleWindowState, { id: window.id, wasFocused: false });
      } catch (error) {
        console.error("Failed to focus the announced window:", error);
      } finally {
        dismissActiveNotification();
      }
    },
  };
}

subscribe(SeelenEvent.Notifications, ({ payload }) => {
  const fresh = payload.filter((n) => !known.has(n.id));
  known = new Set(payload.map((n) => n.id));
  if (fresh.length === 0) {
    return;
  }
  // several can arrive at once (a batch of messages), show the newest
  show(fromToast(fresh.reduce((newest, n) => (n.date > newest.date ? n : newest))));
});

await invoke(SeelenCommand.GetNotifications).then((list) => {
  // everything already in the action center is old news; merged instead of replaced so a payload
  // that lands while this call is in flight does not resurrect an already announced notification
  for (const notification of list) {
    known.add(notification.id);
  }
});

/** focus assist suppresses toasts at the shell level, so the window fallback must honour it too */
let focusAssist = false;

subscribe(SeelenEvent.FocusAssistChanged, ({ payload }) => {
  focusAssist = payload;
});

void invoke(SeelenCommand.GetFocusAssist)
  .then((value) => {
    focusAssist = value;
  })
  .catch(() => {
    // the system module is unavailable, announcing is better than staying silent
  });

/** last attention state seen per window, so only the transition into attention is announced */
const lastAttention = new Map<string, WindowAttention>();

function announceAttention(windows: UserAppWindow[], announce: boolean): void {
  // a toast for the same app carries more than a window ever will, do not talk over it
  const candidate = pickAttentionCandidate(lastAttention, windows, _active?.appName ?? null);
  if (announce && candidate && !focusAssist) {
    show(fromWindow(candidate));
  }
}

subscribe(SeelenEvent.UserAppWindowsChanged, ({ payload }) => {
  announceAttention(payload, true);
});

// the windows open at startup may already be asking for attention, that request is old news
void invoke(SeelenCommand.GetUserAppWindows).then((list) => announceAttention(list, false));
