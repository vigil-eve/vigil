//! Self repair: passive shield regen for every fit, and the pilot's own shield boosters, armor
//! repairers and cap boosters when the fit has them, assumed running from the first incoming
//! damage of a fight (owner, 2026-12-21; regen for every fit, owner 2026-12-23). The logs never
//! show any of it, so this is a model. Regen follows EVE's curve from the fit's own shield and
//! recharge time, needs no capacitor and runs until the shield is full again. Reps are stepped
//! one whole cycle at a time: shield boosters repair at the start of a cycle, armor repairers at
//! the end. The
//! capacitor pays each cycle at its start and recharges on EVE's curve; the neuts and nosferatu
//! the logs show drain it, remote cap the logs show fills it. Three lines that do show the
//! truth correct it: "...the capacitor has only M units", a reload, and "out of charges".
//!
//! The numbers per module come from EVEShipFit's dogma engine (src-tauri/src/fits.rs). Not
//! assumed: heat, hull repairers, bastion or siege, implants and boosters.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type Ms = i64;

/// How long a module waits before trying again when the capacitor can't pay for a cycle, or a
/// cap booster waits for room (1 s).
const RETRY: Ms = 1000;
/// A layer this close to full counts as full (HP).
const FULL: f64 = 0.5;
/// How far ahead "cap empty in" looks (s).
const CAP_LOOKAHEAD: u32 = 600;

/// The charges a module uses (ancillary shield booster, ancillary armor repairer, cap booster).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Charges {
    pub charge_type: i32,
    /// The charge's name, for the hover.
    pub charge: String,
    /// Charges a full load holds, and how many one cycle uses (4 nanite paste for an AAR).
    pub per_load: u32,
    pub per_cycle: u32,
    /// Reload time (s).
    pub reload: f64,
    /// The copied fit named no charge: a full load of the usual one is assumed.
    pub assumed: bool,
}

/// One local shield booster or armor repairer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalRep {
    /// The module's English name, as the logs write it.
    pub module: String,
    /// 0: shield (repairs at the start of a cycle), 1: armor (at the end).
    pub layer: usize,
    /// HP per cycle and capacitor per cycle (GJ) with charges loaded; `_dry` without them (the
    /// same for a module that takes no charges).
    pub amount: f64,
    pub amount_dry: f64,
    pub cap: f64,
    pub cap_dry: f64,
    /// Cycle time (s).
    pub cycle: f64,
    pub charges: Option<Charges>,
}

/// A capacitor booster.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CapBooster {
    pub module: String,
    /// GJ one charge gives.
    pub gj: f64,
    pub cycle: f64,
    pub charges: Charges,
}

/// What a fit's own tank is made of, from the dogma engine. Saved with the fit.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LocalTank {
    pub reps: Vec<LocalRep>,
    #[serde(default)]
    pub cap_boosters: Vec<CapBooster>,
    /// Capacitor (GJ) and the full recharge times of capacitor and shield (s).
    pub capacitor: f64,
    pub cap_recharge: f64,
    pub shield_recharge: f64,
    /// Capacitor every other active module uses (GJ/s; a nosferatu's gain taken off).
    pub other_cap: f64,
    /// Charges in the cargo hold, by type.
    #[serde(default)]
    pub cargo: BTreeMap<i32, u32>,
}

impl LocalTank {
    /// The local reps' HP/s on shield and armor, every module running with its charges.
    pub fn rep_rates(&self) -> [f64; 2] {
        let mut r = [0.0; 2];
        for m in &self.reps {
            r[m.layer.min(1)] += m.amount / m.cycle;
        }
        r
    }

    /// Passive shield regen at its peak (HP/s, at 25% shield) for a shield of `shield` HP.
    pub fn regen_peak(&self, shield: f64) -> f64 {
        if self.shield_recharge > 0.0 { 2.5 * shield / self.shield_recharge } else { 0.0 }
    }

    /// Passive shield regen (HP/s) with `left` of a `full` shield, on EVE's curve.
    pub fn regen_at(&self, left: f64, full: f64) -> f64 {
        if self.shield_recharge <= 0.0 || full <= 0.0 {
            return 0.0;
        }
        let x = (left.max(0.0) / full).min(1.0).sqrt();
        10.0 * full * x * (1.0 - x) / self.shield_recharge
    }

