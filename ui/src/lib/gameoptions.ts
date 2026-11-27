// The well-known options.txt entries the launcher edits in its template.
// UI values are strings; "" means "not in the template" (Minecraft's own
// default). Everything else in the template (keybinds etc.) is kept as is.

export interface OptionDef {
  key: string;
  label: string;
  kind: "number" | "bool" | "select" | "text";
  /** UI unit and conversion (FOV in degrees, volumes in percent). */
  unit?: string;
  toUi?: (v: string) => string;
  fromUi?: (v: string) => string;
  min?: number;
  max?: number;
  choices?: [string, string][];
  placeholder?: string;
}

const num = (v: string) => Number.parseFloat(v);

export const OPTIONS: OptionDef[] = [
  { key: "lang", label: "Language", kind: "text", placeholder: "e.g. en_us, es_es, ja_jp" },
  {
    key: "fov",
    label: "Field of view",
    kind: "number",
    unit: "°",
    min: 30,
    max: 110,
    // Stored as -1…1 around 70°.
    toUi: (v) => String(Math.round(num(v) * 40 + 70)),
    fromUi: (v) => String((num(v) - 70) / 40),
  },
  { key: "renderDistance", label: "Render distance", kind: "number", unit: "chunks", min: 2, max: 32 },
  { key: "simulationDistance", label: "Simulation distance", kind: "number", unit: "chunks", min: 5, max: 32 },
  {
    key: "guiScale",
    label: "GUI scale",
    kind: "select",
    choices: [
      ["0", "Auto"],
      ["1", "1"],
      ["2", "2"],
      ["3", "3"],
      ["4", "4"],
    ],
  },
  { key: "maxFps", label: "Max framerate", kind: "number", unit: "fps (260 = unlimited)", min: 10, max: 260 },
  { key: "enableVsync", label: "VSync", kind: "bool" },
  { key: "fullscreen", label: "Fullscreen", kind: "bool" },
  { key: "autoJump", label: "Auto-jump", kind: "bool" },
  {
    key: "soundCategory_master",
    label: "Master volume",
    kind: "number",
    unit: "%",
    min: 0,
    max: 100,
    toUi: (v) => String(Math.round(num(v) * 100)),
    fromUi: (v) => String(num(v) / 100),
  },
  {
    key: "soundCategory_music",
    label: "Music volume",
    kind: "number",
    unit: "%",
    min: 0,
    max: 100,
    toUi: (v) => String(Math.round(num(v) * 100)),
    fromUi: (v) => String(num(v) / 100),
  },
];

/** Template values → editable strings for the curated options. */
export function toUi(values: Record<string, string>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const d of OPTIONS) {
    const v = values[d.key];
    out[d.key] = v === undefined ? "" : d.toUi && Number.isFinite(num(v)) ? d.toUi(v) : v;
  }
  return out;
}

/** What to send to the template: changed options, `null` to remove. */
export function changes(ui: Record<string, string>, before: Record<string, string>): Record<string, string | null> {
  const out: Record<string, string | null> = {};
  for (const d of OPTIONS) {
    const v = (ui[d.key] ?? "").toString().trim();
    if (v === (before[d.key] ?? "")) continue;
    out[d.key] = v === "" ? null : d.fromUi ? d.fromUi(v) : v;
  }
  return out;
}

/** Template entries not edited here (keybinds, video settings, …). */
export function otherCount(values: Record<string, string>): number {
  const known = new Set(OPTIONS.map((d) => d.key));
  return Object.keys(values).filter((k) => !known.has(k) && k !== "version").length;
}
