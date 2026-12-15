import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, Update } from "@tauri-apps/plugin-updater";
import { useEffect, useRef, useState } from "react";
import { exportBackup, restoreBackup, send, State } from "./api";
import { useMsg } from "./Crosshair";
import { ACCENTS, applyTheme, isLight, loadTheme, PRESETS, Theme } from "./theme";
import { Icon, Panel, Row, Seg, Toggle } from "./ui";

function Swatches({ value, options, onChange }: { value: string; options: [string, string][]; onChange: (c: string) => void }) {
  const custom = !options.some(([c]) => c === value);
  return (
    <div className="accents">
      {options.map(([c, name]) => (
        <button key={c} title={name} className={c === value ? "on" : ""} style={{ "--c": c } as React.CSSProperties} onClick={() => onChange(c)}>
          {c === value && <Icon name="check" size={14} stroke={3} />}
        </button>
      ))}
      <label title="Pick any colour" className={`pick${custom ? " on" : ""}`} style={{ "--c": value } as React.CSSProperties}>
        <input type="color" value={value} onChange={e => onChange(e.target.value)} />
      </label>
    </div>
  );
}

const BASES: [string, string][] = [["#101014", "Midnight"], ["#000000", "Black"], ["#0e131a", "Slate"], ["#17110c", "Warm"], ["#eeedf2", "Light"]];

export function AppearanceView() {
  const [t, setT] = useState(loadTheme);
  const change = (patch: Partial<Theme>) => { const next = { ...t, ...patch }; setT(next); applyTheme(next); };
  return (
    <>
      <Panel title="Themes" icon="sun">
        <div className="themes" id="st-theme">
          {PRESETS.map(([name, base, accent]) => (
            <button key={name} className={base === t.base && accent === t.accent ? "on" : ""} onClick={() => change({ base, accent })}
              style={{ "--tb": base, "--ta": accent, "--ti": isLight(base) ? "#000" : "#fff" } as React.CSSProperties}>
              <span className="mini"><i /><b /><b /><em /></span>
              {name}
            </button>
          ))}
        </div>
      </Panel>
      <Panel title="Customize" icon="pen">
        <Row id="st-accent" label="Accent colour" sub={(ACCENTS.find(a => a[0] === t.accent)?.[1] ?? "Custom ") + (ACCENTS.some(a => a[0] === t.accent) ? "" : t.accent.toUpperCase())}>
          <Swatches value={t.accent} options={ACCENTS} onChange={accent => change({ accent })} />
        </Row>
        <Row id="st-bg" label="Background" sub="Panels and the sidebar are shaded from this. Light colours switch to dark text">
          <Swatches value={t.base} options={BASES} onChange={base => change({ base })} />
        </Row>
        <Row id="st-scale" label="Interface size" sub="Scales all text and controls">
          <Seg value={String(t.scale)} options={[["0.9", "90%"], ["1", "100%"], ["1.1", "110%"], ["1.25", "125%"]]} onChange={v => change({ scale: +v })} />
        </Row>
        <Row id="st-motion" label="Animations" sub="Smooth transitions for pages, tabs and controls">
          <Toggle on={t.motion} onChange={motion => change({ motion })} />
        </Row>
      </Panel>
    </>
  );
}

export function StartupView({ s }: { s: State }) {
  return (
    <Panel title="Startup" icon="power">
      <Row id="st-auto" label="Start with Windows" sub="Raven opens when you sign in, so your filter and crosshair are ready">
        <Toggle on={s.autostart} onChange={on => send({ cmd: "autostart", on })} />
      </Row>
      <Row id="st-hidden" label="Start hidden in the tray" sub="When Windows starts Raven, skip the window" dim={!s.autostart}>
        <Toggle on={s.startHidden} disabled={!s.autostart} onChange={on => send({ cmd: "starthidden", on })} />
      </Row>
    </Panel>
  );
}