    /// The fit has local reps: their capacitor and charges matter.
    pub fn has_reps(&self) -> bool {
        !self.reps.is_empty()
    }

    /// Seconds until the capacitor is empty from full with every rep and module running, and
    /// `neut` GJ/s drained; none: it holds (looked at up to 10 minutes).
    pub fn cap_empty_in(&self, neut: f64) -> Option<f64> {
        let use_per_s: f64 = self.reps.iter().map(|m| m.cap / m.cycle).sum::<f64>() + self.other_cap + neut
            - self.cap_boosters.iter().map(|b| b.gj / b.cycle).sum::<f64>();
        empty_in(self.capacitor, self.capacitor, self.cap_recharge, use_per_s)
    }
}

/// EVE's recharge curve (capacitor and passive shield): `level` of `full` after `dt` ms.
pub(crate) fn recharge(level: f64, full: f64, time: f64, dt: Ms) -> f64 {
    if full <= 0.0 || time <= 0.0 || dt <= 0 {
        return level.clamp(0.0, full.max(0.0));
    }
    let x = (level.max(0.0) / full).min(1.0).sqrt();
    let x = 1.0 + (x - 1.0) * (-5.0 * dt as f64 / 1000.0 / time).exp();
    x * x * full
}

/// Seconds until a capacitor at `cap` of `full` runs dry with `use_per_s` GJ/s going out
/// (1 s steps); none if it holds for `CAP_LOOKAHEAD` s.
fn empty_in(cap: f64, full: f64, time: f64, use_per_s: f64) -> Option<f64> {
    if use_per_s <= 0.0 || full <= 0.0 {
        return None;
    }
    let mut c = cap;
    for s in 1..=CAP_LOOKAHEAD {
        c = recharge(c, full, time, 1000) - use_per_s;
        if c <= 0.0 {
            return Some(f64::from(s));
        }
    }
    None
}

/// Charges left in one module, for the hover.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChargesLeft {
    pub module: String,
    pub charge: String,
    /// Cycles left in the module, and in the cargo hold.
    pub loaded: u32,
    pub cargo: u32,
    /// Seconds left reloading.
    pub reloading: Option<f64>,
    pub assumed: bool,
}

/// One module's state.
#[derive(Debug, Clone, Default)]
struct Run {
    /// When its next cycle starts (none: off).
    next: Option<Ms>,
    /// An armor cycle's repair, landing at the end of the cycle.
    land: Option<(Ms, f64)>,
    /// Charges in the module.
    loaded: u32,
    reload_until: Option<Ms>,
    /// It could not pay for its last try.
    waiting: bool,
}

/// The model for one ship, from the first hit of a fight until its layers are full again. A fit
/// with no reps only regens its shield: no capacitor or charges to follow.
#[derive(Debug, Clone)]
pub struct SelfRep {
    tank: LocalTank,
    t: Ms,
    cap: f64,
    reps: Vec<Run>,
    boosters: Vec<Run>,
    cargo: BTreeMap<i32, u32>,
    active: bool,
}

impl SelfRep {
    pub fn new(tank: LocalTank) -> SelfRep {
        let mut s = SelfRep { cap: 0.0, t: 0, reps: Vec::new(), boosters: Vec::new(), cargo: BTreeMap::new(), active: false, tank };
        s.reset();
        s
    }

    /// Back to a ship at rest: full capacitor, full loads, the cargo as copied.
    fn reset(&mut self) {
        self.cap = self.tank.capacitor;
        self.cargo = self.tank.cargo.clone();
        let load = |c: &Option<Charges>| c.as_ref().map_or(0, |c| c.per_load);
        self.reps = self.tank.reps.iter().map(|m| Run { loaded: load(&m.charges), ..Run::default() }).collect();
        self.boosters = self.tank.cap_boosters.iter().map(|b| Run { loaded: b.charges.per_load, ..Run::default() }).collect();
        self.active = false;
    }

    pub fn tank(&self) -> &LocalTank {
        &self.tank
    }

