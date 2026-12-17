// The words behind the numbers in a share link, the same as in Vigil (crates/copies/src/dscan.rs).
// Links already posted use these numbers: add new words at the end, never move or remove one.
// tests/share checks that both lists agree.
//
// The d-scan rules and some of the wording are adapted from Haruspex:
// https://github.com/mogglemoss/haruspex, by mogglemoss (Cormorant Fell). MIT, as stated in its
// README (the repository has no separate licence file):
//
// Permission is hereby granted, free of charge, to any person obtaining a copy of this
// software and associated documentation files (the "Software"), to deal in the Software
// without restriction, including without limitation the rights to use, copy, modify, merge,
// publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons
// to whom the Software is furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all copies or
// substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED,
// INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR
// PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE
// FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
// OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
// DEALINGS IN THE SOFTWARE.

export const LEVELS = ["none", "low", "medium", "high"];
export const ROLES = ["combat", "recon", "logi", "hauler", "other"];

/** [chip, label, level] */
export const SIGNALS = [
  ["BLOPS", "Black Ops", "high"],
  ["CAPITAL", "Capital", "high"],
  ["HIC", "Heavy Interdictor", "high"],
  ["DICTOR", "Interdictor", "high"],
  ["T3C", "Strategic Cruiser", "medium"],
  ["RECON", "Force Recon", "medium"],
  ["COMMAND", "Command Ship", "medium"],
  ["COVERT", "Covert Hunter", "medium"],
  ["COMBAT", "Combat ships", "medium"],
  ["LOGI BS", "Logistics Battleship", "low"],
  ["LOGI", "Logistics", "low"],
];

/** A link holds the place + 1 (0 = no clear pattern). */
export const FLEETS = [
  "Capital escalation",
  "Black ops drop",
  "Tackle gang",
  "Gate camp",
  "Wormhole hunter gang",
  "Cloaked hunter",
  "Doctrine fleet with EWAR",
  "Doctrine fleet",
  "Nano roam",
  "Industry or PvE",
];

const LINES = [
  () => "No ships, structures only.",
  () => "No ships on scan.",
  () => "One ship. Could be bait.",
  (n) => `Small group of ${n}.`,
  (n) => `Medium gang of ${n}.`,
  (n) => `Large gang of ${n} with logistics: they plan to stay.`,
  (n) => `Large gang of ${n}.`,
  (n) => `Fleet of ${n}.`,
  (n) => `Logi ${n}% of the fleet: heavily supported, hard to break.`,
  (n) => `Logi ${n}% of the fleet: can hold a fight.`,
  (n) => `Logi ${n}% of the fleet: light support.`,
  () => "Tackle and a bubble: getting out will be hard.",
];

/** An assessment line; "" for a number this page does not know. */
export const line = ({ code, n }) => LINES[code]?.(n) ?? "";

const CONDITIONS = [
  ["Combat Scanner Probe", "someone may be hunting", "high"],
  ["Warp Disruption Probe", "a bubble is up", "high"],
  ["Mobile Warp Disruptor", "an anchored bubble", "medium"],
  ["Cynosural field", "capitals can jump in", "high"],
  ["Mobile Tractor Unit", "a site was just run", "low"],
  ["Mobile Tractor Unit", "someone is running sites", "low"],
  ["Core Scanner Probe", "the system is being scanned", "low"],
];

/** A field condition as { what, why, level }, or null for an unknown number. */
export function condition({ code, n }, wrecks) {
  const c = CONDITIONS[code];
  if (!c) return null;
  const times = n > 1 ? `${c[0]} ×${n}` : c[0];
  return { what: code === 4 ? `${times} + ${wrecks} wrecks` : times, why: c[1], level: c[2] };
}
