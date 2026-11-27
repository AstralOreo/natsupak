// The options.txt entries the launcher edits in its template (Settings →
// Minecraft → In-game defaults). UI values are strings; "" means "not set"
// (Minecraft's own default). Everything else in the template is kept as is.

export type Group = "Video" | "Controls" | "Sound" | "Key bindings";

export interface OptionDef {
  key: string;
  label: string;
  group: Group;
  kind: "slider" | "bool" | "key";
  /** The UI value Minecraft starts with. */
  def: string;
  min?: number;
  max?: number;
  /** UI → text on the slider (e.g. GUI scale 0 = "Auto"). */
  format?: (v: number) => string;
  /** Shown as a warning when the slider is above this. */
  warnAbove?: number;
  warn?: string;
  /** Stored value ↔ UI value (volumes are stored 0–1, shown as 0–100). */
  toUi?: (v: string) => string;
  fromUi?: (v: string) => string;
}

const num = (v: string) => Number.parseFloat(v);
const scaled = (k: number) => ({
  toUi: (v: string) => String(Math.round(num(v) * k)),
  fromUi: (v: string) => String(Math.round((num(v) / k) * 1000) / 1000),
});

const volume = (key: string, label: string, def = "100"): OptionDef => ({
  key,
  label,
  group: "Sound",
  kind: "slider",
  def,
  min: 0,
  max: 100,
  ...scaled(100),
});

const bind = (id: string, label: string, def: string): OptionDef => ({
  key: `key_key.${id}`,
  label,
  group: "Key bindings",
  kind: "key",
  def,
});

export const OPTIONS: OptionDef[] = [
  { key: "fullscreen", label: "Full-screen", group: "Video", kind: "bool", def: "false" },
  { key: "enableVsync", label: "VSync", group: "Video", kind: "bool", def: "true" },
  { key: "bobView", label: "View bobbing", group: "Video", kind: "bool", def: "true" },
  {
    key: "guiScale",
    label: "GUI scale",
    group: "Video",
    kind: "slider",
    def: "0",
    min: 0,
    max: 6,
    format: (v) => (v === 0 ? "Auto" : String(v)),
  },
  { key: "gamma", label: "Brightness", group: "Video", kind: "slider", def: "50", min: 0, max: 100, ...scaled(100) },
  {
    key: "renderDistance",
    label: "Render distance",
    group: "Video",
    kind: "slider",
    def: "12",
    min: 2,
    max: 32,
    warnAbove: 20,
    warn: "A high render distance can make the game slow.",
  },
  { key: "simulationDistance", label: "Simulation distance", group: "Video", kind: "slider", def: "12", min: 5, max: 32 },
  {
    key: "maxFps",
    label: "Max framerate",
    group: "Video",
    kind: "slider",
    def: "120",
    min: 10,
    max: 260,
    format: (v) => (v >= 260 ? "Unlimited" : String(v)),
  },
  {
    // Stored as -1…1 around 70°.
    key: "fov",
    label: "FOV",
    group: "Video",
    kind: "slider",
    def: "70",
    min: 30,
    max: 110,
    toUi: (v) => String(Math.round(num(v) * 40 + 70)),
    fromUi: (v) => String((num(v) - 70) / 40),
  },

  { key: "autoJump", label: "Auto-jump", group: "Controls", kind: "bool", def: "false" },
  { key: "invertYMouse", label: "Invert mouse", group: "Controls", kind: "bool", def: "false" },
  // 0.5 is "100%" in the game's own slider, which goes up to 200%.
  { key: "mouseSensitivity", label: "Mouse sensitivity", group: "Controls", kind: "slider", def: "100", min: 0, max: 200, ...scaled(200) },

  volume("soundCategory_master", "Master volume"),
  volume("soundCategory_music", "Music"),
  volume("soundCategory_record", "Jukebox/Note blocks"),
  volume("soundCategory_weather", "Weather"),
  volume("soundCategory_block", "Blocks"),
  volume("soundCategory_hostile", "Hostile creatures"),
  volume("soundCategory_neutral", "Friendly creatures"),
  volume("soundCategory_player", "Players"),
  volume("soundCategory_ambient", "Ambient/Environment"),
  volume("soundCategory_voice", "Voice/Speech"),

  bind("forward", "Walk forwards", "key.keyboard.w"),
  bind("left", "Strafe left", "key.keyboard.a"),
  bind("back", "Walk backwards", "key.keyboard.s"),
  bind("right", "Strafe right", "key.keyboard.d"),
  bind("jump", "Jump", "key.keyboard.space"),
  bind("sneak", "Sneak (Crouch)", "key.keyboard.left.shift"),
  bind("sprint", "Sprint", "key.keyboard.left.control"),
  bind("inventory", "Open/Close inventory", "key.keyboard.e"),
  bind("drop", "Drop selected item", "key.keyboard.q"),
  bind("swapOffhand", "Swap item with offhand", "key.keyboard.f"),
];

