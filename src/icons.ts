// Line icons from the design canvas (original drawings, not CCP art).

const svg16 = (label: string, body: string, extra = "") =>
  `<svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" role="img" aria-label="${label}" ${extra}>${body}</svg>`;
const svg14 = (body: string, width = "1.5") =>
  `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="${width}" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;

export const LIGHT = {
  scram: (cls: string) => svg16("Warp scramble", '<path d="M3 4.5 6.5 8 3 11.5M7.5 4.5 11 8l-3.5 3.5"></path><path d="M12.5 3.5v9"></path>', `class="${cls}"`),
  ecm: (cls: string) =>
    svg16("ECM jam", '<circle cx="8" cy="5" r="1.2"></circle><path d="M8 6.5V14M5.5 14h5"></path><path d="M5 2.5 3.8 4l1.2 1.5L3.8 7M11 2.5 12.2 4 11 5.5 12.2 7"></path>', `class="${cls}"`),
  neut: (cls: string) =>
    svg16("Energy neutralizer", '<circle cx="8" cy="8" r="6" stroke-dasharray="3 1.6"></circle><path d="M8.8 3.8 6 8.5h2.4l-1 3.7 3-4.9H8z"></path>', `class="${cls}"`),
  bubble: (cls: string) =>
    svg16("Warp bubble", '<circle cx="6" cy="8" r="4.6" stroke-dasharray="2 1.5"></circle><path d="M8 8h6.5M12 5.5 14.5 8 12 10.5"></path>', `class="${cls}"`),
};

export const ICON = {
  gear: svg14(
    '<path d="M15.10 6.78 L15.10 9.22 L13.16 9.60 L12.78 10.52 L13.88 12.16 L12.16 13.88 L10.52 12.78 L9.60 13.16 L9.22 15.10 L6.78 15.10 L6.40 13.16 L5.48 12.78 L3.84 13.88 L2.12 12.16 L3.22 10.52 L2.84 9.60 L0.90 9.22 L0.90 6.78 L2.84 6.40 L3.22 5.48 L2.12 3.84 L3.84 2.12 L5.48 3.22 L6.40 2.84 L6.78 0.90 L9.22 0.90 L9.60 2.84 L10.52 3.22 L12.16 2.12 L13.88 3.84 L12.78 5.48 L13.16 6.40Z"></path><circle cx="8" cy="8" r="2.4"></circle>',
    "1.3",
  ),
  layoutRow: svg14('<rect x="1" y="5" width="4" height="6" rx="1"></rect><rect x="6" y="5" width="4" height="6" rx="1"></rect><rect x="11" y="5" width="4" height="6" rx="1"></rect>', "1.4"),
  layoutFree: svg14('<rect x="1" y="1" width="6" height="4" rx="1"></rect><rect x="9" y="5" width="6" height="4" rx="1"></rect><rect x="3" y="11" width="6" height="4" rx="1"></rect>', "1.4"),
  layoutColumn: svg14('<rect x="4" y="1" width="8" height="4" rx="1"></rect><rect x="4" y="6" width="8" height="4" rx="1"></rect><rect x="4" y="11" width="8" height="4" rx="1"></rect>', "1.4"),
  travel: svg14('<circle cx="3" cy="12" r="1.8"></circle><circle cx="8" cy="4" r="1.8"></circle><circle cx="13" cy="10" r="1.8"></circle><path d="M4 10.5 7 5.6M9.6 5.2l2.4 3.4"></path>'),
  /** Power: the main tile's corner Quit button. */
  power:
    '<svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><path d="M8 1.8v6"></path><path d="M4.4 4.1a5.6 5.6 0 1 0 7.2 0"></path></svg>',
  context: svg14('<rect x="2" y="2.5" width="12" height="11" rx="1.5"></rect><path d="M5 6h6M5 8.5h6M5 11h3.5"></path>'),
  locked: svg14('<rect x="3" y="7" width="10" height="7" rx="1.5"></rect><path d="M5 7V5a3 3 0 0 1 6 0v2"></path>'),
  unlocked: svg14('<rect x="3" y="7" width="10" height="7" rx="1.5"></rect><path d="M5 7V5a3 3 0 0 1 5.8-1"></path>'),
  soundOn: svg14('<path d="M2 6h2.5L8 3v10L4.5 10H2z"></path><path d="M10.5 5.8a3 3 0 0 1 0 4.4M12.3 4a5.5 5.5 0 0 1 0 8"></path>', "1.4"),
  soundOff: svg14('<path d="M2 6h2.5L8 3v10L4.5 10H2z"></path><path d="M10.5 6l4 4M14.5 6l-4 4"></path>', "1.4"),
  grip: '<svg width="10" height="10" viewBox="0 0 10 10" stroke="#8a979b" stroke-width="1.2" aria-hidden="true"><path d="M9 3 3 9M9 6 6 9"></path></svg>',
};
