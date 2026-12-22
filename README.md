# jhmod-obd

OBD-II-Fahrzeugdiagnose: Fehlercodes, Live-Daten und Prüfpläne aus gemeinsam gepflegtem Wissen, für Werkstatt, Mensch und KI.

Ein JHMOD-Modul für ABI 5 (`abi` in `jhmod.json`, dieselbe Zahl wie in `src/lib.rs`), gebaut mit der Crate
`jhmod-modul` 5 aus dem [JHMOD-SDK](https://github.com/Netdoc64/jhmod-sdk).

## Mit einer KI bauen

Claude Code, Codex und Gemini CLI finden den Bauplan selbst: `AGENTS.md` (mit den Verweisen `CLAUDE.md` und
`GEMINI.md`). Sag deiner KI in diesem Ordner, was das Modul tun soll; sie baut und prüft es nach dem Plan.

## Bauen

```
cargo test
cargo build --release --target wasm32-unknown-unknown
```

Dafür braucht dein Rust das Ziel `wasm32-unknown-unknown`. Mit `rustup` ergänzt du es einmal je Rechner:
`rustup target add wasm32-unknown-unknown`. Kam dein Rust ohne `rustup`, muss es das Ziel schon mitbringen.

Ergebnis: `target/wasm32-unknown-unknown/release/jhmod_obd.wasm`. Diese Datei wird ausgeliefert; die
Übersetzung für den Host geschieht erst bei der Installation.

## Veröffentlichen

`AGENTS.md` beschreibt im Abschnitt „Auf GitHub und geprüft mergen“, wie deine KI das Repo anlegt, `main` schützt und jede
Änderung als PR mit Auto-Merge einreicht. Dazu gehören zwei Regeldateien für GitHub: `jhmod-ruleset.json` (ohne grüne CI kein
Merge) und `jhmod-ruleset-pruefnetz.json` (zusätzlich das Urteil des Prüfnetzes). Die zweite erst anlegen, wenn die GitHub-App
des Prüfnetzes installiert ist, sonst lässt sich nichts mehr mergen.

## Grenzen

Ein Modul hat kein eigenes Netz und keine Dateien. Daten holt es über `werkzeug(name, args)` oder `jhmod_modul::http`
(nur `https`), und nur über die Werkzeuge und Origins, die `jhmod.json` beantragt und ein Mensch am Host freigibt.
Mehr dazu in `AGENTS.md`. Rechen- und Speicherbudget, Rufe je Ereignis und die Größe der Ansicht sind
begrenzt; die Werte stehen im Vertrag des SDK (`vertrag.json`).

## Wissen beitragen

Das Wissen (Fehlercodes, Messwerte, Prüfreihenfolgen, Adapter) steht als Daten unter `daten/` (CC BY 4.0, siehe `LICENSE-DATEN`);
der Code ist MIT oder Apache-2.0. Eine Zeile ergänzen und `cargo test` laufen lassen genügt. Nur eigene Worte, eigene Messungen
oder frei lizenziertes Wissen, nie aus Normtexten, Handbüchern, Kaufsoftware oder GPL-Projekten: `AGENTS.md`, Abschnitt
„Wissen beitragen“.
