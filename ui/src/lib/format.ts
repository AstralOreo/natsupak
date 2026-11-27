import type { Loader, LoaderKind } from "./types";

const numberFmt = new Intl.NumberFormat();

export function count(n: number): string {
  return numberFmt.format(n);
}

export function bytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(v < 10 ? 1 : 0)} ${units[i]}`;
}

export function playtime(secs: number): string {
  if (secs < 60) return secs === 0 ? "Not played yet" : "Under a minute played";
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  if (h === 0) return `${m} min played`;
  return `${h} h ${m.toString().padStart(2, "0")} min played`;
}

const rtf = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });

/** Relative time for a Unix timestamp in seconds. */
export function ago(unixSecs: number | null): string {
  if (!unixSecs) return "Never";
  const diff = unixSecs - Date.now() / 1000;
  const abs = Math.abs(diff);
  if (abs < 60) return "Just now";
  if (abs < 3600) return rtf.format(Math.round(diff / 60), "minute");
  if (abs < 86400) return rtf.format(Math.round(diff / 3600), "hour");
  if (abs < 86400 * 30) return rtf.format(Math.round(diff / 86400), "day");
  return new Date(unixSecs * 1000).toLocaleDateString();
}

export function clock(ms: number | null): string {
  if (ms == null) return "";
  return new Date(ms).toLocaleTimeString(undefined, { hour12: false });
}

export function duration(secs: number): string {
  if (!isFinite(secs) || secs < 0) return "";
  if (secs < 60) return `${Math.ceil(secs)} s`;
  const m = Math.floor(secs / 60);
  return `${m} min ${Math.round(secs % 60)} s`;
}

export const stageLabel: Record<string, string> = {
  version: "Checking version",
  loader: "Installing mod loader",
  content: "Downloading content",
  modpack: "Downloading modpack",
  libraries: "Libraries",
  assets: "Assets",
  java: "Java runtime",
};

/** Stable hue for placeholder icons. */
export function hue(seed: string): number {
  let h = 0;
  for (const c of seed) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return h % 360;
}

export const loaderNames: Record<LoaderKind, string> = {
  fabric: "Fabric",
  quilt: "Quilt",
  forge: "Forge",
  neoforge: "NeoForge",
};

/** The loader's own version without Minecraft affixes (mirrors Loader::short_version). */
export function loaderShortVersion(loader: Loader, minecraft: string): string {
  let v = loader.version;
  if (v.startsWith(`${minecraft}-`)) v = v.slice(minecraft.length + 1);
  if (v.endsWith(`-${minecraft}`)) v = v.slice(0, -(minecraft.length + 1));
  return v;
}

/** "Fabric 0.16.9", "Forge 47.3.0" or "Vanilla". */
export function loaderLabel(c: { loader: Loader | null; minecraft_version: string }, withVersion = true): string {
  if (!c.loader) return "Vanilla";
  const name = loaderNames[c.loader.kind];
  return withVersion ? `${name} ${loaderShortVersion(c.loader, c.minecraft_version)}` : name;
}

const compactFmt = new Intl.NumberFormat(undefined, { notation: "compact", maximumFractionDigits: 1 });

/** 1234567 → "1.2M". */
export function compact(n: number): string {
  return compactFmt.format(n);
}

/** Relative time for an ISO date string. */
export function agoIso(iso: string | null | undefined): string {
  if (!iso) return "";
  const t = Date.parse(iso);
  return Number.isNaN(t) ? "" : ago(Math.floor(t / 1000));
}
