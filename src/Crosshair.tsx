import { useEffect, useState } from "react";
import { copy, exportCrosshair, importCrosshair, send, State, thumbs, Xh } from "./api";
import { ColorPick, Icon, Panel, PixelImg, Row, Seg, Slider, Tabs, Toggle } from "./ui";

const SHAPE: Partial<Xh> = {
  lines: true, length: 6, thickness: 2, gap: 3, rotation: 0, top: true, bottom: true, left: true, right: true, dot: false, dotSize: 2, dotSquare: true,
  circle: false, radius: 12, circleThickness: 1.5, smooth: false, opacity: 1, color: "#39ff88", outline: true, outlineWidth: 1, outlineColor: "#000000", outlineOpacity: 0.85,
};
export const LIB: [string, string, Partial<Xh>][] = [
  ["Classic", "Field Green", {}],
  ["Classic", "Red Thin", { color: "#ff3b3b", thickness: 2, length: 7, gap: 4 }],
  ["Classic", "Cyan Box", { color: "#2fe6e6", length: 5, dot: true }],
  ["Classic", "White Bold", { color: "#ffffff", thickness: 4, length: 8, gap: 4 }],
  ["Classic", "Violet Plus", { color: "#b04cff", thickness: 4, length: 6, gap: 0, outline: false }],
  ["Classic", "Amber", { color: "#ffb020", thickness: 2, length: 5, gap: 2 }],
  ["Dot", "Pin Dot", { lines: false, dot: true, dotSize: 4 }],
  ["Dot", "Red Dot", { lines: false, dot: true, dotSize: 6, dotSquare: false, color: "#ff3b3b", smooth: true }],
  ["Dot", "Micro", { lines: false, dot: true, dotSize: 2, color: "#ffffff" }],
  ["Dot", "Magenta Dot", { lines: false, dot: true, dotSize: 4, dotSquare: false, color: "#ff3bd2", smooth: true }],
  ["Tactical", "T-Shape", { top: false, length: 7 }],
  ["Tactical", "X-Ray", { rotation: 45, color: "#ffffff", length: 6, gap: 4, smooth: true }],
  ["Tactical", "Wide Gap", { color: "#ffd23f", length: 9, gap: 9, dot: true }],
  ["Tactical", "Longshot", { color: "#ffffff", thickness: 2, length: 28, gap: 6, dot: true, dotSize: 2 }],
  ["Tactical", "Brackets", { color: "#2fe6e6", thickness: 2, length: 4, gap: 8, rotation: 45, smooth: true, dot: true, dotSize: 2 }],
  ["Circle", "Ring Dot", { lines: false, circle: true, radius: 10, dot: true, dotSquare: false, dotSize: 4, smooth: true }],
  ["Circle", "Ring Cross", { circle: true, radius: 12, thickness: 2, length: 5, gap: 7, color: "#ffffff", smooth: true }],
  ["Circle", "Halo", { lines: false, circle: true, radius: 6, circleThickness: 2, color: "#2fe6e6", smooth: true }],
  ["Circle", "Scope", { circle: true, radius: 22, circleThickness: 1, thickness: 2, length: 16, gap: 4, color: "#ff3b3b", smooth: true, dot: true, dotSize: 2 }],
  ["Minimal", "Tiny Plus", { color: "#ffffff", thickness: 2, length: 3, gap: 1 }],
  ["Minimal", "Gap Dot", { thickness: 2, length: 4, gap: 5, dot: true, dotSize: 2 }],
  ["Minimal", "Ghost", { color: "#ffffff", opacity: 0.55, outline: false }],
  ["Minimal", "No Outline", { outline: false, color: "#39ff88", thickness: 2, length: 5, gap: 2 }],
];
const CATS = ["All", "Classic", "Dot", "Tactical", "Circle", "Minimal"];
const cfg = (o: Partial<Xh>) => ({ ...SHAPE, ...o });
const set = (k: keyof Xh, v: unknown) => send({ cmd: "xh", k, v });

let libThumbs: string[] = [];

function Tile({ img, name, on, onPick, action, i }: { img?: string; name: string; on: boolean; onPick: () => void; action: React.ReactNode; i: number }) {
  return (
    <div className={`tile${on ? " on" : ""}`} onClick={onPick} style={{ "--i": i } as React.CSSProperties}>
      <div className="art"><PixelImg src={img} zoom={2} /></div>
      <div className="cap"><span>{name}</span>{action}</div>
    </div>
  );
}

