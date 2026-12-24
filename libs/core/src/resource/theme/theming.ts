import { UIColors } from "../../system_state/ui_colors.ts";
import { WallpaperAccent } from "../../system_state/wallpaper_accent.ts";
import { RuntimeStyleSheet } from "../../utils/DOM.ts";
import { Settings } from "../../state/settings/mod.ts";
import { ThemeList } from "./mod.ts";
import { registerPerformanceStyles } from "../widget/performance.ts";

/**
 * This will apply the active themes for this widget, and automatically update
 * when the themes or settings change. Also will add the systehm ui colors to the document.
 */
export async function startThemingTool(): Promise<void> {
  let settings = await Settings.getAsync();
  let themes = await ThemeList.getAsync();

  await ThemeList.onChange((newThemes) => {
    themes = newThemes;
    themes.applyToDocument(settings.activeThemes, settings.byTheme);
  });

  await Settings.onChange((newSettings) => {
    settings = newSettings;
    themes.applyToDocument(settings.activeThemes, settings.byTheme);
  });

  registerPerformanceStyles();
  startDateCssVariables();

  /**
   * The accent of the widgets: the color extracted from the current wallpaper when there is one,
   * the Windows accent otherwise.
   *
   * The wallpaper accent only lives inside Seelen: the Windows accent is never written, because
   * that broadcasts a system wide setting change and makes explorer, the dwm and every app
   * repaint. So the Windows accent is only a fallback, and it must not overwrite the wallpaper
   * accent when the user changes it in the system settings.
   */
  let osColors = await UIColors.getAsync();
  let wallpaperAccent: UIColors | null = null;

  const applyAccentColors = (): void => {
    (wallpaperAccent ?? osColors).setAsCssVariables();
  };

  await UIColors.onChange((colors) => {
    osColors = colors;
    applyAccentColors();
  });

  await WallpaperAccent.onChange((accent) => {
    wallpaperAccent = accent.inner ? new UIColors(accent.inner) : null;
    applyAccentColors();
  });

  const accent = await WallpaperAccent.getAsync();
  if (accent.inner) {
    wallpaperAccent = new UIColors(accent.inner);
  }

  applyAccentColors();

  themes.applyToDocument(settings.activeThemes, settings.byTheme);
}

function startDateCssVariables(): void {
  // Set initial values immediately
  updateDateCssVariables();
  // Update every minute (60000ms) to avoid overhead from seconds
  setInterval(updateDateCssVariables, 60000);
}

function updateDateCssVariables(): void {
  const now = new Date();
  const locale = navigator.language;

  // Time values
  const hour = now.getHours(); // 0-23
  const minute = now.getMinutes(); // 0-59

  // Date name values using Intl API
  const dayName = new Intl.DateTimeFormat(locale, { weekday: "long" }).format(now);
  const monthName = new Intl.DateTimeFormat(locale, { month: "long" }).format(now);

  // Date numeric values
  const dayOfMonth = now.getDate(); // 1-31
  const monthNumber = now.getMonth() + 1; // 1-12
  const year = now.getFullYear(); // 2025, etc.

  const styleSheet = new RuntimeStyleSheet("@runtime/date-variables");

  // Time variables
  styleSheet.addVariable("--date-hour", String(hour));
  styleSheet.addVariable("--date-minute", String(minute));

  // Date name variables (localized)
  styleSheet.addVariable("--date-day-name", dayName);
  styleSheet.addVariable("--date-month-name", monthName);

  // Date numeric variables
  styleSheet.addVariable("--date-day", String(dayOfMonth));
  styleSheet.addVariable("--date-month", String(monthNumber));
  styleSheet.addVariable("--date-year", String(year));

  styleSheet.applyToDocument();
}
