import { useEffect, useRef, useState } from "react";
import { exportPresets, importPresets, send, State } from "./api";
import { Icon, Panel, Row, Slider } from "./ui";

const A = "#7765ff";
export const SLIDERS: [string, string][] = [
  ["Brightness", A], ["Contrast", A], ["Exposure", A], ["Gamma", A],
  ["Shadows", A], ["Highlights", A], ["Blacks", A], ["Whites", A],
  ["Temperature", A], ["Tint", A],
  ["Red", "#ef5b5b"], ["Green", "#58d17a"], ["Blue", "#5b8ff0"], ["Dark Lift", A],
  ["Vibrance", "#c86bff"],
];
export const GROUPS: [string, number[], string][] = [
  ["Basic", [0, 1, 2, 3], "sun"],
  ["Visibility", [13, 14, 4, 5, 6, 7], "eye"],
  ["White balance", [8, 9], "temp"],
  ["RGB channels", [10, 11, 12], "rgb"],
];
const HINTS: Record<number, string> = {
  13: "Lifts near-black detail without greying out true black",
  14: "Stronger colours so players stand out. NVIDIA driver setting",
  4: "Brighten the darker half of the image",
  5: "Pull back bright areas so they don't wash out",
  6: "Raise the black floor",
  7: "Lower the white ceiling",
};

const fmt = (v: number) => (v > 0 ? "+" : "") + v.toFixed(2);