export function LibraryView({ s }: { s: State }) {
  const [cat, setCat] = useState("All");
  const [pick, setPick] = useState(-1);
  const [imgs, setImgs] = useState(libThumbs);
  useEffect(() => { if (!libThumbs.length) thumbs(LIB.map(l => cfg(l[2]))).then(t => setImgs((libThumbs = t))); }, []);
  const apply = (i: number) => { send({ cmd: "xhset", v: { ...cfg(LIB[i][2]), on: true } }); setPick(i); };
  return (
    <>
      <Tabs className="chips" value={cat} options={CATS.map(c => [c, c] as [string, string])} onChange={setCat} />
      <div className="tiles" key={cat}>
        {LIB.map((l, i) => [l, i] as const).filter(([l]) => cat === "All" || l[0] === cat).map(([l, i], n) => (
          <Tile key={i} i={n} img={imgs[i]} name={l[1]} on={pick === i && s.xh.on} onPick={() => apply(i)}
            action={<button className="icon-btn" title="Save to My crosshairs" onClick={e => { e.stopPropagation(); apply(i); send({ cmd: "xhsave", name: l[1] }); }}><Icon name="bookmark" size={14} /></button>} />
        ))}
      </div>
    </>
  );
}

/** Short-lived status line under a form. */
export function useMsg(): [string, (m: string) => void] {
  const [msg, setMsg] = useState("");
  useEffect(() => { if (msg) { const t = setTimeout(() => setMsg(""), 4000); return () => clearTimeout(t); } }, [msg]);
  return [msg, setMsg];
}

export async function shareCrosshair(index: number | null, label: string, say: (m: string) => void) {
  const code = await exportCrosshair(index);
  say(await copy(code) ? `Copied the code for ${label}. Send it to a friend` : `Couldn't use the clipboard. Code: ${code}`);
}

export function SavedView({ s }: { s: State }) {
  const [imgs, setImgs] = useState<string[]>([]);
  const [code, setCode] = useState("");
  const [name, setName] = useState("");
  const [msg, say] = useMsg();
  const sig = JSON.stringify(s.xhSaved);
  useEffect(() => { thumbs(s.xhSaved.map(x => x.cfg)).then(setImgs); }, [sig]);
  const doImport = async () => {
    try {
      await importCrosshair(code, name);
      say(`Added "${name.trim() || "Shared crosshair"}" to My crosshairs`);
      setCode(""); setName("");
    } catch (e) {
      say(String(e));
    }
  };
  return (
    <>
      <div className="import-bar">
        <Icon name="download" size={17} />
        <input className="field code-in" value={code} onChange={e => setCode(e.target.value)} placeholder="Paste a crosshair code, e.g. abbf-0252-gwq4-…" spellCheck={false}
          onKeyDown={e => e.key === "Enter" && code.trim() && doImport()} />
        <input className="field" value={name} onChange={e => setName(e.target.value)} placeholder="Name it" maxLength={40}
          onKeyDown={e => e.key === "Enter" && code.trim() && doImport()} />
        <button className="btn solid" disabled={!code.trim()} onClick={doImport}>Import</button>
      </div>
      {msg && <p className="list-msg wide">{msg}</p>}
      {!s.xhSaved.length ? (
        <div className="empty"><Icon name="bookmark" size={28} /><p>No saved crosshairs yet.<br />Make one in the Designer, bookmark one from the Library, or import a code above.</p></div>
      ) : (
        <div className="tiles">
          {s.xhSaved.map((x, i) => (
            <Tile key={x.name} i={i} img={imgs[i]} name={x.name} on={false} onPick={() => send({ cmd: "xhload", index: i })}
              action={<span className="tile-acts">
                <button className="icon-btn" title="Copy a share code" onClick={e => { e.stopPropagation(); shareCrosshair(i, x.name, say); }}><Icon name="share" size={14} /></button>
                <button className="icon-btn danger" title="Delete" onClick={e => { e.stopPropagation(); if (confirm(`Delete "${x.name}"?`)) send({ cmd: "xhdel", index: i }); }}><Icon name="trash" size={14} /></button>
              </span>} />
          ))}
        </div>
      )}
    </>
  );
}

const px = (v: number) => `${v}px`;
const pct = (v: number) => `${Math.round(v * 100)}%`;

