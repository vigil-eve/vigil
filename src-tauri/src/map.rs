//! Map lookups for the travel window: system name → ID, space, security, region, and for
//! wormhole systems their class, effect and statics. Read from the repo's data files, which
//! are built into the app (CCP static data and Vigil's wormhole file).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

const KSPACE: &str = include_str!("../../data/sde/vigil_kspace_map.json");
pub(crate) const WORMHOLES: &str = include_str!("../../data/wormholes/vigil_wormhole_systems.json");
const LAYOUTS: &str = include_str!("../../data/sde/vigil_region_layouts.json");

/// Known space (high, low, null, Pochven) or wormhole space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Space {
    K,
    J,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SystemInfo {
    pub id: u32,
    pub name: String,
    pub space: Space,
    /// True security status (k-space; wormholes have none to show).
    pub security: Option<f64>,
    pub region_id: u32,
    pub region: String,
    /// Wormhole class key from the wormhole file: c1..c6, c13, thera, sentinel, …
    pub class: Option<String>,
    /// Wormhole effect, e.g. "Pulsar".
    pub effect: Option<String>,
    /// Where each static wormhole leads (hs, ls, ns, c1..c6, …).
    pub statics: Vec<String>,
}

/// The arrival briefing's extra details for one system (the context window's HERE tab).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Brief {
    pub name: String,
    /// Known space: the constellation.
    pub constellation: Option<String>,
    /// Wormhole statics: code ("U210") and where it leads ("ls").
    pub statics: Vec<Static>,
    /// The effect's modifiers at this system's class strength, as written ("+58%"); without
    /// numbers when the strength is not known (C13, Drifter systems).
    pub modifiers: Vec<Modifier>,
    pub sun: Option<String>,
    pub planets: u32,
    /// Planet type → count (wormholes).
    pub planet_types: BTreeMap<String, u32>,
    pub moons: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Static {
    pub code: String,
    pub destination: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Modifier {
    pub name: String,
    pub value: Option<String>,
}

#[derive(Deserialize)]
struct KFile {
    regions: Vec<KRegion>,
    #[serde(default)]
    constellations: Vec<KRegion>,
    systems: Vec<KSystem>,
}

#[derive(Deserialize)]
struct KRegion {
    id: u32,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KSystem {
    id: u32,
    name: String,
    #[serde(rename = "regionID")]
    region_id: u32,
    #[serde(rename = "constellationID")]
    constellation_id: u32,
    security: f64,
    #[serde(default)]
    planets: u32,
    /// Systems this one has stargates to.
    #[serde(default)]
    gates: Vec<u32>,
}

#[derive(Deserialize)]
struct WFile {
    systems: Vec<WSystem>,
    /// Effect → modifier → value at strength 0..5.
    #[serde(default)]
    effects: HashMap<String, BTreeMap<String, Vec<String>>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WSystem {
    id: u32,
    name: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(rename = "regionID")]
    region_id: u32,
    region_name: String,
    class_key: String,
    effect: Option<String>,
    effect_strength_index: Option<usize>,
    #[serde(default)]
    statics: Vec<WStatic>,
    sun: Option<String>,
    #[serde(default)]
    planet_count: u32,
    #[serde(default)]
    planet_types: BTreeMap<String, u32>,
    moon_count: Option<u32>,
}

#[derive(Deserialize)]
struct WStatic {
    #[serde(default)]
    code: String,
    destination: String,
}

pub struct Map {
    systems: Vec<SystemInfo>,
    /// Name (and wormhole alias) → index, as written, and lower-cased.
    by_name: HashMap<String, usize>,
    by_id: HashMap<u32, usize>,
    /// Arrival briefing details, by the same index as `systems`.
    briefs: Vec<Brief>,
    /// Stargates: system ID → the systems it has gates to (known space only).
    gates: HashMap<u32, Vec<u32>>,
}

impl Map {
    /// The map, read once on first use.
    pub fn get() -> &'static Map {
        static MAP: OnceLock<Map> = OnceLock::new();
        MAP.get_or_init(|| Map::parse(KSPACE, WORMHOLES).expect("built-in map data"))
    }

    fn parse(kspace: &str, wormholes: &str) -> Result<Map, String> {
        let k: KFile = serde_json::from_str(kspace).map_err(|e| format!("k-space map: {e}"))?;
        let w: WFile = serde_json::from_str(wormholes).map_err(|e| format!("wormhole systems: {e}"))?;
        let regions: HashMap<u32, String> = k.regions.into_iter().map(|r| (r.id, r.name)).collect();
        let constellations: HashMap<u32, String> = k.constellations.into_iter().map(|r| (r.id, r.name)).collect();
        let mut map = Map { systems: Vec::new(), by_name: HashMap::new(), by_id: HashMap::new(), briefs: Vec::new(), gates: HashMap::new() };
        for s in k.systems {
            map.gates.insert(s.id, s.gates.clone());
            let region = regions.get(&s.region_id).cloned().unwrap_or_default();
            map.briefs.push(Brief {
                name: s.name.clone(),
                constellation: constellations.get(&s.constellation_id).cloned(),
                planets: s.planets,
                ..Brief::default()
            });
            map.add(
                SystemInfo {
                    id: s.id,
                    name: s.name,
                    space: Space::K,
                    security: Some(s.security),
                    region_id: s.region_id,
                    region,
                    class: None,
                    effect: None,
                    statics: Vec::new(),
                },
                &[],
            );
        }
        for s in w.systems {
            let modifiers = s
                .effect
                .as_ref()
                .and_then(|e| w.effects.get(e))
                .map(|table| {
                    table
                        .iter()
                        .map(|(name, values)| Modifier {
                            name: name.clone(),
                            value: s.effect_strength_index.and_then(|i| values.get(i).cloned()),
                        })
                        .collect()
                })
                .unwrap_or_default();
            map.briefs.push(Brief {
                name: s.name.clone(),
                constellation: None,
                statics: s.statics.iter().map(|x| Static { code: x.code.clone(), destination: x.destination.clone() }).collect(),
                modifiers,
                sun: s.sun.clone(),
                planets: s.planet_count,
                planet_types: s.planet_types.clone(),
                moons: s.moon_count,
            });
            let info = SystemInfo {
                id: s.id,
                name: s.name,
                space: Space::J,
                security: None,
                region_id: s.region_id,
                region: s.region_name,
                class: Some(s.class_key),
                effect: s.effect,
                statics: s.statics.into_iter().map(|x| x.destination).collect(),
            };
            map.add(info, &s.aliases);
        }
        Ok(map)
    }

    fn add(&mut self, info: SystemInfo, aliases: &[String]) {
        let i = self.systems.len();
        for name in std::iter::once(&info.name).chain(aliases) {
            self.by_name.entry(name.clone()).or_insert(i);
            self.by_name.entry(name.to_lowercase()).or_insert(i);
        }
        self.by_id.entry(info.id).or_insert(i);
        self.systems.push(info);
    }

    /// A system by the name EVE writes in the logs (exact first, then ignoring case).
    pub fn system(&self, name: &str) -> Option<&SystemInfo> {
        let name = name.trim();
        self.by_name.get(name).or_else(|| self.by_name.get(&name.to_lowercase())).map(|&i| &self.systems[i])
    }

    /// The arrival briefing's details for a system (by the name the logs use).
    pub fn brief(&self, name: &str) -> Option<&Brief> {
        let name = name.trim();
        self.by_name.get(name).or_else(|| self.by_name.get(&name.to_lowercase())).map(|&i| &self.briefs[i])
    }

    /// A system by its ID.
    pub fn by_id(&self, id: u32) -> Option<&SystemInfo> {
        self.by_id.get(&id).map(|&i| &self.systems[i])
    }

    /// A known-space region drawn as CCP's own 2D map: systems, gates inside it, and gates out.
    pub fn region(&self, region_id: u32) -> Option<RegionMap> {
        let layout = layouts().iter().find(|r| r.region_id == region_id)?;
        let name = |id: u32| self.by_id(id).map(|s| s.name.clone());
        let systems = layout
            .nodes
            .iter()
            .filter_map(|n| {
                let s = self.by_id(n.id)?;
                Some(RegionSystem { name: s.name.clone(), security: s.security.unwrap_or(0.0), x: n.x, y: n.y })
            })
            .collect();
        let links = layout.edges.iter().filter_map(|&[a, b]| Some((name(a)?, name(b)?))).collect();
        let exits = layout
            .exits
            .iter()
            .filter_map(|&[from, to]| {
                let other = self.by_id(to)?;
                Some(RegionExit { from: name(from)?, to: other.name.clone(), region: other.region.clone() })
            })
            .collect();
        Some(RegionMap { id: region_id, name: layout.name.clone(), systems, links, exits })
    }
}

/// How a route is chosen: fewest jumps, or high sec first (like EVE's "Safer").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prefer {
    Shortest,
    Safer,
}

