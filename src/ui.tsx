import { ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";

const PATHS: Record<string, string> = {
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>',
  eye: '<path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12Z"/><circle cx="12" cy="12" r="3"/>',
  temp: '<path d="M14 14.8V5a2 2 0 0 0-4 0v9.8a4 4 0 1 0 4 0Z"/>',
  rgb: '<circle cx="9" cy="9" r="5"/><circle cx="15" cy="9" r="5"/><circle cx="12" cy="15" r="5"/>',
  target: '<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3"/><path d="M12 1v4M12 19v4M1 12h4M19 12h4"/>',
  grid: '<rect x="3" y="3" width="7" height="7" rx="2"/><rect x="14" y="3" width="7" height="7" rx="2"/><rect x="3" y="14" width="7" height="7" rx="2"/><rect x="14" y="14" width="7" height="7" rx="2"/>',
  bookmark: '<path d="M6 3h12v18l-6-4-6 4Z"/>',
  pen: '<path d="M4 20h4L19 9l-4-4L4 16v4Z"/><path d="m13.5 6.5 4 4"/>',
  move: '<path d="M12 3v18M3 12h18M12 3l-3 3M12 3l3 3M12 21l-3-3M12 21l3-3M3 12l3-3M3 12l3 3M21 12l-3-3M21 12l-3 3"/>',
  cube: '<path d="m12 2 9 5v10l-9 5-9-5V7Z"/><path d="m3 7 9 5 9-5M12 12v10"/>',
  flag: '<path d="M5 21V4M5 4h11l-2 4 2 4H5"/>',
  bolt: '<path d="M13 2 4 14h7l-1 8 9-12h-7Z"/>',
  key: '<rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M7 14h10"/>',
  cog: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1Z"/>',
  download: '<path d="M12 3v12M7 10l5 5 5-5M5 21h14"/>',
  share: '<path d="M12 15V3M7 8l5-5 5 5M5 14v5a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-5"/>',
  sidebar: '<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M9 4v16"/>',
  panel: '<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M15 4v16"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>',
  arrow: '<path d="M5 12h14M13 6l6 6-6 6"/>',
  chev: '<path d="m9 6 6 6-6 6"/>',
  reset: '<path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5"/>',
  power: '<path d="M12 3v8"/><path d="M6.3 6.8a8 8 0 1 0 11.4 0"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  x: '<path d="M6 6l12 12M18 6 6 18"/>',
  trash: '<path d="M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13"/>',
  check: '<path d="m5 12 5 5L20 7"/>',
  line: '<path d="M4 12h6M14 12h6M12 4v6M12 14v6"/>',
  dot: '<circle cx="12" cy="12" r="3"/>',
  ring: '<circle cx="12" cy="12" r="8"/>',
  square: '<rect x="4" y="4" width="16" height="16" rx="3"/>',
};

export function Icon({ name, size = 18, stroke = 2 }: { name: string; size?: number; stroke?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={stroke}
      strokeLinecap="round" strokeLinejoin="round" dangerouslySetInnerHTML={{ __html: PATHS[name] ?? "" }} />
  );
}

export function RavenMark({ size = 34 }: { size?: number }) {
  return (
    <svg width={size} height={size * 0.75} viewBox="0 0 40 30">
      <defs>
        <linearGradient id="rv" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#b3a8ff" />
          <stop offset="1" stopColor="#6450ff" />
        </linearGradient>
      </defs>
      <path d="M3 27c1-9 5-16 11-20 4-3 9-4 13-2l11 4-9 3c-1 6-5 11-11 13l-4 4-2-3-5 4-1-4Z" fill="url(#rv)" />
      <circle cx="22" cy="10" r="2.4" fill="#101014" />
    </svg>
  );
}

export function Toggle({ on, onChange, disabled }: { on: boolean; onChange: (v: boolean) => void; disabled?: boolean }) {
  return (
    <button className={`toggle${on ? " on" : ""}`} disabled={disabled} onClick={() => onChange(!on)} role="switch" aria-checked={on}>
      <i />
    </button>
  );
}

type SliderProps = {
  value: number; min: number; max: number; step: number; onChange: (v: number) => void;
  zero?: number; color?: string; format?: (v: number) => string; onReset?: () => void;
};

/** Fill grows from `zero` (the slider's neutral point), so bipolar sliders fill left or right. */
export function Slider({ value, min, max, step, onChange, zero = min, color, format = String, onReset }: SliderProps) {
  const [local, setLocal] = useState<number | null>(null);
  const v = local ?? value;
  const pct = (x: number) => ((x - min) / (max - min)) * 100;
  const [a, b] = [Math.min(pct(v), pct(zero)), Math.max(pct(v), pct(zero))];
  return (
    <div className="slider">
      <span className={`num${v !== zero ? " changed" : ""}`}>{format(v)}</span>
      <input type="range" min={min} max={max} step={step} value={v}
        style={{ "--a": `${a}%`, "--b": `${b}%`, "--c": color } as React.CSSProperties}
        onPointerDown={() => setLocal(value)}
        onPointerUp={() => setLocal(null)}
        onDoubleClick={onReset}
        onChange={e => { const x = +e.target.value; setLocal(l => (l === null ? null : x)); onChange(x); }} />
    </div>
  );
}

/** Segmented control with a pill that slides to the active option. */
export function Tabs<T extends string | boolean>({ value, options, onChange, className = "seg" }: {
  value: T; options: [T, string, string?][]; onChange: (v: T) => void; className?: string;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [ind, setInd] = useState<{ x: number; w: number } | null>(null);
  useLayoutEffect(() => {
    const box = ref.current;
    if (!box) return;
    const measure = () => {
      const on = box.querySelector<HTMLElement>(":scope > button.on");
      setInd(on ? { x: on.offsetLeft, w: on.offsetWidth } : null);
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(box);
    return () => ro.disconnect();
  }, [value, options.length]);
  return (
    <div ref={ref} className={`${className} slide`}>
      {ind && <span className="ind" style={{ transform: `translateX(${ind.x}px)`, width: ind.w }} />}
      {options.map(([v, label, icon]) => (
        <button key={String(v)} className={v === value ? "on" : ""} onClick={() => onChange(v)}>
          {icon && <Icon name={icon} size={16} />}{label}
        </button>
      ))}
    </div>
  );
}

export const Seg = Tabs;

/** Shows an image at exact screen pixels (1 image pixel = 1 device pixel) times `zoom`. */
export function PixelImg({ src, zoom = 1 }: { src?: string; zoom?: number }) {
  const [nat, setNat] = useState(0);
  if (!src) return null;
  return <img className="pix" src={src} alt="" draggable={false} onLoad={e => setNat(e.currentTarget.naturalWidth)}
    style={nat ? { width: (nat * zoom) / devicePixelRatio } : { visibility: "hidden" }} />;
}

const SWATCHES = ["#39ff88", "#a3d14a", "#2fe6e6", "#ffffff", "#ff3b3b", "#ffd23f", "#ff3bd2", "#7765ff"];

export function ColorPick({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  return (
    <div className="colorpick">
      {SWATCHES.map(c => (
        <button key={c} className={c.toLowerCase() === value.toLowerCase() ? "on" : ""} style={{ background: c }} onClick={() => onChange(c)} />
      ))}
      <label className="custom" style={{ background: value }}>
        <input type="color" value={value} onChange={e => onChange(e.target.value)} />
      </label>
      <span className="hex">{value}</span>
    </div>
  );
}

export function Row({ id, label, sub, children, dim, wide }: { id?: string; label: ReactNode; sub?: ReactNode; children?: ReactNode; dim?: boolean; wide?: boolean }) {
  return (
    <div className={`row${dim ? " dim" : ""}${wide ? " wide" : ""}`} id={id}>
      <div className="lbl">
        <span>{label}</span>
        {sub && <small>{sub}</small>}
      </div>
      {children && <div className="ctl">{children}</div>}
    </div>
  );
}

export function Panel({ title, icon, actions, children }: { title: string; icon?: string; actions?: ReactNode; children: ReactNode }) {
  return (
    <section className="panel">
      <header>
        {icon && <span className="pic"><Icon name={icon} size={16} /></span>}
        <h3>{title}</h3>
        <span className="sp" />
        {actions}
      </header>
      <div className="rows">{children}</div>
    </section>
  );
}

/** Scrolls to and briefly highlights an element, used by search results. */
export function useFlash(target: string | null, deps: unknown[]) {
  const last = useRef<string | null>(null);
  useEffect(() => {
    if (!target || target === last.current) return;
    last.current = target;
    const el = document.getElementById(target);
    if (!el) return;
    el.scrollIntoView({ block: "center", behavior: "smooth" });
    el.classList.remove("flash");
    void el.offsetWidth;
    el.classList.add("flash");
  }, [target, ...deps]);
}

export function Tooltip() {
  const [tip, setTip] = useState<{ text: string; x: number; y: number; up: boolean } | null>(null);
  useEffect(() => {
    const over = (e: MouseEvent) => {
      const el = (e.target as Element).closest?.("[title], [data-tip]");
      if (!el) return setTip(null);
      const title = el.getAttribute("title");
      if (title) { el.setAttribute("data-tip", title); el.removeAttribute("title"); }
      const text = el.getAttribute("data-tip");
      if (!text) return setTip(null);
      const z = parseFloat(document.documentElement.style.zoom || "1");
      const r = el.getBoundingClientRect();
      const up = r.bottom / z > innerHeight / z - 48;
      const x = Math.min(Math.max((r.left + r.width / 2) / z, 90), innerWidth / z - 90);
      setTip({ text, x, y: up ? r.top / z - 8 : r.bottom / z + 8, up });
    };
    const hide = () => setTip(null);
    document.addEventListener("mouseover", over);
    document.addEventListener("mousedown", hide);
    document.addEventListener("scroll", hide, true);
    return () => { document.removeEventListener("mouseover", over); document.removeEventListener("mousedown", hide); document.removeEventListener("scroll", hide, true); };
  }, []);
  return tip && <div key={tip.text + tip.x + tip.y} className={`tip${tip.up ? " up" : ""}`} style={{ left: tip.x, top: tip.y }}>{tip.text}</div>;
}
