//! What ESI says about signed-in characters (milestone 4 step 0b): online or not, docked or in
//! space, and the ship type. Only characters that are signed in *and* have a tile (their EVE
//! client runs) are asked about. The logs stay the first source for the current system.
//!
//! - Online: every 60 s. While a character is offline, nothing else is asked.
//! - Location and ship: every 10 s while online.
//! - A station's name: once (public ESI, no sign-in). A structure's name: with the docked
//!   character's token, kept 1 hour.
//! - Corporation and alliance (public): every hour. Personal, corporation and alliance
//!   contacts: every 5 minutes, all pages (step 0c: friendly pilots in LOCAL).
//!
//! `Presence` is plain data (tested without a network); `run` is the thread that asks.

use crate::online::{self, Client, NoAnswer, Why};
use crate::sso::{AccessError, Sso};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const ESI: &str = "https://esi.evetech.net";
const ONLINE_EVERY: i64 = 60_000;
const PLACE_EVERY: i64 = 10_000;
const CONTACTS_EVERY: i64 = 5 * 60_000;
const HOUR: i64 = 60 * 60_000;
/// After a failed call (network, ESI trouble).
const RETRY: i64 = 60_000;

/// What one ESI call asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ask {
    Online(u64),
    Location(u64),
    Ship(u64),
    /// A station's name (public).
    Station(u64),
    /// A structure's name, with this character's token (structure ID, character ID).
    Structure(u64, u64),
    /// The character's corporation and alliance (public).
    Affiliation(u64),
    /// The character's own contacts.
    Contacts(u64),
    /// The character's corporation's contacts (corporation ID, character ID).
    CorpContacts(u64, u64),
    /// The character's alliance's contacts (alliance ID, character ID).
    AllianceContacts(u64, u64),
}

impl Ask {
    pub fn url(self) -> String {
        match self {
            Ask::Online(id) => format!("{ESI}/characters/{id}/online/"),
            Ask::Location(id) => format!("{ESI}/characters/{id}/location/"),
            Ask::Ship(id) => format!("{ESI}/characters/{id}/ship/"),
            Ask::Station(id) => format!("{ESI}/universe/stations/{id}/"),
            Ask::Structure(id, _) => format!("{ESI}/universe/structures/{id}/"),
            Ask::Affiliation(id) => format!("{ESI}/characters/{id}/"),
            Ask::Contacts(id) => format!("{ESI}/characters/{id}/contacts/"),
            Ask::CorpContacts(corp, _) => format!("{ESI}/corporations/{corp}/contacts/"),
            Ask::AllianceContacts(alliance, _) => format!("{ESI}/alliances/{alliance}/contacts/"),
        }
    }

    /// Lists that come in pages (ESI's X-Pages).
    pub fn paged(self) -> bool {
        matches!(self, Ask::Contacts(_) | Ask::CorpContacts(..) | Ask::AllianceContacts(..))
    }

    /// The character whose token the call needs (none: public).
    pub fn character(self) -> Option<u64> {
        match self {
            Ask::Online(id) | Ask::Location(id) | Ask::Ship(id) | Ask::Contacts(id) => Some(id),
            Ask::Structure(_, id) | Ask::CorpContacts(_, id) | Ask::AllianceContacts(_, id) => Some(id),
            Ask::Station(_) | Ask::Affiliation(_) => None,
        }
    }

    /// The character the answer is about (public calls included).
    fn about(self) -> Option<u64> {
        match self {
            Ask::Affiliation(id) => Some(id),
            Ask::Station(_) => None,
            other => other.character(),
        }
    }
}

/// Where a docked character is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dock {
    Station(u64),
    Structure(u64),
}

