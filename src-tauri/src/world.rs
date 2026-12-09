//! Weltstatus direkt vom offiziellen Warframe-Weltstatus (api.warframe.com): Spalten, Void-Stürme,
//! Baro, Zyklen von Erde/Cetus/Vallis/Cambion, Sortie, Archon-Jagd, Nightwave.
//! Gleiches Ausgabeformat wie electron/world.cjs. Neu: Der Rust-Teil lädt ihn jede Minute selbst
//! und schickt ihn an alle Fenster ("world") – die Oberfläche muss nichts mehr abfragen.
use crate::net::{client, err_text, now_ms};
use serde_json::{json, Map, Value};
use std::path::Path;
use std::sync::Mutex as StdMutex;
use tokio::sync::Mutex;

const WORLDSTATE: &str = "https://api.warframe.com/cdn/worldState.php";
// Namen für Knoten ("SolNode84" -> "Nereid (Neptune)") und Missionstypen (WFCD, Open Source)
/// Knoten-, Missions- und Sortie-Namen; Version kommt aus datasrc.rs (neueste 3.x).
fn names_url(version: &str) -> String {
    format!("https://cdn.jsdelivr.net/npm/{}@{version}/dist/data/", crate::datasrc::WORLDSTATE.0)
}
const NAMES_TTL_MS: i64 = 7 * 24 * 60 * 60 * 1000;

const TIERS: [(&str, &str, u8); 6] = [
    ("VoidT1", "Lith", 1),
    ("VoidT2", "Meso", 2),
    ("VoidT3", "Neo", 3),
    ("VoidT4", "Axi", 4),
    ("VoidT5", "Requiem", 5),
    ("VoidT6", "Omnia", 6),
];

static NAMES_CACHE: Mutex<Option<Value>> = Mutex::const_new(None);
static LATEST: StdMutex<Option<Value>> = StdMutex::new(None);

pub fn latest() -> Option<Value> {
    LATEST.lock().ok()?.clone()
}

async fn get_json(url: &str) -> Result<Value, String> {
    // Ein zweiter Versuch, falls der Server eine ruhende Verbindung geschlossen hat ("error sending request")
    let res = match client().get(url).send().await {
        Ok(r) => r,
        Err(e) if e.is_request() || e.is_connect() => {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            client().get(url).send().await.map_err(err_text)?
        }
        Err(e) => return Err(err_text(e)),
    };
    crate::net::set_online(true); // Server erreichbar
    if !res.status().is_success() {
        return Err(format!("HTTP {} für {url}", res.status().as_u16()));
    }
    res.json().await.map_err(err_text)
}

async fn names(data: &Path) -> Value {
    let mut slot = NAMES_CACHE.lock().await;
    let file = data.join("cache").join("worldstate-names.json");
    if slot.is_none() {
        // Auch den Cache der Electron-Version (im Datenordner) akzeptieren
        let read = |p: &Path| std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
        *slot = read(&file).or_else(|| read(&data.join("worldstate-names.json")));
    }
    // Neu laden, sobald es eine neuere Datenversion gibt (neue Knoten nach einem Warframe-Update)
    let source = crate::datasrc::latest(crate::datasrc::WORLDSTATE).await;
    let fresh = slot.as_ref().is_some_and(|n| {
        now_ms() - n["ts"].as_i64().unwrap_or(0) < NAMES_TTL_MS
            && n.get("sortie").is_some()
            && n.get("lang").is_some()
            && n["source"].as_str() == Some(source.as_str())
    });
    if fresh {
        return slot.clone().unwrap_or_default();
    }
    let fetched = async {
        let base = names_url(&source);
        let urls = ["solNodes", "missionTypes", "sortieData", "languages"].map(|n| format!("{base}{n}.json"));
        let (nodes, missions, sortie, langs) =
            tokio::try_join!(get_json(&urls[0]), get_json(&urls[1]), get_json(&urls[2]), get_json(&urls[3]))?;
        // Texte aus languages.json (Nightwave, Items der Invasionen, Darvo, Events, Archimedea).
        // Schlüssel klein geschrieben – die Datei mischt "/Lotus/…" und "/lotus/…".
        let lang: Map<String, Value> = langs
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| (k.to_lowercase(), json!({ "value": v["value"], "desc": v["desc"] })))
            .collect();
        Ok::<Value, String>(json!({
            "ts": now_ms(),
            "source": source,
            "nodes": nodes,
            "missions": missions,
            "sortie": { "bosses": sortie["bosses"], "modifiers": sortie["modifierTypes"], "descriptions": sortie["modifierDescriptions"] },
            "lang": lang,
        }))
    }
    .await;
    match fetched {
        Ok(n) => {
            let _ = std::fs::create_dir_all(file.parent().unwrap_or(data));
            let _ = crate::paths::write_atomic(&file, &n.to_string());
            *slot = Some(n.clone());
            n
        }
        // Offline: alten Cache nehmen, sonst ohne Namen (dann stehen die Roh-IDs da)
        Err(e) => {
            crate::logger::warn("world", format!("Namen nicht geladen: {e}"));
            slot.clone().unwrap_or_else(|| json!({ "nodes": {}, "missions": {}, "sortie": {}, "lang": {} }))
        }
    }
}

