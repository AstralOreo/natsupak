// Picks the UI palette. "natsupak" (the default) is the brand palette from
// app.css in light or dark, following the desktop's preference; "dark" and
// "light" force one. "system" applies the desktop's GTK colors (from the
// backend's theme watcher) to the CSS variables, live, with the brand
// palette as the fallback for anything the theme does not define.

import { listen } from "@tauri-apps/api/event";
import { api, message } from "./api";
import type { SystemTheme, ThemeMode } from "./types";

/** Every variable this module may set, so switching modes can clear them. */
const VARS = [
  "--rail",
  "--bg",
  "--surface",
  "--surface-2",
  "--surface-3",
  "--border",
  "--text",
  "--text-dim",
  "--text-faint",
  "--accent",
  "--accent-hover",
  "--accent-ink",
  "--accent-soft",
  "--danger",
  "--danger-soft",
  "--ok",
  "--ok-soft",
  "--horizon",
];

const mix = (a: string, b: string, pct: number) => `color-mix(in srgb, ${a} ${pct}%, ${b})`;
const soft = (c: string, pct: number) => `color-mix(in srgb, ${c} ${pct}%, transparent)`;

/**
 * Derives the launcher's layers from a few GTK colors: the rail sits below
 * the window background, cards and controls step up toward the text color.
 */
export function themeVars(t: SystemTheme): Record<string, string> {
  const dark = t.scheme !== "light";
  const v: Record<string, string> = {};

  if (t.bg && t.fg) {
    const { bg, fg } = t;
    // Same layering as NextForge's GTK mode: the window color for the page,
    // the card color for the side rail and cards, steps toward the text
    // color for hovers and active items.
    const surface = t.card && t.card !== bg ? t.card : dark ? mix(fg, bg, 6) : mix("#fff", bg, 70);
    Object.assign(v, {
      "--bg": bg,
      "--rail": dark ? surface : mix(fg, bg, 6),
      "--surface": surface,
      "--surface-2": mix(fg, surface, 8),
      "--surface-3": mix(fg, surface, 14),
      "--border": mix(fg, bg, dark ? 16 : 13),
      "--text": fg,
      "--text-dim": mix(fg, bg, 80),
      "--text-faint": mix(fg, bg, 60),
    });
  }
  if (t.accent) {
    const hover = mix(dark ? "#fff" : "#000", t.accent, 12);
    Object.assign(v, {
      "--accent": t.accent,
      "--accent-hover": hover,
      "--accent-soft": soft(t.accent, 15),
      "--horizon": `linear-gradient(90deg, ${t.accent}, ${hover})`,
    });
    if (t.accent_fg) v["--accent-ink"] = t.accent_fg;
  }
  if (t.danger) Object.assign(v, { "--danger": t.danger, "--danger-soft": soft(t.danger, 14) });
  if (t.success) Object.assign(v, { "--ok": t.success, "--ok-soft": soft(t.success, 15) });
  return v;
}

const media = window.matchMedia("(prefers-color-scheme: light)");

class ThemeStore {
  mode = $state<ThemeMode>("natsupak");
  system = $state<SystemTheme | null>(null);
  /** Window opacity in percent (levels of 10, 40–100), kept in localStorage. */
  opacity = $state(Math.min(100, Math.max(40, Number(localStorage.getItem("ui.opacity")) || 100)));

  /** Sets the scheme right away (no flash), then loads and follows the theme. */
  async init() {
    this.apply();
    media.addEventListener("change", () => this.apply());
    await listen<SystemTheme>("theme:changed", ({ payload }) => {
      this.system = payload;
      this.apply();
    });
    try {
      const t = await api.getTheme();
      this.mode = t.mode;
      this.system ??= t.system;
    } catch (e) {
      console.error("theme:", message(e));
    }
    this.apply();
  }

  async setMode(mode: ThemeMode) {
    this.mode = mode;
    this.apply();
    await api.setThemeMode(mode);
  }

  setOpacity(percent: number) {
    this.opacity = Math.min(100, Math.max(40, Math.round(percent / 10) * 10));
    localStorage.setItem("ui.opacity", String(this.opacity));
    this.apply();
  }

  /** True when the GTK theme provides at least the base colors. */
  get followsGtk(): boolean {
    return this.mode === "system" && !!this.system?.bg && !!this.system?.fg;
  }

  apply() {
    const root = document.documentElement;
    root.style.setProperty("--alpha", `${this.opacity}%`);
    for (const k of VARS) root.style.removeProperty(k);
    if (this.mode === "dark" || this.mode === "light") {
      root.dataset.scheme = this.mode;
      return;
    }
    const t = this.system;
    root.dataset.scheme = t?.scheme ?? (media.matches ? "light" : "dark");
    if (this.mode === "system" && t) for (const [k, val] of Object.entries(themeVars(t))) root.style.setProperty(k, val);
  }
}

export const theme = new ThemeStore();
