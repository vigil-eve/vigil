// The UPDATE READY tile word (docs/design/TILES.md, SETTINGS.md "Updates"): once when a verified
// update is downloaded, then at most every 4 hours while it waits; never during combat.
// Pure: the overlay feeds it the time and whether any character is busy fighting.

import type { TileState } from "./types";

export const UPDATE_EVERY_MS = 4 * 3600_000;
/** Quiet: no combat log line on any character for this long. */
export const QUIET_MS = 60_000;
/** How long the word holds, like the fit words. */
export const UPDATE_WORD_MS = 4000;

/** What the status line shows while combat lines arrive (crates/rules/src/activity.rs). */
const FIGHTING = new Set(["shooting", "drones", "repping", "repped", "cap_chain"]);

/** A character in a fight (hit, scrammed, pointed, jammed or neuted in the last 60 s) or
 *  logging combat of its own (shooting, drones, reps). */
export function busy(states: readonly TileState[]): boolean {
  return states.some((s) => s.in_fight || s.activity.some((a) => FIGHTING.has(a.kind)));
}

export class UpdateWord {
  private version: string | null = null;
  private busyAt = -Infinity;
  private nextAt = 0;
  private until = 0;

  /** The waiting update's version (null: none). A new version shows again at once. */
  set(version: string | null): void {
    if (version === this.version) return;
    this.version = version;
    this.nextAt = 0;
    this.until = 0;
  }

  get waiting(): string | null {
    return this.version;
  }

  /** Called on every render, whatever the tile shows. */
  note(now: number, busyNow: boolean): void {
    if (busyNow) this.busyAt = now;
  }

  /** The word for the main tile, asked only when it has no other word to show. */
  word(now: number): [string, string] | null {
    // A fight that starts while the word shows takes the tile back at once.
    if (!this.version || now - this.busyAt < QUIET_MS) return null;
    if (now < this.until) return this.shown();
    if (now < this.nextAt) return null;
    this.until = now + UPDATE_WORD_MS;
    this.nextAt = now + UPDATE_EVERY_MS;
    return this.shown();
  }

  private shown(): [string, string] {
    return ["UPDATE READY", `${this.version} · installs when you quit Vigil`];
  }
}