fn ms(d: &Value) -> i64 {
    let v = &d["$date"]["$numberLong"];
    v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_i64()).unwrap_or(0)
}

/// ISO-Zeit (UTC) für die Oberfläche.
fn iso(t: i64) -> String {
    let secs = t.div_euclid(1000);
    let millis = t.rem_euclid(1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z", rem / 3600, (rem % 3600) / 60, rem % 60)
}

fn cycle(state: &str, from: i64, to: i64) -> Value {
    json!({ "state": state, "activation": iso(from), "expiry": iso(to) })
}

// Erde: 4 Std. Tag, 4 Std. Nacht, Wechsel zu jeder vollen 4. UTC-Stunde (00:00 beginnt ein Tag)
fn earth_cycle(now: i64) -> Value {
    let len = 4 * 3_600_000;
    let slot = now.div_euclid(len);
    cycle(if slot % 2 == 0 { "day" } else { "night" }, slot * len, (slot + 1) * len)
}

// Cetus: 150 Min. (100 Tag + 50 Nacht); das Cetus-Kopfgeld endet genau mit der Nacht.
fn cetus_cycle(bounty_end: i64, now: i64) -> Value {
    let len = 150 * 60_000;
    let night = 50 * 60_000;
    let mut end = if bounty_end > 0 { bounty_end } else { now };
    while end <= now {
        end += len;
    }
    while end - len > now {
        end -= len;
    }
    let night_start = end - night;
    if now < night_start {
        cycle("day", end - len, night_start)
    } else {
        cycle("night", night_start, end)
    }
}

// Orb Vallis: 1600 s (400 s warm, 1200 s kalt), gleichbleibend seit dem 10.11.2018 08:13:48 UTC
fn vallis_cycle(now: i64) -> Value {
    let start: i64 = 1_541_837_628_000;
    let (lp, warm) = (1_600_000, 400_000);
    let loop_start = now - (now - start).rem_euclid(lp);
    if now - loop_start < warm {
        cycle("warm", loop_start, loop_start + warm)
    } else {
        cycle("cold", loop_start + warm, loop_start + lp)
    }
}

/// "SORTIE_MODIFIER_LOW_ENERGY" -> "Low Energy" (falls kein Name bekannt)
fn humanize(s: &str, prefix: &str) -> String {
    let s = s.strip_prefix(prefix).unwrap_or(s).replace('_', " ");
    let mut spaced = String::new();
    let mut prev_lower = false;
    for c in s.chars() {
        if prev_lower && (c.is_ascii_uppercase() || c.is_ascii_digit()) {
            spaced.push(' ');
        }
        prev_lower = c.is_ascii_lowercase();
        spaced.push(c);
    }
    spaced
        .to_lowercase()
        .split_whitespace()
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Knoten, den die Namensdaten (noch) nicht kennen – z. B. direkt nach einem Warframe-Update.
/// "TauNode155" -> "Tau-System (155)", sonst die Roh-ID.
fn unknown_node(id: &str) -> String {
    match id.strip_prefix("TauNode") {
        Some(n) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => format!("Tau-System ({n})"),
        _ => id.to_string(),
    }
}

/// Missionstyp, den die Namensdaten (noch) nicht kennen: "MT_VOID_CASCADE" -> "Void Cascade".
fn unknown_mission(mt: &str) -> String {
    let rest = mt.strip_prefix("MT_").unwrap_or(mt);
    if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return mt.to_string();
    }
    rest.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c.flat_map(char::to_lowercase)).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Eintrag aus languages.json ({ value, desc }); Schlüssel ohne Rücksicht auf Groß/klein.
fn lang<'a>(names: &'a Value, key: &str) -> Option<&'a Value> {
    let e = names["lang"].get(key.to_lowercase())?;
    e["value"].is_string().then_some(e)
}

/// Anzeigename eines Items aus dem Weltstatus ("/Lotus/Types/Recipes/Components/OrokinCatalystBlueprint"
/// -> "Orokin Catalyst Blueprint"). Der Laden nennt Dinge "/Lotus/StoreItems/…", die Belohnungen nicht.
pub fn item_name(names: &Value, path: &str) -> String {
    let lower = path.to_lowercase();
    let alt = match lower.strip_prefix("/lotus/storeitems/") {
        Some(rest) => format!("/lotus/{rest}"),
        None => lower.replacen("/lotus/", "/lotus/storeitems/", 1),
    };
    [lower.as_str(), alt.as_str()]
        .iter()
        .find_map(|k| lang(names, k).and_then(|e| e["value"].as_str()))
        .map(String::from)
        .unwrap_or_else(|| humanize(path.rsplit('/').next().unwrap_or(path), ""))
}

