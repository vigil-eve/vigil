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

Never edit the JSON by hand.

**Weekly, by itself:** the Data check workflow (`.github/workflows/data-check.yml`, Mondays 09:00
UTC, or Actions › Data check › Run workflow) runs `tools/data_check.py`. It fetches the sheet with
`tools/rykki/fetch_rykki_parts.mjs` (which runs `extract_rykki.js` unchanged, in Node), builds with
`build_rykki_sites.py` and compares. Only the data counts, not the dates. When it changed, the file is
rebuilt with today's date and the sheet's own "Updated at", `verify_rykki_sites.py` must pass, the
site guide is rebuilt too, and one pull request from the branch `data-update` shows the sites added,
removed and changed. The sheet refreshes its gas and ore prices by itself, so **ISK figures alone
don't count** (owner, 2026-12-19): a price-only change opens no pull request. With a real change, the
new prices come along and the pull request counts them in one line.

**By hand** (the same steps; or `python tools/data_check.py --summary <file>` on a PC with Node 18+):

1. Open the sheet's page above in a browser and run `tools/rykki/extract_rykki.js` in the console.
2. Save `window.PARTS.P1` to `P8` as `P1.json` to `P8.json` in a folder **outside the repo**, and
   check them against the SHA-256 prefixes the script prints.
3. Pass the dates: `--extracted YYYY-MM-DD` and `--source-updated` with the sheet's "Updated at" (ISO
   time). Without them the build keeps the last refresh's dates (`tools/rykki/build_rykki_sites.py`).
4. Build, then check. The check must print PASSED:
   ```
   python tools/rykki/build_rykki_sites.py <that folder> --extracted <date> --source-updated <time>
   python tools/rykki/verify_rykki_sites.py
   ```
5. Rebuild the site guide (`data/sites/README.md`), so it leaves out any site this guide added.