/// Security as EVE shows it, in tenths: above 0.0 shows at least 0.1.
pub fn shown_tenths(security: f64) -> i32 {
    if security > 0.0 && security < 0.05 {
        1
    } else {
        (security * 10.0).round() as i32
    }
}

/// A route through known space (and Thera, by a shortcut), for the travel window.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Route {
    /// Every system from the start to the destination, both included.
    pub systems: Vec<RouteStop>,
    pub jumps: usize,
    /// Known-space systems after the start in low sec (0.1-0.4) and null sec (0.0 and below).
    pub low: usize,
    pub null: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RouteStop {
    pub name: String,
    /// Known space only (0.0 for a wormhole system).
    pub security: f64,
    pub region: String,
    /// A wormhole system (Thera).
    pub j: bool,
    /// Reached through a wormhole, not a stargate.
    pub hole: bool,
}

/// A wormhole between two systems (a Thera or Turnur connection), usable both ways.
#[derive(Debug, Clone, PartialEq)]
pub struct Hole {
    pub a: u32,
    pub b: u32,
}

impl Map {
    /// The route from `from` through `via` (in order) to `to`. None if a system is unknown,
    /// in J-space, or out of reach by gates.
    #[cfg(test)]
    pub fn route(&self, from: &str, via: &[String], to: &str, prefer: Prefer) -> Option<Route> {
        self.route_with(from, via, to, prefer, &[], &HashSet::new())
    }

