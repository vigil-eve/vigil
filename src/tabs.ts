// The context window's tabs: which character it shows, which tab is open, and each tab's age
// and state. Plain data in, plain data out (checked in Node).
//
// - The window shows the character of the newest copy (before any copy: the main).
// - A new copy opens its tab.
// - When that character jumps, the window goes to HERE and the old system's copies go grey.
// - Copied fits feed the tiles, not this window.
// - INTEL is not a copy: it never opens by itself, and its age is the newest report's (set by
//   the context window).

import type { Copied } from "./types";

export type Tab = "here" | "dscan" | "local" | "probes" | "intel";
export const TABS: Tab[] = ["here", "dscan", "local", "probes", "intel"];
export const TAB_NAME: Record<Tab, string> = { here: "HERE", dscan: "D-SCAN", local: "LOCAL", probes: "PROBES", intel: "INTEL" };

/** The tab a copy goes to (none for a fit; a Locations copy goes to PROBES). */
export function tabOf(c: Copied): Exclude<Tab, "intel"> | null {
  if (c.copy.kind === "fit") return null;
  return c.copy.kind === "locations" ? "probes" : c.copy.kind;
}

export interface View {
  character: string | null;
  active: Tab;
  /** The newest copy already acted on (its time). */
  seen: number;
  /** The character's system when last looked at (a change is a jump). */
  system: string | null;
}

export const FIRST: View = { character: null, active: "here", seen: 0, system: null };

/**
 * The next view: `copies` are the latest copies, `main` the main character, `here` where each
 * character is now.
 */
export function next(v: View, copies: Copied[], main: string | null, here: Record<string, string | null | undefined>): View {
  let out = { ...v };
  const newest = copies.filter((c) => tabOf(c)).reduce<Copied | null>((a, c) => (!a || c.at > a.at ? c : a), null);
  if (newest && newest.at > out.seen) {
    out = { character: newest.character, active: tabOf(newest)!, seen: newest.at, system: here[newest.character] ?? null };
  }
  if (!out.character && main) out = { ...out, character: main, system: here[main] ?? null };
  const now = out.character ? here[out.character] ?? null : null;
  if (now && now !== out.system) {
    // A jump (or the first time the system is known): HERE, unless a copy was just made there.
    if (out.system !== null) out.active = "here";
    out.system = now;
  }
  return out;
}

export interface TabState {
  tab: Tab;
  /** When its content is from (ms), null when empty. */
  at: number | null;
  /** From a system the character has left. */
  grey: boolean;
  copy: Copied | null;
}

/** Each tab for the shown character; `arrived` = when it entered its current system. */
export function tabStates(v: View, copies: Copied[], here: Record<string, string | null | undefined>, arrived: number | null): TabState[] {
  const now = v.character ? here[v.character] ?? null : null;
  return TABS.map((tab) => {
    if (tab === "here") return { tab, at: now ? arrived : null, grey: false, copy: null };
    if (tab === "intel") return { tab, at: null, grey: false, copy: null };
    // PROBES shows the newer of the scanner copy and the Locations copy.
    const copy = copies.filter((c) => c.character === v.character && tabOf(c) === tab).reduce<Copied | null>((a, c) => (!a || c.at > a.at ? c : a), null);
    return { tab, at: copy?.at ?? null, grey: !!copy && !!copy.system && !!now && copy.system !== now, copy };
  });
}

/** "0:12", "3:40", "1h05". */
export function age(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 3600) return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
  return `${Math.floor(s / 3600)}h${String(Math.floor((s % 3600) / 60)).padStart(2, "0")}`;
}
