import { invoke } from "@tauri-apps/api/core";

export type Xh = {
  on: boolean; color: string; opacity: number; smooth: boolean;
  lines: boolean; length: number; thickness: number; gap: number; rotation: number;
  top: boolean; bottom: boolean; left: boolean; right: boolean;
  dot: boolean; dotSize: number; dotSquare: boolean;
  circle: boolean; radius: number; circleThickness: number;
  outline: boolean; outlineWidth: number; outlineColor: string; outlineOpacity: number;
  pos: "center" | "custom"; offX: number; offY: number; x: number; y: number;
};

export type State = {
  active: boolean; ok: boolean; status: string; vals: number[]; selected: number; modified: boolean;
  curve: number[][]; presets: { cat: string; name: string }[];
  xh: Xh; xhPreview: string; xhSaved: { name: string; cfg: Xh }[];
  gammaUnlocked: boolean; hotkeyFails: string[];
  flags: { id: string; name: string; desc: string; on: boolean }[];
  smooth: { capable: boolean; on: boolean; note: string; error: boolean; exe: string };
  latency: { capable: boolean; on: boolean }; vibrance: boolean;
  autostart: boolean; startHidden: boolean;
  screen: { w: number; h: number };
};

export type Msg = { cmd: string; [k: string]: unknown };

let listener: (s: State) => void = () => {};
export const onState = (f: (s: State) => void) => (listener = f);

// One request in flight per control; while it runs, only the latest value is kept.
const busy = new Set<string>();
const pending = new Map<string, Msg>();

export async function send(msg: Msg) {
  const key = `${msg.cmd}:${msg.i ?? msg.k ?? ""}`;
  if (busy.has(key)) { pending.set(key, msg); return; }
  busy.add(key);
  try {
    listener(await invoke<State>("api", { msg }));
  } finally {
    busy.delete(key);
    const next = pending.get(key);
    if (next) { pending.delete(key); send(next); }
  }
}

export const thumbs = (items: Partial<Xh>[]) => invoke<string[]>("thumbs", { items });
export const exportPresets = (cat: string) => invoke<string>("export_presets", { cat });
export const importPresets = (code: string) => invoke<number>("import_presets", { code });
export const exportCrosshair = (index: number | null) => invoke<string>("export_crosshair", { index });
export const exportBackup = (ui: unknown, stamp: string) => invoke<string>("export_backup", { ui, stamp });
export const restoreBackup = (text: string) => invoke<Record<string, string> | null>("restore_backup", { text });
export const importCrosshair = (code: string, name: string) => invoke<void>("import_crosshair", { code, name });

/** Copies text; false if the clipboard was blocked. */
export async function copy(text: string) {
  try { await navigator.clipboard.writeText(text); return true; } catch { return false; }
}
