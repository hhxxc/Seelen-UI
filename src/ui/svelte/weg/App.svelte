<script lang="ts">
  import { Widget } from "@seelen-ui/lib";
  import { onMount } from "svelte";
  import { debounce } from "lodash";
  import Dock from "./components/Dock.svelte";
  import { focused, widgetStatuses, windowsState } from "./state/windows.svelte.ts";
  import { settingsState } from "./state/settings.svelte.ts";

  const startMenuExes = ["SearchHost.exe", "StartMenuExperienceHost.exe"];

  const topWindowIsFullscreen = $derived(windowsState.topInteractableWindow?.isFullscreen);

  const focusedIsAppsMenu = $derived(
    startMenuExes.some((program) => (focused.value?.exe || "").endsWith(program)) ||
      widgetStatuses.value.some(
        (w) => w.widgetId === "@seelen/apps-menu" && w.webviewWindowId === focused.value?.id,
      ),
  );

  const showWidget = $derived(!topWindowIsFullscreen || focusedIsAppsMenu);
  // Keep the window shown and hide it with CSS. `Widget.self.hide()` destroys the window visibility
  // on the WebView2 side, and a hidden WebView2 can suspend its renderer process, leaving the dock
  // unresponsive / events silent until the app is restarted (same pitfall the island hit).
  const setWidgetVisibility = debounce((value: boolean) => {
    document.documentElement.toggleAttribute("data-fullscreen-hidden", !value);
  }, 100);

  $effect(() => {
    if (settingsState.isReady) {
      setWidgetVisibility(showWidget);
    }
  });

  onMount(() => {
    Widget.self.ready().then(() => {
      settingsState.isReady = true;
    });
  });
</script>

<Dock />
