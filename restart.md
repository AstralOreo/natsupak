# Restart

## Current state (2026-11-27)
- **M6 implemented, awaiting the user's review:**
  - Theme: new default mode "Natsupak" (brand palette, light/dark follows the desktop), plus Desktop colors and forced Natsupak dark/light. The user's config was switched to `natsupak`.
  - GPU picker per instance (`natsu_core::system`, `InstanceConfig.gpu`).
  - Wrappers: missing ones are greyed out, and a launch with one is refused with a clear message.
  - Copy buttons for errors and paths.
  - The two old clippy warnings are fixed.
- **Earlier today:** M5 (`.mrpack`), the rename to Natsupak, sharper icons, GPU rendering kept on (smoother scrolling), the new branding, and the native-app feel.
- **Checks:**
  - `cargo test --workspace` 54 passed, 1 ignored; clippy clean; `npm run check` 0/0; `npm run build` OK.
  - CLI dry runs against a throwaway data folder: a missing wrapper is refused; `gpu` → `DRI_PRIME=pci-0000_00_02_0`; an absent GPU warns and uses the default; an installed wrapper with args is accepted.
- **Not verified:** the GPU picker UI (only one GPU on this machine), the theme on a light desktop, and a real game launch since these changes.

- **Global Minecraft settings (done, awaiting review):**
  - Settings → Minecraft holds launch defaults (Java/JVM args, memory, wrappers/GPU/env, window) that instances follow live, with per-group Override switches on each instance.
  - Game options: an `options.txt` template for new instances, with common options editable and "copy from an instance".
  - Checks: 59 tests; CLI dry runs confirmed following globals, a memory override, inferred overrides for an old file, and the template being copied into a new instance.
- **CurseForge key** saved to the user's config only (mode 600); not in the repo.

## Next action
Get the user's review of M6 and the global Minecraft settings in `npm run tauri dev`, fix what comes up, then CurseForge support (backlog P1) or M7 packaging, whichever the user prefers.
