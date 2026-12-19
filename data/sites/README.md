# data/sites — site guide for the PROBES tab

## eveuni_sites.json

What a pilot needs to know to run a cosmic signature or anomaly: where it spawns, danger,
suggested minimum ship, acceleration-gate limit, EWAR, the NPCs wave by wave (with triggers
where known), escalation, loot notes, a short description and the source wiki page.

- **884 sites**:
  - combat anomalies and combat sites (DED and unrated);
  - data, relic, ghost and chemical lab sites;
  - gas, ore and ice sites;
  - Faction Warfare, Pochven, incursion, insurgency, homefront and COSMOS sites.
  - Mostly known space.
- **Wormhole space:** only sites that Rykki's Guide does not have, such as the Superior
  Covert Research Facilities and pirate data/relic sites. Rykki's Guide stays the source for
  every wormhole site it covers.
- **No ISK estimates.**

### Source and licence

Site descriptions, NPC tables, escalations and loot notes come from the
[EVE University wiki](https://wiki.eveuniversity.org) by the EVE University wiki contributors.
They were extracted and curated by [expo-catalog](https://github.com/grimmy0/expo-catalog)
(grimmy0), and selected and reorganised for Vigil, with ISK estimates removed.

This data is licensed under **CC BY-SA 4.0** (`LICENSE-DATA`,
https://creativecommons.org/licenses/by-sa/4.0/). It is not covered by Vigil's AGPL. Anyone
who redistributes this file, or something built from it, must keep this attribution and share
it under the same licence.

The danger rating and minimum ship are expo-catalog's own rules applied to the wiki data.

### Rebuilding

**Weekly, by itself:** the Data check workflow (`.github/workflows/data-check.yml`, Mondays 09:00
UTC, or Actions › Data check › Run workflow) runs `tools/data_check.py`. It clones expo-catalog's
latest commit, builds with `build_eveuni_sites.py` (so ISK estimates and Rykki's sites are left out as
below) and compares the sites. A new commit that changes nothing is ignored. When the sites changed,
one pull request from the branch `data-update` lists the sites added, removed and changed, with the
fields that changed and the expo-catalog commit used (also in the file's `meta.sourceCommit`).

**By hand:**

1. Clone expo-catalog and check out the commit you want to use:
   ```
   git clone https://github.com/grimmy0/expo-catalog ../expo-catalog
   ```
2. Build the file:
   ```
   python tools/build_eveuni_sites.py ../expo-catalog data/sites/eveuni_sites.json
   ```
3. Record the commit you used. The file's `meta.sourceCommit` is filled in automatically.

The sites Rykki's Guide covers are left out: the script reads their names from
`data/rykki/rykki_sites.json` (or another file given with `--skip-names`). After a refresh of that
file, rebuild this one too.

### Corrections

Errors in site data should be fixed at the source:
- edit the EVE University wiki page (each site's `source`), or
- use expo-catalog's data-correction form:
  https://github.com/grimmy0/expo-catalog/issues/new?template=data_correction.yml