#[derive(Debug, Default)]
struct Char {
    online: Option<bool>,
    dock: Option<Dock>,
    /// Location known at least once (so "in space" is a fact, not a guess).
    placed: bool,
    ship_type_id: Option<u32>,
    corp: Option<u64>,
    alliance: Option<u64>,
    /// Positive standings: (pilot, corporation, alliance) IDs, by list ("own", "corp",
    /// "alliance"), so each list can be replaced on its own.
    blues: HashMap<&'static str, [BTreeSet<u64>; 3]>,
    next: HashMap<&'static str, i64>,
}

/// Who a signed-in character counts as friendly: positive standings in its own, its
/// corporation's and its alliance's contacts, plus its own corporation and alliance.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Friends {
    pub pilots: BTreeSet<u64>,
    pub corps: BTreeSet<u64>,
    pub alliances: BTreeSet<u64>,
}

/// What the overlay shows for one signed-in character.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CharView {
    pub online: Option<bool>,
    /// Docked (station or structure); false in space or not known yet.
    pub docked: bool,
    /// The station's name, or "a structure", when docked.
    pub place: Option<String>,
    pub ship_type_id: Option<u32>,
    /// The ship type's name (English, from CCP's static data).
    pub ship: Option<String>,
}

#[derive(Default)]
pub struct Presence {
    /// Signed-in characters with a tile now (both lists below).
    wanted: BTreeSet<u64>,
    signed: BTreeSet<u64>,
    tiles: BTreeSet<u64>,
    chars: BTreeMap<u64, Char>,
    stations: HashMap<u64, Option<String>>,
    /// Structure names, with when they were asked (kept 1 hour).
    structures: HashMap<u64, (Option<String>, i64)>,
    /// Characters whose token EVE refused (the thread ends their sign-in).
    refused: Vec<u64>,
    /// ESI's error limit is nearly used up: ask nothing until then (ms).
    pause: i64,
    version: u64,
}

#[derive(Deserialize)]
struct OnlineBody {
    online: bool,
}
#[derive(Deserialize)]
struct LocationBody {
    station_id: Option<u64>,
    structure_id: Option<u64>,
}
#[derive(Deserialize)]
struct ShipBody {
    ship_type_id: u32,
}
#[derive(Deserialize)]
struct StationBody {
    name: String,
}
#[derive(Deserialize)]
struct CharacterBody {
    corporation_id: u64,
    alliance_id: Option<u64>,
}
#[derive(Deserialize)]
struct Contact {
    contact_id: u64,
    contact_type: String,
    standing: f64,
}

/// NPC corporations (starter and faction corps): never "your corporation" for friendliness.
fn npc_corp(id: u64) -> bool {
    (1_000_000..2_000_000).contains(&id)
}

/// One ESI answer.
#[derive(Debug, Clone, Default)]
pub struct Answer {
    /// 0 when there was no answer at all.
    pub status: u16,
    pub body: String,
    pub error_limit_remain: Option<i64>,
    pub error_limit_reset: Option<i64>,
}

/// Ship type names and (unfitted) masses in kg by ID, from CCP's static data (built in).
static SHIP_NAMES: LazyLock<HashMap<u32, (String, f64)>> = LazyLock::new(|| {
    #[derive(Deserialize)]
    struct Ship {
        id: u32,
        name: String,
        mass: f64,
    }
    #[derive(Deserialize)]
    struct File {
        ships: Vec<Ship>,
    }
    serde_json::from_str::<File>(include_str!("../../data/sde/vigil_ship_types.json"))
        .map(|f| f.ships.into_iter().map(|s| (s.id, (s.name, s.mass))).collect())
        .unwrap_or_default()
});

/// A ship type's name (English), from CCP's static data.
pub fn ship_name(type_id: u32) -> Option<String> {
    SHIP_NAMES.get(&type_id).map(|s| s.0.clone())
}

/// A ship type's unfitted mass in kg, from CCP's static data.
pub fn ship_mass(type_id: u32) -> Option<f64> {
    SHIP_NAMES.get(&type_id).map(|s| s.1)
}

impl Presence {
    /// The characters with a tile now (IDs from the logs).
    pub fn tile_ids(&self) -> BTreeSet<u64> {
        self.tiles.clone()
    }

