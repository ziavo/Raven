import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useMemo, useRef, useState } from "react";
import { onState, send, State } from "./api";
import { CrosshairAside, DesignerView, LIB, LibraryView, PositionView, SavedView } from "./Crosshair";
import { DisplayAside, DisplayView, GROUPS, PresetList, SLIDERS } from "./Display";
import { FlagsView, HOTKEYS, HotkeysView, SmoothView, UpdateModal, UpdatesView, useUpdater, useVersion } from "./Other";
import { Icon, RavenMark, useFlash } from "./ui";

type Item = [id: string, name: string, icon: string, blurb: string];
const CATS: { id: string; name: string; icon: string; items: Item[] }[] = [
  { id: "display", name: "Display", icon: "sun", items: [["display", "Display filter", "sun", "Brighten dark games with a gamma curve. Works in any game, no injection."]] },
  {
    id: "crosshair", name: "Crosshair", icon: "target", items: [
      ["library", "Library", "grid", "Ready-made crosshairs. Click one to use it."],
      ["saved", "My crosshairs", "bookmark", "Crosshairs you saved from the Designer or Library."],
      ["designer", "Designer", "pen", "Build your own crosshair. Changes show live on screen."],
      ["position", "Position", "move", "Where the crosshair sits on your screen."],
    ],
  },
  {
    id: "roblox", name: "Roblox", icon: "cube", items: [
      ["flags", "FastFlags", "flag", "Roblox-allowlisted tweaks for visibility and FPS."],
      ["smooth", "NVIDIA", "bolt", "Driver settings for Roblox: Smooth Motion and Ultra Low Latency."],
    ],
  },
  {
    id: "system", name: "System", icon: "cog", items: [
      ["hotkeys", "Hotkeys", "key", "Global shortcuts that work in-game."],
      ["updates", "Updates", "download", "Version and updates."],
    ],
  },
];
const catOf = (item: string) => CATS.find(c => c.items.some(i => i[0] === item))!;
const itemOf = (item: string) => catOf(item).items.find(i => i[0] === item)!;

type Hit = { label: string; path: string; item: string; target?: string; run?: () => void };

const DESIGNER_ROWS: [string, string, string][] = [
  ["x-on", "Show crosshair", "General"], ["x-smooth", "Smooth edges", "General"], ["x-color", "Color", "General"], ["x-opacity", "Opacity", "General"],
  ["x-lines", "Show lines", "Lines"], ["x-arms", "Arms", "Lines"], ["x-length", "Length", "Lines"], ["x-thickness", "Thickness", "Lines"], ["x-gap", "Gap", "Lines"], ["x-rotation", "Rotation", "Lines"],
  ["x-dot", "Show dot", "Center dot"], ["x-dotshape", "Dot shape", "Center dot"], ["x-dotsize", "Dot size", "Center dot"],
  ["x-circle", "Show circle", "Circle"], ["x-radius", "Radius", "Circle"], ["x-cthick", "Circle thickness", "Circle"],
  ["x-outline", "Show outline", "Outline"], ["x-owidth", "Outline width", "Outline"], ["x-ocolor", "Outline color", "Outline"], ["x-oopacity", "Outline opacity", "Outline"],
];

