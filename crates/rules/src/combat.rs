//! The combat analyst: damage taken and dealt, remote reps and neuts received, per second over
//! the last few seconds of a fight; and, when the ship's fit is known, an estimate of the
//! shield, armor and hull left.
//!
//! The logs give damage after resists, so it comes straight off the layers' raw HP: shield
//! first, then armor, then hull. Remote reps go back on the layer the line names. The pilot's
//! own reps and passive shield regen are not logged: regen runs for every fit from the first hit,
//! on EVE's curve from the fit's own shield and recharge time, and local reps are assumed running
//! when the fit has them (selfrep.rs, owner 2026-12-21 and 2026-12-23). Only a fit saved before
//! Vigil kept its tank gets the worst case. Everything resets when a fight ends and nothing is
//! left to refill.

use serde::Serialize;
use std::collections::VecDeque;

use crate::selfrep::{recharge, ChargesLeft, LocalTank, SelfRep};

type Ms = i64;

/// Rates are averaged over this long (10 s).
pub const WINDOW: Ms = 10_000;
/// How far ahead "breaks in" looks when the shield regens (s): past it, the ship holds.
const BREAKS_LOOKAHEAD: u32 = 3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    DamageIn,
    DamageOut,
    RepsIn,
    NeutIn,
    /// Remote capacitor received (only the self repair model uses it).
    CapIn,
}

/// A ship layer, for remote reps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Shield = 0,
    Armor = 1,
    Hull = 2,
}

/// The ship's own reps in the hover, when its fit has local reps.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SelfRepState {
    /// Shield and armor HP/s the local reps give now.
    pub reps: [f64; 2],
    /// Shield and armor HP/s with every local rep running (the fit's numbers).
    pub fitted: [f64; 2],
    /// Capacitor left (0 to 1).
    pub cap: f64,
    /// Seconds until the capacitor is empty at the current neut; none: it holds.
    pub cap_empty_in: Option<f64>,
    /// Charges left in the modules that use them.
    pub charges: Vec<ChargesLeft>,
}

/// Passive shield regen, for the hover.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Regen {
    /// HP/s at the shield left now, and at its peak (25% shield).
    pub now: f64,
    pub peak: f64,
}

/// What the tile shows during a fight.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CombatState {
    /// Damage taken per second (last 10 s).
    pub dps_in: f64,
    /// Damage dealt per second (last 10 s).
    pub dps_out: f64,
    /// Remote reps received per second (last 10 s).
    pub reps_in: f64,
    /// Energy neutralised on the ship, GJ per second (last 10 s).
    pub neut_in: f64,
    /// Damage taken since the fight started.
    pub taken: f64,
    /// Shield, armor and hull left (HP), when the fit is known.
    pub hp: Option<[f64; 3]>,
    /// Seconds until the hull is gone at the current rates (taken minus remote reps, own reps
    /// and passive shield regen on its curve), when the fit is known and the ship would break.
    pub breaks_in: Option<f64>,
    /// The ship's own reps, when its fit has any.
    pub self_rep: Option<SelfRepState>,
    /// Passive shield regen, when the fit's tank is known.
    pub regen: Option<Regen>,
}

#[derive(Debug, Default)]
pub struct Combat {
    /// The fight these numbers belong to (its start time).
    fight: Option<Ms>,
    flows: VecDeque<(Ms, Flow, f64)>,
    taken: f64,
    /// Full shield, armor and hull, from the fit.
    max: Option<[f64; 3]>,
    left: [f64; 3],
    /// The fit's own tank: regen, and reps when it has them (none: no fit, or one saved before
    /// Vigil kept its tank).
    selfrep: Option<SelfRep>,
}

impl Combat {
    /// The ship's full shield, armor and hull (none: no fit known). A new fit fills them.
    pub fn set_max(&mut self, max: Option<[f64; 3]>) {
        self.set_fit(max, None);
    }

    /// The ship's full shield, armor and hull and its local tank (none: no fit, or a fit
    /// copied before Vigil kept it). A new fit fills the layers.
    pub fn set_fit(&mut self, max: Option<[f64; 3]>, tank: Option<&LocalTank>) {
        let tank = tank.filter(|_| max.is_some());
        if max != self.max || tank != self.selfrep.as_ref().map(SelfRep::tank) {
            self.max = max;
            self.left = max.unwrap_or_default();
            self.selfrep = tank.cloned().map(SelfRep::new);
        }
    }

