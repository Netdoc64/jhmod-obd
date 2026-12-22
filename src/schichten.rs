//! Wissen in drei Schichten: Werk → Gemeinschaft → Werkstatt. Die obere gewinnt.
//!
//! | Schicht | Woher | Wer pflegt |
//! |---|---|---|
//! | `Werk` | `daten/` im Modul (zur Bauzeit eingebettet) | das Repo, per PR |
//! | `Gemeinschaft` | neuere Daten aus dem Repo, die der Host dem Modul zureicht | das Repo, per PR |
//! | `Werkstatt` | `%USERPROFILE%/fp-jihad/obd/` auf dem Rechner der Werkstatt, vom Host zugereicht | die Werkstatt selbst |
//!
//! Das Modul liest nie selbst Dateien (Sandbox). Es bekommt die Texte vom Host oder aus dem eigenen Speicher und
//! reicht sie hier mit [`Wissen::laden`] ein. Je Schlüssel gilt der **ganze Eintrag** der obersten Schicht, die ihn
//! kennt; Felder werden nicht gemischt, damit eine Werkstatt-Korrektur nie halb mit alten Angaben vermengt ist.
//!
//! Dateiform (alle Wissensdateien): `{ "format": "obd-…", "version": 1, "eintraege": [ { "<schluesselfeld>": …, … } ] }`.

use jhmod_modul::Value;
use std::collections::BTreeMap;

/// Ordner der Werkstatt-Schicht auf dem Rechner (nur zur Anzeige; gelesen wird über den Host).
pub const WERKSTATT_ORDNER: &str = "%USERPROFILE%/fp-jihad/obd/";

/// Die drei Schichten, von unten nach oben.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Schicht {
    Werk,
    Gemeinschaft,
    Werkstatt,
}

impl Schicht {
    /// Alle Schichten, die unterste zuerst.
    pub const ALLE: [Schicht; 3] = [Schicht::Werk, Schicht::Gemeinschaft, Schicht::Werkstatt];

