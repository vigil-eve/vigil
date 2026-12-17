// The tags on a tile's name line (pure, so tests can run it without a page).

/** The threat tag to show ("" for none). The name line of a tile has little room: while an
 *  INTEL tag shows, SYSTEM QUIET (the least urgent) gives way so the name stays readable;
 *  ACTIVE and DANGER always show (owner, 2026-12-17). */
export function threatTag(level: string | undefined, intelShown: boolean): string {
  const shown = level && level !== "unknown" ? level : "";
  return shown === "quiet" && intelShown ? "" : shown;
}
