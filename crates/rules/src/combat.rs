//! The combat analyst: damage taken and dealt, remote reps and neuts received, per second over
//! the last few seconds of a fight; and, when the ship's fit is known, an estimate of the
//! shield, armor and hull left.
//!
//! The logs give damage after resists, so it comes straight off the layers' raw HP: shield
//! first, then armor, then hull. Remote reps go back on the layer the line names. The pilot's
//! own reps, passive shield regen and overheating are not logged, so the estimate is the
//! worst case. Everything resets when a fight ends or a new one starts.

use serde::Serialize;
use std::collections::VecDeque;

type Ms = i64;

/// Rates are averaged over this long (10 s).
pub const WINDOW: Ms = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    DamageIn,
    DamageOut,
    RepsIn,
    NeutIn,
}

/// A ship layer, for remote reps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Shield = 0,
    Armor = 1,
    Hull = 2,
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
    /// Seconds until the hull is gone at the current rates (taken minus remote reps), when the
    /// fit is known and the ship is losing HP.
    pub breaks_in: Option<f64>,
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
}

impl Combat {
    /// The ship's full shield, armor and hull (none: no fit known). A new fit fills them.
    pub fn set_max(&mut self, max: Option<[f64; 3]>) {
        if max != self.max {
            self.max = max;
            self.left = max.unwrap_or_default();
        }
    }

    /// Starts afresh when `fight` is not the fight these numbers belong to.
    fn follow(&mut self, fight: Option<Ms>) {
        if fight != self.fight {
            self.fight = fight;
            self.flows.clear();
            self.taken = 0.0;
            self.left = self.max.unwrap_or_default();
        }
    }

    /// One line's amount. `fight` is the current fight's start (none: not in a fight).
    pub fn add(&mut self, fight: Option<Ms>, t: Ms, flow: Flow, amount: f64, layer: Option<Layer>) {
        self.follow(fight);
        if fight.is_none() || !(amount >= 0.0) {
            return;
        }
        self.flows.push_back((t, flow, amount));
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
                }
                Flow::RepsIn => {
                    let i = layer.unwrap_or(Layer::Shield) as usize;
                    self.left[i] = (self.left[i] + amount).min(max[i]);
                }
                _ => {}
            }
        } else if flow == Flow::DamageIn {
            self.taken += amount;
        }
    }

    /// The numbers at `now`, for the fight that started at `fight` (none once it ended).
    pub fn state(&self, fight: Option<Ms>, now: Ms) -> Option<CombatState> {
        let start = fight?;
        if self.fight != Some(start) {
            // Nothing logged with amounts in this fight yet (only tackle, say).
            return Some(CombatState {
                dps_in: 0.0,
                dps_out: 0.0,
                reps_in: 0.0,
                neut_in: 0.0,
                taken: 0.0,
                hp: self.max,
                breaks_in: None,
            });
        }
        // Log times are whole seconds: early in a fight, divide by the time it has lasted.
        let span = ((now - start + 1000).clamp(1000, WINDOW)) as f64 / 1000.0;
        let rate = |flow: Flow| {
            self.flows.iter().filter(|f| f.1 == flow && now - f.0 < WINDOW).map(|f| f.2).sum::<f64>() / span
        };
        let (dps_in, reps_in) = (rate(Flow::DamageIn), rate(Flow::RepsIn));
        let hp = self.max.map(|_| self.left);
        let losing = dps_in - reps_in;
        let breaks_in = hp.filter(|_| losing > 0.0).map(|hp| hp.iter().sum::<f64>() / losing);
        Some(CombatState {
            dps_in,
            dps_out: rate(Flow::DamageOut),
            reps_in,
            neut_in: rate(Flow::NeutIn),
            taken: self.taken,
            hp,
            breaks_in,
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