    pub fn name(self) -> &'static str {
        match self {
            Schicht::Werk => "werk",
            Schicht::Gemeinschaft => "gemeinschaft",
            Schicht::Werkstatt => "werkstatt",
        }
    }

    pub fn aus_name(name: &str) -> Option<Schicht> {
        Self::ALLE.into_iter().find(|s| s.name() == name)
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// Ein Treffer: der Eintrag und die Schicht, aus der er kommt.
#[derive(Debug, Clone, PartialEq)]
pub struct Treffer {
    pub schicht: Schicht,
    pub eintrag: Value,
}

/// Das Wissen aller Schichten für einen Dateityp (etwa alle Fehlercodes).
#[derive(Debug, Clone, Default)]
pub struct Wissen {
    schichten: [BTreeMap<String, Value>; 3],
}

impl Wissen {
    pub fn neu() -> Self {
        Self::default()
    }

    /// Liest eine Wissensdatei in eine Schicht. `format` ist der erwartete Wert des Felds `format`, `schluessel` das
    /// Feld, das jeden Eintrag benennt. Doppelte Schlüssel in **einer** Datei sind ein Fehler; eine spätere Datei
    /// derselben Schicht ersetzt gleiche Schlüssel einer früheren. Bei einem Fehler bleibt die Schicht unverändert.
    /// Gibt zurück, wie viele Einträge hinzukamen.
    pub fn laden(&mut self, schicht: Schicht, format: &str, schluessel: &str, text: &str) -> Result<usize, String> {
        let wurzel: Value = text.parse().map_err(|e| format!("kein gültiges JSON: {e}"))?;
        if wurzel.get("format").and_then(Value::as_str) != Some(format) {
            return Err(format!("erwartet format \"{format}\""));
        }
        if wurzel.get("version").and_then(Value::as_u64).is_none() {
            return Err("version fehlt".into());
        }
        let liste = wurzel
            .get("eintraege")
            .and_then(Value::as_array)
            .ok_or_else(|| "eintraege fehlt oder ist keine Liste".to_string())?;
        let mut neu: BTreeMap<String, Value> = BTreeMap::new();
        for (i, e) in liste.iter().enumerate() {
            let s = e
                .get(schluessel)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("Eintrag {i}: Feld \"{schluessel}\" fehlt"))?;
            if neu.insert(s.to_string(), e.clone()).is_some() {
                return Err(format!("Schlüssel \"{s}\" kommt doppelt vor"));
            }
        }
        let n = neu.len();
        self.schichten[schicht.index()].extend(neu);
        Ok(n)
    }

    /// Entfernt eine ganze Schicht (etwa wenn die Werkstatt ihre Datei löscht).
    pub fn leeren(&mut self, schicht: Schicht) {
        self.schichten[schicht.index()].clear();
    }

    /// Der Eintrag der obersten Schicht, die den Schlüssel kennt.
    pub fn finde(&self, schluessel: &str) -> Option<Treffer> {
        Schicht::ALLE
            .into_iter()
            .rev()
            .find_map(|s| self.schichten[s.index()].get(schluessel).map(|e| Treffer { schicht: s, eintrag: e.clone() }))
    }

    /// Alle Schichten, die den Schlüssel kennen, die oberste zuerst (zum Anzeigen, was überdeckt wird).
    pub fn schichten_von(&self, schluessel: &str) -> Vec<Schicht> {
        Schicht::ALLE.into_iter().rev().filter(|s| self.schichten[s.index()].contains_key(schluessel)).collect()
    }

    /// Alle Schlüssel mit ihrem gültigen Eintrag, nach Schlüssel sortiert.
    pub fn alle(&self) -> Vec<(String, Treffer)> {
        let mut schluessel: Vec<&String> = self.schichten.iter().flat_map(BTreeMap::keys).collect();
        schluessel.sort();
        schluessel.dedup();
        schluessel.into_iter().filter_map(|k| self.finde(k).map(|t| (k.clone(), t))).collect()
    }

    /// Wie viele Einträge eine Schicht hält.
    pub fn anzahl(&self, schicht: Schicht) -> usize {
        self.schichten[schicht.index()].len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn datei(eintraege: &str) -> String {
        format!(r#"{{ "format": "obd-test", "version": 1, "eintraege": [{eintraege}] }}"#)
    }

    #[test]
    fn obere_schicht_gewinnt() {
        let mut w = Wissen::neu();
        w.laden(Schicht::Werk, "obd-test", "id", &datei(r#"{"id":"A","t":"werk"},{"id":"B","t":"werk"}"#)).unwrap();
        w.laden(Schicht::Gemeinschaft, "obd-test", "id", &datei(r#"{"id":"A","t":"gemeinschaft"}"#)).unwrap();
        w.laden(Schicht::Werkstatt, "obd-test", "id", &datei(r#"{"id":"B","t":"werkstatt"}"#)).unwrap();
        let a = w.finde("A").unwrap();
        assert_eq!(a.schicht, Schicht::Gemeinschaft);
        assert_eq!(a.eintrag["t"], "gemeinschaft");
        let b = w.finde("B").unwrap();
        assert_eq!(b.schicht, Schicht::Werkstatt);
        assert_eq!(w.schichten_von("B"), vec![Schicht::Werkstatt, Schicht::Werk]);
        assert!(w.finde("C").is_none());
        assert_eq!(w.alle().len(), 2);
    }

    #[test]
    fn felder_werden_nicht_gemischt() {
        let mut w = Wissen::neu();
        w.laden(Schicht::Werk, "obd-test", "id", &datei(r#"{"id":"A","t":"alt","extra":1}"#)).unwrap();
        w.laden(Schicht::Werkstatt, "obd-test", "id", &datei(r#"{"id":"A","t":"neu"}"#)).unwrap();
        assert!(w.finde("A").unwrap().eintrag.get("extra").is_none());
    }

    #[test]
    fn werkstatt_leeren_gibt_darunter_frei() {
        let mut w = Wissen::neu();
        w.laden(Schicht::Werk, "obd-test", "id", &datei(r#"{"id":"A","t":"werk"}"#)).unwrap();
        w.laden(Schicht::Werkstatt, "obd-test", "id", &datei(r#"{"id":"A","t":"werkstatt"}"#)).unwrap();
        w.leeren(Schicht::Werkstatt);
        assert_eq!(w.finde("A").unwrap().schicht, Schicht::Werk);
        assert_eq!(w.anzahl(Schicht::Werkstatt), 0);
    }

    #[test]
    fn fehlerhafte_datei_aendert_nichts() {
        let mut w = Wissen::neu();
        w.laden(Schicht::Werk, "obd-test", "id", &datei(r#"{"id":"A"}"#)).unwrap();
        let doppelt = w.laden(Schicht::Werk, "obd-test", "id", &datei(r#"{"id":"X"},{"id":"X"}"#));
        assert!(doppelt.unwrap_err().contains("doppelt"));
        assert!(w.laden(Schicht::Werk, "obd-test", "id", &datei(r#"{"x":1}"#)).is_err());
        assert!(w.laden(Schicht::Werk, "obd-andere", "id", &datei("")).is_err());
        assert!(w.laden(Schicht::Werk, "obd-test", "id", "{kaputt").is_err());
        assert_eq!(w.anzahl(Schicht::Werk), 1);
        assert!(w.finde("X").is_none());
    }

    #[test]
    fn schichtnamen_rund() {
        for s in Schicht::ALLE {
            assert_eq!(Schicht::aus_name(s.name()), Some(s));
        }
        assert_eq!(Schicht::aus_name("irgendwas"), None);
        assert!(Schicht::Werk < Schicht::Gemeinschaft && Schicht::Gemeinschaft < Schicht::Werkstatt);
    }
}
