# Vigil — Voice spec

Decided by the owner, 2026-12-12/13; updated to the build (2026-12-13): **what is built is the
decision**. Read this before building anything that plays sound.

## Voices
- Vigil ships **two voices**: **Artaius** (calm British male) and **Odette** (calm American female).
- The user picks one in Settings › Voice (see `SETTINGS.md`); its ▶ plays "Under attack". **Default: Artaius** (owner, 2026-12-13). The choice applies at once and is saved.
- Both voices say exactly the same lines; a clip has the same file name in each voice folder.
- Recorded once with ElevenLabs (Voice Library voices) by the owner. **No AI or text-to-speech runs in Vigil**: it only plays recordings.

## Audio files
- Layout: `voice/<voice>/<clip_id>.<ext>`, e.g. `voice/artaius/under_attack.mp3`, `voice/odette/under_attack.mp3`.
- Current files: MP3, 44.1 kHz, mono, 128 kbps (test set, not yet trimmed or loudness-matched). The shipped pack may be converted (e.g. OGG Vorbis); the code must not care about the extension beyond what the manifest says.
- **The clips are in the repo, in `data/voice/<voice>/`** (owner, 2026-12-16), with each voice's manifest. They were made with ElevenLabs and are part of Vigil, under the same AGPL-3.0 licence as the code. They are replaced only by the owner's new recordings.
- The installer bundles `data/voice/` as `voice/`, and the installed app reads that. A debug build reads the repo's folder. A test checks that both voices are complete.
- `VIGIL_VOICE_DIR` (the environment, or the repository's `.env`) is an optional override for debug builds only, to hear new recordings before they go in the repo.
- A voice counts as missing if its folder, its manifest or any file the manifest lists is gone. Then the start-up ready check shows "Voice pack missing" with what is missing, the Voice settings show it in red, **nothing is spoken**, and every visual cue keeps working.
- A `manifest.json` in each voice pack lists `{ "id", "file", "text", "kind" }` per clip (`kind`: `alert` or `prefix`) so new lines can be added without code changes.

## Clips (23 alerts + 1 prefix + 11 parts)

**Prefix clip `alt` — says "Alt"** (owner, 2026-12-13). Not an alert on its own; never shown in the alerts table.

| clip_id | Spoken text | Trigger (log signal) |
|---|---|---|
| under_attack | Under attack | first incoming damage of a fight (said once per fight) |
| warp_scramble | Warp scrambled | scram on you |
| warp_disruption | Warp disrupted | point on you |
| tackled | Tackled | tackled |
| ecm_jam | ECM | ECM jam on you |
| neuted | Neuted | neut on you |
| warp_bubble | Bubbled | warp bubble |
| decloak | Decloaked | decloak **and** cloak dropped (one clip for both) |
| hold_full | Hold full | hold full |
| jumped | Jumped | movement word JUMPED |
| new_system | New system | movement word NEW SYSTEM |
| undocked | Undocked | movement word UNDOCKED |
| docking | Docking | movement word DOCKING |
| dock_denied | Dock denied | movement word DOCK DENIED |
| in_warp | In warp | movement word IN WARP |
| regrouping | Regrouping | movement word REGROUPING |
| stopped | Stopped | movement word STOPPED |
| out_of_ammo | Out of ammo | movement word OUT OF AMMO |
| fleet_boss | You are fleet boss | movement word FLEET BOSS |
| update_fit | Update your fit | tile word UPDATE FIT (no fit for the ship the character flies; again every 60 s while that lasts) |
| fit_updated | Fit updated | tile word FIT UPDATED (a copied fit was applied to a character) |
| update_ready | Update ready | not recorded yet (owner, 2026-12-29): the tile word UPDATE READY shows without a voice. To add it: `update_ready.mp3` in both voices, listed in both manifests |
| intel_hostiles | Hostiles | a new hostile intel report (milestone 6, `INTEL.md`), followed by a distance part |
| intel_clear | Clear | a clear report that ended a hostile report, followed by a distance part |

**Part clips** (kind `part`, recorded 2026-12-13): `here` "In your system", and `jumps_1` … `jumps_10`
"One jump" … "Ten jumps". They follow the intel alerts and get no row in the alerts table.

**Intel phrases**: "Hostiles, two jumps"; "Alt, hostiles, in your system"; "Clear, three jumps".
- The alert clip's switch decides: Hostiles defaults MAIN and ALTS on, Clear MAIN on, ALTS off
  (owner, 2026-12-13).
- Hostiles is **urgent at 0–1 jump** only. Clear never is.
- The board decides what is said: each report once; the same system not again within 60 s unless
  closer; Clear only when it ended a hostile report; never for start-up lines (`INTEL.md`).

## Which character (decided by the owner, 2026-12-13)
- Event on the **main** character: play the alert clip alone (e.g. "Warp scrambled").
- Event on an **alt**: play `alt` then the alert clip, back to back as one queue item (e.g. "Alt" + "Warp scrambled"). Use the ALTS switch for that clip.
- **Merge the same clip within 2 seconds, main and alts (owner, 2026-12-20; before, the main was never merged):** if several characters trigger the **same clip within 2 seconds**, it is said **once** (a fleet moving together: one "Jumped"). The window starts at the first trigger that was said; a trigger after 2 s plays again.
  - Said the main's way when the main is among them: the voice thread takes the events that arrived together (one poll of the logs) with the main's first, and a main's trigger that comes a moment later turns an alt's "Alt + clip" still waiting in the queue into the main's. If the alt's is already playing, the main's is merged into it.
  - Several alts alone: "Alt + clip" once, as before.
  - Intel reports are not merged with the main: the board already says each report once (`INTEL.md`); alts' identical intel phrases within 2 s still merge.
- The tile shows exactly which character it was; voice only says main vs alt.

## Playback rules
- Every spoken alert also has its visual cue; voice off never hides anything.
- Speech priority queue: **urgent** clips are Hostiles at 0–1 jump and the 8 combat clips (under_attack, warp_scramble, warp_disruption, tackled, ecm_jam, neuted, warp_bubble, decloak). An urgent clip cuts off a clip that is not urgent; it never cuts another urgent clip, it waits ahead of the others. All other clips wait their turn. A ▶ in settings plays at once.
- Settings › Voice: **every clip has its own on/off switch, set separately for the MAIN character and for ALTS** (owner, 2026-12-13); before playing a clip, check the switch for the character the event belongs to. A clip added to the pack later: MAIN on, ALTS off. Also output device, volume, ear (left/both/right). There is no voice mode (removed 2026-12-13).
- The **sound icon on the main tile mutes everything**, ▶ buttons included.
- Nothing is spoken while the overlay steps aside (every client minimized, or EVE not in front with "Hide when EVE is not in front" on), or for log lines older than Vigil's start.
- Playback: rodio in the Rust core (`src-tauri/src/voice.rs`); the sound output opens at the first clip.
