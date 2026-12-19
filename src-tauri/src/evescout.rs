//! Thera and Turnur shortcuts (milestone 4 step 4). EVE-Scout's public list of wormholes from
//! Thera and Turnur (`api.eve-scout.com/v2/public/signatures`, no key) is fetched only while
//! the travel window has a destination: when one is set, then again after the answer's
//! `max-age` (5 minutes today; at least 1 minute), with the last ETag (304: unchanged). A 429
//! waits its Retry-After (60 s when absent). Only connections into known space with at least
//! 2 hours left are used. The names of the scouts who report them are never kept.

use crate::map::{Hole, Map, Prefer, Route};
use crate::online::{self, Client, Why};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

type Ms = i64;
const MINUTE: Ms = 60_000;
const HOUR: Ms = 60 * MINUTE;
/// How often the list is fetched while a destination is set, when the answer gives no max-age.
const EVERY: Ms = 5 * MINUTE;
/// After a failed fetch.
const RETRY: Ms = MINUTE;
/// A connection with less time left is not suggested.
const MIN_LEFT: Ms = 2 * HOUR;
/// A shortcut must save at least this many jumps to be shown.
pub const MIN_SAVING: usize = 5;
pub const URL: &str = "https://api.eve-scout.com/v2/public/signatures";

/// One wormhole between Thera or Turnur (the hub) and a known-space system.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub id: String,
    pub hub: String,
    pub hub_id: u32,
    /// The signature in the hub.
    pub hub_sig: String,
    pub system: String,
    pub system_id: u32,
    /// The signature in the known-space system.
    pub sig: String,
    pub wh_type: String,
    /// EVE-Scout's largest ship size: small, medium, large, xlarge or capital.
    pub size: String,
    pub expires: Ms,
}

#[derive(Deserialize)]
struct Sig {
    id: String,
    #[serde(default)]
    signature_type: String,
    #[serde(default)]
    wh_type: Option<String>,
    #[serde(default)]
    max_ship_size: Option<String>,
    expires_at: String,
    out_system_id: u32,
    out_system_name: String,
    #[serde(default)]
    out_signature: Option<String>,
    in_system_id: u32,
    in_system_name: String,
    #[serde(default)]
    in_system_class: Option<String>,
    #[serde(default)]
    in_signature: Option<String>,
}

/// EVE-Scout's answer: the Thera and Turnur connections into known space.
pub fn parse(body: &str) -> Option<Vec<Link>> {
    let sigs: Vec<Sig> = serde_json::from_str(body).ok()?;
    Some(
        sigs.into_iter()
            .filter(|s| s.signature_type == "wormhole")
            .filter(|s| s.out_system_name == "Thera" || s.out_system_name == "Turnur")
            .filter(|s| matches!(s.in_system_class.as_deref(), Some("hs" | "ls" | "ns")))
            .filter_map(|s| {
                Some(Link {
                    expires: threat::iso_time(&s.expires_at)?,
                    id: s.id,
                    hub: s.out_system_name,
                    hub_id: s.out_system_id,
                    hub_sig: s.out_signature.unwrap_or_default(),
                    system: s.in_system_name,
                    system_id: s.in_system_id,
                    sig: s.in_signature.unwrap_or_default(),
                    wh_type: s.wh_type.unwrap_or_default(),
                    size: s.max_ship_size.unwrap_or_default(),
                })
            })
            .collect(),
    )
}

/// The latest list and when to fetch it again.
#[derive(Default)]
pub struct Scout {
    /// `None` until EVE-Scout has answered (and while Online features are off).
    links: Option<Vec<Link>>,
    next: Ms,
    /// The ETag of the list held, sent back to ask whether it changed.
    etag: Option<String>,
}

/// The parts of EVE-Scout's answer that matter (status 0: no answer).
#[derive(Debug, Default)]
pub struct Reply {
    pub status: u16,
    pub body: String,
    pub etag: Option<String>,
    pub cache_control: Option<String>,
    pub retry_after: Option<String>,
}

impl Scout {
    /// The list, or `None` while it is not known: then nothing can be said to have closed.
    pub fn links(&self) -> Option<&[Link]> {
        self.links.as_deref()
    }

    /// The ETag to send: only while a list is held (a 304 must have something to keep).
    pub fn etag(&self) -> Option<&str> {
        self.links.as_ref().and(self.etag.as_deref())
    }