    /// Who is signed in (settings).
    pub fn set_signed(&mut self, ids: impl IntoIterator<Item = u64>) {
        self.signed = ids.into_iter().collect();
        self.refresh_wanted();
    }

    /// Which characters have a tile now (their client runs), from the log loop.
    pub fn set_tiles(&mut self, ids: impl IntoIterator<Item = u64>) {
        self.tiles = ids.into_iter().collect();
        self.refresh_wanted();
    }

    /// Asks only about signed-in characters with a tile; forgets the others.
    fn refresh_wanted(&mut self) {
        let wanted: BTreeSet<u64> = self.signed.intersection(&self.tiles).copied().collect();
        if wanted != self.wanted {
            self.chars.retain(|id, _| wanted.contains(id));
            self.wanted = wanted;
            self.version += 1;
        }
    }

    /// The Online features switch changed: where the characters are and what they fly is
    /// forgotten (it would go stale), and everything is asked again once it is on. Who is
    /// blue stays, and so does the sign-in.
    pub fn forget(&mut self) {
        for c in self.chars.values_mut() {
            (c.online, c.dock, c.placed, c.ship_type_id) = (None, None, false, None);
            c.next.clear();
        }
        self.version += 1;
    }

    /// The calls due at `now`, most useful first.
    pub fn due(&self, now: i64) -> Vec<Ask> {
        if now < self.pause {
            return Vec::new();
        }
        let mut out = Vec::new();
        for &id in &self.wanted {
            let c = self.chars.get(&id);
            let when = |k: &str| c.and_then(|c| c.next.get(k).copied()).unwrap_or(i64::MIN);
            if now >= when("online") {
                out.push(Ask::Online(id));
            }
            // Contacts do not depend on being online.
            if now >= when("affiliation") {
                out.push(Ask::Affiliation(id));
            }
            if now >= when("contacts") {
                out.push(Ask::Contacts(id));
            }
            if let Some(corp) = c.and_then(|c| c.corp).filter(|c| !npc_corp(*c)) {
                if now >= when("corp_contacts") {
                    out.push(Ask::CorpContacts(corp, id));
                }
            }
            if let Some(alliance) = c.and_then(|c| c.alliance) {
                if now >= when("alliance_contacts") {
                    out.push(Ask::AllianceContacts(alliance, id));
                }
            }
            // Offline: nothing else. Not known yet: wait for the online answer first.
            if c.and_then(|c| c.online) != Some(true) {
                continue;
            }
            if now >= when("location") {
                out.push(Ask::Location(id));
            }
            if now >= when("ship") {
                out.push(Ask::Ship(id));
            }
            match c.and_then(|c| c.dock) {
                Some(Dock::Station(s)) if !self.stations.contains_key(&s) => out.push(Ask::Station(s)),
                Some(Dock::Structure(s)) if self.structures.get(&s).is_none_or(|(_, at)| now - at >= HOUR) => {
                    out.push(Ask::Structure(s, id))
                }
                _ => {}
            }
        }
        out.dedup();
        out
    }