    /// Like `route`, also through these wormholes where they make the route shorter, and
    /// around the `avoid` systems where another way exists.
    pub fn route_with(&self, from: &str, via: &[String], to: &str, prefer: Prefer, holes: &[Hole], avoid: &HashSet<u32>) -> Option<Route> {
        let mut extra: HashMap<u32, Vec<u32>> = HashMap::new();
        for h in holes {
            extra.entry(h.a).or_default().push(h.b);
            extra.entry(h.b).or_default().push(h.a);
        }
        let k = |name: &str| self.system(name).filter(|s| s.space == Space::K).map(|s| s.id);
        let mut points = vec![k(from)?];
        for v in via {
            points.push(k(v)?);
        }
        points.push(k(to)?);
        let mut ids = vec![points[0]];
        for pair in points.windows(2) {
            let leg = self.leg(pair[0], pair[1], prefer, &extra, avoid)?;
            ids.extend(leg.into_iter().skip(1));
        }
        let gate = |a: u32, b: u32| self.gates.get(&a).is_some_and(|g| g.contains(&b));
        let systems: Vec<RouteStop> = ids
            .iter()
            .enumerate()
            .filter_map(|(i, id)| self.by_id(*id).map(|s| (i, s)))
            .map(|(i, s)| RouteStop {
                name: s.name.clone(),
                security: s.security.unwrap_or(0.0),
                region: s.region.clone(),
                j: s.space == Space::J,
                hole: i > 0 && !gate(ids[i - 1], ids[i]),
            })
            .collect();
        let tenths: Vec<i32> = systems.iter().skip(1).filter(|s| !s.j).map(|s| shown_tenths(s.security)).collect();
        Some(Route {
            jumps: systems.len() - 1,
            low: tenths.iter().filter(|&&t| (1..=4).contains(&t)).count(),
            null: tenths.iter().filter(|&&t| t <= 0).count(),
            systems,
        })
    }