export function DesignerView({ s }: { s: State }) {
  const x = s.xh;
  const range = (k: keyof Xh, min: number, max: number, step: number, f = px) => (
    <Slider value={x[k] as number} min={min} max={max} step={step} format={f} onChange={v => set(k, v)} />
  );
  return (
    <>
      <Panel title="General" icon="target">
        <Row id="x-on" label="Show crosshair" sub="Ctrl+Alt+C toggles it in game"><Toggle on={x.on} onChange={v => set("on", v)} /></Row>
        <Row id="x-smooth" label="Smooth edges" sub="Antialiased. Use even sizes for a perfectly centered crosshair"><Toggle on={x.smooth} onChange={v => set("smooth", v)} /></Row>
        <Row id="x-color" label="Color" wide><ColorPick value={x.color} onChange={v => set("color", v)} /></Row>
        <Row id="x-opacity" label="Opacity">{range("opacity", 0, 1, 0.05, pct)}</Row>
      </Panel>
      <Panel title="Lines" icon="line">
        <Row id="x-lines" label="Show lines"><Toggle on={x.lines} onChange={v => set("lines", v)} /></Row>
        <Row id="x-arms" label="Arms" dim={!x.lines}>
          <div className="arms">{(["top", "bottom", "left", "right"] as const).map(a => (
            <button key={a} className={x[a] ? "on" : ""} onClick={() => set(a, !x[a])}>{a[0].toUpperCase() + a.slice(1)}</button>
          ))}</div>
        </Row>
        <Row id="x-length" label="Length" dim={!x.lines}>{range("length", 0, 60, 1)}</Row>
        <Row id="x-thickness" label="Thickness" dim={!x.lines}>{range("thickness", 1, 12, 1)}</Row>
        <Row id="x-gap" label="Gap" dim={!x.lines}>{range("gap", 0, 40, 1)}</Row>
        <Row id="x-rotation" label="Rotation" dim={!x.lines}>{range("rotation", 0, 90, 1, v => `${v}°`)}</Row>
      </Panel>
      <Panel title="Center dot" icon="dot">
        <Row id="x-dot" label="Show dot"><Toggle on={x.dot} onChange={v => set("dot", v)} /></Row>
        <Row id="x-dotshape" label="Shape" sub="Round dots need 4px or more" dim={!x.dot}><Seg value={x.dotSquare} options={[[true, "Square"], [false, "Round"]]} onChange={v => set("dotSquare", v)} /></Row>
        <Row id="x-dotsize" label="Size" dim={!x.dot}>{range("dotSize", 1, 16, 1)}</Row>
      </Panel>
      <Panel title="Circle" icon="ring">
        <Row id="x-circle" label="Show circle"><Toggle on={x.circle} onChange={v => set("circle", v)} /></Row>
        <Row id="x-radius" label="Radius" dim={!x.circle}>{range("radius", 2, 80, 1)}</Row>
        <Row id="x-cthick" label="Thickness" dim={!x.circle}>{range("circleThickness", 1, 10, 0.5)}</Row>
      </Panel>
      <Panel title="Outline" icon="square">
        <Row id="x-outline" label="Show outline"><Toggle on={x.outline} onChange={v => set("outline", v)} /></Row>
        <Row id="x-owidth" label="Width" dim={!x.outline}>{range("outlineWidth", 1, 4, 1)}</Row>
        <Row id="x-ocolor" label="Color" dim={!x.outline} wide><ColorPick value={x.outlineColor} onChange={v => set("outlineColor", v)} /></Row>
        <Row id="x-oopacity" label="Opacity" dim={!x.outline}>{range("outlineOpacity", 0, 1, 0.05, pct)}</Row>
      </Panel>
    </>
  );
}

