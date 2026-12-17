// Small rules shared by the overlay, the travel window and the context window.

import { secText } from "./kspace";
import type { SystemInfo } from "./types";

/** The main character: the one the user chose if it has a tile, else the first by name. */
export function mainName(names: string[], chosen: string | null): string | undefined {
  return chosen && names.includes(chosen) ? chosen : [...names].sort()[0];
}

/** The small line under a system name: class and effect, or security and region. */
export function detail(info: SystemInfo | undefined): string {
  if (!info) return "";
  if (info.space === "j") {
    const cls = info.class ? info.class.toUpperCase().replace(/^(SENTINEL|BARBICAN|VIDETTE|CONFLUX|REDOUBT)$/, "DRIFTER") : "";
    return [cls, info.effect?.toUpperCase()].filter(Boolean).join(" · ");
  }
  return [info.security === null ? "" : secText(info.security), info.region.toUpperCase()].filter(Boolean).join(" · ");
}
