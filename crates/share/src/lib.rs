//! Share links (docs/design/SHARE.md): a D-SCAN or LOCAL analysis packed into a URL that the
//! viewer page (web/share) shows. The data follows "#", which browsers never send to a server.
//!
//! A link carries the analysis only. This crate never sees raw clipboard text, the sharer's
//! name, nor who is blue: its input has no field for them.
//!
//! The format is `v1`: web/share/decode.js reads it too. Never change what v1 means; a new
//! layout is v2.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use copies::dscan;

pub mod local;
mod wire;

pub use local::Local;
use wire::{Reader, Writer};

/// The longest link: it has to fit in a Discord message (2,000 characters) with some words.
pub const MAX_LINK: usize = 1800;
/// Unpacked data larger than this is refused.
const MAX_UNPACKED: usize = 64 * 1024;
/// 2026-01-01T00:00Z, in minutes since 1970: times are counted from here.
const EPOCH_MIN: i64 = 1_767_225_600 / 60;

/// When and where it was copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Head {
    /// Minutes since 1970 (UTC, which is EVE time).
    pub minute: i64,
    /// None: hidden by the sharer, or not known.
    pub system: Option<u32>,
}

impl Head {
    pub fn new(at_ms: i64, system: Option<u32>) -> Head {
        Head { minute: at_ms.div_euclid(60_000), system }
    }

    fn write(&self, w: &mut Writer) {
        w.byte(self.system.is_some() as u8);
        w.num((self.minute - EPOCH_MIN).max(0) as u64);
        if let Some(s) = self.system {
            w.num(s as u64);
        }
    }

    fn read(r: &mut Reader) -> Option<Head> {
        let has_system = r.byte()? & 1 != 0;
        let minute = EPOCH_MIN + i64::from(r.num()?);
        Some(Head { minute, system: if has_system { Some(r.num()?) } else { None } })
    }
}

/// `https://viewer/#v1.d.…`
fn link(viewer: &str, kind: char, raw: &[u8]) -> String {
    format!("{viewer}#v1.{kind}.{}", URL_SAFE_NO_PAD.encode(miniz_oxide::deflate::compress_to_vec(raw, 10)))
}

/// A link's kind and unpacked data.
fn open(link: &str) -> Option<(char, Vec<u8>)> {
    let mut parts = link.split_once('#')?.1.splitn(3, '.');
    if parts.next()? != "v1" {
        return None;
    }
    let kind = parts.next()?.chars().next()?;
    let packed = URL_SAFE_NO_PAD.decode(parts.next()?).ok()?;
    Some((kind, miniz_oxide::inflate::decompress_to_vec_with_limit(&packed, MAX_UNPACKED).ok()?))
}

// ---- d-scan ---------------------------------------------------------------------------------------

/// A d-scan analysis as a link holds it (codes: see copies::dscan).
#[derive(Debug, Clone, PartialEq)]
pub struct Dscan {
    pub ships: u32,
    pub others: u32,
    pub drones: u32,
    pub fighters: u32,
    pub structures: u32,
    pub wrecks: u32,
    pub npcs: u32,
    /// Ships per role, in the order of ROLES.
    pub roles: Vec<u32>,
    pub signals: Vec<Hulls>,
    /// (code, count)
    pub conditions: Vec<(u8, u32)>,
    /// 0 = none, else its place in FLEETS + 1.
    pub fleet: u8,
    pub lines: Vec<(u8, u32)>,
    /// 0 none, 1 low, 2 medium, 3 high.
    pub threat: u8,
}

/// One signal of interest.
#[derive(Debug, Clone, PartialEq)]
pub struct Hulls {
    /// Its place in SIGNALS.
    pub code: u8,
    /// (type ID, count), most first.
    pub hulls: Vec<(u32, u32)>,
    /// Ships of hulls left out to keep the link short.
    pub more: u32,
}

impl From<&dscan::Report> for Dscan {
    fn from(r: &dscan::Report) -> Dscan {
        Dscan {
            ships: r.ships,
            others: r.others,
            drones: r.drones,
            fighters: r.fighters,
            structures: r.structures,
            wrecks: r.wrecks,
            npcs: r.npcs,
            roles: r.roles.iter().map(|x| x.1).collect(),
            signals: r
                .signals
                .iter()
                .filter_map(|s| {
                    let code = dscan::SIGNALS.iter().position(|x| x.0 == s.chip)? as u8;
                    Some(Hulls { code, hulls: s.ids.iter().zip(&s.hulls).map(|(&id, h)| (id, h.1)).collect(), more: 0 })
                })
                .collect(),
            conditions: r.conditions.iter().map(|c| (c.code, c.count)).collect(),
            fleet: r.fleet.as_deref().and_then(|f| dscan::FLEETS.iter().position(|x| *x == f)).map_or(0, |i| i as u8 + 1),
            lines: r.line_codes.iter().map(|l| l.code()).collect(),
            threat: r.threat as u8,
        }
    }
}

