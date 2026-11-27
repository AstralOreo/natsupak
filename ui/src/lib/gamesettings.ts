// Editable form of the launch settings shared by Settings → Minecraft (the
// global defaults) and each instance's settings (per-group overrides).

import type { GameDefaults, JavaSettings, Overrides, Resolution } from "./types";

export type Group = keyof Overrides;

export interface GameForm {
  java: JavaSettings;
  /** Extra JVM arguments, one per line. */
  jvmArgs: string;
  wrapper: string | null;
  gpu: string | null;
  /** NAME=value lines. */
  env: string;
  customRes: boolean;
  resolution: Resolution;
}

type Settings = Pick<GameDefaults, "java" | "wrapper" | "gpu" | "env" | "resolution">;

export function toForm(s: Settings): GameForm {
  return {
    java: { ...s.java, extra_args: [...s.java.extra_args] },
    jvmArgs: s.java.extra_args.join("\n"),
    wrapper: s.wrapper ?? null,
    gpu: s.gpu ?? null,
    env: Object.entries(s.env)
      .map(([k, v]) => `${k}=${v}`)
      .join("\n"),
    customRes: !!s.resolution,
    resolution: s.resolution ? { ...s.resolution } : { width: 1280, height: 720 },
  };
}

export function parseEnv(text: string): Record<string, string> {
  const env: Record<string, string> = {};
  for (const [n, raw] of text.split("\n").entries()) {
    const line = raw.trim();
    if (!line) continue;
    const eq = line.indexOf("=");
    if (eq <= 0) throw new Error(`Environment line ${n + 1} needs the form NAME=value`);
    env[line.slice(0, eq).trim()] = line.slice(eq + 1);
  }
  return env;
}

/** Back to settings; throws on malformed environment lines. */
export function fromForm(f: GameForm): Required<Settings> {
  return {
    java: {
      path: f.java.path?.trim() || null,
      min_memory_mb: f.java.min_memory_mb || null,
      max_memory_mb: f.java.max_memory_mb,
      extra_args: f.jvmArgs
        .split("\n")
        .map((s) => s.trim())
        .filter(Boolean),
    },
    wrapper: f.wrapper?.trim() || null,
    gpu: f.gpu || null,
    env: parseEnv(f.env),
    resolution: f.customRes ? { ...f.resolution } : null,
  };
}

/** Copies one group's values (used when an instance starts overriding it). */
export function copyGroup(from: GameForm, to: GameForm, g: Group) {
  if (g === "java") {
    to.java.path = from.java.path;
    to.jvmArgs = from.jvmArgs;
  } else if (g === "memory") {
    to.java.min_memory_mb = from.java.min_memory_mb;
    to.java.max_memory_mb = from.java.max_memory_mb;
  } else if (g === "launch") {
    to.wrapper = from.wrapper;
    to.gpu = from.gpu;
    to.env = from.env;
  } else {
    to.customRes = from.customRes;
    to.resolution = { ...from.resolution };
  }
}