export function PositionView({ s }: { s: State }) {
  const x = s.xh, { w, h } = s.screen;
  const cx = Math.floor(w / 2), cy = Math.floor(h / 2);
  const custom = x.pos === "custom";
  const px_ = custom ? x.x : cx, py = custom ? x.y : cy;
  const to = (nx: number, ny: number) => send({ cmd: "xhset", v: { pos: "custom", x: Math.round(nx), y: Math.round(ny) } });
  return (
    <>
      <Panel title="Position" icon="move">
        <Row id="p-mode" label="Mode" sub="Most games aim at the exact screen center">
          <Seg value={x.pos} options={[["center", "Screen center"], ["custom", "Custom X / Y"]]} onChange={v => set("pos", v)} />
        </Row>
        <div className="monitor" style={{ aspectRatio: `${w}/${h}` }}
          onClick={e => { const r = e.currentTarget.getBoundingClientRect(); to(((e.clientX - r.left) / r.width) * w, ((e.clientY - r.top) / r.height) * h); }}>
          <i className="pt" style={{ left: `${(px_ / w) * 100}%`, top: `${(py / h) * 100}%` }} />
          <span className="res">{w} × {h}</span>
        </div>
        <Row id="p-offx" label="Offset X" sub="Moving this switches to Custom">
          <Slider value={Math.max(-200, Math.min(200, px_ - cx))} min={-200} max={200} step={1} zero={0} format={v => `${v > 0 ? "+" : ""}${v}px`} onChange={v => to(cx + v, py)} />
        </Row>
        <Row id="p-offy" label="Offset Y" sub="Moving this switches to Custom">
          <Slider value={Math.max(-200, Math.min(200, py - cy))} min={-200} max={200} step={1} zero={0} format={v => `${v > 0 ? "+" : ""}${v}px`} onChange={v => to(px_, cy + v)} />
        </Row>
        <Row id="p-xy" label="Exact pixel">
          <div className="xy">
            <label>X<input className="field" type="number" key={`x${px_}`} defaultValue={Math.round(px_)} onBlur={e => to(+e.target.value, py)} onKeyDown={e => e.key === "Enter" && (e.target as HTMLInputElement).blur()} /></label>
            <label>Y<input className="field" type="number" key={`y${py}`} defaultValue={Math.round(py)} onBlur={e => to(px_, +e.target.value)} onKeyDown={e => e.key === "Enter" && (e.target as HTMLInputElement).blur()} /></label>
            <button className="btn" onClick={() => set("pos", "center")}>Back to center</button>
          </div>
        </Row>
      </Panel>
    </>
  );
}

const BGS: [string, string][] = [["grid", "Grid"], ["dark", "Dark"], ["night", "Night"], ["sky", "Day"]];

export function CrosshairAside({ s }: { s: State }) {
  const [bg, setBg] = useState(() => localStorage.getItem("xhBg") ?? "grid");
  const [zoom, setZoom] = useState(() => +(localStorage.getItem("xhZoom") ?? 1));
  useEffect(() => { localStorage.setItem("xhBg", bg); localStorage.setItem("xhZoom", String(zoom)); }, [bg, zoom]);
  const [name, setName] = useState("");
  const [saved, setSaved] = useState(false);
  const [msg, say] = useMsg();
  const save = () => { if (!name.trim()) return; send({ cmd: "xhsave", name }); setName(""); setSaved(true); setTimeout(() => setSaved(false), 1200); };
  return (
    <>
      <div className={`hero${s.xh.on ? " on" : ""}`}>
        <div><b>Crosshair overlay</b><small>{s.xh.on ? (s.xh.pos === "custom" ? `Custom · ${Math.round(s.xh.x)}, ${Math.round(s.xh.y)}` : "Screen center") : "Hidden"}</small></div>
        <button className="big-power" onClick={() => set("on", !s.xh.on)} title="Ctrl+Alt+C"><Icon name="power" size={20} stroke={2.4} /></button>
      </div>
      <div className="aside-label">Live preview</div>
      <div className="preview">
        {BGS.map(([k]) => <i key={k} className={`pbg bg-${k}${k === bg ? " on" : ""}`} />)}
        <PixelImg src={s.xhPreview} zoom={zoom} />
        <span className="zoom-tag">{zoom === 1 ? "Actual size" : `${zoom}× zoom`}</span>
      </div>
      <Seg value={bg} options={BGS} onChange={setBg} />
      <Seg value={String(zoom)} options={[["1", "Actual"], ["2", "2×"], ["4", "4×"]]} onChange={v => setZoom(+v)} />
      <div className="aside-label">Save to My crosshairs</div>
      <div className="inline-form">
        <input className="field" value={name} onChange={e => setName(e.target.value)} onKeyDown={e => e.key === "Enter" && save()} placeholder="Name, e.g. ARMO Night" maxLength={40} />
        <button className="btn solid" onClick={save}>{saved ? <Icon name="check" size={16} /> : "Save"}</button>
      </div>
      <button className="btn share-btn" onClick={() => shareCrosshair(null, "this crosshair", say)}><Icon name="share" size={15} />Share this crosshair</button>
      {msg && <p className="list-msg flush">{msg}</p>}
    </>
  );
}
