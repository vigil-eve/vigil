# Privacy policy

Vigil works on your PC. It collects nothing for its author: no analytics, no telemetry, no crash
reports, no Vigil account and no Vigil server.

Some features ask public EVE services for information. One switch turns all of that off: **Settings ›
About › Online features**.

Last changed: 30 December 2026.

## What stays on your PC

- **EVE's log files** (`Documents\EVE\logs`, or the folder you pick): read, never changed, never sent.
- **The clipboard:** read only when you copy something while EVE is in front. Vigil keeps the result (a
  list of names, ship counts, signatures), never the raw text. Of a copied Local list, the pilot names
  are looked up online (see the table).
- **Settings and your latest fits:** `%APPDATA%\app.vigil.overlay` (`settings.json`, `fits.json`).
- **Trip logs:** the `trips` folder there, or the folder you pick. They hold your route, fights and
  summaries of your copies, with the names of dangerous pilots only. You can delete them in Settings ›
  Files and data.
- **Trip reports you export:** `Documents\Vigil\exports`, or the folder you pick.
- **Client previews** (Settings › Client Preview, off unless you turn them on): Windows draws a live
  picture of each EVE window on your PC next to its tile. Vigil never captures, reads, stores or sends
  these pictures.
- **EVE sign-in tokens:** Windows Credential Manager, never in a file.
- **The External Mapper's sign-in and cookies:** `%APPDATA%\app.vigil.overlay\mapper-webview`.
- **The External Websites' sign-ins and cookies**, one folder per website:
  `%APPDATA%\app.vigil.overlay\site-1-webview` to `site-4-webview`. Settings › Files and data ›
  CLEAR WEBSITE SIGN-INS deletes them.
- **The zKillboard window's cookies** (and zKillboard sign-in, if you sign in there):
  `%APPDATA%\app.vigil.overlay\zkill-webview`.
- **Window data** (Microsoft WebView2, which draws Vigil's windows) and a downloaded update, until it is
  installed at the next start: `%LOCALAPPDATA%\app.vigil.overlay`.

## What Vigil asks online by itself

All of this stops when **Online features** is off. Every request also carries Vigil's name, version
and contact address. Like any website, each service sees your IP address.

| Service | What is sent | When |
|---|---|---|
| **ESI**, EVE's public data service (Fenris Creations), `esi.evetech.net` | Nothing about you, for kills and jumps in all systems | While Vigil runs, about once an hour |
| | The pilot names in a Local list you copy, and your own characters' names (to know your corporations and alliances), then the IDs of those pilots, their corporations and alliances | When you copy Local |
| | The IDs of corporations and alliances with recent kills where you are | When they appear in the threat level |
| | For a character you signed in: its ID and access token, and the IDs of its corporation, alliance, station or structure. The answers: online, ship, where it is docked, contacts | While that character's EVE client runs, every 10 seconds to 1 hour |
| | For a character you signed in: the systems of a route you set | When you set or change the route, and when a shortcut or a gate camp changes it |
| **EVE login**, `login.eveonline.com` | The character's sign-in token and Vigil's app ID, to renew the sign-in; EVE's public keys are fetched to check it | While a signed-in character's client runs, about every 20 minutes |
| **zKillboard**, `zkillboard.com` | The IDs of systems your characters are in, wormhole systems on your path, and systems on your route with recent kills | While Vigil runs, every 5 minutes or more |
| | The IDs of the first 50 pilots in a Local list you copy, never your own characters nor pilots in your corporations or alliances | When you copy Local |
| | The IDs of corporations with recent kills where you are | When they appear in the threat level |
| **zKillboard's live feed**, `r2z2.zkillboard.com` | Nothing about you: Vigil downloads zKillboard's public feed of every kill in New Eden, one small file at a time, and keeps only the kills in systems your characters are in (in memory, for 2 hours); every other kill is dropped at once. It remembers its place in the feed in `r2z2.json`, next to the settings | While an EVE client runs and your characters' systems are known; stops when every client closes or the overlay has stepped aside for 5 minutes |
| **EVE-Scout**, `api.eve-scout.com` | Nothing about you: it gives the list of Thera and Turnur connections | Every 5 minutes while a destination is set |
| **GitHub**, `github.com` and `*.githubusercontent.com` | Nothing about you: Vigil fetches the number of the newest version, and downloads it if it is newer | At start-up and every 4 hours |

## What you start yourself

These happen only when you click, so the switch does not cover them.

- **EVE sign-in** (optional, per character). Your browser opens EVE's own login page; Vigil never sees
  your password. Vigil then trades the code EVE gives it for a token, and checks the token with EVE's
  public keys. Signing out tells EVE to cancel the token. Vigil asks for these permissions only:
  - `esi-location.read_location.v1`: where the character is
  - `esi-location.read_ship_type.v1`: its ship
  - `esi-location.read_online.v1`: whether it is online
  - `esi-ui.write_waypoint.v1`: set a route in EVE
  - `esi-characters.read_contacts.v1`, `esi-corporations.read_contacts.v1` and
    `esi-alliances.read_contacts.v1`: who is blue
  - `esi-universe.read_structures.v1`: names of structures it docks in
- **The External Mapper** window shows the website you choose. That site has its own privacy policy.
  Vigil reads nothing from the page and sends it nothing. If you leave the window open, it opens again
  at the next start, unless Online features is off.
- **The zKillboard window:** a zKillboard link in Vigil (a pilot, a corporation, a kill, a system,
  the credit in Settings › About) opens that page in a window inside the overlay. It loads
  zkillboard.com, and whatever that page loads itself (its images, ads and scripts), like a browser
  would. zKillboard has its own privacy policy. Vigil reads nothing from the page and sends it
  nothing. The window keeps its own cookies (see above). Links to other sites in it open in your
  browser. It opens only when you click a link, and not again at the next start.
- **The External Websites** (up to four, set in Settings › External Websites): a click on a website's
  tab on the main tile shows the website you chose in its own window inside the overlay. It loads that
  site, and whatever the page loads itself, like a browser would. Each site has its own privacy
  policy. Vigil reads nothing from the page and sends it nothing; links to other sites open in your
  browser. Each window keeps its own cookies (see above). If you leave one open, it opens again at the
  next start, unless Online features is off.
- **Links** (the EVE University wiki, Discord, the setup guide, the other credits) open in your
  browser.
- **Share links:** SHARE puts a link on your clipboard. The analysis is inside the link, and Vigil
  sends it nowhere. Anyone you give it to can read it. It never holds your own characters, or who is
  blue.

## Outside the app

- **The share page** (`vigil-eve.github.io`, hosted by GitHub) keeps nothing and has no analytics. The
  analysis stays in the browser. The page asks ESI for names the link leaves out and, if you paste a
  Local list there, sends its pilot names to ESI.
- **The installer** downloads Microsoft's WebView2 from Microsoft if your PC doesn't have it. Windows
  keeps WebView2 up to date by itself.
- **The scripts in `tools/`** are for building Vigil and are not part of the app.

## Contact

Questions: **FlailleEVE@gmail.com**. Security problems: see `SECURITY.md`.