    /// Takes in an answer; true when there is a new list.
    pub fn take(&mut self, r: &Reply, now: Ms) -> bool {
        let max_age = r
            .cache_control
            .as_deref()
            .and_then(|c| c.split(',').find_map(|p| p.trim().strip_prefix("max-age=")?.trim().parse::<i64>().ok()))
            .map_or(EVERY, |s| (s * 1000).max(MINUTE));
        match r.status {
            200 => match parse(&r.body) {
                Some(links) => {
                    self.links = Some(links);
                    self.etag = r.etag.clone();
                    self.next = now + max_age;
                    return true;
                }
                None => self.next = now + RETRY,
            },
            304 if self.links.is_some() => self.next = now + max_age,
            429 => {
                let wait = r.retry_after.as_deref().and_then(|v| v.trim().parse::<i64>().ok()).filter(|&s| s >= 0).unwrap_or(60);
                self.next = now + (wait * 1000).max(RETRY);
            }
            _ => self.next = now + RETRY,
        }
        false
    }
}

/// One wormhole jump on a shortcut route.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HoleHop {
    pub from: String,
    /// The signature to warp to in `from`.
    pub from_sig: String,
    pub to: String,
    pub hub: String,
    pub size: String,
    pub hours_left: i64,
    /// The main's ship (unfitted) is heavier than the wormhole lets through.
    pub too_big: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shortcut {
    pub route: Route,
    pub hops: Vec<HoleHop>,
    /// Jumps saved against the stargate route.
    pub saves: usize,
    /// The pilot chose it (USE).
    pub in_use: bool,
    /// Its EVE-Scout connection IDs (what USE keeps).
    pub ids: Vec<String>,
}

/// The travel window's route: by stargates, a shortcut found or in use, and whether a
/// shortcut in use has closed (left EVE-Scout's list).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Answer {
    pub route: Option<Route>,
    pub shortcut: Option<Shortcut>,
    pub closed: bool,
}

/// The heaviest ship (kg) a wormhole type lets through, from the wormhole data; else from
/// EVE-Scout's size word.
fn max_jump_mass(link: &Link) -> Option<f64> {
    static TYPES: LazyLock<HashMap<String, f64>> = LazyLock::new(|| {
        #[derive(Deserialize)]
        struct T {
            #[serde(rename = "maxJumpMass")]
            max_jump_mass: Option<f64>,
        }
        #[derive(Deserialize)]
        struct F {
            types: HashMap<String, T>,
        }
        serde_json::from_str::<F>(include_str!("../../data/wormholes/vigil_wormhole_types.json"))
            .map(|f| f.types.into_iter().filter_map(|(k, t)| Some((k, t.max_jump_mass?))).collect())
            .unwrap_or_default()
    });
    TYPES.get(&link.wh_type).copied().or(match link.size.as_str() {
        "small" => Some(5e6),
        "medium" => Some(62e6),
        "large" => Some(375e6),
        "xlarge" => Some(1e9),
        "capital" => Some(2e9),
        _ => None,
    })
}

/// Works out the route, and a shortcut through Thera or Turnur that saves at least
/// `MIN_SAVING` jumps. With `pinned` (a shortcut in use), the route goes through those
/// connections while they are listed; `closed` when one is gone.
#[allow(clippy::too_many_arguments)]
pub fn plan(
    map: &Map,
    from: &str,
    via: &[String],
    to: &str,
    prefer: Prefer,
    links: &[Link],
    pinned: &[String],
    avoid: &HashSet<u32>,
    ship_mass: Option<f64>,
    now: Ms,
) -> Answer {
    let gates = map.route_with(from, via, to, prefer, &[], avoid);
    let alive: Vec<&Link> = links.iter().filter(|l| l.expires > now).collect();
    let holes = |ls: &[&Link]| ls.iter().map(|l| Hole { a: l.hub_id, b: l.system_id }).collect::<Vec<_>>();

    if !pinned.is_empty() {
        let pins: Vec<&Link> = alive.iter().copied().filter(|l| pinned.contains(&l.id)).collect();
        if pins.len() < pinned.len() {
            return Answer { route: gates, shortcut: None, closed: true };
        }
        let route = map.route_with(from, via, to, prefer, &holes(&pins), avoid);
        let shortcut = route.as_ref().and_then(|r| describe(r, &pins, gates.as_ref(), ship_mass, now, true));
        return Answer { route, shortcut, closed: false };
    }

    let usable: Vec<&Link> = alive.into_iter().filter(|l| l.expires - now >= MIN_LEFT).collect();
    let shortcut = map
        .route_with(from, via, to, prefer, &holes(&usable), avoid)
        .and_then(|r| describe(&r, &usable, gates.as_ref(), ship_mass, now, false))
        .filter(|s| s.saves >= MIN_SAVING);
    Answer { route: gates, shortcut, closed: false }
}

