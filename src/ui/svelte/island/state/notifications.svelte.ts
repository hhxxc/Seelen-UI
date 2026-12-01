import { invoke, SeelenCommand, SeelenEvent, subscribe } from "@seelen-ui/lib";
import type { AppNotification, ToastBindingChild } from "@seelen-ui/lib/types";

/** how long a notification stays on the island */
const HOLD_MS = 6_000;

let _active = $state.raw<AppNotification | null>(null);
let timer: ReturnType<typeof setTimeout> | null = null;

/**
 * Ids present in the action center on the last event. Replaced on every payload instead of being
 * accumulated: the payload is the full list, so the set is always as large as the action center
 * and can not grow forever in a long running session.
 */
let known = new Set<number>();

function show(notification: AppNotification): void {
  _active = notification;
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

export const activeNotification = {
  get value() {
    return _active;
  },
};

subscribe(SeelenEvent.Notifications, ({ payload }) => {
  const fresh = payload.filter((n) => !known.has(n.id));
  known = new Set(payload.map((n) => n.id));
  if (fresh.length === 0) {
    return;
  }
  // several can arrive at once (a batch of messages), show the newest
  show(fresh.reduce((newest, n) => (n.date > newest.date ? n : newest)));
});

await invoke(SeelenCommand.GetNotifications).then((list) => {
  // everything already in the action center is old news; merged instead of replaced so a payload
  // that lands while this call is in flight does not resurrect an already announced notification
  for (const notification of list) {
    known.add(notification.id);
  }
});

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
export function summarize(notification: AppNotification): NotificationSummary {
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
