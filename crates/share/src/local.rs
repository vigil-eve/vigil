//! A Local analysis in a link. It is worked out again from kill stats and the wormhole group
//! list alone, as if nobody were blue, so a link cannot show who the sharer's friends are.

use crate::wire::{Reader, Writer};
use crate::{link, Head, MAX_LINK};

/// A corporation or alliance as the app knows it.
#[derive(Debug, Clone, PartialEq)]
pub struct OrgIn {
    pub id: u32,
    pub name: Option<String>,
    pub ticker: Option<String>,
    pub npc: bool,
}

/// One pilot, the sharer's own characters already taken out. There is no field for "blue" on
/// purpose.
#[derive(Debug, Clone, PartialEq)]
pub struct PilotIn {
    pub name: String,
    /// None: ESI does not know the name (it is counted, never written).
    pub id: Option<u32>,
    pub corp: Option<OrgIn>,
    pub alliance: Option<OrgIn>,
    /// (kills, danger %, dangerous)
    pub stats: Option<(u32, u32, bool)>,
    /// In a known wormhole group, by the list alone.
    pub wh: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Corp {
    pub id: u32,
    pub ticker: String,
    /// None: the viewer asks ESI.
    pub name: Option<String>,
    pub npc: bool,
    pub wh: bool,
    /// Its pilots in all, listed or not.
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Alliance {
    pub id: u32,
    pub ticker: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pilot {
    pub id: u32,
    pub name: Option<String>,
    /// Places in `corps` and `alliances`.
    pub corp: Option<usize>,
    pub alliance: Option<usize>,
    pub wh: bool,
    pub dangerous: bool,
    /// (kills, danger %)
    pub stats: Option<(u32, u32)>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Local {
    /// Totals over everybody, listed below or not.
    pub total: u32,
    pub dangerous: u32,
    pub wh: u32,
    pub unknown: u32,
    pub with_stats: u32,
    pub esi_failed: bool,
    pub zkill_failed: bool,
    pub corps: Vec<Corp>,
    /// Pilots of corporations left out: NPC ones, and the others.
    pub rest_npc: u32,
    pub rest: u32,
    pub alliances: Vec<Alliance>,
    /// Most dangerous first; fewer than known when the link would be too long.
    pub pilots: Vec<Pilot>,
}

/// The groups shown by name before "Others" (as in the context window).
const TOP: usize = 8;

impl Local {
    pub fn new(pilots: &[PilotIn], esi_failed: bool, zkill_failed: bool) -> Local {
        let mut known: Vec<(&PilotIn, u32)> = pilots.iter().filter_map(|p| Some((p, p.id?))).collect();
        let rank = |p: &PilotIn| {
            let (kills, danger, dangerous) = p.stats.map_or((-1, -1, false), |s| (i64::from(s.0), i64::from(s.1), s.2));
            (!dangerous, -danger, -kills)
        };
        known.sort_by(|a, b| rank(a.0).cmp(&rank(b.0)).then_with(|| a.0.name.cmp(&b.0.name)));
        let mut l = Local {
            total: pilots.len() as u32,
            unknown: (pilots.len() - known.len()) as u32,
            esi_failed,
            zkill_failed,
            ..Local::default()
        };
        for (p, id) in known {
            let corp = p.corp.as_ref().map(|c| {
                let i = l.corps.iter().position(|x| x.id == c.id).unwrap_or_else(|| {
                    l.corps.push(Corp { id: c.id, ticker: c.ticker.clone().unwrap_or_default(), name: c.name.clone(), npc: c.npc, wh: false, count: 0 });
                    l.corps.len() - 1
                });
                l.corps[i].count += 1;
                l.corps[i].wh |= p.wh;
                i
            });
            let alliance = p.alliance.as_ref().map(|a| {
                l.alliances.iter().position(|x| x.id == a.id).unwrap_or_else(|| {
                    l.alliances.push(Alliance { id: a.id, ticker: a.ticker.clone().unwrap_or_default(), name: a.name.clone() });
                    l.alliances.len() - 1
                })
            });
            let dangerous = p.stats.is_some_and(|s| s.2);
            l.dangerous += dangerous as u32;
            l.wh += p.wh as u32;
            l.with_stats += p.stats.is_some() as u32;
            l.pilots.push(Pilot { id, name: Some(p.name.clone()), corp, alliance, wh: p.wh, dangerous, stats: p.stats.map(|s| (s.0, s.1)) });
        }
        l
    }

    fn without_pilot_names(&self) -> Local {
        let mut l = self.clone();
        l.pilots.iter_mut().for_each(|p| p.name = None);
        l
    }

    fn without_org_names(&self) -> Local {
        let mut l = self.clone();
        l.corps.iter_mut().for_each(|c| c.name = None);
        l.alliances.iter_mut().for_each(|a| a.name = None);
        l
    }

    /// Places of the biggest player corporations.
    fn top(&self) -> Vec<usize> {
        let mut i: Vec<usize> = (0..self.corps.len()).filter(|&i| !self.corps[i].npc).collect();
        i.sort_by(|&a, &b| self.corps[b].count.cmp(&self.corps[a].count).then(self.corps[a].id.cmp(&self.corps[b].id)));
        i.truncate(TOP);
        i
    }

    /// The `n` most dangerous pilots, with their groups and the biggest ones; totals stay.
    fn cut(&self, n: usize) -> Local {
        let mut l = Local { corps: vec![], alliances: vec![], pilots: self.pilots.iter().take(n).cloned().collect(), ..self.clone() };
        let top = self.top();
        let mut corp_at = vec![None; self.corps.len()];
        for (i, c) in self.corps.iter().enumerate() {
            if top.contains(&i) || l.pilots.iter().any(|p| p.corp == Some(i)) {
                corp_at[i] = Some(l.corps.len());
                l.corps.push(c.clone());
            } else if c.npc {
                l.rest_npc += c.count;
            } else {
                l.rest += c.count;
            }
        }
        let mut alliance_at = vec![None; self.alliances.len()];
        for (i, a) in self.alliances.iter().enumerate() {
            if l.pilots.iter().any(|p| p.alliance == Some(i)) {
                alliance_at[i] = Some(l.alliances.len());
                l.alliances.push(a.clone());
            }
        }
        for p in &mut l.pilots {
            p.corp = p.corp.and_then(|i| corp_at[i]);
            p.alliance = p.alliance.and_then(|i| alliance_at[i]);
        }
        l
    }

    fn bytes(&self, head: &Head) -> Vec<u8> {
        let mut w = Writer::default();
        head.write(&mut w);
        for n in [self.total, self.dangerous, self.wh, self.unknown, self.with_stats, self.rest_npc, self.rest] {
            w.num(n as u64);
        }
        w.byte(self.esi_failed as u8 | (self.zkill_failed as u8) << 1);
        // A missing name is an empty text.
        let name = |w: &mut Writer, n: &Option<String>| w.text(n.as_deref().unwrap_or(""));
        w.list(&self.corps, |w, c| {
            w.num(c.id as u64);
            w.byte(c.npc as u8 | (c.wh as u8) << 1);
            w.num(c.count as u64);
            w.text(&c.ticker);
            name(w, &c.name);
        });
        w.list(&self.alliances, |w, a| {
            w.num(a.id as u64);
            w.text(&a.ticker);
            name(w, &a.name);
        });
        // Column by column: like values next to each other pack better.
        w.list(&self.pilots, |w, p| w.num(p.id as u64));
        let place = |i: Option<usize>| i.map_or(0, |i| i as u64 + 1);
        for p in &self.pilots {
            w.num(place(p.corp));
        }
        for p in &self.pilots {
            w.num(place(p.alliance));
        }
        for p in &self.pilots {
            w.byte(p.dangerous as u8 | (p.wh as u8) << 1 | (p.stats.is_some() as u8) << 2);
        }
        for (kills, danger) in self.pilots.iter().filter_map(|p| p.stats) {
            w.num(kills as u64);
            w.num(danger as u64);
        }
        for p in &self.pilots {
            name(&mut w, &p.name);
        }
        w.0
    }

    pub(crate) fn read(r: &mut Reader) -> Option<Local> {
        let mut l = Local {
            total: r.num()?,
            dangerous: r.num()?,
            wh: r.num()?,
            unknown: r.num()?,
            with_stats: r.num()?,
            rest_npc: r.num()?,
            rest: r.num()?,
            ..Local::default()
        };
        let failed = r.byte()?;
        l.esi_failed = failed & 1 != 0;
        l.zkill_failed = failed & 2 != 0;
        fn name(r: &mut Reader) -> Option<Option<String>> {
            Some(Some(r.text()?).filter(|s| !s.is_empty()))
        }
        l.corps = r.list(|r| {
            let (id, flags, count) = (r.num()?, r.byte()?, r.num()?);
            Some(Corp { id, npc: flags & 1 != 0, wh: flags & 2 != 0, count, ticker: r.text()?, name: name(r)? })
        })?;
        l.alliances = r.list(|r| Some(Alliance { id: r.num()?, ticker: r.text()?, name: name(r)? }))?;
        let ids = r.list(|r| r.num())?;
        fn place(r: &mut Reader, len: usize) -> Option<Option<usize>> {
            match r.num()? as usize {
                0 => Some(None),
                i if i <= len => Some(Some(i - 1)),
                _ => None,
            }
        }
        let corps = ids.iter().map(|_| place(r, l.corps.len())).collect::<Option<Vec<_>>>()?;
        let alliances = ids.iter().map(|_| place(r, l.alliances.len())).collect::<Option<Vec<_>>>()?;
        let flags = ids.iter().map(|_| r.byte()).collect::<Option<Vec<_>>>()?;
        let mut stats = Vec::new();
        for f in &flags {
            stats.push(if f & 4 != 0 { Some((r.num()?, r.num()?)) } else { None });
        }
        for (i, id) in ids.into_iter().enumerate() {
            l.pilots.push(Pilot {
                id,
                name: name(r)?,
                corp: corps[i],
                alliance: alliances[i],
                dangerous: flags[i] & 1 != 0,
                wh: flags[i] & 2 != 0,
                stats: stats[i],
            });
        }
        Some(l)
    }

    /// The link: everything if it fits, else without pilot names, then without group names,
    /// then the most dangerous pilots only.
    pub fn link(&self, viewer: &str, head: &Head) -> String {
        let make = |l: &Local| link(viewer, 'l', &l.bytes(head));
        let bare = self.without_pilot_names();
        let barest = bare.without_org_names();
        for l in [self, &bare, &barest] {
            let out = make(l);
            if out.len() <= MAX_LINK {
                return out;
            }
        }
        let (mut fits, mut too_many) = (0, self.pilots.len());
        while too_many - fits > 1 {
            let n = (fits + too_many) / 2;
            if make(&barest.cut(n)).len() <= MAX_LINK {
                fits = n;
            } else {
                too_many = n;
            }
        }
        make(&barest.cut(fits))
    }

    /// "Vigil Local: 23 · 4 dangerous · 6 in WH groups · biggest: [TICK] ×9"
    pub fn summary(&self) -> String {
        let mut parts = vec![self.total.to_string()];
        if self.dangerous > 0 {
            parts.push(format!("{} dangerous", self.dangerous));
        }
        if self.wh > 0 {
            parts.push(format!("{} in WH groups", self.wh));
        }
        if let Some(c) = self.top().first().map(|&i| &self.corps[i]).filter(|c| c.count > 1 && !c.ticker.is_empty()) {
            parts.push(format!("biggest: [{}] ×{}", c.ticker, c.count));
        }
        format!("Vigil Local: {}", parts.join(" · "))
    }
}
