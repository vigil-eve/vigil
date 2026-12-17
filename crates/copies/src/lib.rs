//! What a pilot copies in EVE, parsed. Only the parsed result is kept; the copied text is
//! never stored (CLAUDE.md, rule 6).
//!
//! EVE copies a window as lines of tab-separated columns:
//! - d-scan: type ID, item name, type name, distance ("-" when none).
//! - probe scanner: ID (ABC-123), "Cosmic Anomaly" / "Cosmic Signature", group, name, signal
//!   ("100.0%"), distance ("17.92 AU"); group and name are empty until scanned down.
//! - Local member list: one pilot name per line.
//! - fitting (EFT): "[Ship, Fit name]" then one module, drone or charge per line.
//!
//! Anything else is not a copy Vigil reads.

use serde::Serialize;

pub mod dscan;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Copy {
    Dscan { rows: Vec<DscanRow> },
    Probes { sigs: Vec<Sig> },
    Local { pilots: Vec<String> },
    Fit(Fit),
}

impl Copy {
    /// "D-SCAN", "PROBES", "LOCAL", "FIT".
    pub fn label(&self) -> &'static str {
        match self {
            Copy::Dscan { .. } => "D-SCAN",
            Copy::Probes { .. } => "PROBES",
            Copy::Local { .. } => "LOCAL",
            Copy::Fit(_) => "FIT",
        }
    }
}

/// One d-scan line. The item's own name (often chosen by its pilot) is not kept.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DscanRow {
    pub type_id: u32,
    pub type_name: String,
    /// Kilometres; None when EVE shows "-" (not on the same grid or no distance).
    pub km: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SigKind {
    Anomaly,
    Signature,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sig {
    pub id: String,
    pub kind: SigKind,
    /// "Combat Site", "Gas Site", "Wormhole"...; None until scanned down.
    pub group: Option<String>,
    /// The site's name; None until scanned down.
    pub name: Option<String>,
    /// Signal strength, 0-100.
    pub signal: f64,
    pub au: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fit {
    pub ship: String,
    /// Modules, rigs, drones and charges as written, with a count ("x5") taken off.
    pub items: Vec<FitItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FitItem {
    pub name: String,
    /// Charge loaded in a module ("Heavy Assault Launcher II, Scourge Rage...").
    pub charge: Option<String>,
    pub count: u32,
    /// Offline modules are marked "/OFFLINE".
    pub offline: bool,
}

/// What `text` is, or None if it is none of the copies Vigil reads.
pub fn parse(text: &str) -> Option<Copy> {
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() || lines.len() > 5000 {
        return None;
    }
    probes(&lines).or_else(|| dscan(&lines)).or_else(|| fit(&lines)).or_else(|| local(&lines))
}

/// A line's columns. EVE separates them with tabs; a copy passed through something that
/// turned tabs into four spaces is read the same way.
fn columns(line: &str) -> Vec<&str> {
    if line.contains('\t') {
        line.split('\t').map(str::trim).collect()
    } else {
        line.split("    ").map(str::trim).collect()
    }
}

fn probes(lines: &[&str]) -> Option<Copy> {
    let sigs = lines
        .iter()
        .map(|l| {
            let c = columns(l);
            if c.len() != 6 || !is_sig_id(c[0]) {
                return None;
            }
            let kind = match c[1] {
                "Cosmic Anomaly" => SigKind::Anomaly,
                "Cosmic Signature" => SigKind::Signature,
                _ => return None,
            };
            let text = |s: &str| (!s.is_empty()).then(|| s.to_owned());
            Some(Sig {
                id: c[0].to_owned(),
                kind,
                group: text(c[2]),
                name: text(c[3]),
                signal: number(c[4].strip_suffix('%')?)?,
                au: distance_au(c[5]),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Copy::Probes { sigs })
}

/// "ABC-123".
fn is_sig_id(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7 && b[..3].iter().all(u8::is_ascii_uppercase) && b[3] == b'-' && b[4..].iter().all(u8::is_ascii_digit)
}

fn dscan(lines: &[&str]) -> Option<Copy> {
    let rows = lines
        .iter()
        .map(|l| {
            let c = columns(l);
            if c.len() != 4 {
                return None;
            }
            let type_id = c[0].parse().ok()?;
            if c[2].is_empty() {
                return None;
            }
            Some(DscanRow { type_id, type_name: c[2].to_owned(), km: distance_km(c[3]) })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Copy::Dscan { rows })
}

fn fit(lines: &[&str]) -> Option<Copy> {
    let head = lines[0].trim().strip_prefix('[')?.strip_suffix(']')?;
    let (ship, _name) = head.split_once(',')?;
    let ship = ship.trim();
    if ship.is_empty() || lines.len() < 2 {
        return None;
    }
    let items = lines[1..]
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.starts_with("[Empty "))
        .map(|l| {
            let (l, offline) = match l.strip_suffix("/OFFLINE") {
                Some(rest) => (rest.trim(), true),
                None => (l, false),
            };
            // "Hobgoblin II x5" (drones, cargo)
            let (l, count) = match l.rsplit_once(" x") {
                Some((name, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => (name, n.parse().unwrap_or(1)),
                _ => (l, 1),
            };
            let (name, charge) = match l.split_once(',') {
                Some((m, c)) => (m.trim().to_owned(), Some(c.trim().to_owned())),
                None => (l.to_owned(), None),
            };
            FitItem { name, charge, count, offline }
        })
        .collect();
    Some(Copy::Fit(Fit { ship: ship.to_owned(), items }))
}

/// A Local member list: every line could be a pilot name.
fn local(lines: &[&str]) -> Option<Copy> {
    let pilots: Vec<String> = lines.iter().map(|l| l.trim().to_owned()).collect();
    pilots.iter().all(|p| is_pilot_name(p)).then_some(Copy::Local { pilots })
}

/// EVE character names: 3-37 characters, letters, digits, spaces, apostrophes, hyphens and
/// dots; no tab, no leading or trailing space.
pub fn is_pilot_name(s: &str) -> bool {
    let n = s.chars().count();
    (3..=37).contains(&n)
        && s == s.trim()
        && !s.contains("  ")
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '\'' | '-' | '.'))
        && s.chars().any(|c| c.is_ascii_alphabetic() || c.is_ascii_digit())
}

/// "100.0" or "1,234" or "1 234" (EVE groups thousands by language).
fn number(s: &str) -> Option<f64> {
    let cleaned: String = s.chars().filter(|c| !matches!(c, ',' | ' ' | '\u{a0}' | '\u{202f}')).collect();
    cleaned.parse().ok()
}

/// "17.92 AU" → AU.
fn distance_au(s: &str) -> Option<f64> {
    let (n, unit) = s.rsplit_once(' ')?;
    let n = number(n)?;
    match unit {
        "AU" => Some(n),
        "km" => Some(n / 149_597_870.7),
        "m" => Some(n / 149_597_870_700.0),
        _ => None,
    }
}

/// "1,234 km", "2.5 AU", "800 m" → km; "-" → None.
fn distance_km(s: &str) -> Option<f64> {
    let (n, unit) = s.rsplit_once(' ')?;
    let n = number(n)?;
    match unit {
        "km" => Some(n),
        "m" => Some(n / 1000.0),
        "AU" => Some(n * 149_597_870.7),
        _ => None,
    }
}
