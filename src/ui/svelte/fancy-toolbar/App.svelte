<script lang="ts">
  import { Widget } from "@seelen-ui/lib";
  import { onMount } from "svelte";
  import { debounce } from "lodash";
  import Toolbar from "./components/Toolbar.svelte";
  import { settingsState } from "./state/settings.svelte.ts";
  import { weixinUnread } from "./state/unread.svelte.ts";
  import { focused, widgetStatuses, windowsState } from "./state/windows.svelte.ts";

  // The tray icons are rendered by a sandboxed toolbar plugin, which can not read the
  // notifications state. The plugin only tags the WeChat button (`--tb-tray-weixin`), and this
  // attribute is the single switch: the theme marks the tagged button while there is an unread
  // message, and stops as soon as WeChat is opened.
  $effect(() => {
    document.documentElement.toggleAttribute("data-weixin-unread", weixinUnread.value);
  });

  const startMenuExes = ["SearchHost.exe", "StartMenuExperienceHost.exe"];

  const topWindowIsFullscreen = $derived(windowsState.topInteractableWindow?.isFullscreen);

  const focusedIsAppsMenu = $derived(
    startMenuExes.some((program) => (focused.value?.exe || "").endsWith(program)) ||
      widgetStatuses.value.some(
        (w) => w.widgetId === "@seelen/apps-menu" && w.webviewWindowId === focused.value?.id,
      ),
  );

  const showWidget = $derived(!topWindowIsFullscreen || focusedIsAppsMenu);
  const setWidgetVisibility = debounce((value: boolean) => {
    if (value) {
      Widget.self.show();
    } else {
      Widget.self.hide();
    }
  }, 100);

  $effect(() => {
    if (settingsState.isReady) {
      setWidgetVisibility(showWidget);
    }
  });

  onMount(() => {
    Widget.self.ready({ show: false }).then(() => {
      settingsState.isReady = true;
    });
  });
</script>

<Toolbar />