function searchIndex(s: State): Hit[] {
  const hits: Hit[] = [];
  GROUPS.forEach(([g, idx]) => idx.forEach(i => hits.push({ label: SLIDERS[i][0], path: `Display › ${g}`, item: "display", target: `s-${i}` })));
  s.presets.forEach((p, i) => hits.push({ label: p.name, path: `Preset › ${p.cat}`, item: "display", run: () => send({ cmd: "select", index: i }) }));
  DESIGNER_ROWS.forEach(([id, label, g]) => hits.push({ label, path: `Designer › ${g}`, item: "designer", target: id }));
  LIB.forEach(l => hits.push({ label: l[1], path: `Library › ${l[0]}`, item: "library" }));
  s.xhSaved.forEach(x => hits.push({ label: x.name, path: "My crosshairs", item: "saved" }));
  [["p-mode", "Position mode"], ["p-offx", "Offset X"], ["p-offy", "Offset Y"], ["p-xy", "Exact pixel X / Y"]].forEach(([id, label]) => hits.push({ label, path: "Crosshair › Position", item: "position", target: id }));
  s.flags.forEach(f => hits.push({ label: f.name, path: "Roblox › FastFlags", item: "flags", target: `f-${f.id}` }));
  hits.push({ label: "Smooth Motion", path: "Roblox › NVIDIA", item: "smooth", target: "sm-on" });
  hits.push({ label: "Ultra Low Latency", path: "Roblox › NVIDIA", item: "smooth", target: "sm-ull" });
  HOTKEYS.forEach(([label], i) => hits.push({ label, path: "Hotkeys", item: "hotkeys", target: `h-${i}` }));
  hits.push({ label: "Check for updates", path: "System › Updates", item: "updates", target: "u-check" });
  return hits;
}

