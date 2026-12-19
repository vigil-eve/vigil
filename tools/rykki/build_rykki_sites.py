#!/usr/bin/env python3
"""Builds data/rykki/rykki_sites.json from the parts extracted from Rykki's Guide 1.5 (see
extract_rykki.js). How to refresh: data/rykki/README.md.

Usage (from the repo root):
    python tools/rykki/build_rykki_sites.py <parts folder> [out] [--extracted DATE] [--source-updated TIME]
--extracted (YYYY-MM-DD) and --source-updated (the sheet's own "Updated at", ISO time) default to
the dates of the last refresh below; tools/data_check.py sets them when the data changed.
"""
import json, os, sys
EXTRACTED, SOURCE_UPDATED = '2026-12-08', '2026-12-08T14:38:00Z'
args, opts = [], {}
it = iter(sys.argv[1:])
for a in it:
    if a in ('--extracted', '--source-updated'): opts[a] = next(it, None)
    else: args.append(a)
if not args or None in opts.values(): sys.exit(__doc__)
src = args[0]
out = args[1] if len(args) > 1 else os.path.join('data', 'rykki', 'rykki_sites.json')
extracted = opts.get('--extracted', EXTRACTED)
source_updated = opts.get('--source-updated', SOURCE_UPDATED)
P = {}
for i in range(1, 9):
    P.update(json.load(open(os.path.join(src, f'P{i}.json'), encoding='utf-8')))
CLASS = {'F': 'frigate', 'C': 'cruiser', 'B': 'battleship', 'T': 'sentry tower'}
sleepers = {n: dict(sleeperClass=v[0], sleeperClassLabel=CLASS.get(v[0], v[0]), scram=v[1], web=v[2], neut=v[3], rrep=v[4],
                    signatureRadius=v[5], speed=v[6], orbitDistance=v[7], orbitVelocity=v[8], dps=v[9], alpha=v[10], ehp=v[11])
            for n, v in P['sleepers'].items()}
def wave(w):
    label, note, eff, dps, alpha, ehp, rows = w
    return dict(wave=label, note=note or None, effects=dict(scram=eff[0], web=eff[1], neut=eff[2], rrep=eff[3]),
                dps=dps, alpha=alpha, ehp=ehp,
                sleepers=[dict(qty=r[0], sleeper=r[1], flag=r[2] if len(r) > 2 else None) for r in rows])
def site(s, cls=None, kind=None):
    d = dict(name=s[0], signatureType=s[1])
    if cls: d['wormholeClass'] = cls
    d.update(blueLoot=s[2], iskPerEhp=s[3])
    waves = [wave(w) for w in s[5]]
    if kind:
        d['defenders'] = waves[0]
        d[kind] = [dict(name=r[0], units=r[1], m3=r[2], iskPerM3=r[3], isk=r[4]) for r in (s[6] if len(s) > 6 else [])]
        d['estimatedValue'] = s[4]
    else:
        d['waves'] = waves
        d['totalEhp'] = sum(w['ehp'] for w in waves)
        d['peakDps'] = max(w['dps'] for w in waves)
    return d
combat = {k.lower(): [site(s, int(k[1])) for s in P[k]] for k in ('C1', 'C2', 'C3', 'C4', 'C5', 'C6')}
doc = dict(
    meta=dict(
        file='rykki_sites.json', format=1,
        source="Grobu's Maintained Nolak's Updated Karr's Modified Rykki's Guide 1.5 (published Google Sheet)",
        sourceUrl='https://docs.google.com/spreadsheets/d/e/2PACX-1vSaCHnBRDw8Ki6nuamMzQv3InN978Zh7F6RcwlYdJHnlQkDrrdz5zrG3Of_8eoyxeqJimMHt9-7GjLn/pubhtml',
        sourceUpdatedAt=source_updated + ' (sheet\'s own "Updated at"; prices and loot values move with the market)',
        extracted=extracted,
        credits='Rykki Atruin (original guide), Karr (modified), Nolak (updated), Grobu (maintains). Sleeper and site data from the guide.',
        licence="Used under the guide's terms, with attribution. Credits: Rykki Atruin (original guide), Karr (modified), Nolak (updated), Grobu (maintains).",
        fields=dict(
            sleeperClass='F frigate, C cruiser, B battleship, T sentry tower (as in the guide)',
            effects='scram/web: number of points or webs; neut: energy neutralised as shown in the guide (negative); rrep: remote repair as shown in the guide. Wave effects are the wave totals.',
            flag='Trigger = killing it spawns the next wave; 1st Death Trigger = the first one destroyed triggers; Opt / Opt? = optional spawn; DTA = ship that triggers the Decloaked Transmission Array (C5/C6, starts the Drifter escalation); Trigger on Attack = triggers when attacked',
            note='Wave-level notes from the guide, e.g. "Trigger on Hack" (wave spawns when the can is hacked), "Random Trigger"',
            blueLoot='ISK value of Sleeper loot for the whole site, from the guide', iskPerEhp='ISK of blue loot per point of EHP',
            ehp='effective HP; wave totals are the guide\'s own (rounded per-sleeper values may differ by a few points)',
            estimatedValue='gas or ore value of the whole site at the sheet\'s market prices'),
        notes=['Waves are kept in the guide\'s order (The Ruins of Enclave Cohort 27 lists Wave 1, Wave 3, Wave 2).',
               'Wave totals sometimes leave out optional spawns (e.g. C5 Forgotten Core Information Pen wave 1 excludes the Opt Sleepless Sentinel) and sometimes include them (C2 Unsecured Perimeter Comms Relay wave 1). Kept as the guide shows.',
               'Ore sites list only ores with units > 0. Shattered Debris Field and Shattered Ice Field have no ore value in the guide.',
               'The guide does not say which wormhole classes each gas or ore site appears in.']),
    sleepers=sleepers,
    combatSites=combat,
    gasSites=[site(s, kind='gas') for s in P['Gas']],
    oreSites=[site(s, kind='ore') for s in P['Ore']],
    drifter=P['Drifter'], avenger=P['Avenger'])
with open(out, 'w', encoding='utf-8', newline='\n') as f: json.dump(doc, f, ensure_ascii=False, indent=1)
print('written', out, os.path.getsize(out))
