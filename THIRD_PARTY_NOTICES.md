# Third-party notices

Vigil is licensed AGPL-3.0-only. It includes code adapted from the projects below, whose
notices are kept here and in the files that use them.

## Haruspex

- Source: https://github.com/mogglemoss/haruspex
- Author: mogglemoss (Cormorant Fell)
- Licence: MIT, as stated in its README (the repository has no separate licence file).
- Used in: `web/share/words.js` (the share viewer's wording) and `crates/copies/src/dscan.rs` (d-scan rules: ship roles, signals of interest,
  field conditions, fleet types, logistics ratio, threat by fleet size). Rewritten in Rust
  with Vigil's wording; ships are sorted with CCP's static data instead of Haruspex's list.

```
Permission is hereby granted, free of charge, to any person obtaining a copy of this software
and associated documentation files (the "Software"), to deal in the Software without
restriction, including without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## EVEShipFit

Vigil works out a copied fit's shield, armor and hull with EVEShipFit's dogma engine (Rust
crates `esf-dogma-engine`, `esf-data`, `esf-format`, https://github.com/EVEShipFit/dogma-engine)
and its data files (npm package `@eveshipfit/sde`, fetched by `tools/fetch_esf_data.py` and
bundled with the app as `esf/`). The data is from CCP's static data export: its use is covered by
CCP's developer licence (`esf/LICENSE.EVE`, shipped beside the data).

```
Copyright (c) 2026 EVEShipFit Team

Permission is hereby granted, free of charge, to any person obtaining a copy of this software
and associated documentation files (the "Software"), to deal in the Software without
restriction, including without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## Inspiration

Thanks to EVE-O Preview (https://github.com/Proopai/eve-o-preview) and EVE-X-Preview
(https://github.com/g0nzo83/EVE-X-Preview), whose projects inspired Vigil's client previews. No code
from either project is used in Vigil.

## Data and services

Vigil uses these projects' data or public services. It is not affiliated with or endorsed by
any of them. Thanks to everyone who keeps them running.

### zKillboard

- Site: https://zkillboard.com
- Used for: kills per system, killboard statistics, and pilot danger ratings (Local, the threat
  level, route safety). Asked through zKillboard's public API, with a User-Agent that names Vigil
  and a contact, within its rate limits. Links open zKillboard's own pages in the browser.

### EVE-Scout

- Site: https://www.eve-scout.com
- Used for: the public list of Thera and Turnur connections (`api.eve-scout.com/v2/public/signatures`,
  no key), for the travel window's shortcuts.

### EVE Apex

- Site: https://eveapex.com
- Used for: Vigil's built-in list of known wormhole groups (`data/wormholes/wh_groups.json`) comes
  from EVE Apex's wormhole leaderboards, which are built from zKillboard data (snapshot
  2026-12-13). The repository holds alliance and corporation IDs only. Vigil never calls EVE
  Apex itself.

### Rykki's Guide

- Source: https://docs.google.com/spreadsheets/d/e/2PACX-1vSaCHnBRDw8Ki6nuamMzQv3InN978Zh7F6RcwlYdJHnlQkDrrdz5zrG3Of_8eoyxeqJimMHt9-7GjLn/pubhtml
- Credits: Rykki Atruin (original guide), Karr (modified), Nolak (updated), Grubu (maintains).
- Used under the guide's terms, with attribution.
- Used in: data/rykki/rykki_sites.json (built by tools/rykki), shown on the PROBES tab's wormhole
  site cards (waves, sleepers, loot).
- ISK figures are the guide's, at the date in the file.

### EVE University wiki (via expo-catalog)

- Source: EVE University wiki, https://wiki.eveuniversity.org, by the EVE University wiki
  contributors; extracted and curated by expo-catalog, https://github.com/grimmy0/expo-catalog
  (grimmy0).
- Licence: CC BY-SA 4.0 (data/sites/LICENSE-DATA).
- Used in: data/sites/eveuni_sites.json (built by tools/build_eveuni_sites.py), shown on the
  PROBES tab's site cards. Changes: sites selected (Rykki's Guide sites, removed sites, beacons
  and wormhole connections left out), fields reorganised, ISK estimates removed.
- No code from expo-catalog is used (its code is MIT; Vigil's build script is its own).

### anoik.is

- Site: https://anoik.is
- Used for: Vigil's wormhole database (`data/wormholes/`): each J-space system's statics, its
  effect and the effect's strengths. Taken from anoik.is's published data (version 11, via
  github.com/Amryu/eve-spai), checked against Wanderer and zKillboard.

### Wanderer

- Source: https://github.com/wanderer-industries/wanderer
- Author: Wanderer Industries
- Licence: MIT
- Used for: Vigil's wormhole database (`data/wormholes/`): statics, and where each wormhole type
  can appear (from `priv/repo/data/wormholeSystems.json` and `wormholes.json`, 2026-11-19).

```
MIT License

Copyright (c) 2024 Wanderer Industries

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Barlow Semi Condensed (font)

- Source: https://github.com/jpt/barlow
- Author: The Barlow Project Authors
- Licence: SIL Open Font License 1.1
- Used in: every Vigil window (`src/fonts/`) and the share page (`web/share/fonts/`).

```
Copyright 2017 The Barlow Project Authors (https://github.com/jpt/barlow)

This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
http://scripts.sil.org/OFL


-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded, 
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.
```

## Discord

Discord and the Discord logo are trademarks of Discord Inc. Vigil is not affiliated with Discord.
The logo (`src/assets/brand/Discord-Logo-White.png`) is Discord's own file, unchanged, shown on the
start-up screen under its brand guidelines (https://discord.com/branding). Vigil's licence does not
cover it.

## Voice clips

The Artaius and Odette voice clips were made with ElevenLabs (https://elevenlabs.io/) and are part of
Vigil, under the same AGPL-3.0 licence as the code.
