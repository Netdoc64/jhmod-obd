//! Kleiner Formelrechner für die Messwerte der Datendateien.
//!
//! Eine Formel steht in den Daten als Text, etwa `(A*256+B)/4` für die Motordrehzahl. Gerechnet wird mit den
//! Antwortbytes `A` bis `H` (A ist das erste Datenbyte nach der PID). Es gibt **keine** Skriptausführung: keine
//! Funktionen, keine Namen außer `A`–`H`, keine Schleifen, kein Zugriff nach außen. Der Text wird in einen kleinen
//! Baum übersetzt und dieser mit Zahlen ausgewertet.
//!
//! Erlaubt:
//!
//! | Zeichen | Bedeutung | Bindung (schwach → stark) |
//! |---|---|---|
//! | `\|` | Bit-ODER | 1 |
//! | `^` | Bit-XOR | 2 |
//! | `&` | Bit-UND | 3 |
//! | `<<` `>>` | Bits schieben (0 bis 52) | 4 |
//! | `+` `-` | Plus, Minus | 5 |
//! | `*` `/` `%` | Mal, geteilt, Rest | 6 |
//! | `-x` `+x` | Vorzeichen | 7 |
//! | `( )` | Klammern | |
//!
//! Zahlen: `12`, `0.25`, `0x1F`. Bit-Rechnen verlangt ganze Zahlen; sonst kommt [`FormelFehler::NichtGanzzahlig`].
//! Länge und Tiefe sind begrenzt ([`LAENGE_MAX`], [`TIEFE_MAX`]), damit eine Formel aus fremden Daten nie
//! unbegrenzt rechnet.

use std::fmt;

/// Längste Formel in Zeichen.
pub const LAENGE_MAX: usize = 200;
/// Tiefste Verschachtelung (Klammern und Vorzeichen).
pub const TIEFE_MAX: usize = 32;
/// Anzahl der Variablen `A` bis `H`.
pub const VARIABLEN_MAX: usize = 8;

/// Warum eine Formel nicht übersetzt oder nicht gerechnet werden konnte.
#[derive(Debug, Clone, PartialEq)]
pub enum FormelFehler {
    Leer,
    ZuLang,
    ZuTief,
    /// Unerlaubtes Zeichen an dieser Stelle.
    Zeichen(char, usize),
    /// Zahl nicht lesbar.
    Zahl(String),
    /// An dieser Stelle fehlt etwas (Zahl, Variable, Klammer, Ende).
    Erwartet(&'static str, usize),
    /// Die Formel nennt eine Variable, zu der es kein Byte gibt.
    WertFehlt(char),
    DurchNull,
    NichtGanzzahlig,
    SchiebenUngueltig,
    /// Ergebnis ist keine endliche Zahl.
    Ueberlauf,
}

impl fmt::Display for FormelFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Leer => write!(f, "Die Formel ist leer."),
            Self::ZuLang => write!(f, "Die Formel ist länger als {LAENGE_MAX} Zeichen."),
            Self::ZuTief => write!(f, "Die Formel ist zu tief verschachtelt (höchstens {TIEFE_MAX})."),
            Self::Zeichen(c, p) => write!(f, "Unerlaubtes Zeichen '{c}' an Stelle {p}."),
            Self::Zahl(z) => write!(f, "Die Zahl '{z}' ist nicht lesbar."),
            Self::Erwartet(was, p) => write!(f, "An Stelle {p} wird {was} erwartet."),
            Self::WertFehlt(v) => write!(f, "Zu {v} gibt es kein Antwortbyte."),
            Self::DurchNull => write!(f, "Teilen durch null."),
            Self::NichtGanzzahlig => write!(f, "Bit-Rechnen braucht ganze Zahlen."),
            Self::SchiebenUngueltig => write!(f, "Schieben nur um 0 bis 52 Bits."),
            Self::Ueberlauf => write!(f, "Das Ergebnis ist keine endliche Zahl."),
        }
    }
}

impl std::error::Error for FormelFehler {}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Op {
    Plus,
    Minus,
    Mal,
    Geteilt,
    Rest,
    Und,
    Oder,
    Xor,
    Links,
    Rechts,
}

#[derive(Debug, Clone, PartialEq)]
enum Knoten {
    Zahl(f64),
    Var(usize),
    Neg(Box<Knoten>),
    Bin(Op, Box<Knoten>, Box<Knoten>),
}

#[derive(Debug, Clone, PartialEq)]
enum Zeichen {
    Zahl(f64),
    Var(usize),
    Op(Op),
    Auf,
    Zu,
}

/// Eine übersetzte Formel. Übersetzen einmal, rechnen beliebig oft.
#[derive(Debug, Clone, PartialEq)]
pub struct Formel {
    wurzel: Knoten,
    variablen: usize,
}