    /// The model is running (in a fight, or refilling after one).
    fn refilling(&self) -> bool {
        self.selfrep.as_ref().is_some_and(SelfRep::active)
    }

    /// Starts afresh when `fight` is not the fight these numbers belong to. Layers still
    /// refilling from the last fight carry over (owner, 2026-12-21).
    fn follow(&mut self, fight: Option<Ms>) {
        if fight != self.fight {
            self.fight = fight;
            self.flows.clear();
            self.taken = 0.0;
            if !self.refilling() {
                self.left = self.max.unwrap_or_default();
            }
        }
    }

    /// Moves the self repair model to `t`.
    fn catch_up(&mut self, t: Ms, in_fight: bool) {
        if let (Some(s), Some(max)) = (&mut self.selfrep, self.max) {
            s.advance(t, in_fight, &mut self.left, max);
        }
    }

    /// The clock moved to `now` (every poll). `in_fight`: a fight is on. A ship whose hull is
    /// gone was lost: once its fight is over the layers show full again (the next ship), and
    /// nothing is left refilling (owner, 2026-12-28).
    pub fn tick(&mut self, now: Ms, in_fight: bool) {
        self.catch_up(now, in_fight);
        if let Some(max) = self.max.filter(|_| !in_fight && self.left[2] <= 0.0) {
            self.left = max;
            self.selfrep = self.selfrep.as_ref().map(|s| SelfRep::new(s.tank().clone()));
        }
    }

    /// One line's amount. `fight` is the current fight's start (none: not in a fight).
    pub fn add(&mut self, fight: Option<Ms>, t: Ms, flow: Flow, amount: f64, layer: Option<Layer>) {
        self.follow(fight);
        if fight.is_none() || !(amount >= 0.0) {
            return;
        }
        if self.refilling() {
            self.catch_up(t, true);
        }
        if flow != Flow::CapIn {
            self.flows.push_back((t, flow, amount));
        }
        while self.flows.front().is_some_and(|f| t - f.0 >= WINDOW) {
            self.flows.pop_front();
        }
        if let Some(max) = self.max {
            match flow {
                Flow::DamageIn => {
                    self.taken += amount;
                    let mut rest = amount;
                    for left in &mut self.left {
                        let off = rest.min(*left);
                        *left -= off;
                        rest -= off;
                    }
                    if let Some(s) = &mut self.selfrep {
                        s.start(t);
                        s.advance(t, true, &mut self.left, max);
                    }
                }
                Flow::RepsIn => {
                    let i = layer.unwrap_or(Layer::Shield) as usize;
                    self.left[i] = (self.left[i] + amount).min(max[i]);
                }
                Flow::NeutIn => {
                    if let Some(s) = self.selfrep.as_mut().filter(|s| s.active()) {
                        s.neut(amount);
                    }
                }
                Flow::CapIn => {
                    if let Some(s) = self.selfrep.as_mut().filter(|s| s.active()) {
                        s.cap_in(amount);
                    }
                }
                Flow::DamageOut => {}
            }
        } else if flow == Flow::DamageIn {
            self.taken += amount;
        }
    }

    /// A module could not start: the log says the capacitor has `have` GJ.
    pub fn cap_seen(&mut self, t: Ms, have: f64) {
        if self.refilling() {
            self.catch_up(t, true);
            if let Some(s) = &mut self.selfrep {
                s.cap_seen(have);
            }
        }
    }

    /// The log shows `module` reloading at `t` for `seconds`.
    pub fn reloading(&mut self, t: Ms, module: &str, seconds: f64) {
        if self.refilling() {
            self.catch_up(t, true);
            if let Some(s) = &mut self.selfrep {
                s.reloading(module, t, seconds);
            }
        }
    }

    /// The log shows `module` out of charges.
    pub fn out_of_charges(&mut self, module: &str) {
        if let Some(s) = self.selfrep.as_mut().filter(|s| s.active()) {
            s.out_of_charges(module);
        }
    }

    /// Shield, armor and hull while the layers refill after a fight (none: at rest, full).
    pub fn refill(&self) -> Option<[f64; 3]> {
        self.refilling().then_some(self.left)
    }