    fn key(ask: Ask) -> &'static str {
        match ask {
            Ask::Online(_) => "online",
            Ask::Location(_) => "location",
            Ask::Ship(_) => "ship",
            Ask::Station(_) => "station",
            Ask::Structure(..) => "structure",
            Ask::Affiliation(_) => "affiliation",
            Ask::Contacts(_) => "contacts",
            Ask::CorpContacts(..) => "corp_contacts",
            Ask::AllianceContacts(..) => "alliance_contacts",
        }
    }

    fn every(ask: Ask) -> i64 {
        match ask {
            Ask::Online(_) => ONLINE_EVERY,
            Ask::Affiliation(_) => HOUR,
            Ask::Contacts(_) | Ask::CorpContacts(..) | Ask::AllianceContacts(..) => CONTACTS_EVERY,
            _ => PLACE_EVERY,
        }
    }

    /// The token for `id` could not be had: refused (sign-in over) or failed (retry later).
    pub fn no_token(&mut self, ask: Ask, why: &AccessError, now: i64) {
        let Some(id) = ask.character() else { return };
        match why {
            AccessError::Refused | AccessError::NotSignedIn => {
                self.refused.push(id);
                self.signed.remove(&id);
                self.wanted.remove(&id);
                self.chars.remove(&id);
                self.version += 1;
            }
            AccessError::Failed(_) => {
                if let Ask::Structure(s, _) = ask {
                    self.structures.insert(s, (None, now - HOUR + RETRY));
                } else {
                    self.chars.entry(id).or_default().next.insert(Self::key(ask), now + RETRY);
                }
            }
        }
    }

    /// Characters whose sign-in ended since the last call.
    pub fn take_refused(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.refused)
    }

    /// Takes ESI's answer to `ask`. Returns true when it was 401/403 (the access token
    /// should be dropped and fetched again).
    pub fn take(&mut self, ask: Ask, a: &Answer, now: i64) -> bool {
        if let (Some(remain), Some(reset)) = (a.error_limit_remain, a.error_limit_reset) {
            if remain <= 10 {
                self.pause = now + reset.max(1) * 1000;
            }
        }
        if let Ask::Station(s) = ask {
            let name = (a.status == 200).then(|| serde_json::from_str::<StationBody>(&a.body).ok().map(|b| b.name)).flatten();
            // A failed lookup is kept as "no name" (it is only a nicety).
            self.stations.insert(s, name);
            self.version += 1;
            return false;
        }
        if let Ask::Structure(s, _) = ask {
            // No access (403) or trouble: no name, asked again in an hour.
            let name = (a.status == 200).then(|| serde_json::from_str::<StationBody>(&a.body).ok().map(|b| b.name)).flatten();
            self.structures.insert(s, (name, now));
            self.version += 1;
            return a.status == 401;
        }
        let Some(id) = ask.about() else { return false };
        if !self.wanted.contains(&id) {
            return false;
        }
        let c = self.chars.entry(id).or_default();
        let every = Self::every(ask);
        if a.status != 200 {
            c.next.insert(Self::key(ask), now + RETRY.max(every.min(HOUR)));
            if matches!(ask, Ask::CorpContacts(..) | Ask::AllianceContacts(..)) && a.status == 403 {
                // Not allowed for this character: do not ask again for an hour.
                c.next.insert(Self::key(ask), now + HOUR);
                return false;
            }
            return matches!(a.status, 401 | 403) && ask.character().is_some();
        }
        c.next.insert(Self::key(ask), now + every);
        let before = (c.online, c.dock, c.placed, c.ship_type_id, c.corp, c.alliance, c.blues.clone());
        match ask {
            Ask::Online(_) => {
                if let Ok(b) = serde_json::from_str::<OnlineBody>(&a.body) {
                    c.online = Some(b.online);
                    if !b.online {
                        // Logged off: where it was is no longer news.
                        c.dock = None;
                        c.placed = false;
                    }
                }
            }
            Ask::Location(_) => {
                if let Ok(b) = serde_json::from_str::<LocationBody>(&a.body) {
                    c.placed = true;
                    c.dock = b.station_id.map(Dock::Station).or(b.structure_id.map(Dock::Structure));
                }
            }
            Ask::Ship(_) => {
                if let Ok(b) = serde_json::from_str::<ShipBody>(&a.body) {
                    c.ship_type_id = Some(b.ship_type_id);
                }
            }
            Ask::Affiliation(_) => {
                if let Ok(b) = serde_json::from_str::<CharacterBody>(&a.body) {
                    if c.corp != Some(b.corporation_id) {
                        c.blues.remove("corp");
                        c.next.remove("corp_contacts");
                    }
                    if c.alliance != b.alliance_id {
                        c.blues.remove("alliance");
                        c.next.remove("alliance_contacts");
                    }
                    c.corp = Some(b.corporation_id);
                    c.alliance = b.alliance_id;
                }
            }
            Ask::Contacts(_) | Ask::CorpContacts(..) | Ask::AllianceContacts(..) => {
                if let Ok(list) = serde_json::from_str::<Vec<Contact>>(&a.body) {
                    let mut blues: [BTreeSet<u64>; 3] = Default::default();
                    for x in list.into_iter().filter(|x| x.standing > 0.0) {
                        match x.contact_type.as_str() {
                            "character" => blues[0].insert(x.contact_id),
                            "corporation" => blues[1].insert(x.contact_id),
                            "alliance" => blues[2].insert(x.contact_id),
                            _ => false,
                        };
                    }
                    let list = match ask {
                        Ask::Contacts(_) => "own",
                        Ask::CorpContacts(..) => "corp",
                        _ => "alliance",
                    };
                    c.blues.insert(list, blues);
                }
            }
            Ask::Station(_) | Ask::Structure(..) => {}
        }
        if before != (c.online, c.dock, c.placed, c.ship_type_id, c.corp, c.alliance, c.blues.clone()) {
            self.version += 1;
        }
        false
    }

    /// Changes each time what the overlay shows changes.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// What the overlay shows, by character ID (as text, like the tiles' IDs).
    pub fn view(&self) -> BTreeMap<String, CharView> {
        self.chars
            .iter()
            .map(|(id, c)| {
                let place = match c.dock {
                    Some(Dock::Station(s)) => Some(self.stations.get(&s).cloned().flatten().unwrap_or_else(|| "a station".into())),
                    Some(Dock::Structure(s)) => {
                        Some(self.structures.get(&s).and_then(|(n, _)| n.clone()).unwrap_or_else(|| "a structure".into()))
                    }
                    None => None,
                };
                let view = CharView {
                    online: c.online,
                    docked: c.placed && c.dock.is_some(),
                    place,
                    ship_type_id: c.ship_type_id,
                    ship: c.ship_type_id.and_then(ship_name),
                };
                (id.to_string(), view)
            })
            .collect()
    }

    /// Who each signed-in character counts as friendly, by character ID.
    pub fn friends(&self) -> BTreeMap<u64, Friends> {
        self.chars
            .iter()
            .map(|(id, c)| {
                let mut f = Friends::default();
                for [pilots, corps, alliances] in c.blues.values() {
                    f.pilots.extend(pilots);
                    f.corps.extend(corps);
                    f.alliances.extend(alliances);
                }
                f.corps.extend(c.corp.filter(|c| !npc_corp(*c)));
                f.alliances.extend(c.alliance);
                (*id, f)
            })
            .collect()
    }

    /// Ship types ESI gave, by character ID (to drop a fit for another ship).
    pub fn ships(&self) -> Vec<(u64, u32)> {
        self.chars.iter().filter_map(|(id, c)| Some((*id, c.ship_type_id?))).collect()
    }
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Every page of a paged list, joined into one JSON array (the first page's status and
/// headers). Stops at 20 pages. `None` when Online features are off.
fn fetch_all(client: &Client, ask: Ask, token: Option<&str>) -> Option<Answer> {
    let (mut first, pages) = fetch_page(client, ask, token, 1)?;
    if first.status != 200 || !ask.paged() || pages <= 1 {
        return Some(first);
    }
    let mut all: Vec<serde_json::Value> = serde_json::from_str(&first.body).unwrap_or_default();
    for page in 2..=pages.min(20) {
        let (a, _) = fetch_page(client, ask, token, page)?;
        if a.status != 200 {
            return Some(a);
        }
        all.extend(serde_json::from_str::<Vec<serde_json::Value>>(&a.body).unwrap_or_default());
    }
    first.body = serde_json::to_string(&all).unwrap_or_default();
    Some(first)
}

fn fetch_page(client: &Client, ask: Ask, token: Option<&str>, page: u32) -> Option<(Answer, u32)> {
    let url = if ask.paged() { format!("{}?page={page}", ask.url()) } else { ask.url() };
    let mut req = client.get(url);
    if let Some(t) = token {
        req = req.bearer(t);
    }
    let r = match req.send(Why::Background) {
        Ok(r) => r,
        Err(NoAnswer::Off) => return None,
        Err(NoAnswer::Failed) => return Some((Answer::default(), 0)),
    };
    let num = |name: &str| r.header(name).and_then(|v| v.trim().parse::<i64>().ok());
    let pages = num("x-pages").unwrap_or(1).clamp(1, 1000) as u32;
    let (error_limit_remain, error_limit_reset) = (num("x-esi-error-limit-remain"), num("x-esi-error-limit-reset"));
    Some((Answer { status: r.status, error_limit_remain, error_limit_reset, body: r.body }, pages))
}

/// The thread: asks what is due, one call at a time. `signed_in` gives the signed-in IDs;
/// `changed` is called with the new view after a change; `ended` with each character whose
/// sign-in EVE no longer accepts; `ships` with the ship types ESI gave.
pub fn run(
    presence: Arc<Mutex<Presence>>,
    sso: Arc<Sso>,
    changed: impl Fn(BTreeMap<String, CharView>, Vec<(u64, u32)>, BTreeMap<u64, Friends>) + Send + 'static,
    ended: impl Fn(u64) + Send + 'static,
) {
    std::thread::Builder::new()
        .name("vigil-presence".into())
        .spawn(move || {
            let Some(client) = Client::new() else { return };
            let mut shown = u64::MAX;
            loop {
                let due = presence.lock().ok().filter(|_| online::on()).map(|p| p.due(now_ms())).unwrap_or_default();
                for ask in due {
                    let token = match ask.character().map(|id| sso.access_token(id)) {
                        None => None,
                        Some(Ok(t)) => Some(t),
                        Some(Err(e)) => {
                            if let Some(mut p) = presence.lock().ok().filter(|_| online::on()) {
                                p.no_token(ask, &e, now_ms());
                            }
                            continue;
                        }
                    };
                    // Switched off: the rest waits. Checked again with the lock held, so nothing
                    // comes back after `forget`.
                    let Some(answer) = fetch_all(&client, ask, token.as_deref()) else { break };
                    let bad_token =
                        presence.lock().ok().filter(|_| online::on()).is_some_and(|mut p| p.take(ask, &answer, now_ms()));
                    if let (true, Some(id)) = (bad_token, ask.character()) {
                        sso.drop_access(id);
                    }
                }
                let (version, view, ships, friends, refused) = match presence.lock() {
                    Ok(mut p) => (p.version(), p.view(), p.ships(), p.friends(), p.take_refused()),
                    Err(_) => return,
                };
                for id in refused {
                    sso.forget(id);
                    ended(id);
                }
                if version != shown {
                    shown = version;
                    changed(view, ships, friends);
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        })
        .expect("start the presence thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_800_000_000_000;

    fn ok(body: &str) -> Answer {
        Answer { status: 200, body: body.into(), ..Answer::default() }
    }

    /// The calls about where the character is (contacts and affiliation left out).
    fn place(p: &Presence, now: i64) -> Vec<Ask> {
        p.due(now).into_iter().filter(|a| matches!(a, Ask::Online(_) | Ask::Location(_) | Ask::Ship(_) | Ask::Station(_) | Ask::Structure(..))).collect()
    }

    #[test]
    fn only_signed_in_characters_with_a_tile_and_online_first() {
        let mut p = Presence::default();
        assert!(p.due(T0).is_empty());
        p.set_signed([1]);
        p.set_tiles([1]);
        assert_eq!(place(&p, T0), [Ask::Online(1)], "online first");
        p.take(Ask::Online(1), &ok(r#"{"online": true}"#), T0);
        assert_eq!(place(&p, T0), [Ask::Location(1), Ask::Ship(1)]);
        p.take(Ask::Location(1), &ok(r#"{"solar_system_id": 30000142, "station_id": 60003760}"#), T0);
        p.take(Ask::Ship(1), &ok(r#"{"ship_type_id": 22544, "ship_item_id": 1, "ship_name": "x"}"#), T0);
        assert_eq!(place(&p, T0), [Ask::Station(60003760)]);
        p.take(Ask::Station(60003760), &ok(r#"{"name": "Test Station IV - Moon 4"}"#), T0);
        assert!(place(&p, T0 + 9_999).is_empty());
        assert_eq!(place(&p, T0 + 10_000), [Ask::Location(1), Ask::Ship(1)]);
        assert_eq!(place(&p, T0 + 60_000), [Ask::Online(1), Ask::Location(1), Ask::Ship(1)]);

        let v = &p.view()["1"];
        assert!(v.docked);
        assert_eq!(v.place.as_deref(), Some("Test Station IV - Moon 4"));
        assert_eq!((v.ship_type_id, v.ship.as_deref()), (Some(22544), Some("Hulk")));
        assert_eq!(p.ships(), [(1, 22544)]);

        // Online features off: where it is and its ship are forgotten; on again: asked again.
        p.forget();
        let v = &p.view()["1"];
        assert_eq!((v.online, v.docked, v.ship_type_id), (None, false, None));
        assert!(p.ships().is_empty());
        assert_eq!(place(&p, T0 + 1), [Ask::Online(1)]);

        // The tile goes (client closed): forgotten, nothing asked.
        p.set_tiles([]);
        assert!(p.due(T0 + 60_000).is_empty() && p.view().is_empty());
    }

    #[test]
    fn offline_pauses_the_other_calls_and_space_is_not_docked() {
        let mut p = Presence::default();
        p.set_signed([1]);
        p.set_tiles([1]);
        p.take(Ask::Online(1), &ok(r#"{"online": true}"#), T0);
        p.take(Ask::Location(1), &ok(r#"{"solar_system_id": 31000005, "structure_id": 1035466617946}"#), T0);
        assert_eq!(p.view()["1"].place.as_deref(), Some("a structure"));
        p.take(Ask::Location(1), &ok(r#"{"solar_system_id": 31000005}"#), T0 + 10_000);
        assert!(!p.view()["1"].docked, "in space");
        p.take(Ask::Online(1), &ok(r#"{"online": false}"#), T0 + 60_000);
        assert_eq!(place(&p, T0 + 70_000), Vec::<Ask>::new(), "offline: only the next online check");
        assert_eq!(place(&p, T0 + 120_000), [Ask::Online(1)]);
        assert!(!p.view()["1"].docked);
    }

    #[test]
    fn errors_retry_later_and_a_refused_token_ends_the_sign_in() {
        let mut p = Presence::default();
        p.set_signed([1, 2]);
        p.set_tiles([1, 2]);
        let v0 = p.version();
        assert!(!p.take(Ask::Online(1), &Answer::default(), T0), "no answer: retry, keep the token");
        assert!(p.due(T0 + 59_999).iter().all(|a| *a != Ask::Online(1)));
        assert!(p.take(Ask::Online(1), &Answer { status: 403, ..Answer::default() }, T0 + 60_000), "drop the token");
        p.no_token(Ask::Online(2), &AccessError::Failed("net".into()), T0);
        assert!(p.due(T0 + 1).iter().all(|a| *a != Ask::Online(2)));
        p.no_token(Ask::Online(2), &AccessError::Refused, T0);
        assert_eq!(p.take_refused(), [2]);
        assert!(p.take_refused().is_empty());
        assert_ne!(p.version(), v0);
        assert!(place(&p, T0 + 120_000).iter().all(|a| a.character() != Some(2)), "no more calls for 2");
    }

    #[test]
    fn the_error_limit_pauses_every_call() {
        let mut p = Presence::default();
        p.set_signed([1]);
        p.set_tiles([1]);
        let a = Answer { status: 200, body: r#"{"online": true}"#.into(), error_limit_remain: Some(5), error_limit_reset: Some(30) };
        p.take(Ask::Online(1), &a, T0);
        assert!(p.due(T0 + 29_999).is_empty(), "nothing at all");
        assert!(!p.due(T0 + 30_000).is_empty());
    }

    #[test]
    fn contacts_make_friends_and_structures_get_names() {
        let mut p = Presence::default();
        p.set_signed([1]);
        p.set_tiles([1]);
        assert_eq!(p.due(T0), [Ask::Online(1), Ask::Affiliation(1), Ask::Contacts(1)], "contacts even before online");
        p.take(Ask::Affiliation(1), &ok(r#"{"corporation_id": 98000001, "alliance_id": 99000001, "name": "x"}"#), T0);
        let due = p.due(T0);
        assert!(due.contains(&Ask::CorpContacts(98000001, 1)) && due.contains(&Ask::AllianceContacts(99000001, 1)));
        p.take(
            Ask::Contacts(1),
            &ok(r#"[{"contact_id": 90000002, "contact_type": "character", "standing": 10.0},
                    {"contact_id": 90000003, "contact_type": "character", "standing": -10.0},
                    {"contact_id": 98000005, "contact_type": "corporation", "standing": 5.0},
                    {"contact_id": 500001, "contact_type": "faction", "standing": 10.0}]"#),
            T0,
        );
        p.take(Ask::AllianceContacts(99000001, 1), &ok(r#"[{"contact_id": 99000007, "contact_type": "alliance", "standing": 0.5}]"#), T0);
        // The corporation's contacts are not allowed for this character: not asked for an hour.
        assert!(!p.take(Ask::CorpContacts(98000001, 1), &Answer { status: 403, ..Answer::default() }, T0));
        assert!(!p.due(T0 + CONTACTS_EVERY).contains(&Ask::CorpContacts(98000001, 1)));
        let f = &p.friends()[&1];
        assert_eq!(f.pilots.iter().copied().collect::<Vec<_>>(), [90000002], "negative standings are not friends");
        assert_eq!(f.corps.iter().copied().collect::<Vec<_>>(), [98000001, 98000005], "own corporation counts");
        assert_eq!(f.alliances.iter().copied().collect::<Vec<_>>(), [99000001, 99000007]);

        // An NPC corporation is not "friendly".
        p.take(Ask::Affiliation(1), &ok(r#"{"corporation_id": 1000167}"#), T0 + HOUR);
        let f = &p.friends()[&1];
        assert!(!f.corps.contains(&1000167) && !f.alliances.contains(&99000001), "left the alliance: its list goes");

        // Docked in a structure: its name, with the character's token, kept an hour.
        p.take(Ask::Online(1), &ok(r#"{"online": true}"#), T0);
        p.take(Ask::Location(1), &ok(r#"{"solar_system_id": 31000005, "structure_id": 1000000000001}"#), T0);
        assert!(place(&p, T0).contains(&Ask::Structure(1000000000001, 1)));
        p.take(Ask::Structure(1000000000001, 1), &ok(r#"{"name": "Test Citadel", "owner_id": 1, "solar_system_id": 31000005}"#), T0);
        assert_eq!(p.view()["1"].place.as_deref(), Some("Test Citadel"));
        assert!(!place(&p, T0 + HOUR - 1).iter().any(|a| matches!(a, Ask::Structure(..))));
        assert!(place(&p, T0 + HOUR).contains(&Ask::Structure(1000000000001, 1)));
    }

    #[test]
    fn ship_names_come_from_the_static_data() {
        assert_eq!(ship_name(22544).as_deref(), Some("Hulk"));
        assert_eq!(ship_mass(22544), Some(15_000_000.0));
        assert!(SHIP_NAMES.len() > 300);
    }
}