    /// One leg, by Dijkstra over the stargates (and `extra` wormhole links). "Safer" makes each
    /// jump into low sec, null sec or a wormhole system cost as much as a long detour through
    /// high sec.
    fn leg(&self, from: u32, to: u32, prefer: Prefer, extra: &HashMap<u32, Vec<u32>>, avoid: &HashSet<u32>) -> Option<Vec<u32>> {
        use std::cmp::Reverse;
        use std::collections::BinaryHeap;
        let cost = |id: u32| match prefer {
            Prefer::Shortest => 1u64,
            Prefer::Safer => {
                let sec = self.by_id(id).and_then(|s| s.security).unwrap_or(-1.0);
                if shown_tenths(sec) >= 5 { 1 } else { 10_000 }
            }
        };
        let mut best: HashMap<u32, u64> = HashMap::from([(from, 0)]);
        let mut came: HashMap<u32, u32> = HashMap::new();
        let mut heap = BinaryHeap::from([Reverse((0u64, from))]);
        while let Some(Reverse((d, at))) = heap.pop() {
            if at == to {
                let mut path = vec![to];
                while let Some(&p) = came.get(path.last()?) {
                    path.push(p);
                }
                path.reverse();
                return Some(path);
            }
            if best.get(&at).is_some_and(|&b| d > b) {
                continue;
            }
            for &next in self.gates.get(&at).into_iter().flatten().chain(extra.get(&at).into_iter().flatten()) {
                // An avoided system (not the leg's end) costs more than any detour.
                let nd = d + cost(next) + if next != to && avoid.contains(&next) { 1_000_000 } else { 0 };
                if best.get(&next).is_none_or(|&b| nd < b) {
                    best.insert(next, nd);
                    came.insert(next, at);
                    heap.push(Reverse((nd, next)));
                }
            }
        }
        None
    }

    /// The fewest points to give EVE's autopilot so that, flying the shortest way (or the
    /// safer way) between them, it follows `stops`: the last stop, and each stop where the
    /// way would otherwise turn off.
    pub fn eve_points(&self, stops: &[String], prefer: Prefer) -> Vec<String> {
        let ids: Vec<u32> = stops.iter().filter_map(|n| self.system(n).map(|s| s.id)).collect();
        if ids.len() != stops.len() || ids.len() < 2 {
            return stops.iter().skip(1).cloned().collect();
        }
        let none = (HashMap::new(), HashSet::new());
        let mut points = Vec::new();
        let mut anchor = 0;
        for i in 2..ids.len() {
            if self.leg(ids[anchor], ids[i], prefer, &none.0, &none.1).as_deref() != Some(&ids[anchor..=i]) {
                points.push(stops[i - 1].clone());
                anchor = i - 1;
            }
        }
        points.push(stops[stops.len() - 1].clone());
        points
    }

    /// Every known-space system within `jumps` stargate jumps of `from`, with its distance.
    pub fn within(&self, from: &[u32], jumps: u32) -> HashMap<u32, u32> {
        let mut seen: HashMap<u32, u32> = from.iter().map(|&id| (id, 0)).collect();
        let mut edge: Vec<u32> = from.to_vec();
        for d in 1..=jumps {
            let mut next = Vec::new();
            for id in edge {
                for &n in self.gates.get(&id).into_iter().flatten() {
                    if let std::collections::hash_map::Entry::Vacant(e) = seen.entry(n) {
                        e.insert(d);
                        next.push(n);
                    }
                }
            }
            edge = next;
        }
        seen
    }

