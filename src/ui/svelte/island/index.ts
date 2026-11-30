import { mount } from "svelte";
import App from "./app.svelte";
import { Widget } from "@seelen-ui/lib";

import "@seelen-ui/lib/styles/reset.css";

const widget = Widget.getCurrent();
await widget.init();
await widget.window.setResizable(false);

mount(App, {
  target: document.getElementById("root")!,
});