    /// Running: in a fight, or refilling after one.
    pub fn active(&self) -> bool {
        self.active
    }

    /// The first incoming damage of a fight at `t`: every rep and cap booster starts (those
    /// already running carry on).
    pub fn start(&mut self, t: Ms) {
        if !self.active {
            self.active = true;
            self.t = t;
        }
        let now = self.t.max(t);
        for r in self.reps.iter_mut().chain(self.boosters.iter_mut()) {
            if r.next.is_none() && r.reload_until.is_none() {
                r.next = Some(now);
            }
        }
    }

    /// Moves the model to `to`. `in_fight`: a fight is on (reps keep cycling even on a full
    /// layer); after it, each rep stops once its layer is full, and once nothing is left to
    /// refill every layer shows full again and the model rests (returns false).
    pub fn advance(&mut self, to: Ms, in_fight: bool, left: &mut [f64; 3], max: [f64; 3]) -> bool {
        if !self.active {
            self.t = self.t.max(to);
            return false;
        }
        // Bounded, so bad data can never hang the overlay (a day of 0.1 s cycles is far less).
        for _ in 0..1_000_000 {
            self.fire(in_fight, left, max);
            let next = self.next_event().filter(|&e| e > self.t).map_or(to, |e| e.min(to));
            if next <= self.t {
                break;
            }
            self.integrate(next - self.t, left, max);
            self.t = next;
        }
        if !in_fight && self.done(left, max) {
            *left = max;
            self.reset();
            return false;
        }
        true
    }

    /// Nothing is left to refill: no rep running or landing, the shield full.
    fn done(&self, left: &[f64; 3], max: [f64; 3]) -> bool {
        let reps_off = self.reps.iter().all(|r| r.next.is_none() && r.land.is_none() && r.reload_until.is_none());
        reps_off && left[0] >= max[0] - FULL
    }

    fn next_event(&self) -> Option<Ms> {
        self.reps
            .iter()
            .chain(self.boosters.iter())
            .flat_map(|r| [r.next, r.land.map(|l| l.0), r.reload_until])
            .flatten()
            .min()
    }

    /// Capacitor recharge, the other modules' use and passive shield regen over `dt`.
    fn integrate(&mut self, dt: Ms, left: &mut [f64; 3], max: [f64; 3]) {
        let tk = &self.tank;
        self.cap = (recharge(self.cap, tk.capacitor, tk.cap_recharge, dt) - tk.other_cap * dt as f64 / 1000.0).max(0.0);
        left[0] = recharge(left[0], max[0], tk.shield_recharge, dt);
    }

