//! OBD-II-Fahrzeugdiagnose: Fehlercodes, Live-Daten und Prüfpläne aus gemeinsam gepflegtem Wissen, für Werkstatt,
//! Mensch und KI.
//!
//! Gebaut mit dem JHMOD-SDK (Crate `jhmod-modul`, Fassung 5):
//!
//!   cargo test
//!   cargo build --release --target wasm32-unknown-unknown
//!
//! Aufbau: alles Wissen steht als Daten unter `daten/` (CC BY 4.0), der Code ist klein.
//!
//! | Baustein | Aufgabe |
//! |---|---|
//! | [`formel`] | rechnet die Formeln der Messwerte, ohne Skriptausführung |
//! | [`schichten`] | Werk → Gemeinschaft → Werkstatt, die obere gewinnt |
//! | [`grenzen`] | Grenzen und ihr Rahmen aus `daten/grenzen.json` |
//! | [`adapter`] | empfohlene Adapter und Eigenheiten von Nachbauten |

use jhmod_modul::ansicht::{hinweis, text, Ansicht, Ton};
use jhmod_modul::{jhmod_modul, Ereignis, Modul};

pub mod adapter;
pub mod formel;
pub mod grenzen;
pub mod schichten;

/// Zustand des Moduls. Er bleibt über alle Ereignisse einer Sitzung erhalten.
#[derive(Debug, Default)]
pub struct Obd;

impl Modul for Obd {
    fn ereignis(&mut self, _e: Ereignis) {
        // Werkzeuge und Ansicht der Buchten kommen mit den nächsten Paketen; unbekannte Ereignisse werden ignoriert.
    }

    fn ansicht(&self) -> Ansicht {
        let mut a = Ansicht::neu("OBD-Diagnose");
        a.inhalt.push(hinweis(
            "Noch kein Adapter angeschlossen. Schließe einen Adapter an das Auto an; empfohlen sind:",
            Ton::Info,
            None,
        ));
        for ad in adapter::empfohlen() {
            a.inhalt.push(text(format!("• {}", ad.name), Ton::Normal));
        }
        a
    }
}

jhmod_modul!(Obd, Obd, abi = 5);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leere_ansicht_nennt_den_naechsten_schritt() {
        let j = Obd.ansicht().json();
        assert!(j.contains("Adapter"));
        assert!(j.contains("OBDLink EX") && j.contains("vLinker MC+"));
    }

    #[test]
    fn unbekanntes_ereignis_wird_ignoriert() {
        let mut m = Obd;
        m.ereignis(Ereignis::Start);
        m.ereignis(Ereignis::Takt);
    }
}