impl Formel {
    /// Übersetzt den Formeltext.
    pub fn parse(text: &str) -> Result<Self, FormelFehler> {
        if text.trim().is_empty() {
            return Err(FormelFehler::Leer);
        }
        if text.chars().count() > LAENGE_MAX {
            return Err(FormelFehler::ZuLang);
        }
        let zeichen = zerlegen(text)?;
        let mut p = Parser { z: &zeichen, i: 0, tiefe: 0, variablen: 0 };
        let wurzel = p.oder()?;
        if p.i < zeichen.len() {
            return Err(FormelFehler::Erwartet("ein Operator oder das Ende", p.i));
        }
        Ok(Self { wurzel, variablen: p.variablen })
    }

    /// Wie viele Antwortbytes die Formel mindestens braucht (`A` allein: 1, `B` : 2).
    pub fn bytes_noetig(&self) -> usize {
        self.variablen
    }

    /// Rechnet mit den Werten für `A`, `B`, … in dieser Reihenfolge.
    pub fn rechne(&self, werte: &[f64]) -> Result<f64, FormelFehler> {
        let r = auswerten(&self.wurzel, werte)?;
        if r.is_finite() {
            Ok(r)
        } else {
            Err(FormelFehler::Ueberlauf)
        }
    }

    /// Rechnet mit den Antwortbytes einer PID.
    pub fn rechne_bytes(&self, bytes: &[u8]) -> Result<f64, FormelFehler> {
        let w: Vec<f64> = bytes.iter().take(VARIABLEN_MAX).map(|b| f64::from(*b)).collect();
        self.rechne(&w)
    }
}

/// Übersetzt und rechnet in einem Schritt (für Prüfungen und einmalige Rufe).
pub fn rechne(text: &str, bytes: &[u8]) -> Result<f64, FormelFehler> {
    Formel::parse(text)?.rechne_bytes(bytes)
}

fn zerlegen(text: &str) -> Result<Vec<Zeichen>, FormelFehler> {
    let z: Vec<char> = text.chars().collect();
    let mut aus = Vec::new();
    let mut i = 0;
    while i < z.len() {
        let c = z[i];
        match c {
            ' ' | '\t' => i += 1,
            '(' => {
                aus.push(Zeichen::Auf);
                i += 1;
            }
            ')' => {
                aus.push(Zeichen::Zu);
                i += 1;
            }
            '+' => {
                aus.push(Zeichen::Op(Op::Plus));
                i += 1;
            }
            '-' => {
                aus.push(Zeichen::Op(Op::Minus));
                i += 1;
            }
            '*' => {
                aus.push(Zeichen::Op(Op::Mal));
                i += 1;
            }
            '/' => {
                aus.push(Zeichen::Op(Op::Geteilt));
                i += 1;
            }
            '%' => {
                aus.push(Zeichen::Op(Op::Rest));
                i += 1;
            }
            '&' => {
                aus.push(Zeichen::Op(Op::Und));
                i += 1;
            }
            '|' => {
                aus.push(Zeichen::Op(Op::Oder));
                i += 1;
            }
            '^' => {
                aus.push(Zeichen::Op(Op::Xor));
                i += 1;
            }
            '<' | '>' => {
                if z.get(i + 1) == Some(&c) {
                    aus.push(Zeichen::Op(if c == '<' { Op::Links } else { Op::Rechts }));
                    i += 2;
                } else {
                    return Err(FormelFehler::Zeichen(c, i));
                }
            }
            'A'..='H' => {
                aus.push(Zeichen::Var(usize::from(c as u8 - b'A')));
                i += 1;
            }
            '0'..='9' => {
                let start = i;
                if c == '0' && matches!(z.get(i + 1), Some('x') | Some('X')) {
                    i += 2;
                    let h = i;
                    while i < z.len() && z[i].is_ascii_hexdigit() {
                        i += 1;
                    }
                    let s: String = z[h..i].iter().collect();
                    let n = u64::from_str_radix(&s, 16)
                        .ok()
                        .filter(|n| *n < (1u64 << 53))
                        .ok_or_else(|| FormelFehler::Zahl(z[start..i].iter().collect()))?;
                    aus.push(Zeichen::Zahl(n as f64));
                } else {
                    while i < z.len() && z[i].is_ascii_digit() {
                        i += 1;
                    }
                    if i < z.len() && z[i] == '.' {
                        i += 1;
                        while i < z.len() && z[i].is_ascii_digit() {
                            i += 1;
                        }
                    }
                    let s: String = z[start..i].iter().collect();
                    let n: f64 = s.parse().map_err(|_| FormelFehler::Zahl(s.clone()))?;
                    if !n.is_finite() {
                        return Err(FormelFehler::Zahl(s));
                    }
                    aus.push(Zeichen::Zahl(n));
                }
            }
            _ => return Err(FormelFehler::Zeichen(c, i)),
        }
    }
    Ok(aus)
}

