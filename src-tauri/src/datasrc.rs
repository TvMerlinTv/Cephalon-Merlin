//! Welche Version der Community-Daten gerade die neueste ist (WFCD warframe-items für Items und
//! Relikte, warframe-worldstate-data für Knoten- und Missionsnamen).
//!
//! Früher: Items über "@latest" (jsDelivr hält das bis zu einer Woche fest) und Namen fest auf einer
//! alten Version. Nach einem großen Warframe-Update (z. B. Update 45: Tau) fehlten neue Relikte,
//! Warframes und Knoten damit tagelang. Jetzt fragt die App jsDelivr nach der neuesten Version
//! derselben Hauptversion (kleine Antwort) und lädt die Daten neu, sobald es eine neuere gibt.
//!
//! Die Antwort wird 3 Stunden gemerkt. Danach wird im Hintergrund nachgefragt, die Aufrufer bekommen
//! solange den alten Stand – das Overlay wartet so nie auf das Netz.
use crate::net::{client, now_ms};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

pub const ITEMS: (&str, &str) = ("@wfcd/items", "1");
pub const WORLDSTATE: (&str, &str) = ("warframe-worldstate-data", "3");
/// Falls jsDelivr nicht antwortet (und noch nie geantwortet hat): diese Stände kennt die App sicher.
const FALLBACK: [(&str, &str); 2] = [("@wfcd/items", "1.1276.54"), ("warframe-worldstate-data", "3.21.2")];
const CHECK_MS: i64 = 3 * 60 * 60 * 1000;

static LATEST: Mutex<Option<HashMap<String, (i64, String)>>> = Mutex::new(None);

fn cached(pkg: &str) -> Option<(i64, String)> {
    LATEST.lock().ok()?.as_ref()?.get(pkg).cloned()
}

fn remember(pkg: &str, version: &str) {
    if let Ok(mut g) = LATEST.lock() {
        g.get_or_insert_with(HashMap::new).insert(pkg.to_string(), (now_ms(), version.to_string()));
    }
}

/// Nur gültige Versionsnummern derselben Hauptversion (Schutz vor unerwarteten Antworten).
fn valid(version: &str, major: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() == 3 && parts[0] == major && parts.iter().all(|p| !p.is_empty() && p.len() <= 6 && p.chars().all(|c| c.is_ascii_digit()))
}

async fn fetch(pkg: &str, major: &str) -> Option<String> {
    let url = format!("https://data.jsdelivr.com/v1/packages/npm/{pkg}/resolved?specifier={major}");
    let res = client().get(&url).timeout(Duration::from_secs(5)).send().await.ok()?;
    if !res.status().is_success() {
        return None;
    }
    let v: Value = res.json().await.ok()?;
    v["version"].as_str().filter(|s| valid(s, major)).map(String::from)
}

/// Neueste bekannte Version. Erster Aufruf wartet kurz auf jsDelivr, danach nie mehr.
pub async fn latest((pkg, major): (&str, &str)) -> String {
    if let Some((at, v)) = cached(pkg) {
        if now_ms() - at > CHECK_MS {
            // im Hintergrund nachfragen; bis dahin gilt der bekannte Stand
            remember(pkg, &v); // verhindert, dass mehrere Aufrufe gleichzeitig nachfragen
            let (p, m, old) = (pkg.to_string(), major.to_string(), v.clone());
            tauri::async_runtime::spawn(async move {
                if let Some(n) = fetch(&p, &m).await {
                    if n != old {
                        crate::logger::info("data", format!("Neue Daten verfügbar: {p} {n}"));
                    }
                    remember(&p, &n);
                }
            });
        }
        return v;
    }
    match fetch(pkg, major).await {
        Some(v) => {
            remember(pkg, &v);
            v
        }
        None => {
            let v = FALLBACK.iter().find(|f| f.0 == pkg).map(|f| f.1).unwrap_or("latest").to_string();
            // in 10 Minuten erneut versuchen statt erst in 3 Stunden
            if let Ok(mut g) = LATEST.lock() {
                g.get_or_insert_with(HashMap::new).insert(pkg.to_string(), (now_ms() - CHECK_MS + 10 * 60 * 1000, v.clone()));
            }
            v
        }
    }
}

/// Bekannte Stände für die Diagnose.
pub fn known() -> Value {
    let g = LATEST.lock().ok();
    let map = g.as_ref().and_then(|g| g.as_ref());
    serde_json::json!({
        "items": map.and_then(|m| m.get(ITEMS.0)).map(|v| v.1.clone()),
        "worldstate": map.and_then(|m| m.get(WORLDSTATE.0)).map(|v| v.1.clone()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_plain_versions_of_the_same_major() {
        assert!(valid("1.1276.54", "1"));
        assert!(valid("3.21.2", "3"));
        assert!(!valid("4.0.0", "3"));
        assert!(!valid("3.21", "3"));
        assert!(!valid("3.21.2-beta", "3"));
        assert!(!valid("3.21.2/../x", "3"));
        assert!(!valid("", "3"));
    }
}