    /// Known-space system names starting with `prefix` (ignoring case), shortest first.
    pub fn suggest(&self, prefix: &str, limit: usize) -> Vec<String> {
        let p = prefix.trim().to_lowercase();
        if p.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<&str> = self
            .systems
            .iter()
            .filter(|s| s.space == Space::K && s.name.to_lowercase().starts_with(&p))
            .map(|s| s.name.as_str())
            .collect();
        found.sort_by_key(|n| (n.len(), n.to_string()));
        found.into_iter().take(limit).map(str::to_owned).collect()
    }
}

/// One region for the travel window. Positions are CCP's, scaled to 0..1000 (y down).
#[derive(Debug, Clone, Serialize)]
pub struct RegionMap {
    pub id: u32,
    pub name: String,
    pub systems: Vec<RegionSystem>,
    /// Gates between two systems of the region.
    pub links: Vec<(String, String)>,
    pub exits: Vec<RegionExit>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RegionSystem {
    pub name: String,
    pub security: f64,
    pub x: f64,
    pub y: f64,
}

/// A gate from a system of the region (`from`) to a system of another region.
#[derive(Debug, Clone, Serialize)]
pub struct RegionExit {
    pub from: String,
    pub to: String,
    pub region: String,
}

#[derive(Deserialize)]
struct LFile {
    regions: Vec<LRegion>,
}

#[derive(Deserialize)]
struct LRegion {
    #[serde(rename = "regionID")]
    region_id: u32,
    name: String,
    nodes: Vec<LNode>,
    edges: Vec<[u32; 2]>,
    exits: Vec<[u32; 2]>,
}

#[derive(Deserialize)]
struct LNode {
    id: u32,
    x: f64,
    y: f64,
}

/// The region layouts, read once on first use.
fn layouts() -> &'static [LRegion] {
    static LAYOUT: OnceLock<Vec<LRegion>> = OnceLock::new();
    LAYOUT.get_or_init(|| serde_json::from_str::<LFile>(LAYOUTS).expect("built-in region layouts").regions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_follow_gates_and_safer_keeps_to_high_sec() {
        let m = Map::get();
        let r = m.route("Jita", &[], "Amarr", Prefer::Shortest).unwrap();
        assert_eq!((r.systems.first().unwrap().name.as_str(), r.systems.last().unwrap().name.as_str()), ("Jita", "Amarr"));
        assert_eq!(r.jumps, r.systems.len() - 1);
        for pair in r.systems.windows(2) {
            let a = m.system(&pair[0].name).unwrap().id;
            let b = m.system(&pair[1].name).unwrap().id;
            assert!(m.gates[&a].contains(&b), "{} → {} is a gate", pair[0].name, pair[1].name);
        }
        let safe = m.route("Jita", &[], "Amarr", Prefer::Safer).unwrap();
        assert_eq!((safe.low, safe.null), (0, 0), "a high-sec route exists");
        assert!(safe.jumps >= r.jumps);

        // Through a waypoint: it is on the route.
        let via = m.route("Jita", &["Dodixie".into()], "Amarr", Prefer::Shortest).unwrap();
        assert!(via.systems.iter().any(|s| s.name == "Dodixie"));
        assert!(via.jumps > r.jumps);

        // Same system: 0 jumps. Unknown or J-space: none.
        assert_eq!(m.route("Jita", &[], "jita", Prefer::Shortest).unwrap().jumps, 0);
        assert!(m.route("Jita", &[], "Nowhere", Prefer::Shortest).is_none());
        assert!(m.route("Jita", &[], "Thera", Prefer::Shortest).is_none());
        assert!(m.route("J100001", &[], "Jita", Prefer::Shortest).is_none());

        assert_eq!((shown_tenths(0.04), shown_tenths(0.0), shown_tenths(-0.3), shown_tenths(0.45)), (1, 0, -3, 5));
    }

    #[test]
    fn routes_take_a_wormhole_when_it_is_shorter() {
        let m = Map::get();
        let id = |n: &str| m.system(n).unwrap().id;
        let gates = m.route("Jita", &[], "Amarr", Prefer::Shortest).unwrap();
        // Through Thera: Jita → Thera → Amarr, two jumps, both by wormhole.
        let holes = [Hole { a: id("Thera"), b: id("Jita") }, Hole { a: id("Thera"), b: id("Amarr") }];
        let r = m.route_with("Jita", &[], "Amarr", Prefer::Shortest, &holes, &HashSet::new()).unwrap();
        let names: Vec<&str> = r.systems.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Jita", "Thera", "Amarr"]);
        assert_eq!((r.jumps, r.low, r.null), (2, 0, 0), "Thera counts as neither low nor null");
        assert!(r.systems[1].j && r.systems[1].hole && r.systems[2].hole && !r.systems[0].hole);
        // A wormhole that does not help is not taken.
        let far = [Hole { a: id("Thera"), b: id("Jita") }];
        assert_eq!(m.route_with("Jita", &[], "Amarr", Prefer::Shortest, &far, &HashSet::new()).unwrap(), gates);
        assert!(gates.systems.iter().all(|s| !s.hole && !s.j));
    }

    #[test]
    fn avoiding_a_system_and_telling_eve_the_detour() {
        let m = Map::get();
        let names = |r: &Route| r.systems.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
        let plain = m.route("Jita", &[], "Amarr", Prefer::Shortest).unwrap();
        // The plain route needs only the destination.
        assert_eq!(m.eve_points(&names(&plain), Prefer::Shortest), ["Amarr"]);
        // Avoid a system in the middle: a different way, and EVE needs a point to follow it.
        let middle = m.system(&plain.systems[plain.systems.len() / 2].name).unwrap().id;
        let around = m.route_with("Jita", &[], "Amarr", Prefer::Shortest, &[], &HashSet::from([middle])).unwrap();
        assert!(around.systems.iter().all(|s| m.system(&s.name).unwrap().id != middle));
        let points = m.eve_points(&names(&around), Prefer::Shortest);
        assert!(points.len() >= 2 && points.last().unwrap() == "Amarr");
        // Flying the shortest way between the points gives the detour.
        let mut flown = vec!["Jita".to_string()];
        for p in &points {
            let leg = m.route(flown.last().unwrap(), &[], p, Prefer::Shortest).unwrap();
            flown.extend(leg.systems.iter().skip(1).map(|s| s.name.clone()));
        }
        assert_eq!(flown, names(&around));
        // The end itself is never avoided.
        let amarr = m.system("Amarr").unwrap().id;
        assert!(m.route_with("Jita", &[], "Amarr", Prefer::Shortest, &[], &HashSet::from([amarr])).is_some());
    }

    #[test]
    fn systems_within_some_jumps() {
        let m = Map::get();
        let jita = m.system("Jita").unwrap().id;
        let near = m.within(&[jita], 1);
        assert_eq!(near[&jita], 0);
        assert!(m.gates[&jita].iter().all(|g| near[g] == 1));
        assert_eq!(near.len(), m.gates[&jita].len() + 1);
        assert!(m.within(&[jita], 5).len() > near.len());
    }

    #[test]
    fn suggestions_are_known_space_names() {
        let m = Map::get();
        let s = m.suggest("jit", 5);
        assert_eq!(s.first().map(String::as_str), Some("Jita"));
        assert!(m.suggest("j1000", 5).is_empty(), "no wormhole systems (J100001 …)");
        assert!(m.suggest("j1", 50).iter().all(|n| m.system(n).unwrap().space == Space::K));
        assert!(m.suggest("  ", 5).is_empty());
    }

    #[test]
    fn known_space_and_wormholes_are_found_by_name() {
        let map = Map::get();
        let jita = map.system("Jita").unwrap();
        assert_eq!((jita.id, jita.space, jita.region.as_str()), (30000142, Space::K, "The Forge"));
        assert!(jita.security.unwrap() > 0.9);
        assert_eq!(jita.class, None);

        let j = map.system("J134914").unwrap();
        assert_eq!((j.id, j.space, j.class.as_deref()), (31000012, Space::J, Some("c1")));
        assert_eq!(j.statics, ["ns"]);
        assert_eq!(j.security, None);

        // Drifter systems also answer to their old J-code.
        assert_eq!(map.system("J055520").unwrap().name, "Sentinel MZ");
        assert_eq!(map.system("Thera").unwrap().class.as_deref(), Some("thera"));
        assert_eq!(map.system("jita").unwrap().id, 30000142, "case does not matter");
        assert!(map.system("Not A System").is_none());
    }

    #[test]
    fn every_system_has_a_region_name() {
        let map = Map::get();
        assert!(map.systems.len() > 8000);
        let missing: Vec<&str> = map.systems.iter().filter(|s| s.region.is_empty()).map(|s| s.name.as_str()).take(5).collect();
        assert!(missing.is_empty(), "{missing:?}");
        assert_eq!(map.briefs.len(), map.systems.len());
    }

    #[test]
    fn briefings_have_statics_effects_planets() {
        let map = Map::get();
        let c1 = map.brief("J134914").unwrap();
        assert_eq!(c1.statics, [Static { code: "Z060".into(), destination: "ns".into() }]);
        assert_eq!(c1.sun.as_deref(), Some("M0 (Orange radiant)"));
        assert_eq!((c1.planets, c1.moons, c1.planet_types.get("Gas").copied()), (9, Some(18), Some(2)));
        assert!(c1.modifiers.is_empty(), "no effect");

        // A C3 Black Hole: modifiers at strength 3 of 6.
        let bh = map.brief("J114342").unwrap();
        let velocity = bh.modifiers.iter().find(|m| m.name == "Ship Velocity").unwrap();
        assert_eq!(velocity.value.as_deref(), Some("+58%"));
        let web = bh.modifiers.iter().find(|m| m.name == "Stasis Webifier Strength").unwrap();
        assert_eq!(web.value.as_deref(), Some("-29%"));

        // Drifter systems: the effect is known, its strength is not.
        let drifter = map.brief("Sentinel MZ").unwrap();
        assert!(!drifter.modifiers.is_empty() && drifter.modifiers.iter().all(|m| m.value.is_none()));

        let jita = map.brief("Jita").unwrap();
        assert_eq!(jita.constellation.as_deref(), Some("Kimotoro"));
        assert!(jita.planets > 0 && jita.statics.is_empty() && jita.sun.is_none());
        assert!(map.brief("Not A System").is_none());
    }

    #[test]
    fn a_region_comes_with_names_gates_and_exits() {
        let map = Map::get();
        let forge = map.region(map.system("Jita").unwrap().region_id).unwrap();
        assert_eq!(forge.name, "The Forge");
        let n = forge.systems.len();
        assert!((80..=110).contains(&n), "{n} systems");
        assert!(forge.systems.iter().all(|s| (0.0..=1000.0).contains(&s.x) && (0.0..=1000.0).contains(&s.y)));
        let names: std::collections::HashSet<&str> = forge.systems.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains("Jita") && names.contains("Perimeter"));
        assert!(forge.links.iter().any(|(a, b)| (a, b) == (&"Jita".to_string(), &"Perimeter".to_string()) || (b, a) == (&"Jita".to_string(), &"Perimeter".to_string())));
        assert!(forge.links.iter().all(|(a, b)| names.contains(a.as_str()) && names.contains(b.as_str())));
        assert!(!forge.exits.is_empty());
        for e in &forge.exits {
            assert!(names.contains(e.from.as_str()), "exit starts inside: {e:?}");
            assert!(!e.region.is_empty() && e.region != "The Forge", "exit leads out: {e:?}");
        }
        assert!(map.region(1).is_none());
        // Every region in the layout file resolves every system it lists.
        for l in layouts() {
            assert_eq!(map.region(l.region_id).unwrap().systems.len(), l.nodes.len(), "{}", l.name);
        }
    }
}
