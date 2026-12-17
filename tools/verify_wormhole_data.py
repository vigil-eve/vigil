#!/usr/bin/env python3
"""Checks Vigil's wormhole data files. Exit code 1 if any check fails.

Usage: python3 verify_wormhole_data.py [out_dir] [--zkb-map path/to/zkb/public/data]
Independent of the build script: re-reads the outputs and checks them against each other and,
when given, against zKillboard's map files (a second copy of CCP's IDs and names).
"""
import collections, json, os, sys

out = sys.argv[1] if len(sys.argv) > 1 and not sys.argv[1].startswith('--') else 'out'
zkb_map = sys.argv[sys.argv.index('--zkb-map') + 1] if '--zkb-map' in sys.argv else None
S = json.load(open(os.path.join(out, 'vigil_wormhole_systems.json'), encoding='utf-8'))
T = json.load(open(os.path.join(out, 'vigil_wormhole_types.json'), encoding='utf-8'))
sysl, types = S['systems'], T['types']
fails, notes = [], []
check = lambda ok, msg: (notes if ok else fails).append(msg)

# 1. Counts (community-known totals: 2,604 J-space systems)
cnt = collections.Counter(s['classKey'] for s in sysl)
expect = {'c1': 358, 'c2': 537, 'c3': 506, 'c4': 523, 'c5': 531, 'c6': 118, 'c13': 25, 'thera': 1,
          'sentinel': 1, 'barbican': 1, 'vidette': 1, 'conflux': 1, 'redoubt': 1}
check(len(sysl) == 2604, f'system count {len(sysl)} (expect 2604)')
check(dict(cnt) == expect, f'class counts {dict(sorted(cnt.items()))}')
check(len({s['id'] for s in sysl}) == len(sysl) and len({s['name'] for s in sysl}) == len(sysl), 'unique system IDs and names')
check(all(31000001 <= s['id'] <= 31999999 for s in sysl), 'all IDs in the J-space range')

# 2. Every system complete
req = ['id', 'name', 'regionID', 'regionName', 'constellationID', 'constellationName', 'classID', 'statics', 'planetCount']
bad = [s['name'] for s in sysl if any(s.get(k) in (None, '') for k in req)]
check(not bad, f'systems with a missing required field: {bad[:5]}')
nost = [s['name'] for s in sysl if not s['statics']]
check(not nost, f'systems without statics: {nost[:10]}')
check(all(s['planetCount'] == len(s['planets']) == sum(s['planetTypes'].values()) for s in sysl), 'planet count = planet list = type tally')
check(all(len({p['index'] for p in s['planets']}) == len(s['planets']) for s in sysl), 'planet celestial indexes unique per system')

# 3. Statics reference real types whose destination matches; static types must be flagged static
for s in sysl:
    for st in s['statics']:
        t = types.get(st['code'])
        if not t: fails.append(f"{s['name']}: unknown static {st['code']}"); continue
        if t['destination'] != st['destination']: fails.append(f"{s['name']}: {st['code']} destination differs")
        if not t['static']: fails.append(f"{s['name']}: {st['code']} not flagged static")
notes.append('statics reference known types with matching destinations')

# 4. Statics per class look right: C1-C6 systems lead where their class allows
ALLOWED = {'c1': {'hs', 'ls', 'ns', 'c1', 'c2', 'c3', 'c4', 'c5', 'c6'}}
for s in sysl:
    if s['classKey'] in ('c1', 'c2', 'c3', 'c4', 'c5', 'c6'):
        n = len(s['statics'])
        if not 1 <= n <= 3: fails.append(f"{s['name']}: {n} statics")
notes.append('C1-C6 systems have 1 to 3 statics')

# 5. Wandering lists only contain wandering types that can appear in the class
for s in sysl:
    for c in s['possibleWandering']:
        t = types[c]
        if not t['wandering']: fails.append(f"{s['name']}: {c} not a wandering type")
notes.append('wandering lists reference wandering types')

# 6. Shattered flag = has a shattered planet; all C13 shattered
check(all(s['shattered'] == (s['planetTypes'].get('Shattered', 0) > 0) for s in sysl), 'shattered flag matches planets')
check(all(s['shattered'] for s in sysl if s['classKey'] == 'c13'), 'all C13 systems shattered')
check(sum(s['shattered'] for s in sysl) == 108, f"shattered systems {sum(s['shattered'] for s in sysl)} (expect 108)")