const UI_KEYS = ["theme", "xhBg", "xhZoom"];

export function BackupView() {
  const [msg, say] = useMsg();
  const file = useRef<HTMLInputElement>(null);
  const save = async () => {
    const ui = Object.fromEntries(UI_KEYS.map(k => [k, localStorage.getItem(k)]).filter(([, v]) => v != null));
    try { say(`Saved to ${await exportBackup(ui, new Date().toLocaleDateString("en-CA"))}`); } catch (e) { say(String(e)); }
  };
  const load = async (f?: File) => {
    if (!f) return;
    try {
      const ui = await restoreBackup(await f.text());
      Object.entries(ui ?? {}).forEach(([k, v]) => UI_KEYS.includes(k) && localStorage.setItem(k, v));
      location.reload();
    } catch (e) { say(String(e)); }
    if (file.current) file.current.value = "";
  };
  return (
    <Panel title="Backup" icon="download">
      <Row id="st-export" label="Save a backup" sub="One file with your presets, crosshairs, FastFlags, theme and settings. Goes to your Downloads folder">
        <button className="btn solid" onClick={save}>Save backup</button>
      </Row>
      <Row id="st-import" label="Restore a backup" sub="Replaces everything with what's in the file">
        <button className="btn" onClick={() => file.current?.click()}>Choose file</button>
        <input ref={file} type="file" accept=".json" hidden onChange={e => load(e.target.files?.[0])} />
      </Row>
      {msg && <p className="list-msg wide">{msg}</p>}
    </Panel>
  );
}

export function FlagsView({ s }: { s: State }) {
  return (
    <Panel title="Roblox FastFlags" icon="flag">
      {s.flags.map(f => (
        <Row key={f.id} id={`f-${f.id}`} label={f.name} sub={f.desc}>
          <Toggle on={f.on} onChange={on => send({ cmd: "flag", id: f.id, on })} />
        </Row>
      ))}
      <p className="panel-foot">Only Roblox-allowlisted flags. Written to Bloxstrap/Corestrap's config. Restart Roblox to apply.</p>
    </Panel>
  );
}

export function SmoothView({ s }: { s: State }) {
  const m = s.smooth, l = s.latency;
  const vulkan = s.flags.find(f => f.id === "vulkan")?.on ?? false;
  const warn = (text: string) => <span className="warn">{text}</span>;
  return (
    <Panel title="NVIDIA" icon="bolt">
      <Row id="sm-on" label="Smooth Motion"
        sub={m.on && !vulkan && !m.error ? warn("Only works with the Vulkan renderer. Turn it on in FastFlags.") : <span className={m.error ? "warn" : ""}>{m.note}</span>}
        dim={!m.capable}>
        <Toggle on={m.on} disabled={!m.capable} onChange={on => send({ cmd: "smooth", on })} />
      </Row>
      <Row id="sm-ull" label="Ultra Low Latency"
        sub={!l.capable ? "Needs an NVIDIA GPU."
          : m.error ? warn(m.note)
          : l.on && vulkan ? warn("Only works on DirectX 11. Turn off Vulkan in FastFlags to use it.")
          : "Less input lag. Roblox only, DirectX 11 only. Restart Roblox to apply."}
        dim={!l.capable}>
        <Toggle on={l.on} disabled={!l.capable} onChange={on => send({ cmd: "latency", on })} />
      </Row>
      {(m.capable || l.capable) && (
        <Row id="sm-exe" label="Roblox version" sub={<span className="mono">{m.exe}</span>}>
          <button className="btn" onClick={() => send({ cmd: "smoothrefresh" })}>Find latest Roblox</button>
        </Row>
      )}
      <p className="panel-foot">Raven re-applies these automatically when Roblox updates. Each change asks for admin once.</p>
    </Panel>
  );
}