    fn self_rep_state(&self, neut: f64) -> Option<SelfRepState> {
        let s = self.selfrep.as_ref().filter(|s| s.tank().has_reps())?;
        Some(SelfRepState {
            reps: s.rates(),
            fitted: s.tank().rep_rates(),
            cap: if s.tank().capacitor > 0.0 { (s.cap() / s.tank().capacitor).clamp(0.0, 1.0) } else { 0.0 },
            cap_empty_in: s.cap_empty_in(neut),
            charges: s.charges(),
        })
    }

    fn regen(&self) -> Option<Regen> {
        let (t, max) = (self.selfrep.as_ref()?.tank(), self.max?);
        let left = if self.refilling() { self.left[0] } else { max[0] };
        (t.shield_recharge > 0.0 && max[0] > 0.0).then(|| Regen { now: t.regen_at(left, max[0]), peak: t.regen_peak(max[0]) })
    }

    /// Seconds until the hull is gone with `losing` HP/s net (damage minus remote and own reps)
    /// and the shield regenerating on its curve; none: it holds.
    fn breaks(&self, hp: [f64; 3], losing: f64) -> Option<f64> {
        if losing <= 0.0 {
            return None;
        }
        let (max, time) = (self.max?, self.selfrep.as_ref().map_or(0.0, |s| s.tank().shield_recharge));
        if time <= 0.0 || max[0] <= 0.0 {
            return Some(hp.iter().sum::<f64>() / losing);
        }
        // Step ahead a second at a time, like "cap empty in".
        let mut left = hp;
        for s in 1..=BREAKS_LOOKAHEAD {
            left[0] = recharge(left[0], max[0], time, 1000);
            let mut rest = losing;
            for l in &mut left {
                let off = rest.min(*l);
                *l -= off;
                rest -= off;
            }
            if rest > 0.0 {
                // The hull went this second: the part of it used.
                return Some(f64::from(s) - rest / losing);
            }
        }
        None
    }

    /// The numbers at `now`, for the fight that started at `fight` (none once it ended).
    pub fn state(&self, fight: Option<Ms>, now: Ms) -> Option<CombatState> {
        let start = fight?;
        if self.fight != Some(start) {
            // Nothing logged with amounts in this fight yet (only tackle, say).
            return Some(CombatState {
                hp: self.max.map(|m| if self.refilling() { self.left } else { m }),
                self_rep: self.self_rep_state(0.0),
                regen: self.regen(),
                ..CombatState::default()
            });
        }
        // Log times are whole seconds: early in a fight, divide by the time it has lasted.
        let span = ((now - start + 1000).clamp(1000, WINDOW)) as f64 / 1000.0;
        let rate = |flow: Flow| {
            self.flows.iter().filter(|f| f.1 == flow && now - f.0 < WINDOW).map(|f| f.2).sum::<f64>() / span
        };
        let (dps_in, reps_in, neut_in) = (rate(Flow::DamageIn), rate(Flow::RepsIn), rate(Flow::NeutIn));
        let hp = self.max.map(|_| self.left);
        let self_rep = self.self_rep_state(neut_in);
        let own = self_rep.as_ref().map_or(0.0, |s| s.reps[0] + s.reps[1]);
        let losing = dps_in - reps_in - own;
        let breaks_in = hp.and_then(|hp| self.breaks(hp, losing));
        Some(CombatState {
            dps_in,
            dps_out: rate(Flow::DamageOut),
            reps_in,
            neut_in,
            taken: self.taken,
            hp,
            breaks_in,
            self_rep,
            regen: self.regen(),
        })
    }
}

/// "1,234.5" or "1.234,5" style amounts from the logs (EVE writes thousands separators).
pub fn amount(text: &str) -> Option<f64> {
    let digits: String = text.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',').collect();
    // The last separator followed by one or two digits is the decimal point.
    let dec = digits.rfind(['.', ',']).filter(|&i| (1..=2).contains(&(digits.len() - i - 1)));
    let clean: String = digits
        .char_indices()
        .filter_map(|(i, c)| match c {
            '.' | ',' if Some(i) == dec => Some('.'),
            '.' | ',' => None,
            c => Some(c),
        })
        .collect();
    clean.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts() {
        assert_eq!(amount("120"), Some(120.0));
        assert_eq!(amount("1,234"), Some(1234.0));
        assert_eq!(amount("1,234.5"), Some(1234.5));
        assert_eq!(amount("12.5"), Some(12.5));
        assert_eq!(amount(""), None);
    }
}