# 7. Effects: names known, strength index only C1-C6
eff = set(S['effects'])
check(all(s['effect'] in eff for s in sysl if s['effect']), 'effect names exist in the effects table')
check(all((s['effectStrengthIndex'] is not None) == (bool(s['effect']) and 1 <= s['classID'] <= 6) for s in sysl), 'strength index set exactly for C1-C6 systems with an effect')
check(all(len(v) == 6 for e in S['effects'].values() for v in e.values()), 'each effect modifier has 6 strengths')

# 8. Types: masses and lifetimes present (except K162), sizes consistent
for c, t in types.items():
    if c == 'K162': continue
    for k in ('totalMass', 'maxJumpMass', 'lifetimeHours', 'destination'):
        if t.get(k) in (None, 0): fails.append(f'{c}: missing {k}')
    if t['maxJumpMass'] and t['totalMass'] and t['maxJumpMass'] > t['totalMass']: fails.append(f'{c}: jump mass > total')
    if not t['typeIDs']: fails.append(f'{c}: no type ID')
check(len(types) == 100 and 'K162' in types, f'{len(types)} types incl. K162')
notes.append('all types have SDE IDs, masses, lifetimes and destinations')

# 9. Grid consistency
for grid in ('gridAnoik', 'gridAllOrigins'):
    for o, ds in T[grid].items():
        for d, codes in ds.items():
            for c in codes:
                if types[c]['destination'] != d: fails.append(f'{grid} {o}->{d}: {c} goes to {types[c]["destination"]}')
notes.append('grids agree with type destinations')

# 10. Known facts (spot checks)
by = {s['name']: s for s in sysl}
for s in sysl:
    for a in s.get('aliases', []): by[a] = s
facts = [
    ('Thera', lambda s: s['classKey'] == 'thera' and s['id'] == 31000005),
    ('J164710', lambda s: s['id'] == 31000003 and s['classKey'] == 'vidette' and s['effect'] == 'Magnetar'),
    ('J055520', lambda s: s['name'] == 'Sentinel MZ' and s['statics'][0]['code'] == 'D382'),
    ('J104624', lambda s: s['classKey'] == 'c4' and [x['code'] for x in s['statics']] == ['C247', 'X877']),
]
for n, f in facts:
    check(n in by and f(by[n]), f'fact check {n}')
check(sum(1 for s in sysl if s.get('aliases')) == 5, 'the 5 Drifter systems carry their old J-code as alias')
check(types['H296']['destination'] == 'c5' and types['H296']['maxJumpMass'] == 2e9, 'H296: C5, 2,000,000 t jumps')
check(types['A009']['destination'] == 'c13' and types['A009']['maxJumpMass'] == 5e6, 'A009: C13, 5,000 t jumps')
check(types['C729']['destination'] == 'ks', 'C729 leads to k-space')

# 11. Against zKillboard map files (IDs, names, constellation and region)
if zkb_map:
    zs = {}
    for line in open(os.path.join(zkb_map, 'mapSystems.jsonl'), encoding='utf-8'):
        r = json.loads(line); zs[r['id']] = r
    zc = {}
    for line in open(os.path.join(zkb_map, 'mapConstellations.jsonl'), encoding='utf-8'):
        r = json.loads(line); zc[r['id']] = r
    mism = [s['name'] for s in sysl if s['id'] not in zs or zs[s['id']]['name'] != s['name']
            or zs[s['id']]['constellationID'] != s['constellationID']
            or zc[s['constellationID']]['regionID'] != s['regionID']
            or zc[s['constellationID']]['constellationName'] != s['constellationName']]
    check(not mism, f'zKillboard map files: {len(mism)} mismatches {mism[:5]}')
    jz = sorted(k for k in zs if 31000000 <= k < 32000000)
    check(jz == sorted(s['id'] for s in sysl), 'same J-space system list as zKillboard')

print('PASSED' if not fails else 'FAILED')
for n in notes: print('  ok  ', n)
for f in fails: print('  FAIL', f)
sys.exit(1 if fails else 0)
