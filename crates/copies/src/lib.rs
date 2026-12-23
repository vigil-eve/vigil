//! What a pilot copies in EVE, parsed. Only the parsed result is kept; the copied text is
//! never stored (CLAUDE.md, rule 6).
//!
//! EVE copies a window as lines of tab-separated columns:
//! - d-scan: type ID, item name, type name, distance ("-" when none).
//! - probe scanner: ID (ABC-123), "Cosmic Anomaly" / "Cosmic Signature", group, name, signal
//!   ("100.0%"), distance ("17.92 AU"); group and name are empty until scanned down.
//! - Local member list: one pilot name per line.
//! - fitting (EFT): "[Ship, Fit name]" then one module, drone or charge per line.
//! - Locations window (saved bookmarks; owner, 2026-12-23): the columns the player chose, in their
//!   order (label, folder, date, solar system, jumps, notes…), and labels the player wrote. Read by
//!   content, not by position (`locations`): a signature ID at the start of a cell, a known site
//!   name inside a cell, a solar system name in a cell of its own. The site and system names come
//!   from the app (the site guides and the map); this crate knows none. Only the ID, the matched
//!   site name and group, and the matched system are kept, with a count of the other bookmarks:
//!   never the rest of the label, folders, creators, notes or dates.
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
    /// Sites from the Locations window; `others`: bookmarks with no known site (stations, safe
    /// spots, wormholes…), counted only.
    Locations { sites: Vec<Bookmark>, others: u32 },
}

/// A site bookmark from the Locations window: only what Vigil recognised in it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bookmark {
    /// The signature ID at the start of the label, if it has one.
    pub id: Option<String>,
    /// The site's name as the guides write it.
    pub name: String,
    /// The site's group from the guides ("Gas Site", "Relic Site", "Combat Anomaly"…).
    pub group: Option<String>,
    /// The solar system from the line's own solar system column, if shown.
    pub system: Option<String>,
}

/// A known site found in some text (the app's site guides): its name, group, and how many words
/// the name has.
#[derive(Debug, Clone, PartialEq)]
pub struct SiteMatch {
    pub name: String,
    pub group: Option<String>,
    pub words: usize,
}

impl Copy {
    /// "D-SCAN", "PROBES", "LOCAL", "FIT", "LOCATIONS".
    pub fn label(&self) -> &'static str {
        match self {
            Copy::Dscan { .. } => "D-SCAN",
            Copy::Probes { .. } => "PROBES",
            Copy::Local { .. } => "LOCAL",
            Copy::Fit(_) => "FIT",
            Copy::Locations { .. } => "LOCATIONS",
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

/// What `text` is, or None if it is none of the copies Vigil reads. A Locations copy needs the
/// site and system names: see `parse_with`.
pub fn parse(text: &str) -> Option<Copy> {
    let lines = lines(text)?;
    probes(&lines).or_else(|| dscan(&lines)).or_else(|| fit(&lines)).or_else(|| local(&lines))
}

/// Like `parse`, and reads Locations copies too. `site` finds the longest known site name in a
/// text (whole words, any case); `system` says whether a whole cell is a solar system's name (and
/// gives it as the map writes it). The probe scanner, d-scan and fits come first; then Locations,
/// before Local, so bookmark labels are never read as pilot names.
pub fn parse_with(text: &str, site: &dyn Fn(&str) -> Option<SiteMatch>, system: &dyn Fn(&str) -> Option<String>) -> Option<Copy> {
    let lines = lines(text)?;
    probes(&lines)
        .or_else(|| dscan(&lines))
        .or_else(|| fit(&lines))
        .or_else(|| locations(&lines, site, system))
        .or_else(|| local(&lines))
}

fn lines(text: &str) -> Option<Vec<&str>> {
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.trim().is_empty()).collect();
    (!lines.is_empty() && lines.len() <= 5000).then_some(lines)
}

/// A Locations copy (owner, 2026-12-23, LOCATIONS_COPY_PROMPT.md). A line is a site line when a
/// cell starts with a signature ID and the rest of that cell holds a known site name, or a cell
/// holds a known site name of two words or more (one-word names such as "Ruins" count only after
/// an ID). The copy is Locations when it has columns and at least one site line (a Local list has
/// no columns), or, without columns, when a line has an ID and a site, or more than half the lines
/// are site lines.
fn locations(lines: &[&str], site: &dyn Fn(&str) -> Option<SiteMatch>, system: &dyn Fn(&str) -> Option<String>) -> Option<Copy> {
    let mut sites = Vec::new();
    let (mut with_id, mut has_columns) = (0, false);
    for line in lines {
        let cells: Vec<&str> = columns(line).into_iter().filter(|c| !c.is_empty()).collect();
        has_columns |= cells.len() > 1;
        // An ID at the start of a cell, and what follows it in that cell.
        let id = cells.iter().find_map(|c| {
            let (first, rest) = c.split_once(char::is_whitespace).unwrap_or((c, ""));
            is_sig_id(first).then_some((first, rest, *c))
        });
        let after_id = id.and_then(|(_, rest, _)| site(rest));
        let found = after_id.clone().or_else(|| {
            cells.iter().filter_map(|c| site(c)).filter(|m| m.words >= 2).max_by_key(|m| m.name.len())
        });
        let Some(found) = found else { continue };
        with_id += usize::from(after_id.is_some());
        let site_cell = id.filter(|_| after_id.is_some()).map(|(_, _, c)| c);
        let system = cells.iter().filter(|c| Some(**c) != site_cell).find_map(|c| system(c));
        sites.push(Bookmark { id: id.map(|(i, _, _)| i.to_owned()), name: found.name, group: found.group, system });
    }
    let is = if has_columns { !sites.is_empty() } else { with_id > 0 || sites.len() * 2 > lines.len() };
    is.then(|| Copy::Locations { others: (lines.len() - sites.len()) as u32, sites })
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
