export type Theme = { accent: string; base: string; scale: number; motion: boolean };

export const ACCENTS: [string, string][] = [
  ["#7765ff", "Violet"], ["#3d7dff", "Blue"], ["#13a9c9", "Cyan"], ["#1fae63", "Green"],
  ["#e0860b", "Amber"], ["#e8457f", "Rose"], ["#e5484d", "Red"],
];

export const PRESETS: [name: string, base: string, accent: string][] = [
  ["Midnight", "#101014", "#7765ff"], ["OLED", "#000000", "#7765ff"], ["Slate", "#0e131a", "#3d7dff"],
  ["Ocean", "#08151a", "#13a9c9"], ["Forest", "#0c140f", "#1fae63"], ["Ember", "#17110c", "#e0860b"],
  ["Blossom", "#170d13", "#e8457f"], ["Crimson", "#150b0c", "#e5484d"], ["Paper", "#eeedf2", "#5b4be0"],
];

const DEFAULT: Theme = { accent: PRESETS[0][2], base: PRESETS[0][1], scale: 1, motion: true };

export function loadTheme(): Theme {
  try {
    const t = JSON.parse(localStorage.getItem("theme") ?? "{}");
    if (t.bg === "black" && !t.base) t.base = "#000000";
    return { accent: t.accent ?? DEFAULT.accent, base: t.base ?? DEFAULT.base, scale: t.scale ?? 1, motion: t.motion !== false && t.motion !== "reduce" };
  } catch {
    return DEFAULT;
  }
}

export const isLight = (hex: string) => {
  const n = parseInt(hex.slice(1), 16);
  return 0.2126 * (n >> 16) + 0.7152 * ((n >> 8) & 255) + 0.0722 * (n & 255) > 140;
};

export function applyTheme(t: Theme) {
  const root = document.documentElement;
  root.style.setProperty("--acc", t.accent);
  root.style.setProperty("--base", t.base);
  root.style.zoom = String(t.scale);
  root.dataset.light = String(isLight(t.base));
  root.dataset.motion = t.motion ? "on" : "off";
  localStorage.setItem("theme", JSON.stringify(t));
}
