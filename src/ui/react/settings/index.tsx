import { getRootContainer } from "libs/ui/react/utils/index.ts";
import { createRoot } from "react-dom/client";
import { I18nextProvider } from "react-i18next";
import { HashRouter } from "react-router";
import { Widget } from "@seelen-ui/lib";
import { LogicalSize } from "@seelen-ui/lib/tauri";

import { App } from "./app.tsx";

import i18n from "./i18n/index.ts";

import "./styles/variables.css";
import "@seelen-ui/lib/styles/reset.css";
import "./styles/global.css";
import "./styles/RichText.css";

const { window } = Widget.self;

/**
 * The window is created hidden and only becomes visible once this module calls `show()`, and the
 * UI is only rendered after the setup below. Everything here talks to the backend, which may
 * still be publishing its initial state right after the app starts: when one of those calls never
 * resolves, the window would stay invisible (and, as the widget instance is reused with
 * `instances: Single`, every later trigger would only re-focus that invisible window).
 *
 * So the setup gets an overall deadline and the window is revealed regardless of it. The pending
 * calls keep running in background, they are idempotent.
 */
const SETUP_DEADLINE_MS = 5000;
let revealed = false;

function reveal(): void {
  if (revealed) return;
  revealed = true;
  Widget.self.show().catch((err) => console.error("Failed to show the settings window", err));
}

function setup(): Promise<void> {
  return (async () => {
    await Promise.all([
      window.setDecorations(false),
      window.setSizeConstraints({ minWidth: 600, minHeight: 400 }),
      window.setSize(new LogicalSize(800, 500)),
    ]);
    await window.center();
    await Widget.self.init({ useThemes: false });
  })();
}

const deadline = new Promise<void>((resolve) => setTimeout(resolve, SETUP_DEADLINE_MS));

try {
  await Promise.race([setup(), deadline]);
} catch (err) {
  console.error("Failed to prepare the settings window", err);
} finally {
  reveal();
}

Widget.self.onTrigger((payload) => {
  window.unminimize();
  window.setFocus();
  const route = payload.customArgs?.["route"] as string | undefined;
  if (route) {
    globalThis.location.hash = route;
  }
});

const container = getRootContainer();
createRoot(container).render(
  <I18nextProvider i18n={i18n}>
    <HashRouter>
      <App />
    </HashRouter>
  </I18nextProvider>,
);
