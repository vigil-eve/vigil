// Voice: which clip each overlay signal says. The Rust side plays the recorded voice pack
// (src-tauri/src/voice.rs): the switches, "Alt" before an alt's clip, merging and the queue.
// No speech synthesis (CLAUDE.md rule 8).

import { invoke } from "@tauri-apps/api/core";
import type { CalloutKind } from "./types";

/** Callouts (combat) and their clips. */
const CALLOUT_CLIP: Record<CalloutKind, string> = {
  under_attack: "under_attack",
  scrambled: "warp_scramble",
  pointed: "warp_disruption",
  tackled: "tackled",
  jammed: "ecm_jam",
  neuted: "neuted",
  bubble: "warp_bubble",
  hold_full: "hold_full",
  decloaked: "decloak",
};

/** Tile words and their clips. CLOAK DROPPED and HOLD FULL come with a callout from the same
 *  log line, which says the clip already. */
const WORD_CLIP: Record<string, string> = {
  JUMPED: "jumped",
  "NEW SYSTEM": "new_system",
  UNDOCKED: "undocked",
  DOCKING: "docking",
  "DOCK DENIED": "dock_denied",
  "IN WARP": "in_warp",
  REGROUPING: "regrouping",
  STOPPED: "stopped",
  "OUT OF AMMO": "out_of_ammo",
  "FLEET BOSS": "fleet_boss",
  "UPDATE FIT": "update_fit",
  "FIT UPDATED": "fit_updated",
};

export function calloutClip(kind: CalloutKind): string {
  return CALLOUT_CLIP[kind];
}

export function wordClip(word: string): string | undefined {
  return WORD_CLIP[word];
}

/** Says a clip for the main character or an alt (the Rust side checks the switches). */
export function say(clip: string, main: boolean): void {
  invoke("voice_say", { clip, main }).catch(() => {});
}
