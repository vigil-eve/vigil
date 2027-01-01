# Vigil

A free desktop copilot overlay for EVE Online.

**Website:** https://vigil-eve.github.io/vigil/ · **Setup guide:** https://vigil-eve.github.io/vigil/guide/

Vigil reads the log files EVE writes for you and the things you copy in game (d-scan, Local,
probe results, fittings), then shows what matters on a see-through overlay and speaks short,
calm callouts. It never sends input to the game and never reads game memory or cache.

**Your data:** your logs and what you copy are read on your PC, and the raw text never leaves it.
Vigil has no server of its own. For live information it asks public services: EVE's ESI (including
the pilot names in a copied Local), zKillboard and EVE-Scout, and GitHub for updates. EVE sign-in is
optional, per character, and everything else works without it. All of it can be turned off in
Settings › About › Online features. The External Mapper window shows the mapper website you choose,
and only that site; the External Websites tabs, up to four sites you choose. Details: [PRIVACY.md](PRIVACY.md).

**Community:** [Discord](https://discord.gg/Duzc7TpXwZ) for tips, updates, bug reports and ideas.
Security problems: see [SECURITY.md](SECURITY.md) (please report privately). Privacy:
[PRIVACY.md](PRIVACY.md). [Code signing policy](CODE_SIGNING.md).

**Status:** early version. Windows only for now, and English EVE clients only.

**Open source, not open contribution.** The code is published under AGPL-3.0-only so anyone can
check what it does. Pull requests and issues are not accepted.

## Download

**Direct download of the latest version:** https://github.com/vigil-eve/vigil/releases/latest/download/Vigil-setup.exe
(the same file as the release's `Vigil_X.Y.Z_x64-setup.exe`). Release notes and every file:
[Releases › latest](https://github.com/vigil-eve/vigil/releases/latest).

Download Vigil **only from this repository's [Releases](https://github.com/vigil-eve/vigil/releases)
page** (the direct link above is the same place); copies from anywhere else are not official. The installer works for your Windows user only and
needs no admin rights. Vigil then updates itself: updates are signed, and checked against a key built
into Vigil before they install. See the [Code signing policy](CODE_SIGNING.md).

To check a download (optional):
- **SHA-256:** in PowerShell, `Get-FileHash .\Vigil-setup.exe` (or `.\Vigil_X.Y.Z_x64-setup.exe`) must
  match its line in the release's `SHA256SUMS.txt`, which lists both names.
- **Build attestation** (proves the file was built from this repository by its release workflow), with
  the [GitHub CLI](https://cli.github.com/):
  `gh attestation verify .\Vigil_X.Y.Z_x64-setup.exe --repo vigil-eve/vigil`

Until Windows code signing starts (see the policy), SmartScreen may warn about an unknown publisher.

## Licences and acknowledgements

The same credits are in Vigil under Settings › About. Full licence notices are in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

**Vigil.** © 2026 Flaille. Free and open source under the GNU Affero General Public License,
version 3 only ([LICENSE](LICENSE), SPDX-License-Identifier: AGPL-3.0-only). The game data, site
guide and other third-party material below keep their own terms.

**Code adapted from other projects (MIT licence)**
- [Haruspex](https://github.com/mogglemoss/haruspex) by mogglemoss (Cormorant Fell): D-scan and Local
  analysis.
- [EVEShipFit dogma engine](https://github.com/EVEShipFit/dogma-engine) by the EVEShipFit Team:
  shield, armor and hull, and the local reps and capacitor, from a copied fit.

**Inspiration.** Thanks to [EVE-O Preview](https://github.com/Proopai/eve-o-preview) and
[EVE-X-Preview](https://github.com/g0nzo83/EVE-X-Preview), whose projects inspired Vigil's client
previews. No code from either project is used in Vigil.

**Game data.** Ship, system and map data comes from CCP's
[Static Data Export](https://developers.eveonline.com/static-data) and EVE's public
[ESI service](https://developers.eveonline.com/docs/services/esi/overview/), used under the
[Developer License Agreement](https://developers.eveonline.com/license-agreement).

**Data and services Vigil uses**
- [zKillboard](https://zkillboard.com/): kills, killboard stats and pilot danger ratings.
- [EVE-Scout](https://www.eve-scout.com/): Thera and Turnur connections.
- [EVE Apex](https://eveapex.com/): the built-in list of known wormhole groups comes from its
  wormhole leaderboards, which are built from zKillboard data.
- [Rykki's Guide](https://docs.google.com/spreadsheets/d/e/2PACX-1vSaCHnBRDw8Ki6nuamMzQv3InN978Zh7F6RcwlYdJHnlQkDrrdz5zrG3Of_8eoyxeqJimMHt9-7GjLn/pubhtml),
  by Rykki Atruin, modified by Karr, updated by Nolak, maintained by Grubu: wormhole site details, for
  the sites it covers.
- [EVE University wiki](https://wiki.eveuniversity.org) by its contributors, via
  [expo-catalog](https://github.com/grimmy0/expo-catalog) by grimmy0: site details for known space
  and for wormhole sites not in Rykki's Guide. CC BY-SA 4.0
  ([data/sites/LICENSE-DATA](data/sites/LICENSE-DATA)), reorganised for Vigil, no ISK estimates.
  This data is not covered by the AGPL.
- [anoik.is](https://anoik.is/): wormhole statics, effects and their strengths.
- [Wanderer](https://github.com/wanderer-industries/wanderer) by Wanderer Industries (MIT licence):
  wormhole statics and where each wormhole type can appear.

Vigil is not affiliated with or endorsed by any of these projects. Thanks to everyone who keeps them
running.

**Voice clips.** The Artaius and Odette voice clips were made with
[ElevenLabs](https://elevenlabs.io/) and are part of Vigil, under the same AGPL-3.0 licence as the code.

**Font.** [Barlow Semi Condensed](https://github.com/jpt/barlow) by The Barlow Project Authors, SIL Open Font License 1.1 ([src/fonts/OFL.txt](src/fonts/OFL.txt)).

**Discord.** Discord and the Discord logo are trademarks of Discord Inc. Vigil is not affiliated with
Discord.

**Other libraries.** Vigil is built with [Tauri](https://tauri.app/) and other open-source libraries.
Each one and its licence is in [THIRD_PARTY_LICENSES.html](THIRD_PARTY_LICENSES.html), which also comes
with Vigil (`python tools/build_licences.py` rebuilds it).

**Fenris Creations.** © 2026 Fenris Creations (formerly CCP hf.). All rights reserved. EVE Online® and
Fenris Creations™ and all related logos and other elements are trademarks of Fenris Creations. "EVE",
"EVE Online", "CCP", and all related logos and images are trademarks or registered trademarks of CCP
hf., now Fenris Creations. Vigil uses EVE Online game data under the Developer License Agreement of
CCP hf. (Fenris Creations). Vigil is an independent, fan-made tool. It is not affiliated with, endorsed
by or supported by Fenris Creations.