    /// Everything due at `self.t`.
    fn fire(&mut self, in_fight: bool, left: &mut [f64; 3], max: [f64; 3]) {
        let t = self.t;
        // Cap boosters first: a rep due at the same moment can use what they inject.
        let reps_on = self.reps.iter().any(|r| r.next.is_some() || r.reload_until.is_some());
        for i in 0..self.boosters.len() {
            let b = &self.tank.cap_boosters[i];
            let r = &mut self.boosters[i];
            if r.reload_until.is_some_and(|u| u <= t) {
                r.reload_until = None;
                let pool = self.cargo.entry(b.charges.charge_type).or_default();
                let take = (*pool).min(b.charges.per_load);
                *pool -= take;
                r.loaded = take;
                r.next = Some(t);
            }
            if r.next.is_none_or(|n| n > t) {
                continue;
            }
            if !reps_on {
                r.next = None;
                continue;
            }
            if r.loaded >= b.charges.per_cycle {
                // Injected when the charge fits (none of it wasted) or the capacitor is below
                // half, as a pilot would.
                if self.cap + b.gj <= self.tank.capacitor + 1e-9 || self.cap < self.tank.capacitor / 2.0 {
                    self.cap = (self.cap + b.gj).min(self.tank.capacitor);
                    r.loaded -= b.charges.per_cycle;
                    r.next = Some(t + secs(b.cycle));
                } else {
                    r.next = Some(t + RETRY);
                }
            } else if self.cargo.get(&b.charges.charge_type).is_some_and(|n| *n >= b.charges.per_cycle) {
                r.reload_until = Some(t + secs(b.charges.reload));
                r.next = None;
            } else {
                r.next = None;
            }
        }
        for i in 0..self.reps.len() {
            let m = &self.tank.reps[i];
            let layer = m.layer.min(1);
            let r = &mut self.reps[i];
            if let Some((_, hp)) = r.land.filter(|l| l.0 <= t) {
                left[layer] = (left[layer] + hp).min(max[layer]);
                r.land = None;
            }
            if r.reload_until.is_some_and(|u| u <= t) {
                r.reload_until = None;
                if let Some(c) = &m.charges {
                    let pool = self.cargo.entry(c.charge_type).or_default();
                    let take = (*pool).min(c.per_load);
                    *pool -= take;
                    r.loaded = take;
                }
                r.next = Some(t);
            }
            if r.next.is_none_or(|n| n > t) {
                continue;
            }
            // After the fight a rep stops once its layer is full.
            if !in_fight && left[layer] >= max[layer] - FULL && r.land.is_none() {
                r.next = None;
                continue;
            }
            let charged = m.charges.as_ref().is_some_and(|c| r.loaded >= c.per_cycle);
            if let Some(c) = &m.charges {
                if !charged && self.cargo.get(&c.charge_type).is_some_and(|n| *n >= c.per_cycle) {
                    r.reload_until = Some(t + secs(c.reload));
                    r.next = None;
                    continue;
                }
            }
            let (cost, hp) = if charged || m.charges.is_none() { (m.cap, m.amount) } else { (m.cap_dry, m.amount_dry) };
            if self.cap + 1e-9 < cost {
                r.waiting = true;
                r.next = Some(t + RETRY);
                continue;
            }
            r.waiting = false;
            self.cap -= cost;
            if charged {
                r.loaded -= m.charges.as_ref().map_or(0, |c| c.per_cycle);
            }
            if layer == 0 {
                left[0] = (left[0] + hp).min(max[0]);
            } else {
                r.land = Some((t + secs(m.cycle), hp));
            }
            r.next = Some(t + secs(m.cycle));
        }
    }

    /// Energy neutralised or drained from the ship (GJ).
    pub fn neut(&mut self, gj: f64) {
        self.cap = (self.cap - gj).max(0.0);
    }

    /// Remote capacitor received (GJ).
    pub fn cap_in(&mut self, gj: f64) {
        self.cap = (self.cap + gj).min(self.tank.capacitor);
    }

    /// A module could not start: the capacitor has `have` GJ (the log says so).
    pub fn cap_seen(&mut self, have: f64) {
        self.cap = have.clamp(0.0, self.tank.capacitor);
    }

    fn find(&self, module: &str) -> (Option<usize>, Option<usize>) {
        let same = |m: &str| m.trim().eq_ignore_ascii_case(module.trim());
        (self.tank.reps.iter().position(|m| same(&m.module)), self.tank.cap_boosters.iter().position(|b| same(&b.module)))
    }

    /// The log shows `module` reloading at `t` for `seconds`.
    pub fn reloading(&mut self, module: &str, t: Ms, seconds: f64) {
        let until = t.max(self.t) + secs(seconds);
        let (rep, booster) = self.find(module);
        let r = match (rep, booster) {
            (Some(i), _) if self.tank.reps[i].charges.is_some() => &mut self.reps[i],
            (_, Some(i)) => &mut self.boosters[i],
            _ => return,
        };
        if r.reload_until.is_none() {
            r.loaded = 0;
            r.reload_until = Some(until);
            r.next = None;
        }
    }

    /// The log shows `module` out of charges.
    pub fn out_of_charges(&mut self, module: &str) {
        let (rep, booster) = self.find(module);
        if let Some(i) = rep {
            self.reps[i].loaded = 0;
        }
        if let Some(i) = booster {
            self.boosters[i].loaded = 0;
        }
    }

