// Which space the travel window shows big, and which in the mini view (the space the main left).
//
// The main's current space is the big view. When the main crosses between J-space and known
// space, the space it left goes to the mini view. Swap trades the two until the next crossing;
// ✕ hides the mini view until the next crossing.

/** J-space (the chain) or one known-space region. */
export type Space = { kind: "j" } | { kind: "k"; region: number };

export interface Spaces {
  current: Space | null;
  departed: Space | null;
  swapped: boolean;
  hidden: boolean;
}

export const START: Spaces = { current: null, departed: null, swapped: false, hidden: false };

export const sameSpace = (a: Space | null, b: Space | null): boolean =>
  a === b || (!!a && !!b && a.kind === b.kind && (a.kind === "j" || (b.kind === "k" && a.region === b.region)));

/** The main is now in `now` (null = not known: nothing changes). */
export function moveTo(s: Spaces, now: Space | null): Spaces {
  if (!now || sameSpace(s.current, now)) return s;
  if (!s.current) return { ...s, current: now };
  if (s.current.kind === now.kind) return { ...s, current: now }; // another region: no crossing
  return { current: now, departed: s.current, swapped: false, hidden: false };
}

export const swap = (s: Spaces): Spaces => (s.departed && !s.hidden ? { ...s, swapped: !s.swapped } : s);
export const hide = (s: Spaces): Spaces => ({ ...s, hidden: true, swapped: false });

/** What the big view shows. */
export const big = (s: Spaces): Space | null => (s.swapped && s.departed ? s.departed : s.current);
/** What the mini view shows (null = no mini view). */
export const mini = (s: Spaces): Space | null => (s.hidden || !s.departed ? null : s.swapped ? s.current : s.departed);
