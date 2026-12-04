<script lang="ts">
  import { invoke, SeelenCommand, Widget } from "@seelen-ui/lib";
  import { emit } from "@tauri-apps/api/event";
  import type { WidgetId } from "@seelen-ui/lib/types";
  import { Icon } from "libs/ui/svelte/components/Icon";
  import BrightnessControl from "./components/BrightnessControl.svelte";
  import MediaDevices from "./components/MediaDevices.svelte";
  import RadioButtons from "./components/RadioButtons.svelte";
  import { t } from "./i18n";

  /**
   * While the user operates a control here, the flyouts widget must not pop up with the same
   * volume/brightness feedback: the value is already on screen, right under the cursor. The event
   * is a short lease, refreshed on every input, so a missed pointerup can not suppress the flyout
   * for ever. Adjustments made with the keyboard or the hardware keys never reach this panel and
   * keep showing the flyout.
   */
  function announceInteraction() {
    emit("internal::quick-settings-interacting", {}).catch(() => {});
  }

  function openAppSettings() {
    invoke(SeelenCommand.TriggerWidget, {
      payload: { id: "@seelen/settings" as WidgetId },
    });
  }

  function openPowerMenu() {
    invoke(SeelenCommand.TriggerWidget, {
      payload: { id: "@seelen/power-menu" as WidgetId },
    });
  }

  $effect(() => {
    const handler = () => announceInteraction();
    // Any pointer/keyboard input in this window means the user is looking at these controls.
    // Captured on the document so the sliders (and anything added later) all count, without
    // putting interaction handlers on a static element.
    const events = ["pointerdown", "input", "keydown"] as const;
    for (const event of events) {
      document.addEventListener(event, handler, true);
    }
    return () => {
      for (const event of events) {
        document.removeEventListener(event, handler, true);
      }
    };
  });

  $effect(() => {
    Widget.getCurrent().ready();
  });
</script>

<div class={["slu-std-popover", "quick-settings"]}>
  <RadioButtons />
  <BrightnessControl />
  <MediaDevices />

  <div class="quick-settings-footer">
    <button data-skin="transparent" onclick={openAppSettings} title={$t("app_settings")}>
      <Icon iconName="RiSettings4Fill" />
    </button>

    <button data-skin="transparent" onclick={openPowerMenu} title={$t("power")}>
      <Icon iconName="IoPower" />
    </button>
  </div>
</div>
