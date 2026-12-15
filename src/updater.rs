//! Checks GitHub Releases and installs updates, the same way the 1.x Tauri updater did:
//! `latest.json` from the latest release, an NSIS installer signed with the Raven minisign key.
//! Progress and results go into the `ui::Updates` global.

use crate::backend::{Msg, post};
use crate::ui::Updates;
use base64::Engine;
use gpui::{App, BorrowAppContext};
use minisign_verify::{PublicKey, Signature};
use std::io::Read;
use std::sync::Mutex;

const ENDPOINT: &str = "https://github.com/ziavo/Raven/releases/latest/download/latest.json";
const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDRFOTUzRTI5Q0UyRTM4MzEKUldReE9DN09LVDZWVGppUFpYM0prdkVZTzQyQlozRXUzb2F5cFVwZ2xqVmlZR0xIV3dBYTQzZWoK";

#[derive(Clone)]
struct Release {
    version: String,
    notes: String,
    url: String,
    signature: String,
}

static FOUND: Mutex<Option<Release>> = Mutex::new(None);

type Change = Box<dyn FnOnce(&mut Updates) + Send>;

/// Looks for a newer version in the background. `manual` shows "Checking…" and errors.
pub fn check(manual: bool, cx: &mut App) {
    if manual { apply(cx, Box::new(|u| u.status = "Checking…".into())); }
    work(cx, move |send| match latest() {
        Ok(Some(r)) => {
            let found = (r.version.clone(), r.notes.clone());
            *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
            send(Box::new(move |u| {
                u.available = Some(found);
                u.status.clear();
            }));
        }
        Ok(None) => send(Box::new(|u| u.status = "You're on the latest version".into())),
        Err(e) if manual => send(Box::new(move |u| u.status = format!("Couldn't check for updates: {e}"))),
        Err(_) => {}
    });
}

/// Downloads and runs the installer for the available version, then quits (the installer restarts Raven).
pub fn install(cx: &mut App) {
    let Some(r) = FOUND.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
    apply(cx, Box::new(|u| {
        u.busy = true;
        u.status = "Downloading…".into();
    }));
    work(cx, move |send| match download_and_run(&r, send) {
        Ok(()) => post(Msg::Quit),
        Err(e) => send(Box::new(move |u| {
            u.status = format!("Update failed: {e}");
            u.busy = false;
        })),
    });
}

fn apply(cx: &mut App, c: Change) {
    cx.update_global::<Updates, _>(|u, _| c(u));
    cx.refresh_windows();
}

/// Runs `f` on its own thread; the changes it sends are applied on the UI thread.
fn work(cx: &mut App, f: impl FnOnce(&dyn Fn(Change)) + Send + 'static) {
    let (tx, rx) = async_channel::unbounded::<Change>();
    std::thread::spawn(move || f(&|c| { let _ = tx.try_send(c); }));
    cx.spawn(async move |cx| {
        while let Ok(c) = rx.recv().await {
            cx.update(|cx| apply(cx, c));
        }
    })
    .detach();
}

fn agent() -> ureq::Agent {
    use ureq::tls::{TlsConfig, TlsProvider};
    ureq::Agent::config_builder().tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).build()).build().into()
}

fn latest() -> Result<Option<Release>, String> {
    let mut res = agent().get(ENDPOINT).call().map_err(|e| e.to_string())?;
    let j: serde_json::Value = serde_json::from_reader(res.body_mut().as_reader()).map_err(|e| e.to_string())?;
    let version = j["version"].as_str().unwrap_or("").trim_start_matches('v').to_string();
    let newer = semver::Version::parse(&version).map_err(|e| e.to_string())? > semver::Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
    if !newer { return Ok(None); }
    let p = &j["platforms"];
    let p = if p["windows-x86_64-nsis"].is_object() { &p["windows-x86_64-nsis"] } else { &p["windows-x86_64"] };
    let field = |k: &str| p[k].as_str().map(String::from).ok_or_else(|| "the release has no Windows installer".to_string());
    Ok(Some(Release { notes: j["notes"].as_str().unwrap_or("").into(), url: field("url")?, signature: field("signature")?, version }))
}

fn download_and_run(r: &Release, send: &dyn Fn(Change)) -> Result<(), String> {
    let mut res = agent().get(&r.url).call().map_err(|e| e.to_string())?;
    let total: usize = res.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(0);
    let mut body = res.body_mut().as_reader();
    let (mut data, mut buf, mut shown) = (Vec::new(), vec![0u8; 1 << 16], usize::MAX);
    loop {
        let n = body.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 { break; }
        data.extend_from_slice(&buf[..n]);
        let pct = if total > 0 { data.len() * 100 / total } else { 0 };
        if total > 0 && pct != shown {
            shown = pct;
            send(Box::new(move |u| u.status = format!("Downloading… {pct}%")));
        }
    }
    send(Box::new(|u| u.status = "Installing…".into()));
    verify(&data, &r.signature, &r.version)?;
    let path = std::env::temp_dir().join(format!("Raven_{}_x64-setup.exe", r.version));
    std::fs::write(&path, &data).map_err(|e| e.to_string())?;
    std::process::Command::new(&path).args(["/P", "/R"]).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// Same check as the Tauri updater: minisign signature by the Raven key, and the signed version must match.
fn verify(data: &[u8], signature: &str, version: &str) -> Result<(), String> {
    let text = |b64: &str| {
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|e| e.to_string())?;
        String::from_utf8(bytes).map_err(|e| e.to_string())
    };
    let key = PublicKey::decode(&text(PUBKEY)?).map_err(|e| e.to_string())?;
    let sig = Signature::decode(&text(signature)?).map_err(|e| e.to_string())?;
    key.verify(data, &sig, true).map_err(|_| "the download's signature is invalid".to_string())?;
    let signed = sig.trusted_comment().split('\t').find_map(|f| f.strip_prefix("version:"));
    if signed.is_some_and(|v| v.trim_start_matches('v') != version) { return Err("the download is signed for another version".into()); }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Network test against the published 1.3.0 release: `cargo test verify -- --ignored`.
    #[test]
    #[ignore]
    fn verify() {
        let base = "https://github.com/ziavo/Raven/releases/download/v1.3.0/Raven_1.3.0_x64-setup.exe";
        let mut res = super::agent().get(base).call().unwrap();
        let mut data = res.body_mut().with_config().limit(u64::MAX).read_to_vec().unwrap();
        let sig = super::agent().get(&format!("{base}.sig")).call().unwrap().body_mut().read_to_string().unwrap();
        assert!(super::verify(&data, &sig, "1.3.0").is_ok());
        assert!(super::verify(&data, &sig, "2.0.0").is_err());
        data[1000] ^= 1;
        assert!(super::verify(&data, &sig, "1.3.0").is_err());
    }
}