/// "FC_GRINEER" -> "Grineer"
fn faction(f: &str) -> String {
    match f {
        "FC_GRINEER" => "Grineer".into(),
        "FC_CORPUS" => "Corpus".into(),
        "FC_INFESTATION" => "Infested".into(),
        "FC_OROKIN" => "Corrupted".into(),
        "FC_SENTIENT" => "Sentient".into(),
        "FC_NARMER" => "Narmer".into(),
        "FC_MITW" => "The Murmur".into(),
        "FC_TECHROT" => "Techrot".into(),
        "FC_SCALDRA" => "Scaldra".into(),
        "" => String::new(),
        other => humanize(other, "FC_"),
    }
}

/// Name aus dem Circuit-Plan: "AckAndBrunt" -> "Ack & Brunt"
fn circuit_name(id: &str) -> String {
    humanize(id, "").replace(" And ", " & ")
}

fn oid(v: &Value, fallback: impl FnOnce() -> String) -> String {
    v["_id"]["$oid"].as_str().map(String::from).unwrap_or_else(fallback)
}

pub fn parse(ws: &Value, names: &Value, now: i64) -> Value {
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let node = |id: &Value| names["nodes"][id.as_str().unwrap_or("")]["value"].as_str().map(String::from).unwrap_or_else(|| unknown_node(&s(id)));
    let node_type = |id: &Value| s(&names["nodes"][id.as_str().unwrap_or("")]["type"]);
    let mission = |mt: &Value, id: &Value| {
        let m = s(&names["missions"][mt.as_str().unwrap_or("")]["value"]);
        if !m.is_empty() {
            m
        } else if !node_type(id).is_empty() {
            node_type(id)
        } else {
            unknown_mission(&s(mt))
        }
    };
    let tier = |key: &Value| TIERS.iter().find(|t| Some(t.0) == key.as_str());
    let list = |key: &str| ws[key].as_array().cloned().unwrap_or_default();

    let mut fissures: Vec<Value> = list("ActiveMissions")
        .iter()
        .filter(|m| ms(&m["Expiry"]) > now)
        .filter_map(|m| {
            let t = tier(&m["Modifier"])?;
            Some(json!({
                "id": oid(m, || format!("{}{}", s(&m["Node"]), ms(&m["Activation"]))),
                "tier": t.1, "tierNum": t.2,
                "missionType": mission(&m["MissionType"], &m["Node"]),
                "node": node(&m["Node"]),
                "isHard": m["Hard"].as_bool().unwrap_or(false),
                "isStorm": false,
                "activation": iso(ms(&m["Activation"])), "expiry": iso(ms(&m["Expiry"])),
            }))
        })
        .collect();
    fissures.extend(list("VoidStorms").iter().filter(|m| ms(&m["Expiry"]) > now).filter_map(|m| {
        let t = tier(&m["ActiveMissionTier"])?;
        let nt = node_type(&m["Node"]);
        Some(json!({
            "id": oid(m, || format!("{}{}", s(&m["Node"]), ms(&m["Activation"]))),
            "tier": t.1, "tierNum": t.2,
            "missionType": if nt.is_empty() { "Railjack".to_string() } else { nt },
            "node": node(&m["Node"]),
            "isHard": false, "isStorm": true,
            "activation": iso(ms(&m["Activation"])), "expiry": iso(ms(&m["Expiry"])),
        }))
    }));

    let bounty_end = list("SyndicateMissions").iter().find(|x| x["Tag"] == "CetusSyndicate").map(|b| ms(&b["Expiry"])).unwrap_or(0);
    let cetus = cetus_cycle(bounty_end, now);
    let mut cambion = cetus.clone();
    cambion["state"] = json!(if cetus["state"] == "day" { "fass" } else { "vome" });
    let baro = list("VoidTraders").first().map(|t| {
        json!({ "activation": iso(ms(&t["Activation"])), "expiry": iso(ms(&t["Expiry"])), "location": node(&t["Node"]), "items": baro_items(t) })
    });

    let bosses = &names["sortie"]["bosses"];
    let sortie = list("Sorties").iter().find(|x| ms(&x["Expiry"]) > now).map(|x| {
        let boss = &bosses[x["Boss"].as_str().unwrap_or("")];
        json!({
            "id": oid(x, || ms(&x["Activation"]).to_string()),
            "boss": boss["name"].as_str().map(String::from).unwrap_or_else(|| humanize(&s(&x["Boss"]), "SORTIE_BOSS_")),
            "faction": s(&boss["faction"]),
            "activation": iso(ms(&x["Activation"])), "expiry": iso(ms(&x["Expiry"])),
            "missions": x["Variants"].as_array().into_iter().flatten().map(|v| {
                let mt = s(&v["modifierType"]);
                json!({
                    "missionType": mission(&v["missionType"], &v["node"]),
                    "node": node(&v["node"]),
                    "modifier": names["sortie"]["modifiers"][&mt].as_str().map(String::from).unwrap_or_else(|| humanize(&mt, "SORTIE_MODIFIER_")),
                    "modifierDesc": s(&names["sortie"]["descriptions"][&mt]),
                })
            }).collect::<Vec<_>>(),
        })
    });
    let archon = list("LiteSorties").iter().find(|x| ms(&x["Expiry"]) > now).map(|x| {
        let b = s(&x["Boss"]);
        let shard = match b.as_str() {
            "SORTIE_BOSS_AMAR" => json!("crimson"),
            "SORTIE_BOSS_NIRA" => json!("amber"),
            "SORTIE_BOSS_BOREAL" => json!("azure"),
            _ => Value::Null,
        };
        json!({
            "id": oid(x, || ms(&x["Activation"]).to_string()),
            "boss": bosses[&b]["name"].as_str().map(String::from).unwrap_or_else(|| humanize(&b, "SORTIE_BOSS_")),
            "shard": shard,
            "activation": iso(ms(&x["Activation"])), "expiry": iso(ms(&x["Expiry"])),
            "missions": x["Missions"].as_array().into_iter().flatten().map(|m| json!({
                "missionType": mission(&m["missionType"], &m["node"]), "node": node(&m["node"]),
            })).collect::<Vec<_>>(),
        })
    });
    let n = &ws["SeasonInfo"];
    let nightwave = (ms(&n["Expiry"]) > now).then(|| {
        let challenges: Vec<Value> = n["ActiveChallenges"].as_array().into_iter().flatten().filter(|c| ms(&c["Expiry"]) > now).map(|c| {
            let ch = s(&c["Challenge"]);
            let kind = if c["Daily"].as_bool().unwrap_or(false) { "daily" } else if ch.to_lowercase().contains("weeklyhard") { "elite" } else { "weekly" };
            let tr = lang(names, &ch).unwrap_or(&names["challenges"][ch.to_lowercase()]);
            let last = ch.rsplit('/').next().unwrap_or("");
            let short = ["SeasonWeeklyHardPermanent", "SeasonWeeklyHard", "SeasonWeeklyPermanent", "SeasonWeekly", "SeasonDailyPermanent", "SeasonDaily"]
                .iter().find_map(|p| last.strip_prefix(p)).unwrap_or(last);
            json!({
                "id": oid(c, || ch.clone()),
                "kind": kind,
                "title": tr["value"].as_str().map(String::from).unwrap_or_else(|| humanize(short, "")),
                "desc": s(&tr["desc"]),
                "standing": match kind { "daily" => 1000, "weekly" => 4500, _ => 7000 },
                "activation": iso(ms(&c["Activation"])), "expiry": iso(ms(&c["Expiry"])),
            })
        }).collect();
        json!({
            "season": n["Season"], "phase": n["Phase"], "tag": n["AffiliationTag"],
            "activation": iso(ms(&n["Activation"])), "expiry": iso(ms(&n["Expiry"])),
            "challenges": challenges,
        })
    });

    // ---------- Invasionen ----------
    // Fortschritt wie bei WFCD: (1 + Count/Goal) * 50 = Anteil der Angreifer
    let reward_list = |r: &Value| -> Vec<Value> {
        let counted = r["countedItems"].as_array().into_iter().flatten().map(|c| (s(&c["ItemType"]), c["ItemCount"].as_i64().unwrap_or(1)));
        let single = r["items"].as_array().into_iter().flatten().map(|i| (s(i), 1));
        counted
            .chain(single)
            .filter(|(p, _)| !p.is_empty())
            .map(|(p, n)| json!({ "id": p, "name": item_name(names, &p), "count": n, "rare": !p.contains("/Research/") }))
            .collect()
    };
    let invasions: Vec<Value> = list("Invasions")
        .iter()
        .filter(|x| !x["Completed"].as_bool().unwrap_or(false))
        .filter_map(|x| {
            let goal = x["Goal"].as_f64().filter(|g| *g > 0.0)?;
            let count = x["Count"].as_f64().unwrap_or(0.0);
            if count.abs() >= goal {
                return None;
            }
            let completion = ((1.0 + count / goal) * 50.0).clamp(0.0, 100.0);
            Some(json!({
                "id": oid(x, || s(&x["Node"])),
                "node": node(&x["Node"]),
                "attacker": faction(&s(&x["Faction"])),
                "defender": faction(&s(&x["DefenderFaction"])),
                "attackerReward": reward_list(&x["AttackerReward"]),
                "defenderReward": reward_list(&x["DefenderReward"]),
                "completion": (completion * 10.0).round() / 10.0,
                "activation": iso(ms(&x["Activation"])),
            }))
        })
        .collect();

    // ---------- Darvos Tagesangebot ----------
    let deal = list("DailyDeals").iter().find(|d| ms(&d["Expiry"]) > now).map(|d| {
        let id = s(&d["StoreItem"]);
        json!({
            "id": id.replacen("/Lotus/StoreItems/", "/Lotus/", 1),
            "item": item_name(names, &id),
            "price": d["SalePrice"], "original": d["OriginalPrice"], "discount": d["Discount"],
            "sold": d["AmountSold"], "total": d["AmountTotal"],
            "expiry": iso(ms(&d["Expiry"])),
        })
    });

    // ---------- The Circuit (Duviri) ----------
    let circuit = list("EndlessXpSchedule").iter().find(|c| ms(&c["Expiry"]) > now).map(|c| {
        let pick = |cat: &str| -> Vec<String> {
            c["CategoryChoices"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|x| x["Category"] == cat)
                .and_then(|x| x["Choices"].as_array())
                .into_iter()
                .flatten()
                .filter_map(|n| n.as_str().map(circuit_name))
                .collect()
        };
        json!({ "normal": pick("EXC_NORMAL"), "hard": pick("EXC_HARD"), "expiry": iso(ms(&c["Expiry"])) })
    });

    // ---------- Archimedea (Deep / Temporal) ----------
    let named = |key: &str| -> Value {
        match lang(names, key) {
            Some(e) => json!({ "name": e["value"], "desc": e["desc"].as_str().unwrap_or("") }),
            None => json!({ "name": humanize(key, ""), "desc": "" }),
        }
    };
    let archimedea: Vec<Value> = list("Conquests")
        .iter()
        .filter(|c| ms(&c["Expiry"]) > now)
        .map(|c| {
            let kind = match c["Type"].as_str() {
                Some("CT_LAB") => "deep",
                Some("CT_HEX") => "temporal",
                _ => "other",
            };
            let missions: Vec<Value> = c["Missions"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|m| {
                    let diff = |t: &str| m["difficulties"].as_array().into_iter().flatten().find(|d| d["type"] == t).cloned().unwrap_or(Value::Null);
                    let (normal, hard) = (diff("CD_NORMAL"), diff("CD_HARD"));
                    let risks = |d: &Value| d["risks"].as_array().into_iter().flatten().filter_map(Value::as_str).map(named).collect::<Vec<_>>();
                    let deviation = normal["deviation"].as_str().or(hard["deviation"].as_str()).map(named);
                    json!({
                        "missionType": mission(&m["missionType"], &Value::Null),
                        "faction": faction(&s(&m["faction"])),
                        "deviation": deviation,
                        "risks": risks(&normal),
                        "hardRisks": risks(&hard),
                    })
                })
                .collect();
            let variables: Vec<Value> = c["Variables"].as_array().into_iter().flatten().filter_map(Value::as_str).map(named).collect();
            json!({ "kind": kind, "expiry": iso(ms(&c["Expiry"])), "missions": missions, "variables": variables })
        })
        .collect();

    // ---------- Events (Gemeinschafts-Ziele) ----------
    let events: Vec<Value> = list("Goals")
        .iter()
        .filter(|g| ms(&g["Expiry"]) > now)
        .filter_map(|g| {
            let name = lang(names, &s(&g["Desc"]))?["value"].as_str()?.to_string();
            let goal = g["Goal"].as_f64().unwrap_or(0.0);
            let progress = g["HealthPct"].as_f64().or_else(|| (goal > 0.0).then(|| g["Count"].as_f64().unwrap_or(0.0) / goal));
            let node_id = s(&g["Node"]);
            Some(json!({
                "id": oid(g, || name.clone()),
                "name": name,
                "tooltip": lang(names, &s(&g["ToolTip"])).and_then(|e| e["value"].as_str()).unwrap_or(""),
                "node": if node_id.is_empty() { Value::Null } else { json!(node(&g["Node"])) },
                "progress": progress.map(|p| (p.clamp(0.0, 1.0) * 1000.0).round() / 10.0),
                "rewards": reward_list(&g["Reward"]),
                "activation": iso(ms(&g["Activation"])), "expiry": iso(ms(&g["Expiry"])),
            }))
        })
        .collect();

    let time = ws["Time"].as_i64().map(|t| t * 1000).unwrap_or(now);
    json!({
        "invasions": invasions,
        "deal": deal,
        "circuit": circuit,
        "archimedea": archimedea,
        "events": events,
        "time": iso(time),
        "earth": earth_cycle(now),
        "cetus": cetus,
        "vallis": vallis_cycle(now),
        "cambion": cambion,
        "baro": baro,
        "fissures": fissures,
        "sortie": sortie,
        "archon": archon,
        "nightwave": nightwave,
    })
}