export default function App() {
  const [s, setS] = useState<State | null>(null);
  const [item, setItem] = useState(() => localStorage.getItem("item") ?? "display");
  const [q, setQ] = useState("");
  const [flash, setFlash] = useState<string | null>(null);
  const [laterFor, setLaterFor] = useState<string | null>(null);
  const qRef = useRef<HTMLInputElement>(null);
  const upd = useUpdater();
  const version = useVersion();

  useEffect(() => {
    onState(setS);
    send({ cmd: "state" });
    const un = listen<State>("state", e => setS(e.payload));
    const key = (e: KeyboardEvent) => { if (e.ctrlKey && e.key.toLowerCase() === "f") { e.preventDefault(); qRef.current?.focus(); qRef.current?.select(); } };
    addEventListener("keydown", key);
    return () => { un.then(f => f()); removeEventListener("keydown", key); };
  }, []);
  useEffect(() => localStorage.setItem("item", item), [item]);
  useFlash(flash, [item, s !== null]);

  const hits = useMemo(() => {
    const t = q.trim().toLowerCase();
    if (!s || !t) return [];
    return searchIndex(s).filter(h => h.label.toLowerCase().includes(t) || h.path.toLowerCase().includes(t)).slice(0, 40);
  }, [q, s]);

  if (!s) return <div className="boot"><RavenMark size={48} /></div>;

  const cat = catOf(item);
  const [, itemName, , blurb] = itemOf(item);
  const go = (h: Hit) => { setItem(h.item); h.run?.(); setFlash(null); requestAnimationFrame(() => setFlash(h.target ?? null)); setQ(""); };
  const win = getCurrentWindow();
  const preset = item === "display" && s.selected >= 0 ? s.presets[s.selected] : null;
  const aside = item === "display" ? <DisplayAside s={s} /> : cat.id === "crosshair" ? <CrosshairAside s={s} /> : null;
  const showModal = upd.update && laterFor !== upd.update.version;

  return (
    <div className="app">
      <aside className="side">
        <div className="brand" data-tauri-drag-region><RavenMark /><span>RAVEN</span></div>
        <div className="side-label">Menu</div>
        <nav>
          {CATS.map(c => (
            <button key={c.id} className={`cat${c.id === cat.id && !q ? " on" : ""}`} onClick={() => { setQ(""); setItem(c.items[0][0]); }}>
              <Icon name={c.icon} size={19} /><span>{c.name}</span>
              {c.id === "crosshair" && s.xh.on && <i className="live" title="Crosshair on" />}
              {c.id === "display" && s.active && <i className="live" title="Filter on" />}
            </button>
          ))}
        </nav>
        <div className="profile">
          <span className="avatar"><RavenMark size={22} /></span>
          <div className="who">
            <b>Raven</b>
            {upd.update
              ? <button className="link" onClick={() => setLaterFor(null)}>v{upd.update.version} available</button>
              : <small>Version {version}</small>}
          </div>
          <button className="icon-btn" title="Quit Raven. Closing the window keeps it running in the tray" onClick={() => send({ cmd: "quit" })}><Icon name="power" size={16} /></button>
        </div>
      </aside>

      <div className="main">
        <header className="top" data-tauri-drag-region onDoubleClick={e => e.target === e.currentTarget && win.toggleMaximize()}>
          <label className="search">
            <Icon name="search" size={17} />
            <input ref={qRef} value={q} onChange={e => setQ(e.target.value)} placeholder="Search element" spellCheck={false}
              onKeyDown={e => { if (e.key === "Escape") setQ(""); if (e.key === "Enter" && hits[0]) go(hits[0]); }} />
            {q ? <button className="clear" onClick={() => setQ("")}><Icon name="x" size={14} /></button> : <kbd>Ctrl F</kbd>}
          </label>
          <div className="crumb" data-tauri-drag-region>
            <span className="cic"><Icon name={cat.icon} size={16} /></span>
            <span className="from">{cat.name}</span>
            <Icon name="arrow" size={15} />
            <span>{itemName}</span>
            {preset && <><Icon name="arrow" size={15} /><span className="acc">{preset.name}</span></>}
          </div>
          <span className="grow" data-tauri-drag-region />
          <button className={`pill${s.xh.on ? " on" : ""}`} onClick={() => send({ cmd: "xh", k: "on", v: !s.xh.on })} title="Ctrl+Alt+C"><i />Crosshair</button>
          <button className={`pill${s.active ? (s.ok ? " on" : " warn") : ""}`} onClick={() => send({ cmd: "active", on: !s.active })} title="Ctrl+Alt+N"><i />Filter</button>
          <div className="wc">
            <button onClick={() => win.minimize()} title="Minimize"><svg width="10" height="10" viewBox="0 0 10 10"><path d="M0 5h10" stroke="currentColor" /></svg></button>
            <button onClick={() => win.toggleMaximize()} title="Maximize"><svg width="10" height="10" viewBox="0 0 10 10"><rect x=".5" y=".5" width="9" height="9" rx="2" fill="none" stroke="currentColor" /></svg></button>
            <button className="close" onClick={() => win.close()} title="Close to tray"><svg width="10" height="10" viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10" stroke="currentColor" /></svg></button>
          </div>
        </header>

        <div className={`body${aside ? "" : " no-aside"}`}>
          <section className="list">
            {q ? (
              <>
                <div className="list-head"><span>{hits.length ? `${hits.length} result${hits.length > 1 ? "s" : ""}` : "No results"}</span></div>
                <div className="list-body">
                  {hits.map((h, i) => (
                    <div key={i} className="item hit" onClick={() => go(h)}>
                      <span className="name">{h.label}<small>{h.path}</small></span>
                      <Icon name="chev" size={15} />
                    </div>
                  ))}
                </div>
              </>
            ) : cat.id === "display" ? (
              <PresetList s={s} />
            ) : (
              <>
                <div className="list-head"><span>{cat.name}</span></div>
                <div className="list-body">
                  {cat.items.map(([id, name, icon]) => (
                    <div key={id} className={`item${id === item ? " on" : ""}`} onClick={() => setItem(id)}>
                      <span className="iic"><Icon name={icon} size={16} /></span>
                      <span className="name">{name}</span>
                      <Icon name="chev" size={15} />
                    </div>
                  ))}
                </div>
              </>
            )}
          </section>

          <section className="content">
            <div className="content-head">
              <h1>{itemName}</h1>
              <p>{blurb}</p>
            </div>
            {item === "display" && <DisplayView s={s} />}
            {item === "library" && <LibraryView s={s} />}
            {item === "saved" && <SavedView s={s} />}
            {item === "designer" && <DesignerView s={s} />}
            {item === "position" && <PositionView s={s} />}
            {item === "flags" && <FlagsView s={s} />}
            {item === "smooth" && <SmoothView s={s} />}
            {item === "hotkeys" && <HotkeysView s={s} />}
            {item === "updates" && <UpdatesView u={upd} version={version} />}
          </section>

          {aside && <aside className="aside">{aside}</aside>}
        </div>
      </div>

      {showModal && <UpdateModal u={upd} version={version} onClose={() => setLaterFor(upd.update!.version)} />}
    </div>
  );
}
