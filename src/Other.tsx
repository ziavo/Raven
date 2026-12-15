import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, Update } from "@tauri-apps/plugin-updater";
import { useEffect, useState } from "react";
import { send, State } from "./api";
import { Icon, Panel, Row, Toggle } from "./ui";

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
      <p className="panel-foot">These work everywhere, including in-game.</p>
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