/// The wormhole jumps of a route; None when it takes none.
fn describe(route: &Route, links: &[&Link], gates: Option<&Route>, ship_mass: Option<f64>, now: Ms, in_use: bool) -> Option<Shortcut> {
    let map = Map::get();
    let id = |name: &str| map.system(name).map(|s| s.id);
    let mut hops = Vec::new();
    let mut ids = Vec::new();
    for pair in route.systems.windows(2) {
        if !pair[1].hole {
            continue;
        }
        let (a, b) = (id(&pair[0].name)?, id(&pair[1].name)?);
        let link = links.iter().find(|l| (l.hub_id, l.system_id) == (a, b) || (l.hub_id, l.system_id) == (b, a))?;
        hops.push(HoleHop {
            from: pair[0].name.clone(),
            from_sig: if a == link.hub_id { link.hub_sig.clone() } else { link.sig.clone() },
            to: pair[1].name.clone(),
            hub: link.hub.clone(),
            size: link.size.clone(),
            hours_left: (link.expires - now).max(0) / HOUR,
            too_big: matches!((ship_mass, max_jump_mass(link)), (Some(m), Some(max)) if m > max),
        });
        if !ids.contains(&link.id) {
            ids.push(link.id.clone());
        }
    }
    if hops.is_empty() {
        return None;
    }
    // No stargate route at all (an island): any shortcut saves everything.
    let saves = gates.map_or(usize::MAX, |g| g.jumps.saturating_sub(route.jumps));
    Some(Shortcut { route: route.clone(), hops, saves, in_use, ids })
}

/// Fetches the list on its own thread for the life of the app, only while `wanted()` (a
/// destination is set), and calls `changed()` after each new list.
pub fn run(scout: Arc<Mutex<Scout>>, wanted: impl Fn() -> bool + Send + 'static, changed: impl Fn() + Send + 'static) {
    let _ = std::thread::Builder::new().name("vigil-evescout".into()).spawn(move || {
        let Some(client) = Client::new() else { return };
        loop {
            std::thread::sleep(Duration::from_secs(5));
            let now = now_ms();
            let due = scout.lock().map(|s| now >= s.next).unwrap_or(false);
            if !due || !online::on() || !wanted() {
                continue;
            }
            let etag = scout.lock().ok().and_then(|s| s.etag().map(str::to_owned));
            let mut req = client.get(URL);
            if let Some(tag) = &etag {
                req = req.header("If-None-Match", tag);
            }
            let reply = match req.send(Why::Background) {
                Ok(r) => Reply {
                    status: r.status,
                    etag: r.header("etag"),
                    cache_control: r.header("cache-control"),
                    retry_after: r.header("retry-after"),
                    body: r.body,
                },
                Err(_) => Reply::default(),
            };
            #[cfg(debug_assertions)]
            eprintln!("evescout: {}", reply.status);
            let mut got = false;
            if let Ok(mut s) = scout.lock() {
                // Switched off meanwhile: the list stays forgotten.
                if !online::on() {
                    continue;
                }
                got = s.take(&reply, now);
            }
            if got {
                changed();
            }
        }
    });
}

