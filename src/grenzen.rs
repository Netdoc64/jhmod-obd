//! Grenzen des Moduls aus `daten/grenzen.json`: Vorgabe, Rahmen und Prüfung.
//!
//! Die Zahlen stehen nur in der Datei, nie im Code. Eine Einstellung (Regel 1: `obd_einstellung_setzen`) darf eine
//! Grenze nur innerhalb von `min` und `max` ändern; die Datei ist der Rahmen.

use jhmod_modul::Value;
use std::collections::BTreeMap;

const WERK: &str = include_str!("../daten/grenzen.json");

/// Eine Grenze mit Vorgabe und Rahmen.
#[derive(Debug, Clone, PartialEq)]
pub struct Grenze {
    pub name: String,
    pub wert: i64,
    pub min: i64,
    pub max: i64,
    pub einheit: String,
}

/// Alle Grenzen, nach Namen.
#[derive(Debug, Clone, PartialEq)]
pub struct Grenzen(BTreeMap<String, Grenze>);

impl Grenzen {
    /// Die Grenzen, die mit dem Modul ausgeliefert werden.
    pub fn werk() -> Self {
        Self::aus_text(WERK).expect("daten/grenzen.json ist geprüft (tests/daten.rs)")
    }

    pub fn aus_text(text: &str) -> Result<Self, String> {
        let w: Value = text.parse().map_err(|e| format!("kein gültiges JSON: {e}"))?;
        if w.get("format").and_then(Value::as_str) != Some("obd-grenzen") {
            return Err("erwartet format \"obd-grenzen\"".into());
        }
        let liste = w.get("eintraege").and_then(Value::as_array).ok_or("eintraege fehlt")?;
        let mut m = BTreeMap::new();
        for e in liste {
            let name = e.get("name").and_then(Value::as_str).ok_or("name fehlt")?.to_string();
            let zahl = |k: &str| e.get(k).and_then(Value::as_i64).ok_or(format!("{name}: {k} fehlt"));
            let g = Grenze {
                wert: zahl("wert")?,
                min: zahl("min")?,
                max: zahl("max")?,
                einheit: e.get("einheit").and_then(Value::as_str).unwrap_or("").to_string(),
                name: name.clone(),
            };
            if !(g.min <= g.wert && g.wert <= g.max) {
                return Err(format!("{name}: Vorgabe liegt nicht zwischen min und max"));
            }
            if m.insert(name.clone(), g).is_some() {
                return Err(format!("{name} kommt doppelt vor"));
            }
        }
        Ok(Self(m))
    }

    pub fn get(&self, name: &str) -> Option<&Grenze> {
        self.0.get(name)
    }

    /// Die Vorgabe der Datei.
    pub fn vorgabe(&self, name: &str) -> Option<i64> {
        self.get(name).map(|g| g.wert)
    }

    /// Prüft einen gewünschten Wert gegen den Rahmen. `Err` nennt Satz und Ausweg.
    pub fn pruefen(&self, name: &str, wert: i64) -> Result<i64, String> {
        let g = self.get(name).ok_or_else(|| format!("Die Grenze \"{name}\" gibt es nicht."))?;
        if wert < g.min || wert > g.max {
            return Err(format!(
                "{name}: {wert} liegt außerhalb von {} bis {} {}. Wähle einen Wert in diesem Rahmen.",
                g.min, g.max, g.einheit
            ));
        }
        Ok(wert)
    }

    pub fn namen(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn werk_laedt_und_haelt_den_rahmen() {
        let g = Grenzen::werk();
        assert_eq!(g.vorgabe("live_takt_ms"), Some(1000));
        assert_eq!(g.pruefen("live_takt_ms", 500), Ok(500));
        assert!(g.pruefen("live_takt_ms", 10).unwrap_err().contains("außerhalb"));
        assert!(g.pruefen("gibt_es_nicht", 1).is_err());
        // Der Host erlaubt 40 Werkzeugrufe je Ereignis.
        assert!(g.get("abfragen_je_ereignis_max").unwrap().max <= 40);
    }

    #[test]
    fn kaputte_datei_wird_abgewiesen() {
        let z =
            r#"{"format":"obd-grenzen","version":1,"eintraege":[{"name":"a","wert":5,"min":1,"max":3,"einheit":"x"}]}"#;
        assert!(Grenzen::aus_text(z).unwrap_err().contains("zwischen"));
        assert!(Grenzen::aus_text("{}").is_err());
    }
}
