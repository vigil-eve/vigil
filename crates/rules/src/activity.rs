//! What the ship is doing, from the pilot's own log lines: mining, shooting, repping and so on.
//! Each activity shows on the tile's status line while its lines keep coming, and drops off
//! after a quiet gap that suits how often the game writes that line. Activities do not care
//! about fights; the threat words come first on the status line anyway.

use serde::Serialize;
use std::collections::VecDeque;

type Ms = i64;

/// Rates are averaged over this long (10 s), like the combat analyst.
const WINDOW: Ms = 10_000;

/// One thing the ship is doing. Serialized as a lowercase name; the tile picks the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    /// Weapons hitting or missing (value: damage dealt per second).
    Shooting,
    /// Remote reps given (value: HP per second).
    Repping,
    /// Remote reps received.
    Repped,
    /// Capacitor given (value: GJ per second).
    CapChain,
    /// Command bursts applied (value: fleet members).
    Boosting,
    /// Drones sent on a target.
    Drones,
    /// Ore or ice yield.
    Mining,
    /// Gas yield.
    Huffing,
    /// A rock or cloud ran out.
    Depleted,
    /// Loading charges (value: seconds left).
    Reloading,
    /// The autopilot is flying the ship.
    Autopilot,
}

const ALL: [Act; 11] = [
    Act::Shooting,
    Act::Repping,
    Act::Repped,
    Act::CapChain,
    Act::Boosting,
    Act::Drones,
    Act::Mining,
    Act::Huffing,
    Act::Depleted,
    Act::Reloading,
    Act::Autopilot,
];

impl Act {
    /// How long the activity stays shown after its last line.
    fn hold(self) -> Ms {
        match self {
            // Mining and gas cycles run about 60 s or more; allow a bit over one.
            Act::Mining | Act::Huffing => 90_000,
            // Bursts cycle every 60 s or so; autopilot writes a line per jump.
            Act::Boosting | Act::Autopilot => 90_000,
            // One line per engage order.
            Act::Drones => 60_000,
            Act::Depleted => 20_000,
            // Weapons and remote modules cycle every few seconds.
            _ => 15_000,
        }
    }
}

/// An activity being shown, with its number when it has one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ActivityState {
    pub kind: Act,
    pub value: Option<f64>,
}

#[derive(Debug, Default, Clone)]
struct Track {
    /// First line of this run of the activity (for rates early on).
    since: Ms,
    last: Option<Ms>,
    /// Shown until this time, when it is not `last + hold` (reloading).
    until: Option<Ms>,
    /// Amounts in the last 10 s, for rates.
    amounts: VecDeque<(Ms, f64)>,
    /// The last whole number the line gave (fleet members, seconds).
    count: Option<f64>,
}

#[derive(Debug, Default)]
pub struct Activity {
    tracks: [Track; ALL.len()],
}

impl Activity {
    fn on(&self, kind: Act, now: Ms) -> bool {
        let t = &self.tracks[kind as usize];
        match (t.until, t.last) {
            (Some(until), _) => now < until,
            (None, Some(last)) => now - last < kind.hold(),
            _ => false,
        }
    }

    /// A line of `kind` at `t`, with an amount for rates.
    pub fn add(&mut self, kind: Act, t: Ms, amount: Option<f64>) {
        let was_on = self.on(kind, t);
        let track = &mut self.tracks[kind as usize];
        if !was_on {
            *track = Track { since: t, ..Track::default() };
        }
        track.last = Some(track.last.map_or(t, |l| l.max(t)));
        if let Some(a) = amount.filter(|a| *a >= 0.0) {
            track.amounts.push_back((t, a));
            while track.amounts.front().is_some_and(|f| t - f.0 >= WINDOW) {
                track.amounts.pop_front();
            }
        }
    }

    /// A line that gives a count (fleet members boosted).
    pub fn add_count(&mut self, kind: Act, t: Ms, count: Option<f64>) {
        self.add(kind, t, None);
        self.tracks[kind as usize].count = count;
    }

    /// Reloading for `seconds` from `t`.
    pub fn reload(&mut self, t: Ms, seconds: f64) {
        let track = &mut self.tracks[Act::Reloading as usize];
        *track = Track { since: t, last: Some(t), until: Some(t + (seconds * 1000.0) as Ms), ..Track::default() };
    }

    /// The activity stops now (autopilot disabled).
    pub fn stop(&mut self, kind: Act) {
        self.tracks[kind as usize] = Track::default();
    }

    /// The ship left the place it was working (gate jump, docking, undock): only the autopilot
    /// carries on.
    pub fn moved(&mut self) {
        for kind in ALL {
            if kind != Act::Autopilot {
                self.stop(kind);
            }
        }
    }

    /// What shows at `now`, in status line order.
    pub fn state(&self, now: Ms) -> Vec<ActivityState> {
        ALL.iter()
            .filter(|&&k| self.on(k, now))
            .map(|&kind| {
                let t = &self.tracks[kind as usize];
                let value = match kind {
                    Act::Shooting | Act::Repping | Act::CapChain => {
                        // Log times are whole seconds: early on, divide by the time it has lasted.
                        let span = ((now - t.since + 1000).clamp(1000, WINDOW)) as f64 / 1000.0;
                        Some(t.amounts.iter().filter(|a| now - a.0 < WINDOW).map(|a| a.1).sum::<f64>() / span)
                    }
                    Act::Boosting => t.count,
                    Act::Reloading => t.until.map(|u| ((u - now) as f64 / 1000.0).ceil()),
                    _ => None,
                };
                ActivityState { kind, value }
            })
            .collect()
    }
}

/// Gas, by its name: the clouds' products are Fullerites and the booster gases.
pub fn is_gas(ore: &str) -> bool {
    ore.starts_with("Fullerite") || ore.ends_with("Cytoserocin") || ore.ends_with("Mykoserocin")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gas_names() {
        assert!(is_gas("Fullerite-C50"));
        assert!(is_gas("Amber Cytoserocin"));
        assert!(is_gas("Golden Mykoserocin"));
        assert!(!is_gas("Veldspar"));
        assert!(!is_gas("Clear Icicle"));
    }
}