export const HOTKEYS: [string, string][] = [
  ["Display filter on/off", "Ctrl Alt N"],
  ["Preset in current game", "Ctrl Alt 1–9"],
  ["Switch game", "Ctrl Alt PgUp / PgDn"],
  ["Gamma up / down", "Ctrl Alt ↑ / ↓"],
  ["Crosshair on/off", "Ctrl Alt C"],
];

export function HotkeysView({ s }: { s: State }) {
  return (
    <Panel title="Hotkeys" icon="key">
      {s.hotkeyFails.length > 0 && <p className="panel-foot warn">Taken by another app, so these won't work: {s.hotkeyFails.join(", ")}. Close that app and restart Raven.</p>}
      {HOTKEYS.map(([label, keys], i) => (
        <Row key={label} id={`h-${i}`} label={label}>
          <span className="keys">{keys.split(" ").map((k, j) => <kbd key={j}>{k}</kbd>)}</span>
        </Row>
      ))}
      <p className="panel-foot">These work everywhere, including in game.</p>
    </Panel>
  );
}

// ---------- updates ----------

type Upd = { update: Update | null; status: string; busy: boolean; checkNow: () => void; install: () => void };

export function useUpdater(): Upd {
  const [update, setUpdate] = useState<Update | null>(null);
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);
  const run = async (manual: boolean) => {
    if (manual) setStatus("Checking…");
    try {
      const u = await check();
      setUpdate(u);
      setStatus(u ? "" : "You're on the latest version");
    } catch (e) {
      if (manual) setStatus(`Couldn't check for updates: ${e}`);
    }
  };
  useEffect(() => { run(false); }, []);
  const install = async () => {
    if (!update) return;
    setBusy(true);
    let total = 0, done = 0;
    try {
      await update.downloadAndInstall(ev => {
        if (ev.event === "Started") total = ev.data.contentLength ?? 0;
        if (ev.event === "Progress") { done += ev.data.chunkLength; setStatus(total ? `Downloading… ${Math.round((done / total) * 100)}%` : "Downloading…"); }
        if (ev.event === "Finished") setStatus("Installing…");
      });
      await relaunch();
    } catch (e) {
      setStatus(`Update failed: ${e}`);
      setBusy(false);
    }
  };
  return { update, status, busy, checkNow: () => run(true), install };
}

export function useVersion() {
  const [v, setV] = useState("");
  useEffect(() => { getVersion().then(setV); }, []);
  return v;
}

export function UpdatesView({ u, version }: { u: Upd; version: string }) {
  return (
    <Panel title="Updates" icon="download">
      <Row id="u-ver" label="Installed version" sub={u.update ? `Raven ${u.update.version} is available` : u.status || "Raven checks for updates every time it starts"}>
        <span className="badge">v{version}</span>
      </Row>
      <Row id="u-check" label={u.update ? "Install update" : "Check for updates"} sub={u.update ? "Downloads, installs and restarts Raven. Your settings are kept." : undefined}>
        {u.update
          ? <button className="btn solid" disabled={u.busy} onClick={u.install}>{u.busy ? u.status : "Install & restart"}</button>
          : <button className="btn" onClick={u.checkNow}>Check now</button>}
      </Row>
    </Panel>
  );
}

export function UpdateModal({ u, version, onClose }: { u: Upd; version: string; onClose: () => void }) {
  if (!u.update) return null;
  return (
    <div className="modal">
      <div className="box">
        <span className="badge">Update available</span>
        <h2>Raven {u.update.version}</h2>
        <p className="sub">You have v{version}. Raven restarts after installing; your settings are kept.</p>
        {u.update.body && <div className="notes">{u.update.body}</div>}
        {u.busy && <p className="sub">{u.status}</p>}
        <div className="acts">
          <button className="btn" disabled={u.busy} onClick={onClose}>Later</button>
          <button className="btn solid" disabled={u.busy} onClick={u.install}><Icon name="download" size={16} /> Install & restart</button>
        </div>
      </div>
    </div>
  );
}
