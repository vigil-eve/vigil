# data/rykki — wormhole site details from Rykki's Guide

## rykki_sites.json

The first source for the J-space site cards in the PROBES tab:

- **33 Sleeper types:** class, scram, web, neut, remote repair, signature, speed, orbit, DPS, alpha, EHP.
- **48 combat sites**, C1 to C6, 8 per class: 4 anomalies, 2 relic and 2 data sites. Each wave with
  its Sleepers, triggers, notes, effects, DPS, alpha and EHP, and the site's blue loot.
- **9 gas and 12 ore sites:** defenders, contents and value.
- **Drifter battleships and the Upgraded Avenger:** stats, resists, EHP, spawn rules (not shown yet).

The site guide in `data/sites` fills the gaps: known space, and the wormhole sites this guide
doesn't have.

### Source and credits

Rykki's Guide 1.5, a published Google Sheet:
https://docs.google.com/spreadsheets/d/e/2PACX-1vSaCHnBRDw8Ki6nuamMzQv3InN978Zh7F6RcwlYdJHnlQkDrrdz5zrG3Of_8eoyxeqJimMHt9-7GjLn/pubhtml

By **Rykki Atruin** (original guide), modified by **Karr**, updated by **Nolak**, maintained by
**Grobu**. Used under the guide's terms, with attribution.

### ISK figures

Blue loot, gas and ore values are the guide's own figures at the date in the file
(`meta.sourceUpdatedAt`). They move with the market.

### Refreshing

Never edit the JSON by hand. When the guide changes:

1. Open the sheet's page above in a browser and run `tools/rykki/extract_rykki.js` in the console.
2. Save `window.PARTS.P1` to `P8` as `P1.json` to `P8.json` in a folder **outside the repo**, and
   check them against the SHA-256 prefixes the script prints.
3. Set the dates (`sourceUpdatedAt`, `extracted`) in `tools/rykki/build_rykki_sites.py`.
4. Build, then check. The check must print PASSED:
   ```
   python tools/rykki/build_rykki_sites.py <that folder>
   python tools/rykki/verify_rykki_sites.py
   ```
5. Rebuild the site guide (`data/sites/README.md`), so it leaves out any site this guide added.