export const GROUPS: Group[] = ["Video", "Controls", "Sound", "Key bindings"];

/** Template values → editable strings for the options listed above. */
export function toUi(values: Record<string, string>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const d of OPTIONS) {
    const v = values[d.key];
    out[d.key] = v === undefined ? "" : d.toUi && Number.isFinite(num(v)) ? d.toUi(v) : v;
  }
  return out;
}

/** The form as Minecraft's own defaults. */
export function defaults(): Record<string, string> {
  return Object.fromEntries(OPTIONS.map((d) => [d.key, d.def]));
}

/** Fills in what is not set yet with Minecraft's defaults (turning customizing on). */
export function withDefaults(ui: Record<string, string>): Record<string, string> {
  return Object.fromEntries(OPTIONS.map((d) => [d.key, ui[d.key] || d.def]));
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

/** Template entries not edited here (other keybinds, shaders, …). */
export function otherCount(values: Record<string, string>): number {
  const known = new Set(OPTIONS.map((d) => d.key));
  return Object.keys(values).filter((k) => !known.has(k) && k !== "version").length;
}

// Key names ---------------------------------------------------------------

const NAMED: Record<string, string> = {
  Space: "space",
  Enter: "enter",
  Tab: "tab",
  Backspace: "backspace",
  Escape: "escape",
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
  ShiftLeft: "left.shift",
  ShiftRight: "right.shift",
  ControlLeft: "left.control",
  ControlRight: "right.control",
  AltLeft: "left.alt",
  AltRight: "right.alt",
  MetaLeft: "left.win",
  MetaRight: "right.win",
  CapsLock: "caps.lock",
  Insert: "insert",
  Delete: "delete",
  Home: "home",
  End: "end",
  PageUp: "page.up",
  PageDown: "page.down",
  Backquote: "grave.accent",
  Minus: "minus",
  Equal: "equal",
  BracketLeft: "left.bracket",
  BracketRight: "right.bracket",
  Backslash: "backslash",
  Semicolon: "semicolon",
  Quote: "apostrophe",
  Comma: "comma",
  Period: "period",
  Slash: "slash",
};

/** A keydown → Minecraft's key name, or null for keys it has no name for. */
export function keyFromEvent(e: KeyboardEvent): string | null {
  const c = e.code;
  let n = NAMED[c];
  if (!n && /^Key[A-Z]$/.test(c)) n = c.slice(3).toLowerCase();
  if (!n && /^Digit[0-9]$/.test(c)) n = c.slice(5);
  if (!n && /^F([1-9]|1[0-9]|2[0-5])$/.test(c)) n = c.toLowerCase();
  if (!n && /^Numpad[0-9]$/.test(c)) n = `keypad.${c.slice(6)}`;
  return n ? `key.keyboard.${n}` : null;
}

export function mouseKey(button: number): string {
  return ["key.mouse.left", "key.mouse.middle", "key.mouse.right"][button] ?? `key.mouse.${button + 1}`;
}

/** `key.keyboard.left.shift` → "Shift Left", `key.mouse.left` → "Left Button". */
export function keyLabel(name: string): string {
  const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
  const mouse = name.match(/^key\.mouse\.(.+)$/);
  if (mouse) return /^\d+$/.test(mouse[1]) ? `Button ${mouse[1]}` : `${cap(mouse[1])} Button`;
  const rest = name.replace(/^key\.keyboard\./, "");
  const side = rest.match(/^(left|right)\.(.+)$/);
  if (side && !["bracket"].includes(side[2])) return `${cap(side[2])} ${cap(side[1])}`;
  if (rest.length === 1) return rest.toUpperCase();
  return rest.split(".").map(cap).join(" ");
}
