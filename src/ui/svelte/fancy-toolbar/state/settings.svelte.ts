import { invoke, RuntimeStyleSheet, SeelenCommand, Widget } from "@seelen-ui/lib";
import { Alignment, type AppBarEdge, FancyToolbarSide, HideMode } from "@seelen-ui/lib/types";
import { isTouchPrimary } from "libs/ui/svelte/utils/signals.svelte.ts";
import { locale } from "../i18n/index.ts";
import { declareDocumentAsLayeredHitbox } from "libs/ui/react/utils/layered.ts";
import { systemState } from "./system.svelte.ts";
import { settings as _settings } from "./getters.svelte.ts";
import { dateState } from "libs/ui/svelte/runes/date.svelte.ts";
import { rootEffectAsync } from "libs/ui/svelte/utils/RootEffect.svelte.ts";

let isWidgetReady = $state(false);

const widgetRect = $derived.by(() => {
  const { itemSize, margin, padding } = settingsState;
  const height = Math.round(
    (itemSize + padding * 2 + margin * 2) * systemState.currentMonitor.scaleFactor,
  );
  const rect = { ...systemState.currentMonitor.rect };

  if (settingsState.position === FancyToolbarSide.Top) {
    rect.bottom = systemState.currentMonitor.rect.top + height;
  } else if (settingsState.position === FancyToolbarSide.Bottom) {
    rect.top = systemState.currentMonitor.rect.bottom - height;
  }
  return rect;
});

class SettingsState {
  tooltipY = $derived(
    settingsState.position === FancyToolbarSide.Bottom ? settingsState.widgetRect.top : settingsState.widgetRect.bottom,
  );

  popupAlignY = $derived(
    settingsState.position === FancyToolbarSide.Bottom ? Alignment.End : Alignment.Start,
  );

  get isReady() {
    return isWidgetReady;
  }

  set isReady(v: boolean) {
    isWidgetReady = v;
  }

  get widgetRect() {
    return widgetRect;
  }

  get value() {
    return _settings.value.byWidget["@seelen/fancy-toolbar"];
  }

  get allByWidget() {
    return _settings.value.byWidget;
  }

  get itemSize(): number {
    return this.value.itemSize;
  }
  get margin(): number {
    return this.value.margin;
  }
  get padding(): number {
    return this.value.padding;
  }
  get position(): FancyToolbarSide {
    return this.value.position;
  }
  get hideMode(): HideMode {
    return this.value.hideMode;
  }
  get delayToHide(): number {
    return this.value.delayToHide;
  }
  get delayToShow(): number {
    return this.value.delayToShow;
  }
  get showOnShellFocus(): boolean {
    return this.value.showOnShellFocus;
  }
}

export const settingsState = new SettingsState();

$effect.root(() => {
  $effect(() => {
    locale.set(_settings.value.language);
    dateState.setLang(_settings.value.language);
    dateState.setFormat(_settings.value.dateFormat);
  });
});

/**
 * `ABM_NEW` is occasionally refused while the shell is still tearing down the previous
 * instance (a restart does exactly that). Without a retry the work area stays unreserved and
 * maximized windows end up underneath the toolbar, so give the stale registration time to go
 * away. The geometry is re-read on every attempt in case a monitor or setting changed meanwhile.
 */
async function registerAppBar(attempt = 0): Promise<void> {
  const rect = settingsState.widgetRect;
  const edge = settingsState.position as unknown as AppBarEdge;
  try {
    await invoke(SeelenCommand.RegisterAppBar, { rect, edge });
  } catch (error) {
    if (settingsState.hideMode !== HideMode.Never && !isTouchPrimary.value) {
      return; // autohide was enabled while we were waiting, there is nothing to reserve
    }
    if (attempt >= 4) {
      console.error("Failed to reserve the toolbar's screen space:", error);
      return;
    }
    setTimeout(() => void registerAppBar(attempt + 1), 800 * (attempt + 1));
  }
}

async function updateWidgetPosition() {
  const rect = widgetRect;
  const isTouch = isTouchPrimary.value;
  const hideMode = settingsState.hideMode;
  const isReady = settingsState.isReady;

  await Widget.self.setPosition(rect);

  if (!isReady) {
    return;
  }

  if (hideMode === HideMode.Never || isTouch) {
    await registerAppBar();
  } else {
    await invoke(SeelenCommand.UnregisterAppBar);
  }
}

Widget.self.attachPosition();
Widget.self.preReadyTasks.push(rootEffectAsync(updateWidgetPosition));

$effect.root(() => {
  $effect(() => {
    const { itemSize, margin, padding } = settingsState;
    const sheet = new RuntimeStyleSheet("@config/fancy-toolbar");
    sheet.addVariable("--config-item-size", `${itemSize}px`);
    sheet.addVariable("--config-margin", `${margin}px`);
    sheet.addVariable("--config-padding", `${padding}px`);
    sheet.addVariable("--config-height", `${itemSize + padding * 2 + margin * 2}px`);
    sheet.applyToDocument();
  });

  $effect(() => {
    if (isTouchPrimary.value) return;

    let unlisten: (() => void) | null = null;
    declareDocumentAsLayeredHitbox({
      getPhysicalRect: () => {
        const r = widgetRect;
        return { x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top };
      },
    }).then((unlistenFn) => {
      unlisten = unlistenFn;
    });

    return () => {
      unlisten?.();
    };
  });
});