/// Weltstatus laden. Offline: den zuletzt geladenen Rohstand (cache/worldstate.json) mit der
/// aktuellen Zeit neu auswerten – Zyklen stimmen dann weiter, abgelaufene Einträge fallen weg.
/// Das Ergebnis hat dann "dataAt" (Zeit des Rohstands) und "offline": true.
pub async fn fetch(data: &Path) -> Result<Value, String> {
    let (ws, names) = tokio::join!(get_json(WORLDSTATE), names(data));
    let raw_file = data.join("cache").join("worldstate.json");
    let (ws, data_at, offline) = match ws {
        Ok(ws) => {
            let _ = std::fs::create_dir_all(raw_file.parent().unwrap_or(data));
            let _ = crate::paths::write_atomic(&raw_file, &json!({ "at": now_ms(), "ws": ws }).to_string());
            (ws, now_ms(), false)
        }
        Err(e) => {
            let cached = std::fs::read_to_string(&raw_file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
            match cached {
                Some(c) if c["ws"].is_object() => (c["ws"].clone(), c["at"].as_i64().unwrap_or(0), true),
                _ => return Err(e),
            }
        }
    };
    let mut parsed = tauri::async_runtime::spawn_blocking(move || parse(&ws, &names, now_ms()))
        .await
        .map_err(|e| e.to_string())?;
    parsed["dataAt"] = json!(data_at);
    parsed["offline"] = json!(offline);
    if let Ok(mut l) = LATEST.lock() {
        *l = Some(parsed.clone());
    }
    Ok(parsed)
}

/// Baros Angebot (nur gefüllt, solange er da ist): Spiel-ID, Ducats und Credits je Angebot.
/// Der Laden nennt die Dinge "/Lotus/StoreItems/…" – ohne "StoreItems/" ist es die ID aus dem Inventar.
fn baro_items(trader: &Value) -> Vec<Value> {
    trader["Manifest"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let id = m["ItemType"].as_str()?.replacen("/Lotus/StoreItems/", "/Lotus/", 1);
            Some(json!({ "id": id, "ducats": m["PrimePrice"].as_i64().unwrap_or(0), "credits": m["RegularPrice"].as_i64().unwrap_or(0) }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_tau_nodes_and_missions_stay_readable() {
        assert_eq!(unknown_node("TauNode155"), "Tau-System (155)");
        assert_eq!(unknown_node("SolNode12"), "SolNode12");
        assert_eq!(unknown_node("TauNode"), "TauNode");
        assert_eq!(unknown_mission("MT_VOID_CASCADE"), "Void Cascade");
        assert_eq!(unknown_mission("MT_RACKET"), "Racket");
        assert_eq!(unknown_mission("<b>"), "<b>");
        // Fissur auf einem unbekannten Tau-Knoten: lesbar statt Roh-ID
        let ws = json!({ "ActiveMissions": [{ "_id": { "$oid": "a" }, "Node": "TauNode104", "MissionType": "MT_VOID_CASCADE", "Modifier": "VoidT6",
            "Activation": { "$date": { "$numberLong": "0" } }, "Expiry": { "$date": { "$numberLong": "9999999999999" } } }] });
        let w = parse(&ws, &json!({ "nodes": {}, "missions": {}, "sortie": {}, "challenges": {} }), 1000);
        assert_eq!(w["fissures"][0]["node"], "Tau-System (104)");
        assert_eq!(w["fissures"][0]["missionType"], "Void Cascade");
        assert_eq!(w["fissures"][0]["tier"], "Omnia");
    }

    #[test]
    fn invasions_deal_circuit_archimedea_and_events() {
        let d = |n: i64| json!({ "$date": { "$numberLong": n.to_string() } });
        let names = json!({ "nodes": {}, "missions": { "MT_DEFENSE": { "value": "Defense" } }, "sortie": {}, "lang": {
            "/lotus/storeitems/types/recipes/components/orokincatalystblueprint": { "value": "Orokin Catalyst Blueprint" },
            "/lotus/storeitems/types/items/miscitems/utilityunlocker": { "value": "Exilus Warframe Adapter" },
            "/lotus/language/g1quests/heatfissureseventname": { "value": "Thermia Fractures" },
            "lostintranslation": { "value": "Glyph Inflation", "desc": "Twice as many glyphs." },
        } });
        let ws = json!({
            "Invasions": [
                { "_id": { "$oid": "i1" }, "Node": "SolNode189", "Faction": "FC_CORPUS", "DefenderFaction": "FC_GRINEER", "Count": -28800, "Goal": 72000, "Completed": false,
                  "AttackerReward": { "countedItems": [{ "ItemType": "/Lotus/Types/Recipes/Components/OrokinCatalystBlueprint", "ItemCount": 1 }] },
                  "DefenderReward": { "countedItems": [{ "ItemType": "/Lotus/Types/Items/Research/EnergyComponent", "ItemCount": 3 }] }, "Activation": d(0) },
                { "_id": { "$oid": "i2" }, "Node": "SolNode1", "Count": 5, "Goal": 5, "Completed": false },
                { "_id": { "$oid": "i3" }, "Node": "SolNode2", "Count": 0, "Goal": 5, "Completed": true },
            ],
            "DailyDeals": [{ "StoreItem": "/Lotus/StoreItems/Types/Items/MiscItems/UtilityUnlocker", "SalePrice": 14, "OriginalPrice": 20, "Discount": 30, "AmountSold": 5, "AmountTotal": 125, "Expiry": d(9_999_999_999_999) }],
            "EndlessXpSchedule": [{ "Expiry": d(9_999_999_999_999), "CategoryChoices": [
                { "Category": "EXC_NORMAL", "Choices": ["Loki", "Mag"] }, { "Category": "EXC_HARD", "Choices": ["AckAndBrunt", "NamiSolo"] } ] }],
            "Conquests": [{ "Type": "CT_LAB", "Expiry": d(9_999_999_999_999), "Variables": ["Gearless"], "Missions": [{ "faction": "FC_MITW", "missionType": "MT_DEFENSE",
                "difficulties": [{ "type": "CD_NORMAL", "deviation": "LostInTranslation", "risks": ["AntiMaterialWeapons"] }, { "type": "CD_HARD", "deviation": "LostInTranslation", "risks": ["AntiMaterialWeapons", "Voidburst"] }] }] }],
            "Goals": [
                { "_id": { "$oid": "g1" }, "Desc": "/Lotus/Language/G1Quests/HeatFissuresEventName", "HealthPct": 0.14, "Expiry": d(9_999_999_999_999), "Activation": d(0),
                  "Reward": { "items": ["/Lotus/StoreItems/Types/Items/MiscItems/UtilityUnlocker"] } },
                { "Desc": "/Lotus/Language/Unknown", "Expiry": d(9_999_999_999_999) },
            ],
        });
        let w = parse(&ws, &names, 1000);
        let inv = w["invasions"].as_array().unwrap();
        assert_eq!(inv.len(), 1, "fertige und abgeschlossene Invasionen fallen weg");
        assert_eq!(inv[0]["attacker"], "Corpus");
        assert_eq!(inv[0]["defender"], "Grineer");
        assert_eq!(inv[0]["completion"], 30.0);
        assert_eq!(inv[0]["attackerReward"][0]["name"], "Orokin Catalyst Blueprint");
        assert_eq!(inv[0]["attackerReward"][0]["rare"], true);
        assert_eq!(inv[0]["defenderReward"][0]["name"], "Energy Component");
        assert_eq!(inv[0]["defenderReward"][0]["rare"], false);
        assert_eq!(w["deal"]["item"], "Exilus Warframe Adapter");
        assert_eq!(w["deal"]["id"], "/Lotus/Types/Items/MiscItems/UtilityUnlocker");
        assert_eq!(w["circuit"]["normal"], json!(["Loki", "Mag"]));
        assert_eq!(w["circuit"]["hard"], json!(["Ack & Brunt", "Nami Solo"]));
        let a = &w["archimedea"][0];
        assert_eq!(a["kind"], "deep");
        assert_eq!(a["missions"][0]["missionType"], "Defense");
        assert_eq!(a["missions"][0]["faction"], "The Murmur");
        assert_eq!(a["missions"][0]["deviation"]["name"], "Glyph Inflation");
        assert_eq!(a["missions"][0]["hardRisks"].as_array().unwrap().len(), 2);
        assert_eq!(a["variables"][0]["name"], "Gearless");
        let ev = w["events"].as_array().unwrap();
        assert_eq!(ev.len(), 1, "Ziele ohne bekannten Namen werden nicht gezeigt");
        assert_eq!(ev[0]["name"], "Thermia Fractures");
        assert_eq!(ev[0]["progress"], 14.0);
        assert_eq!(ev[0]["rewards"][0]["name"], "Exilus Warframe Adapter");
    }

    #[test]
    fn baro_items_use_inventory_ids() {
        let t = json!({ "Manifest": [
            { "ItemType": "/Lotus/StoreItems/Upgrades/Mods/Pistol/Expert/WeaponRecoilReductionModExpert", "PrimePrice": 300, "RegularPrice": 220000 },
            { "PrimePrice": 1 },
        ] });
        let items = baro_items(&t);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["id"], "/Lotus/Upgrades/Mods/Pistol/Expert/WeaponRecoilReductionModExpert");
        assert_eq!(items[0]["ducats"], 300);
        assert!(baro_items(&json!({})).is_empty());
    }

    const MIN: i64 = 60_000;
    const H: i64 = 60 * MIN;

    #[test]
    fn earth_switches_every_4_hours() {
        let day = earth_cycle(0);
        assert_eq!((day["state"].as_str(), day["expiry"].as_str()), (Some("day"), Some("1970-01-01T04:00:00.000Z")));
        // Genau an der Grenze beginnt schon der nächste Abschnitt
        assert_eq!(earth_cycle(4 * H)["state"], "night");
        assert_eq!(earth_cycle(4 * H - 1)["state"], "day");
        assert_eq!(earth_cycle(8 * H)["state"], "day");
    }

    #[test]
    fn cetus_night_is_last_50_minutes_before_bounty_end() {
        let end = 1_794_000_000_000;
        let c = cetus_cycle(end, end - 60 * MIN);
        assert_eq!(c["state"], "day");
        assert_eq!(c["expiry"], json!(iso(end - 50 * MIN)));
        let n = cetus_cycle(end, end - 10 * MIN);
        assert_eq!(n["state"], "night");
        assert_eq!(n["expiry"], json!(iso(end)));
        // Altes Kopfgeld-Ende: Zyklus läuft im 150-Min.-Takt weiter
        let later = cetus_cycle(end, end + 150 * MIN + 30 * MIN);
        assert_eq!(later["state"], "day");
        assert_eq!(later["activation"], json!(iso(end + 150 * MIN)));
        // Kopfgeld-Ende weit in der Zukunft: auf den aktuellen Zyklus zurückrechnen
        let early = cetus_cycle(end + 10 * 150 * MIN, end - 10 * MIN);
        assert_eq!(early["state"], "night");
        assert_eq!(early["expiry"], json!(iso(end)));
        // Ohne Kopfgeld-Daten kein Absturz
        assert!(cetus_cycle(0, end)["state"].is_string());
    }

    #[test]
    fn vallis_warm_400s_cold_1200s() {
        let start = 1_541_837_628_000;
        assert_eq!(vallis_cycle(start)["state"], "warm");
        assert_eq!(vallis_cycle(start + 399_999)["state"], "warm");
        let cold = vallis_cycle(start + 400_000);
        assert_eq!(cold["state"], "cold");
        assert_eq!(cold["expiry"], json!(iso(start + 1_600_000)));
        // Viele Zyklen später gleiches Muster
        let t = start + 1000 * 1_600_000 + 100_000;
        assert_eq!(vallis_cycle(t)["state"], "warm");
        assert_eq!(vallis_cycle(t)["activation"], json!(iso(start + 1000 * 1_600_000)));
    }

    #[test]
    fn mongo_dates() {
        assert_eq!(ms(&json!({ "$date": { "$numberLong": "1794000000000" } })), 1_794_000_000_000);
        assert_eq!(ms(&json!({ "$date": { "$numberLong": 5 } })), 5);
        assert_eq!(ms(&json!(null)), 0);
        assert_eq!(iso(1_794_000_000_123), "2026-11-06T21:20:00.123Z");
        assert_eq!(iso(951_782_400_000), "2000-02-29T00:00:00.000Z"); // Schalttag
    }

    #[test]
    fn iso_and_cycles() {
        assert_eq!(iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso(1_541_837_628_000), "2018-11-10T08:13:48.000Z");
        let e = earth_cycle(4 * 3_600_000 + 5);
        assert_eq!(e["state"], "night");
        assert_eq!(humanize("SORTIE_MODIFIER_LOW_ENERGY", "SORTIE_MODIFIER_"), "Low Energy");
        assert_eq!(humanize("GoingDown", ""), "Going Down");
    }
}

/// Vergleich mit der Electron-Version: CMRS_WS, CMRS_NAMES, CMRS_OUT, CMRS_NOW
#[cfg(test)]
#[test]
#[ignore]
fn parity_dump() {
    let read = |k: &str| -> Value { serde_json::from_str(&std::fs::read_to_string(std::env::var(k).unwrap()).unwrap()).unwrap() };
    let now: i64 = std::env::var("CMRS_NOW").unwrap().parse().unwrap();
    std::fs::write(std::env::var("CMRS_OUT").unwrap(), parse(&read("CMRS_WS"), &read("CMRS_NAMES"), now).to_string()).unwrap();
}