    /// Shield and armor HP/s of the reps running now (charged or not; none while reloading,
    /// waiting for capacitor or stopped).
    pub fn rates(&self) -> [f64; 2] {
        let mut out = [0.0; 2];
        for (m, r) in self.tank.reps.iter().zip(&self.reps) {
            if r.next.is_none() || r.waiting || r.reload_until.is_some() {
                continue;
            }
            let charged = m.charges.as_ref().is_some_and(|c| r.loaded >= c.per_cycle);
            let hp = if charged || m.charges.is_none() { m.amount } else { m.amount_dry };
            out[m.layer.min(1)] += hp / m.cycle;
        }
        out
    }

    /// Capacitor left (GJ).
    pub fn cap(&self) -> f64 {
        self.cap
    }

    /// Seconds until the capacitor is empty from now, with the reps that run now, the other
    /// modules and `neut` GJ/s; none: it holds.
    pub fn cap_empty_in(&self, neut: f64) -> Option<f64> {
        let mut use_per_s = self.tank.other_cap + neut;
        for (m, r) in self.tank.reps.iter().zip(&self.reps) {
            if r.next.is_some() || r.waiting {
                let charged = m.charges.as_ref().is_some_and(|c| r.loaded >= c.per_cycle);
                use_per_s += if charged || m.charges.is_none() { m.cap } else { m.cap_dry } / m.cycle;
            }
        }
        for (b, r) in self.tank.cap_boosters.iter().zip(&self.boosters) {
            if r.loaded >= b.charges.per_cycle {
                use_per_s -= b.gj / b.cycle;
            }
        }
        empty_in(self.cap, self.tank.capacitor, self.tank.cap_recharge, use_per_s)
    }

    /// Charges left in each module that uses them.
    pub fn charges(&self) -> Vec<ChargesLeft> {
        let t = self.t;
        let one = |module: &str, c: &Charges, r: &Run| ChargesLeft {
            module: module.to_owned(),
            charge: c.charge.clone(),
            loaded: r.loaded / c.per_cycle.max(1),
            cargo: self.cargo.get(&c.charge_type).copied().unwrap_or(0) / c.per_cycle.max(1),
            reloading: r.reload_until.map(|u| (u - t).max(0) as f64 / 1000.0),
            assumed: c.assumed,
        };
        let reps = self.tank.reps.iter().zip(&self.reps).filter_map(|(m, r)| m.charges.as_ref().map(|c| one(&m.module, c, r)));
        let boosters = self.tank.cap_boosters.iter().zip(&self.boosters).map(|(b, r)| one(&b.module, &b.charges, r));
        reps.chain(boosters).collect()
    }
}

/// Seconds to ms, at least 100 ms (a zero cycle or reload in the data must not stall time).
fn secs(s: f64) -> Ms {
    ((s * 1000.0).round() as Ms).max(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_is_eves_peak_at_a_quarter() {
        // From 25%, a 1 ms step gains 2.5 * full / time per second.
        let (full, time) = (1000.0, 100.0);
        let gained = (recharge(250.0, full, time, 1) - 250.0) * 1000.0;
        assert!((gained - 2.5 * full / time).abs() < 0.01, "{gained}");
        assert_eq!(recharge(1000.0, full, time, 5000), 1000.0);
        assert!(recharge(0.0, full, time, 1000) > 0.0, "it climbs from empty");
    }

    #[test]
    fn regen_now_follows_the_curve() {
        let t = LocalTank { shield_recharge: 100.0, ..LocalTank::default() };
        assert!((t.regen_at(250.0, 1000.0) - t.regen_peak(1000.0)).abs() < 1e-9, "peak at a quarter");
        assert_eq!(t.regen_at(1000.0, 1000.0), 0.0, "none when full");
        assert_eq!(t.regen_at(0.0, 1000.0), 0.0);
        // The slope of the curve itself, between two nearby points.
        let step = (recharge(600.0, 1000.0, 100.0, 1) - 600.0) * 1000.0;
        assert!((t.regen_at(600.0, 1000.0) - step).abs() < 0.01, "{step}");
    }

    #[test]
    fn a_steady_drain_above_the_peak_empties_it() {
        assert_eq!(empty_in(1000.0, 1000.0, 100.0, 1.0), None, "below the peak: holds");
        assert!(empty_in(1000.0, 1000.0, 100.0, 100.0).is_some());
    }
}
