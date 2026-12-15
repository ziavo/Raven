//! Release signing, in the format the 1.x Tauri updater verifies (same as `tauri signer sign` + tauri-action).
//!
//! `cargo run --release --example sign -- <setup.exe> <version> <download url> [notes]`
//! writes `<setup.exe>.sig` and `latest.json` next to the installer.
//! Key: `TAURI_SIGNING_PRIVATE_KEY` (the key text, or a path to it); password `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (default empty).

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, file, version, url, rest @ ..] = args.as_slice() else {
        panic!("usage: sign <setup.exe> <version> <download url> [notes]");
    };
    let notes = rest.first().map_or("See the commits for changes.", String::as_str);

    let key = std::env::var("TAURI_SIGNING_PRIVATE_KEY").expect("TAURI_SIGNING_PRIVATE_KEY is not set");
    let key = if Path::new(key.trim()).is_file() { std::fs::read_to_string(key.trim()).unwrap() } else { key };
    let key = String::from_utf8(STANDARD.decode(key.trim()).expect("key is not base64")).unwrap();
    let password = std::env::var("TAURI_SIGNING_PRIVATE_KEY_PASSWORD").unwrap_or_default();
    let sk = minisign::SecretKeyBox::from_string(&key).unwrap().into_secret_key(Some(password)).expect("wrong key password");

    let data = std::fs::read(file).unwrap();
    let name = Path::new(file).file_name().unwrap().to_string_lossy();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let trusted = format!("timestamp:{}\tfile:{name}\tversion:{version}", now.as_secs());
    let sig = minisign::sign(None, &sk, std::io::Cursor::new(&data), Some(&trusted), Some("signature from tauri secret key")).unwrap();
    let sig = STANDARD.encode(sig.to_string());
    std::fs::write(format!("{file}.sig"), &sig).unwrap();

    let platform = serde_json::json!({ "signature": sig, "url": url });
    let latest = serde_json::json!({
        "version": version,
        "notes": notes,
        "pub_date": rfc3339(now.as_millis() as u64),
        "platforms": { "windows-x86_64": platform, "windows-x86_64-nsis": platform },
    });
    let out = Path::new(file).with_file_name("latest.json");
    std::fs::write(&out, serde_json::to_string_pretty(&latest).unwrap()).unwrap();
    println!("wrote {file}.sig and {}", out.display());
}

/// `2026-12-15T04:15:04.597Z` from Unix milliseconds (civil-from-days, proleptic Gregorian).
fn rfc3339(ms: u64) -> String {
    let (secs, ms) = (ms / 1000, ms % 1000);
    let z = (secs / 86400) as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    let t = secs % 86400;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{ms:03}Z", t / 3600, t / 60 % 60, t % 60)
}

#[test]
fn date() {
    assert_eq!(rfc3339(1_797_308_104_597), "2026-12-15T04:15:04.597Z");
    assert_eq!(rfc3339(951_782_400_000), "2000-02-29T00:00:00.000Z");
}