pub fn now_ms() -> Ms {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as Ms).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Invented connections in EVE-Scout's format.
    const SAMPLE: &str = r#"[
      {"id":"1","created_by_name":"Test Scout","signature_type":"wormhole","wh_type":"Q063","max_ship_size":"medium",
       "expires_at":"2030-01-01T12:00:00.000Z","remaining_hours":10,"out_system_id":31000005,"out_system_name":"Thera",
       "out_signature":"AAA-111","in_system_id":30000142,"in_system_class":"hs","in_system_name":"Jita","in_signature":"BBB-222"},
      {"id":"2","signature_type":"wormhole","wh_type":"V898","max_ship_size":"xlarge",
       "expires_at":"2030-01-01T12:00:00.000Z","out_system_id":31000005,"out_system_name":"Thera",
       "out_signature":"CCC-333","in_system_id":30002187,"in_system_class":"hs","in_system_name":"Amarr","in_signature":"DDD-444"},
      {"id":"3","signature_type":"wormhole","wh_type":"J377","max_ship_size":"medium",
       "expires_at":"2030-01-01T12:00:00.000Z","out_system_id":30002086,"out_system_name":"Turnur",
       "out_signature":"EEE-555","in_system_id":31000837,"in_system_class":"c2","in_system_name":"J161628","in_signature":"FFF-666"},
      {"id":"4","signature_type":"combat","expires_at":"2030-01-01T12:00:00.000Z","out_system_id":31000005,
       "out_system_name":"Thera","in_system_id":30000142,"in_system_class":"hs","in_system_name":"Jita"}
    ]"#;

    fn noon() -> Ms {
        threat::iso_time("2030-01-01T12:00:00.000Z").unwrap()
    }

    #[test]
    fn keeps_known_space_wormholes_only() {
        let links = parse(SAMPLE).unwrap();
        let ids: Vec<&str> = links.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, ["1", "2"], "no wormhole-space exit, no other signature");
        let jita = &links[0];
        assert_eq!((jita.hub.as_str(), jita.hub_sig.as_str(), jita.system.as_str(), jita.sig.as_str()), ("Thera", "AAA-111", "Jita", "BBB-222"));
        assert!(parse("not json").is_none());
    }

    #[test]
    fn etag_max_age_and_retry_after_are_followed() {
        const T0: Ms = 1_796_151_600_000;
        let mut s = Scout::default();
        assert_eq!(s.etag(), None);
        let ok = Reply { status: 200, body: SAMPLE.into(), etag: Some("W/\"a\"".into()), cache_control: Some("public, max-age=300".into()), ..Reply::default() };
        assert!(s.take(&ok, T0));
        assert_eq!((s.etag(), s.next), (Some("W/\"a\""), T0 + 5 * MINUTE));
        // 304: unchanged, the list kept, asked again after max-age (here 10 minutes).
        let same = Reply { status: 304, cache_control: Some("max-age=600".into()), ..Reply::default() };
        assert!(!s.take(&same, T0 + 5 * MINUTE));
        assert_eq!(s.links().map(<[Link]>::len), Some(2));
        assert_eq!(s.next, T0 + 15 * MINUTE);
        // 429: its Retry-After; 60 s when absent.
        assert!(!s.take(&Reply { status: 429, retry_after: Some("300".into()), ..Reply::default() }, T0));
        assert_eq!(s.next, T0 + 5 * MINUTE);
        s.take(&Reply { status: 429, ..Reply::default() }, T0);
        assert_eq!(s.next, T0 + MINUTE);
        // No answer: a minute; the list is kept.
        s.take(&Reply::default(), T0);
        assert_eq!((s.next, s.links().is_some()), (T0 + RETRY, true));
    }

    #[test]
    fn a_shortcut_is_offered_when_it_saves_enough() {
        let map = Map::get();
        let links = parse(SAMPLE).unwrap();
        let now = noon() - 10 * HOUR;
        let a = plan(map, "Jita", &[], "Amarr", Prefer::Shortest, &links, &[], &HashSet::new(), None, now);
        let gates = a.route.unwrap();
        let s = a.shortcut.expect("Jita → Thera → Amarr");
        assert_eq!(s.route.jumps, 2);
        assert_eq!(s.saves, gates.jumps - 2);
        assert!(!s.in_use && !a.closed);
        assert_eq!(s.ids, ["1", "2"]);
        let h = &s.hops[0];
        assert_eq!((h.from.as_str(), h.from_sig.as_str(), h.to.as_str(), h.hours_left), ("Jita", "BBB-222", "Thera", 10));
        assert_eq!(s.hops[1].from_sig, "CCC-333", "the signature in Thera");

        // Too little time left: not offered. Short trips: not worth it.
        assert!(plan(map, "Jita", &[], "Amarr", Prefer::Shortest, &links, &[], &HashSet::new(), None, noon() - HOUR).shortcut.is_none());
        assert!(plan(map, "Jita", &[], "Perimeter", Prefer::Shortest, &links, &[], &HashSet::new(), None, now).shortcut.is_none());

        // A battleship is too heavy for a medium hole (Q063); a frigate is not.
        let bs = plan(map, "Jita", &[], "Amarr", Prefer::Shortest, &links, &[], &HashSet::new(), Some(100e6), now).shortcut.unwrap();
        assert!(bs.hops[0].too_big && !bs.hops[1].too_big);
        let frig = plan(map, "Jita", &[], "Amarr", Prefer::Shortest, &links, &[], &HashSet::new(), Some(1e6), now).shortcut.unwrap();
        assert!(!frig.hops[0].too_big);
    }

    #[test]
    fn a_shortcut_in_use_holds_until_it_closes() {
        let map = Map::get();
        let links = parse(SAMPLE).unwrap();
        let pinned = vec!["1".to_string(), "2".to_string()];
        // In use: the route itself goes through Thera, even with little time left.
        let a = plan(map, "Jita", &[], "Amarr", Prefer::Shortest, &links, &pinned, &HashSet::new(), None, noon() - HOUR);
        assert_eq!(a.route.unwrap().jumps, 2);
        assert!(a.shortcut.unwrap().in_use);
        // One connection gone: closed, back to the stargates.
        let a = plan(map, "Jita", &[], "Amarr", Prefer::Shortest, &links[..1], &pinned, &HashSet::new(), None, noon() - HOUR);
        assert!(a.closed && a.shortcut.is_none());
        assert!(a.route.unwrap().jumps > 2);
    }
}
