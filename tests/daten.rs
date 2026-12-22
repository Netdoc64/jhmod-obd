//! Prüft alle Wissensdateien unter `daten/` (und die Beispiele unter `tests/beispiele/`):
//! Schema, doppelte Schlüssel, Formeln, Regeln je Dateityp, Schichten-Vorrang und das Manifest.
//!
//! Das Schema ist `daten/schema/<typ>.json`, gewählt über das Feld `format` (`obd-<typ>`). Eine Datei mit einem
//! `format` ohne Schema fällt durch: wer einen neuen Typ einführt, legt sein Schema dazu.

use jhmod_modul::Value;
use jhmod_obd::formel::Formel;
use jhmod_obd::schichten::{Schicht, Wissen};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

fn wurzel() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn json_dateien(ordner: &Path, aus: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(ordner) else { return };
    let mut e: Vec<_> = rd.flatten().map(|d| d.path()).collect();
    e.sort();
    for p in e {
        if p.is_dir() {
            json_dateien(&p, aus);
        } else if p.extension().is_some_and(|x| x == "json") {
            aus.push(p);
        }
    }
}

/// Alle Wissensdateien: unter `daten/` (ohne `schema/`) und die Beispiele.
fn wissensdateien() -> Vec<PathBuf> {
    let mut alle = Vec::new();
    json_dateien(&wurzel().join("daten"), &mut alle);
    alle.retain(|p| !p.starts_with(wurzel().join("daten").join("schema")));
    json_dateien(&wurzel().join("tests").join("beispiele"), &mut alle);
    alle
}