struct Parser<'a> {
    z: &'a [Zeichen],
    i: usize,
    tiefe: usize,
    variablen: usize,
}

impl Parser<'_> {
    fn naechst_op(&self, erlaubt: &[Op]) -> Option<Op> {
        match self.z.get(self.i) {
            Some(Zeichen::Op(o)) if erlaubt.contains(o) => Some(*o),
            _ => None,
        }
    }

    fn stufe(
        &mut self,
        ops: &[Op],
        tiefer: fn(&mut Self) -> Result<Knoten, FormelFehler>,
    ) -> Result<Knoten, FormelFehler> {
        let mut links = tiefer(self)?;
        while let Some(o) = self.naechst_op(ops) {
            self.i += 1;
            let rechts = tiefer(self)?;
            links = Knoten::Bin(o, Box::new(links), Box::new(rechts));
        }
        Ok(links)
    }

    fn oder(&mut self) -> Result<Knoten, FormelFehler> {
        self.stufe(&[Op::Oder], Self::xor)
    }
    fn xor(&mut self) -> Result<Knoten, FormelFehler> {
        self.stufe(&[Op::Xor], Self::und)
    }
    fn und(&mut self) -> Result<Knoten, FormelFehler> {
        self.stufe(&[Op::Und], Self::schieben)
    }
    fn schieben(&mut self) -> Result<Knoten, FormelFehler> {
        self.stufe(&[Op::Links, Op::Rechts], Self::summe)
    }
    fn summe(&mut self) -> Result<Knoten, FormelFehler> {
        self.stufe(&[Op::Plus, Op::Minus], Self::produkt)
    }
    fn produkt(&mut self) -> Result<Knoten, FormelFehler> {
        self.stufe(&[Op::Mal, Op::Geteilt, Op::Rest], Self::vorzeichen)
    }

    fn vorzeichen(&mut self) -> Result<Knoten, FormelFehler> {
        match self.z.get(self.i) {
            Some(Zeichen::Op(o @ (Op::Minus | Op::Plus))) => {
                let minus = *o == Op::Minus;
                self.i += 1;
                self.tiefer()?;
                let k = self.vorzeichen();
                self.tiefe -= 1;
                let k = k?;
                Ok(if minus { Knoten::Neg(Box::new(k)) } else { k })
            }
            _ => self.atom(),
        }
    }

    fn tiefer(&mut self) -> Result<(), FormelFehler> {
        self.tiefe += 1;
        if self.tiefe > TIEFE_MAX {
            return Err(FormelFehler::ZuTief);
        }
        Ok(())
    }

    fn atom(&mut self) -> Result<Knoten, FormelFehler> {
        let stelle = self.i;
        match self.z.get(self.i) {
            Some(Zeichen::Zahl(n)) => {
                self.i += 1;
                Ok(Knoten::Zahl(*n))
            }
            Some(Zeichen::Var(v)) => {
                self.i += 1;
                self.variablen = self.variablen.max(v + 1);
                Ok(Knoten::Var(*v))
            }
            Some(Zeichen::Auf) => {
                self.i += 1;
                self.tiefer()?;
                let k = self.oder();
                self.tiefe -= 1;
                let k = k?;
                if self.z.get(self.i) == Some(&Zeichen::Zu) {
                    self.i += 1;
                    Ok(k)
                } else {
                    Err(FormelFehler::Erwartet("eine schließende Klammer", self.i))
                }
            }
            _ => Err(FormelFehler::Erwartet("eine Zahl, ein Byte (A–H) oder eine Klammer", stelle)),
        }
    }
}

fn ganz(x: f64) -> Result<i64, FormelFehler> {
    if x.fract() == 0.0 && x.abs() < 9_007_199_254_740_992.0 {
        Ok(x as i64)
    } else {
        Err(FormelFehler::NichtGanzzahlig)
    }
}