impl Dscan {
    /// At most `n` hulls per signal; the rest are only counted.
    fn cut(&self, n: usize) -> Dscan {
        let mut d = self.clone();
        for s in &mut d.signals {
            s.more += s.hulls.iter().skip(n).map(|h| h.1).sum::<u32>();
            s.hulls.truncate(n);
        }
        d
    }

    fn bytes(&self, head: &Head) -> Vec<u8> {
        let mut w = Writer::default();
        head.write(&mut w);
        for n in [self.ships, self.others, self.drones, self.fighters, self.structures, self.wrecks, self.npcs] {
            w.num(n as u64);
        }
        w.list(&self.roles, |w, n| w.num(*n as u64));
        w.list(&self.signals, |w, s| {
            w.byte(s.code);
            w.list(&s.hulls, |w, h| {
                w.num(h.0 as u64);
                w.num(h.1 as u64);
            });
            w.num(s.more as u64);
        });
        let pair = |w: &mut Writer, c: &(u8, u32)| {
            w.byte(c.0);
            w.num(c.1 as u64);
        };
        w.list(&self.conditions, pair);
        w.byte(self.fleet);
        w.list(&self.lines, pair);
        w.byte(self.threat);
        w.0
    }

    fn read(r: &mut Reader) -> Option<Dscan> {
        Some(Dscan {
            ships: r.num()?,
            others: r.num()?,
            drones: r.num()?,
            fighters: r.num()?,
            structures: r.num()?,
            wrecks: r.num()?,
            npcs: r.num()?,
            roles: r.list(|r| r.num())?,
            signals: r.list(|r| Some(Hulls { code: r.byte()?, hulls: r.list(|r| Some((r.num()?, r.num()?)))?, more: r.num()? }))?,
            conditions: r.list(|r| Some((r.byte()?, r.num()?)))?,
            fleet: r.byte()?,
            lines: r.list(|r| Some((r.byte()?, r.num()?)))?,
            threat: r.byte()?,
        })
    }
}

/// The link for a d-scan; a scan with very many different hulls keeps the most numerous.
pub fn dscan_link(viewer: &str, head: &Head, report: &dscan::Report) -> String {
    let full = Dscan::from(report);
    let mut n = full.signals.iter().map(|s| s.hulls.len()).max().unwrap_or(0);
    loop {
        let l = link(viewer, 'd', &full.cut(n).bytes(head));
        if l.len() <= MAX_LINK || n == 0 {
            return l;
        }
        n -= 1;
    }
}

/// "Vigil d-scan: 14 ships · tackle gang · HIC ×1, Loki ×2 · DANGER"
pub fn dscan_summary(r: &dscan::Report) -> String {
    const SHOWN: usize = 5;
    let mut parts = vec![match r.ships {
        0 => "no ships".to_owned(),
        1 => "1 ship".to_owned(),
        n => format!("{n} ships"),
    }];
    if let Some(f) = &r.fleet {
        // Only the first letter goes small: "doctrine fleet with EWAR".
        let mut c = f.chars();
        parts.push(c.next().map(|x| x.to_lowercase().collect::<String>() + c.as_str()).unwrap_or_default());
    }
    let mut hulls: Vec<(String, u32)> = Vec::new();
    for s in &r.signals {
        if matches!(s.chip, "HIC" | "DICTOR") {
            hulls.push((s.chip.to_owned(), s.hulls.iter().map(|h| h.1).sum()));
        } else {
            hulls.extend(s.hulls.iter().cloned());
        }
    }
    if !hulls.is_empty() {
        let more: u32 = hulls.iter().skip(SHOWN).map(|h| h.1).sum();
        let mut text = hulls.iter().take(SHOWN).map(|(h, n)| format!("{h} ×{n}")).collect::<Vec<_>>().join(", ");
        if more > 0 {
            text += &format!(", +{more} more");
        }
        parts.push(text);
    }
    match r.threat {
        dscan::Level::High => parts.push("DANGER".into()),
        dscan::Level::Medium => parts.push("medium threat".into()),
        dscan::Level::Low => parts.push("low threat".into()),
        dscan::Level::None => {}
    }
    format!("Vigil d-scan: {}", parts.join(" · "))
}

// ---- reading a link back ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    Dscan(Dscan),
    Local(Local),
}

/// Reads a link; None if it is damaged or not a v1 link.
pub fn decode(link: &str) -> Option<(Head, Body)> {
    let (kind, raw) = open(link)?;
    let mut r = Reader::new(&raw);
    let head = Head::read(&mut r)?;
    let body = match kind {
        'd' => Body::Dscan(Dscan::read(&mut r)?),
        'l' => Body::Local(Local::read(&mut r)?),
        _ => return None,
    };
    r.done().then_some((head, body))
}

#[cfg(test)]
mod tests;
