//! Adapter aus `daten/adapter.json`: welche empfohlen sind, was sie können, welche Eigenheiten Nachbauten haben.

use jhmod_modul::Value;

const WERK: &str = include_str!("../daten/adapter.json");

/// Wie der Adapter am Rechner hängt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Usb,
    Ble,
    Seriell,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AdapterInfo {
    pub id: String,
    pub name: String,
    pub transport: Transport,
    pub empfohlen: bool,
    pub klon: bool,
    /// Kann Modi des Standards (S1).
    pub s1: bool,
    /// Kann Herstellerdiagnose über UDS (S2).
    pub s2_uds: bool,
}

/// Liest die Adapterliste aus einem Text im Format `obd-adapter`.
pub fn aus_text(text: &str) -> Result<Vec<AdapterInfo>, String> {
    let w: Value = text.parse().map_err(|e| format!("kein gültiges JSON: {e}"))?;
    if w.get("format").and_then(Value::as_str) != Some("obd-adapter") {
        return Err("erwartet format \"obd-adapter\"".into());
    }
    let liste = w.get("eintraege").and_then(Value::as_array).ok_or("eintraege fehlt")?;
    liste
        .iter()
        .map(|e| {
            let s = |k: &str| e.get(k).and_then(Value::as_str).map(str::to_string).ok_or(format!("{k} fehlt"));
            let b = |k: &str| e.get(k).and_then(Value::as_bool).ok_or(format!("{k} fehlt"));
            Ok(AdapterInfo {
                id: s("id")?,
                name: s("name")?,
                transport: match s("transport")?.as_str() {
                    "usb" => Transport::Usb,
                    "ble" => Transport::Ble,
                    "seriell" => Transport::Seriell,
                    t => return Err(format!("Transport \"{t}\" unbekannt")),
                },
                empfohlen: b("empfohlen")?,
                klon: b("klon")?,
                s1: b("s1")?,
                s2_uds: b("s2_uds")?,
            })
        })
        .collect()
}

/// Die Adapter, die mit dem Modul ausgeliefert werden.
pub fn werk() -> Vec<AdapterInfo> {
    aus_text(WERK).expect("daten/adapter.json ist geprüft (tests/daten.rs)")
}

/// Nur die empfohlenen.
pub fn empfohlen() -> Vec<AdapterInfo> {
    werk().into_iter().filter(|a| a.empfohlen).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empfohlen_sind_obdlink_ex_und_vlinker() {
        let e = empfohlen();
        let ids: Vec<&str> = e.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["obdlink-ex", "vlinker-mc-plus"]);
        assert_eq!(e[0].transport, Transport::Usb);
        assert_eq!(e[1].transport, Transport::Ble);
        assert!(e.iter().all(|a| a.s1 && a.s2_uds && !a.klon));
    }

    #[test]
    fn klon_kann_keine_herstellerdiagnose() {
        let w = werk();
        let k = w.iter().find(|a| a.klon).unwrap();
        assert!(!k.empfohlen && !k.s2_uds);
    }
}