fn auswerten(k: &Knoten, w: &[f64]) -> Result<f64, FormelFehler> {
    match k {
        Knoten::Zahl(n) => Ok(*n),
        Knoten::Var(v) => w.get(*v).copied().ok_or(FormelFehler::WertFehlt((b'A' + *v as u8) as char)),
        Knoten::Neg(x) => Ok(-auswerten(x, w)?),
        Knoten::Bin(op, a, b) => {
            let a = auswerten(a, w)?;
            let b = auswerten(b, w)?;
            match op {
                Op::Plus => Ok(a + b),
                Op::Minus => Ok(a - b),
                Op::Mal => Ok(a * b),
                Op::Geteilt if b == 0.0 => Err(FormelFehler::DurchNull),
                Op::Geteilt => Ok(a / b),
                Op::Rest if b == 0.0 => Err(FormelFehler::DurchNull),
                Op::Rest => Ok(a % b),
                Op::Und => Ok((ganz(a)? & ganz(b)?) as f64),
                Op::Oder => Ok((ganz(a)? | ganz(b)?) as f64),
                Op::Xor => Ok((ganz(a)? ^ ganz(b)?) as f64),
                Op::Links | Op::Rechts => {
                    let n = ganz(b)?;
                    if !(0..=52).contains(&n) {
                        return Err(FormelFehler::SchiebenUngueltig);
                    }
                    let x = ganz(a)?;
                    Ok(if *op == Op::Links { (x << n) as f64 } else { (x >> n) as f64 })
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nahe(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn drehzahl_und_temperatur() {
        // 0x1AF8 = 6904 -> 1726 U/min
        assert!(nahe(rechne("(A*256+B)/4", &[0x1A, 0xF8]).unwrap(), 1726.0));
        assert!(nahe(rechne("A-40", &[0x7B]).unwrap(), 83.0));
        assert!(nahe(rechne("A*100/255", &[0xFF]).unwrap(), 100.0));
        assert!(nahe(rechne("(A-128)*100/128", &[0x40]).unwrap(), -50.0));
    }

    #[test]
    fn bits_und_vorrang() {
        assert!(nahe(rechne("A & 0x80", &[0xFF]).unwrap(), 128.0));
        assert!(nahe(rechne("(A >> 4) & 0xF", &[0xA5]).unwrap(), 10.0));
        assert!(nahe(rechne("1 << 3 | 1", &[]).unwrap(), 9.0));
        // Punkt vor Strich, Vorzeichen
        assert!(nahe(rechne("2+3*4", &[]).unwrap(), 14.0));
        assert!(nahe(rechne("-A+10", &[4]).unwrap(), 6.0));
        assert!(nahe(rechne("--A", &[4]).unwrap(), 4.0));
        assert!(nahe(rechne("7 % 4", &[]).unwrap(), 3.0));
        assert!(nahe(rechne("0.25*A", &[8]).unwrap(), 2.0));
    }

    #[test]
    fn fehler_sind_klar() {
        assert_eq!(Formel::parse("  "), Err(FormelFehler::Leer));
        assert!(matches!(Formel::parse("A+"), Err(FormelFehler::Erwartet(..))));
        assert!(matches!(Formel::parse("(A"), Err(FormelFehler::Erwartet(..))));
        assert!(matches!(Formel::parse("A B"), Err(FormelFehler::Erwartet(..))));
        assert!(matches!(Formel::parse("a+1"), Err(FormelFehler::Zeichen('a', 0))));
        assert!(matches!(Formel::parse("sin(A)"), Err(FormelFehler::Zeichen('s', 0))));
        assert!(matches!(Formel::parse("A < 3"), Err(FormelFehler::Zeichen('<', _))));
        assert!(matches!(Formel::parse("1e5"), Err(FormelFehler::Zeichen('e', _))));
        assert_eq!(rechne("A/B", &[1, 0]), Err(FormelFehler::DurchNull));
        assert_eq!(rechne("A%B", &[1, 0]), Err(FormelFehler::DurchNull));
        assert_eq!(rechne("A+B", &[1]), Err(FormelFehler::WertFehlt('B')));
        assert!(rechne("A.5 & 1", &[1]).is_err());
        assert_eq!(rechne("0.5 & 1", &[]), Err(FormelFehler::NichtGanzzahlig));
        assert_eq!(rechne("1 << 60", &[]), Err(FormelFehler::SchiebenUngueltig));
        assert!(matches!(Formel::parse("0xZZ"), Err(FormelFehler::Zahl(_))));
    }

    #[test]
    fn grenzen_halten() {
        let lang = "1+".repeat(LAENGE_MAX);
        assert_eq!(Formel::parse(&lang), Err(FormelFehler::ZuLang));
        let tief = format!("{}1{}", "(".repeat(TIEFE_MAX + 1), ")".repeat(TIEFE_MAX + 1));
        assert_eq!(Formel::parse(&tief), Err(FormelFehler::ZuTief));
        let minus = format!("{}1", "-".repeat(TIEFE_MAX + 1));
        assert_eq!(Formel::parse(&minus), Err(FormelFehler::ZuTief));
        let ok = format!("{}1{}", "(".repeat(TIEFE_MAX), ")".repeat(TIEFE_MAX));
        assert!(nahe(rechne(&ok, &[]).unwrap(), 1.0));
    }

    #[test]
    fn bytes_noetig_zaehlt_hoechste_variable() {
        assert_eq!(Formel::parse("5").unwrap().bytes_noetig(), 0);
        assert_eq!(Formel::parse("A").unwrap().bytes_noetig(), 1);
        assert_eq!(Formel::parse("(A*256+B)/4+D").unwrap().bytes_noetig(), 4);
    }
}