export function PresetList({ s }: { s: State }) {
  const [form, setForm] = useState<"" | "save" | "import">("");
  const cur = s.selected >= 0 ? s.presets[s.selected] : null;
  const [cat, setCat] = useState("");
  const [name, setName] = useState("");
  const [code, setCode] = useState("");
  const [msg, setMsg] = useState("");
  const curCat = cur?.cat ?? s.presets[0]?.cat;
  let last = "", n = 0;

  useEffect(() => { if (msg) { const t = setTimeout(() => setMsg(""), 4000); return () => clearTimeout(t); } }, [msg]);
  const toggle = (f: "save" | "import") => {
    if (form === f) return setForm("");
    if (f === "save") { setCat(cur?.cat ?? "General"); setName(cur?.name ?? ""); }
    setCode(""); setForm(f);
  };
  const save = () => { if (name.trim()) { send({ cmd: "save", cat, name }); setForm(""); } };
  const doImport = async () => {
    const added = await importPresets(code);
    if (added) { setMsg(`Imported ${added} preset${added === 1 ? "" : "s"}`); setForm(""); }
    else setMsg("That isn't a Raven preset code");
  };
  const share = async (c: string) => {
    const text = await exportPresets(c);
    try { await navigator.clipboard.writeText(text); setMsg(`Copied ${c} presets. Send the code to a friend`); }
    catch { setCode(text); setForm("import"); setMsg("Couldn't use the clipboard. Copy the code below"); }
  };

  return (
    <>
      <div className="list-head">
        <span>Presets</span>
        <span className="head-btns">
          <button className="icon-btn" title="Import presets from a code" onClick={() => toggle("import")}><Icon name={form === "import" ? "x" : "download"} size={16} /></button>
          <button className="icon-btn" title="Save current settings as a preset" onClick={() => toggle("save")}><Icon name={form === "save" ? "x" : "plus"} size={16} /></button>
        </span>
      </div>
      {msg && <p className="list-msg">{msg}</p>}
      {form === "import" && (
        <div className="save-form">
          <textarea className="field code" autoFocus value={code} onChange={e => setCode(e.target.value)} placeholder="Paste a preset code (starts with raven1:)" rows={3} spellCheck={false}
            onKeyDown={e => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); doImport(); } if (e.key === "Escape") setForm(""); }} />
          <button className="btn solid" disabled={!code.trim()} onClick={doImport}>Import presets</button>
        </div>
      )}
      {form === "save" && (
        <div className="save-form">
          <input className="field" value={cat} onChange={e => setCat(e.target.value)} placeholder="Game, e.g. ARMO" maxLength={30} list="cats" />
          <datalist id="cats">{[...new Set(s.presets.map(p => p.cat))].map(c => <option key={c} value={c} />)}</datalist>
          <input className="field" autoFocus value={name} onChange={e => setName(e.target.value)} placeholder="Preset name" maxLength={40}
            onKeyDown={e => { if (e.key === "Enter") save(); if (e.key === "Escape") setForm(""); }} />
          <button className="btn solid" onClick={save}>Save preset</button>
        </div>
      )}
      <div className="list-body">
        {s.presets.map((p, i) => {
          const head = p.cat !== last;
          if (head) { last = p.cat; n = 0; }
          n++;
          const sel = i === s.selected;
          return (
            <div key={i}>
              {head && (
                <div className={`group${p.cat === curCat ? " cur" : ""}`}>
                  <span>{p.cat}</span>
                  <button className="share" title={`Copy a code to share your ${p.cat} presets`} onClick={() => share(p.cat)}><Icon name="share" size={13} /></button>
                </div>
              )}
              <div className={`item${sel ? " on" : ""}`} onClick={() => send({ cmd: "select", index: i })}>
                <span className="key">{p.cat === curCat && n <= 9 ? n : ""}</span>
                <span className="name">{p.name}{sel && s.modified && <em> edited</em>}</span>
                {sel && s.modified && (
                  <button className="save-edit" title={`Save changes to "${p.name}"`}
                    onClick={e => { e.stopPropagation(); send({ cmd: "save", cat: p.cat, name: p.name }); setMsg(`Saved ${p.name}`); }}>
                    Save
                  </button>
                )}
                <button className="del" title="Delete preset" onClick={e => { e.stopPropagation(); if (confirm(`Delete preset "${p.name}"?`)) send({ cmd: "delete", index: i }); }}>
                  <Icon name="trash" size={14} />
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </>
  );
}

export function DisplayView({ s }: { s: State }) {
  return (
    <>
      {GROUPS.map(([title, idx, icon]) => (
        <Panel key={title} title={title} icon={icon}
          actions={<button className="icon-btn" title="Reset section" onClick={() => send({ cmd: "reset", idx })}><Icon name="reset" size={15} /></button>}>
          {idx.filter(i => i !== 14 || s.vibrance).map(i => (
            <Row key={i} id={`s-${i}`} label={SLIDERS[i][0]} sub={HINTS[i]}>
              <Slider value={s.vals[i]} min={i === 14 ? 0 : -1} max={1} step={0.01} zero={0} color={SLIDERS[i][1]}
                format={i === 14 ? v => `${Math.round(50 + v * 50)}%` : fmt}
                onChange={v => send({ cmd: "set", i, v: Math.abs(v) < 0.03 ? 0 : v })}
                onReset={() => send({ cmd: "set", i, v: 0 })} />
            </Row>
          ))}
        </Panel>
      ))}
      <p className="foot">Double-click a slider to reset it. Ctrl+Alt+↑/↓ nudges gamma in-game.</p>
    </>
  );
}

export function DisplayAside({ s }: { s: State }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = ref.current; if (!c) return;
    const g = c.getContext("2d")!, n = c.width, pad = 18, w = n - pad * 2;
    g.clearRect(0, 0, n, n);
    g.strokeStyle = "#24242d"; g.lineWidth = 1;
    for (let k = 0; k <= 4; k++) {
      const p = pad + (k * w) / 4;
      g.beginPath(); g.moveTo(p, pad); g.lineTo(p, n - pad); g.moveTo(pad, p); g.lineTo(n - pad, p); g.stroke();
    }
    g.setLineDash([6, 6]); g.strokeStyle = "#3a3a48"; g.beginPath(); g.moveTo(pad, n - pad); g.lineTo(n - pad, pad); g.stroke(); g.setLineDash([]);
    g.globalCompositeOperation = "lighter"; g.lineWidth = 4; g.lineJoin = "round";
    ["#ef5b5bcc", "#58d17acc", "#5b8ff0cc"].forEach((col, ch) => {
      g.strokeStyle = col; g.beginPath();
      s.curve[ch].forEach((y, i) => { const x = pad + (i / 64) * w, yy = n - pad - y * w; i ? g.lineTo(x, yy) : g.moveTo(x, yy); });
      g.stroke();
    });
    g.globalCompositeOperation = "source-over";
  }, [s.curve]);

  return (
    <>
      <div className={`hero${s.active ? " on" : ""}${s.active && !s.ok ? " warn" : ""}`}>
        <div>
          <b>Display filter</b>
          <small>{s.status}</small>
        </div>
        <button className="big-power" onClick={() => send({ cmd: "active", on: !s.active })} title="Ctrl+Alt+N"><Icon name="power" size={20} stroke={2.4} /></button>
      </div>
      <div className="aside-label">Output curve</div>
      <canvas ref={ref} className="curve" width={520} height={520} />
      <div className="legend"><span><i style={{ background: "#ef5b5b" }} />Red</span><span><i style={{ background: "#58d17a" }} />Green</span><span><i style={{ background: "#5b8ff0" }} />Blue</span></div>
      {s.gammaUnlocked ? (
        <p className="note ok"><Icon name="check" size={14} /> Full gamma range unlocked</p>
      ) : (
        <div className="callout">
          <p>Curve too strong and Windows refuses it? Unlock the full range once. Needs admin, then sign out or restart.</p>
          <button className="btn accent" onClick={() => send({ cmd: "unlock" })}>Unlock full gamma range</button>
        </div>
      )}
    </>
  );
}