fn lesen(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn name(p: &Path) -> String {
    p.strip_prefix(wurzel()).unwrap_or(p).display().to_string().replace('\\', "/")
}

// ---------------------------------------------------------------- doppelte Schlüssel

/// Findet einen Objektschlüssel, der in demselben Objekt zweimal vorkommt (`serde_json` verschluckt ihn sonst still).
fn doppelter_schluessel(text: &str) -> Option<String> {
    enum Rahmen {
        Obj { keys: HashSet<String>, schluessel_erwartet: bool },
        Arr,
    }
    let z: Vec<char> = text.chars().collect();
    let mut stapel: Vec<Rahmen> = Vec::new();
    let mut i = 0;
    while i < z.len() {
        match z[i] {
            '{' => stapel.push(Rahmen::Obj { keys: HashSet::new(), schluessel_erwartet: true }),
            '[' => stapel.push(Rahmen::Arr),
            '}' | ']' => {
                stapel.pop();
            }
            ',' => {
                if let Some(Rahmen::Obj { schluessel_erwartet, .. }) = stapel.last_mut() {
                    *schluessel_erwartet = true;
                }
            }
            ':' => {
                if let Some(Rahmen::Obj { schluessel_erwartet, .. }) = stapel.last_mut() {
                    *schluessel_erwartet = false;
                }
            }
            '"' => {
                let mut s = String::new();
                i += 1;
                while i < z.len() && z[i] != '"' {
                    if z[i] == '\\' {
                        s.push(z[i]);
                        i += 1;
                    }
                    s.push(z[i]);
                    i += 1;
                }
                if let Some(Rahmen::Obj { keys, schluessel_erwartet }) = stapel.last_mut() {
                    if *schluessel_erwartet && !keys.insert(s.clone()) {
                        return Some(s);
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

// ---------------------------------------------------------------- Schema-Prüfer

/// Prüft einen Wert gegen die Teilmenge von JSON-Schema, die `daten/schema/*.json` benutzt:
/// `type`, `enum`, `required`, `properties`, `additionalProperties: false`, `items`, `minItems`, `maxItems`,
/// `minimum`, `maximum`, `minLength`, `maxLength`. `titel` und `hinweis` sind Beschreibungen.
fn pruefe(schema: &Value, wert: &Value, pfad: &str, fehler: &mut Vec<String>) {
    if let Some(t) = schema.get("type").and_then(Value::as_str) {
        let passt = match t {
            "object" => wert.is_object(),
            "array" => wert.is_array(),
            "string" => wert.is_string(),
            "boolean" => wert.is_boolean(),
            "number" => wert.is_number(),
            "integer" => wert.is_i64() || wert.is_u64(),
            _ => panic!("Schema: Typ {t} unbekannt"),
        };
        if !passt {
            fehler.push(format!("{pfad}: erwartet {t}"));
            return;
        }
    }
    if let Some(e) = schema.get("enum").and_then(Value::as_array) {
        if !e.contains(wert) {
            fehler.push(format!("{pfad}: {wert} nicht in {e:?}"));
        }
    }
    if let Some(n) = wert.as_f64() {
        if let Some(m) = schema.get("minimum").and_then(Value::as_f64) {
            if n < m {
                fehler.push(format!("{pfad}: {n} < {m}"));
            }
        }
        if let Some(m) = schema.get("maximum").and_then(Value::as_f64) {
            if n > m {
                fehler.push(format!("{pfad}: {n} > {m}"));
            }
        }
    }
    if let Some(s) = wert.as_str() {
        let l = s.chars().count() as u64;
        if schema.get("minLength").and_then(Value::as_u64).is_some_and(|m| l < m) {
            fehler.push(format!("{pfad}: zu kurz"));
        }
        if schema.get("maxLength").and_then(Value::as_u64).is_some_and(|m| l > m) {
            fehler.push(format!("{pfad}: zu lang"));
        }
    }
    if let Some(o) = wert.as_object() {
        for r in schema.get("required").and_then(Value::as_array).into_iter().flatten() {
            let r = r.as_str().unwrap();
            if !o.contains_key(r) {
                fehler.push(format!("{pfad}: Feld \"{r}\" fehlt"));
            }
        }
        let props = schema.get("properties").and_then(Value::as_object);
        for (k, v) in o {
            match props.and_then(|p| p.get(k)) {
                Some(s) => pruefe(s, v, &format!("{pfad}.{k}"), fehler),
                None if schema.get("additionalProperties") == Some(&Value::Bool(false)) => {
                    fehler.push(format!("{pfad}: unbekanntes Feld \"{k}\""));
                }
                None => {}
            }
        }
    }
    if let Some(a) = wert.as_array() {
        if schema.get("minItems").and_then(Value::as_u64).is_some_and(|m| (a.len() as u64) < m) {
            fehler.push(format!("{pfad}: zu wenige Einträge"));
        }
        if schema.get("maxItems").and_then(Value::as_u64).is_some_and(|m| (a.len() as u64) > m) {
            fehler.push(format!("{pfad}: zu viele Einträge"));
        }
        if let Some(s) = schema.get("items") {
            for (i, v) in a.iter().enumerate() {
                pruefe(s, v, &format!("{pfad}[{i}]"), fehler);
            }
        }
    }
}

fn schema_fuer(format: &str) -> Value {
    let typ = format.strip_prefix("obd-").unwrap_or_else(|| panic!("format \"{format}\" beginnt nicht mit obd-"));
    let p = wurzel().join("daten").join("schema").join(format!("{typ}.json"));
    assert!(p.exists(), "kein Schema für format \"{format}\": {} fehlt", name(&p));
    lesen(&p).parse().unwrap_or_else(|e| panic!("{}: {e}", name(&p)))
}

fn pruefe_datei(p: &Path) -> Vec<String> {
    let text = lesen(p);
    let mut f = Vec::new();
    if let Some(k) = doppelter_schluessel(&text) {
        f.push(format!("doppelter Schlüssel \"{k}\""));
    }
    let w: Value = match text.parse() {
        Ok(w) => w,
        Err(e) => return vec![format!("kein gültiges JSON: {e}")],
    };
    let Some(format) = w.get("format").and_then(Value::as_str) else {
        return vec!["Feld \"format\" fehlt".into()];
    };
    pruefe(&schema_fuer(format), &w, "$", &mut f);
    if f.is_empty() {
        f.extend(regeln(format, &w));
    }
    f
}

// ---------------------------------------------------------------- Regeln je Dateityp

fn eintraege(w: &Value) -> &Vec<Value> {
    w["eintraege"].as_array().unwrap()
}

fn eindeutig(f: &mut Vec<String>, was: &str, werte: impl Iterator<Item = String>) {
    let mut gesehen = HashSet::new();
    for w in werte {
        if !gesehen.insert(w.clone()) {
            f.push(format!("{was} \"{w}\" kommt doppelt vor"));
        }
    }
}

fn ist_hex(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || ('A'..='F').contains(&c))
}

fn regeln(format: &str, w: &Value) -> Vec<String> {
    let mut f = Vec::new();
    let e = eintraege(w);
    match format {
        "obd-pids" => {
            eindeutig(
                &mut f,
                "PID",
                e.iter().map(|x| format!("{}/{}", x["modus"].as_str().unwrap_or("01"), x["pid"].as_str().unwrap())),
            );
            for x in e {
                let pid = x["pid"].as_str().unwrap();
                if !ist_hex(pid) {
                    f.push(format!("PID \"{pid}\" ist nicht hexadezimal (A–F groß)"));
                }
                match (x["art"].as_str().unwrap(), x.get("formel").and_then(Value::as_str)) {
                    ("wert", None) => f.push(format!("PID {pid}: art wert braucht eine formel")),
                    ("wert", Some(_)) if x.get("einheit").is_none() => {
                        f.push(format!("PID {pid}: art wert braucht eine einheit"))
                    }
                    _ => {}
                }
                if let Some(t) = x.get("formel").and_then(Value::as_str) {
                    match Formel::parse(t) {
                        Err(e) => f.push(format!("PID {pid}: Formel \"{t}\": {e}")),
                        Ok(fm) => {
                            if fm.bytes_noetig() as u64 > x["bytes"].as_u64().unwrap() {
                                f.push(format!("PID {pid}: Formel braucht mehr Bytes, als die PID liefert"));
                            }
                            if let Some(b) = x.get("beispiel") {
                                let bytes: Vec<u8> =
                                    b["bytes"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u8).collect();
                                let soll = b["erwartet"].as_f64().unwrap();
                                match fm.rechne_bytes(&bytes) {
                                    Ok(ist) if (ist - soll).abs() < 1e-6 => {}
                                    r => f.push(format!("PID {pid}: Beispiel {bytes:?} ergibt {r:?}, erwartet {soll}")),
                                }
                            }
                        }
                    }
                }
                if let (Some(a), Some(b)) = (x.get("min").and_then(Value::as_f64), x.get("max").and_then(Value::as_f64))
                {
                    if a > b {
                        f.push(format!("PID {pid}: min liegt über max"));
                    }
                }
            }
        }
        "obd-fehlercodes" => {
            eindeutig(&mut f, "Code", e.iter().map(|x| x["code"].as_str().unwrap().to_string()));
            let markenfrei = w.get("marke").is_none();
            for x in e {
                let c = x["code"].as_str().unwrap();
                let b: Vec<char> = c.chars().collect();
                if markenfrei && !(b.len() == 5 && "PCBU".contains(b[0]) && "0123".contains(b[1]) && ist_hex(&c[2..])) {
                    f.push(format!("Code \"{c}\" hat nicht die Form [PCBU][0-3]xxx"));
                }
                if let Some(s) = x.get("system").and_then(Value::as_str) {
                    let soll = match b[0] {
                        'P' => "antrieb",
                        'C' => "fahrwerk",
                        'B' => "karosserie",
                        _ => "netz",
                    };
                    if markenfrei && s != soll {
                        f.push(format!("Code {c}: system {s} passt nicht zum Buchstaben (erwartet {soll})"));
                    }
                }
                if x["text"]["de"] == x["text"]["en"] {
                    f.push(format!("Code {c}: de und en sind gleich (nicht übersetzt?)"));
                }
            }
        }
        "obd-pruefwissen" => {
            eindeutig(
                &mut f,
                "Code mit Marken",
                e.iter().map(|x| {
                    format!(
                        "{}/{}",
                        x["code"].as_str().unwrap(),
                        x.get("marken").map(|m| m.to_string()).unwrap_or_default()
                    )
                }),
            );
            for x in e {
                let c = x["code"].as_str().unwrap();
                for (i, s) in x["schritte"].as_array().unwrap().iter().enumerate() {
                    if s["nr"].as_u64() != Some(i as u64 + 1) {
                        f.push(format!("{c}: Schritte müssen von 1 an lückenlos nummeriert sein (Stelle {})", i + 1));
                    }
                }
            }
        }
        "obd-adapter" => {
            eindeutig(&mut f, "Adapter-ID", e.iter().map(|x| x["id"].as_str().unwrap().to_string()));
            for x in e {
                let id = x["id"].as_str().unwrap();
                if x["empfohlen"] == true && x["klon"] == true {
                    f.push(format!("{id}: ein Nachbau kann nicht empfohlen sein"));
                }
                if let Some(h) = x.get("eigenheiten").and_then(Value::as_array) {
                    eindeutig(
                        &mut f,
                        &format!("{id}: Eigenheit"),
                        h.iter().map(|y| y["id"].as_str().unwrap().to_string()),
                    );
                }
            }
        }
        "obd-grenzen" => {
            eindeutig(&mut f, "Grenze", e.iter().map(|x| x["name"].as_str().unwrap().to_string()));
            if let Err(m) = jhmod_obd::grenzen::Grenzen::aus_text(&lesen_wert(w)) {
                f.push(m);
            }
        }
        "obd-marken" => {
            eindeutig(&mut f, "Marken-ID", e.iter().map(|x| x["id"].as_str().unwrap().to_string()));
            eindeutig(
                &mut f,
                "WMI",
                e.iter().flat_map(|x| x["wmi"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string())),
            );
            for x in e {
                for v in x["wmi"].as_array().unwrap() {
                    let v = v.as_str().unwrap();
                    if !v.chars().all(|c| c.is_ascii_digit() || c.is_ascii_uppercase()) {
                        f.push(format!("WMI \"{v}\": nur A–Z und 0–9, groß"));
                    }
                }
            }
        }
        _ => {}
    }
    f
}

fn lesen_wert(w: &Value) -> String {
    w.to_string()
}

// ---------------------------------------------------------------- Tests

#[test]
fn jede_wissensdatei_besteht() {
    let dateien = wissensdateien();
    assert!(dateien.len() >= 6, "zu wenige Dateien gefunden: {dateien:?}");
    let mut alle = Vec::new();
    for p in &dateien {
        for f in pruefe_datei(p) {
            alle.push(format!("{}: {f}", name(p)));
        }
    }
    assert!(alle.is_empty(), "\n{}", alle.join("\n"));
}

#[test]
fn jedes_schema_ist_gueltiges_json_mit_wurzel() {
    let mut s = Vec::new();
    json_dateien(&wurzel().join("daten").join("schema"), &mut s);
    assert!(s.len() >= 6);
    for p in s {
        let w: Value = lesen(&p).parse().unwrap_or_else(|e| panic!("{}: {e}", name(&p)));
        assert_eq!(w["type"], "object", "{}", name(&p));
        let stamm = p.file_stem().unwrap().to_str().unwrap();
        assert_eq!(w["properties"]["format"]["enum"][0], format!("obd-{stamm}"), "{}", name(&p));
        assert_eq!(w["properties"]["version"]["minimum"], 1, "{}", name(&p));
    }
}

#[test]
fn werk_hat_adapter_und_grenzen() {
    let namen: Vec<String> = wissensdateien().iter().map(|p| name(p)).collect();
    assert!(namen.contains(&"daten/adapter.json".to_string()));
    assert!(namen.contains(&"daten/grenzen.json".to_string()));
}

#[test]
fn doppelter_schluessel_wird_erkannt() {
    assert_eq!(doppelter_schluessel(r#"{"a":1,"b":{"a":2},"a":3}"#), Some("a".into()));
    assert_eq!(doppelter_schluessel(r#"{"a":1,"b":{"a":2},"c":[{"a":1},{"a":2}]}"#), None);
    assert_eq!(doppelter_schluessel(r#"{"a":"a","b":"b"}"#), None);
}

#[test]
fn schema_weist_schlechtes_ab() {
    let s = schema_fuer("obd-pruefwissen");
    let gut: Value = lesen(&wurzel().join("tests/beispiele/obd-pruefwissen.json")).parse().unwrap();
    let mut f = Vec::new();
    pruefe(&s, &gut, "$", &mut f);
    assert!(f.is_empty(), "{f:?}");

    // bestaetigt negativ
    let mut neg = gut.clone();
    neg["eintraege"][0]["bestaetigt"] = (-1).into();
    let mut f = Vec::new();
    pruefe(&s, &neg, "$", &mut f);
    assert!(f.iter().any(|m| m.contains("bestaetigt")), "{f:?}");

    // bestaetigt fehlt
    let mut fehlt = gut.clone();
    fehlt["eintraege"][0].as_object_mut().unwrap().remove("bestaetigt");
    let mut f = Vec::new();
    pruefe(&s, &fehlt, "$", &mut f);
    assert!(f.iter().any(|m| m.contains("\"bestaetigt\" fehlt")), "{f:?}");

    // unbekanntes Feld, zusätzlich: jemand schreibt eine VIN in den Eintrag
    let mut fremd = gut.clone();
    fremd["eintraege"][0]["vin"] = "ABC".into();
    let mut f = Vec::new();
    pruefe(&s, &fremd, "$", &mut f);
    assert!(f.iter().any(|m| m.contains("unbekanntes Feld")), "{f:?}");

    // englischer Text fehlt
    let mut ohne_en = gut;
    ohne_en["eintraege"][0]["schritte"][0]["was"].as_object_mut().unwrap().remove("en");
    let mut f = Vec::new();
    pruefe(&s, &ohne_en, "$", &mut f);
    assert!(f.iter().any(|m| m.contains("\"en\" fehlt")), "{f:?}");
}

#[test]
fn regeln_weisen_falsche_formel_und_beispiel_ab() {
    let mut w: Value = lesen(&wurzel().join("tests/beispiele/obd-pids.json")).parse().unwrap();
    assert!(regeln("obd-pids", &w).is_empty());
    w["eintraege"][0]["beispiel"]["erwartet"] = 1.into();
    assert!(regeln("obd-pids", &w).iter().any(|m| m.contains("Beispiel")));
    w["eintraege"][0]["beispiel"]["erwartet"] = 1726.into();
    w["eintraege"][0]["formel"] = "(A*256+B)/4+C".into();
    assert!(regeln("obd-pids", &w).iter().any(|m| m.contains("mehr Bytes")));
    w["eintraege"][0]["formel"] = "system(A)".into();
    assert!(regeln("obd-pids", &w).iter().any(|m| m.contains("Formel")));
}

#[test]
fn schichten_laden_die_echten_beispiele_mit_vorrang() {
    let werk = lesen(&wurzel().join("tests/beispiele/obd-fehlercodes.json"));
    let mut w = Wissen::neu();
    assert_eq!(w.laden(Schicht::Werk, "obd-fehlercodes", "code", &werk).unwrap(), 3);
    assert_eq!(w.finde("P0300").unwrap().schicht, Schicht::Werk);

    let werkstatt = r#"{"format":"obd-fehlercodes","version":1,"eintraege":[
        {"code":"P0300","text":{"de":"Aussetzer, bei uns meist Zündspule","en":"Misfire, usually ignition coil here"}}]}"#;
    w.laden(Schicht::Werkstatt, "obd-fehlercodes", "code", werkstatt).unwrap();
    let t = w.finde("P0300").unwrap();
    assert_eq!(t.schicht, Schicht::Werkstatt);
    assert!(t.eintrag["text"]["de"].as_str().unwrap().contains("Zündspule"));
    assert_eq!(w.finde("P0171").unwrap().schicht, Schicht::Werk);
    assert_eq!(w.schichten_von("P0300"), vec![Schicht::Werkstatt, Schicht::Werk]);
}

#[test]
fn manifest_stimmt() {
    let m: Value = lesen(&wurzel().join("jhmod.json")).parse().unwrap();
    assert_eq!(m["id"], "obd");
    assert_eq!(m["stufe"], "sandbox");
    assert_eq!(m["abi"], 5);
    assert_eq!(m["faehigkeiten"], jhmod_modul::json!(["leitung_obd"]));
    assert!(!m["werkzeuge"].to_string().contains("beispiel_stand"));
    // dieselbe ABI wie im Makro
    assert!(lesen(&wurzel().join("src/lib.rs")).contains("abi = 5)"));
    let befunde = jhmod_modul::ki::pruefen_json(&lesen(&wurzel().join("jhmod.json")), None);
    assert!(befunde.is_empty(), "{befunde:?}");
}

#[test]
fn lizenzen_liegen_bei() {
    let d = lesen(&wurzel().join("LICENSE-DATEN"));
    assert!(d.contains("CC BY 4.0") || d.contains("Attribution 4.0"));
    assert!(wurzel().join("LICENSE-MIT").exists() && wurzel().join("LICENSE-APACHE").exists());
}
