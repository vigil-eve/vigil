#!/usr/bin/env python3
"""Checks data/rykki/rykki_sites.json. Exit 1 on failure.
Usage (from the repo root): python tools/rykki/verify_rykki_sites.py [file]"""
import json, os, sys
f = sys.argv[1] if len(sys.argv) > 1 else os.path.join('data', 'rykki', 'rykki_sites.json')
D = json.load(open(f, encoding='utf-8')); S = D['sleepers']
fails, ok = [], []
def check(c, m): (ok if c else fails).append(m)
# 1 counts
check(all(len(D['combatSites'][f'c{i}']) == 8 for i in range(1, 7)), '8 combat sites in each of C1-C6 (48)')
check(len(D['gasSites']) == 9 and len(D['oreSites']) == 12, '9 gas sites, 12 ore sites')
check(len(S) == 33, '33 sleeper types')
types = {}
for c, l in D['combatSites'].items():
    for s in l: types[s['signatureType']] = types.get(s['signatureType'], 0) + 1
check(types == {'Relic Signature': 12, 'Anomaly': 24, 'Data Signature': 12}, f'site types {types}')
# 2 every sleeper referenced exists
refs = [r['sleeper'] for l in D['combatSites'].values() for s in l for w in s['waves'] for r in w['sleepers']]
refs += [r['sleeper'] for k in ('gasSites', 'oreSites') for s in D[k] for r in s['defenders']['sleepers']]
check(all(r in S for r in refs), f'all {len(refs)} sleeper references resolve')
check(set(refs) == set(S), 'every sleeper type is used')
# 3 wave totals = sum of sleepers within rounding (known exception: optional spawns left out)
exc = []
def wavecheck(w, where):
    q = sum(r['qty'] for r in w['sleepers'])
    for key in ('dps', 'alpha', 'ehp'):
        tot = sum(r['qty'] * S[r['sleeper']][key] for r in w['sleepers'])
        tot_no_opt = sum(r['qty'] * S[r['sleeper']][key] for r in w['sleepers'] if not (r['flag'] or '').startswith('Opt'))
        if abs(tot - w[key]) <= q * 0.5 + 0.5: continue
        if abs(tot_no_opt - w[key]) <= q * 0.5 + 0.5: exc.append(where); continue
        fails.append(f'{where} {key} {tot} vs {w[key]}')
    for e in ('scram', 'web', 'neut', 'rrep'):
        tot = sum(r['qty'] * S[r['sleeper']][e] for r in w['sleepers'])
        tot2 = sum(r['qty'] * S[r['sleeper']][e] for r in w['sleepers'] if not (r['flag'] or '').startswith('Opt'))
        if w['effects'][e] not in (tot, tot2): fails.append(f'{where} effect {e} {tot}/{tot2} vs {w["effects"][e]}')
for c, l in D['combatSites'].items():
    for s in l:
        for w in s['waves']: wavecheck(w, f"{c} {s['name']} {w['wave']}")
for k in ('gasSites', 'oreSites'):
    for s in D[k]: wavecheck(s['defenders'], f"{k} {s['name']}")
ok.append(f'wave DPS, alpha, EHP and effect totals match their sleepers (rounding); totals that leave out optional spawns: {sorted(set(exc))}')
# 4 gas/ore values: units*... isk = m3 * iskPerM3 (rounded price), site value = sum isk
for k, kind in (('gasSites', 'gas'), ('oreSites', 'ore')):
    for s in D[k]:
        tot = sum(r['isk'] for r in s[kind])
        if abs(tot - s['estimatedValue']) > 2: fails.append(f"{s['name']} value {tot} vs {s['estimatedValue']}")
        for r in s[kind]:
            if abs(r['m3'] * r['iskPerM3'] - r['isk']) > r['m3'] * 0.5 + 1: fails.append(f"{s['name']} {r['name']} isk {r['m3']}*{r['iskPerM3']} vs {r['isk']}")
ok.append('gas/ore: each line m3 x ISK/m3 = ISK (price rounding), site value = sum of lines')
# 5 iskPerEhp consistent with blue loot / total EHP
for c, l in D['combatSites'].items():
    for s in l:
        r = s['blueLoot'] / s['totalEhp']
        if abs(r - s['iskPerEhp']) > 1.5: fails.append(f"{s['name']} ISK/EHP {r:.1f} vs {s['iskPerEhp']}")
ok.append('combat ISK/EHP = blue loot / total EHP')
# 6 drifter/avenger EHP layers add up
for k in ('drifter', 'avenger'):
    for sh in D[k]['ships']:
        mn = sum(l['ehpMin'] for l in sh['layers'].values()); mx = sum(l['ehpMax'] for l in sh['layers'].values())
        check(mn == sh['ehpMin'] and mx == sh['ehpMax'], f"{sh['name']} layer EHP sums")
        for n, l in sh['layers'].items():
            rmin = min(l['resist'].values()); rmax = max(l['resist'].values())
            if abs(l['hp'] / (1 - rmin / 100) - l['ehpMin']) > 2 or abs(l['hp'] / (1 - rmax / 100) - l['ehpMax']) > 2:
                fails.append(f"{sh['name']} {n} EHP from resists")
ok.append('Drifter/Avenger EHP = HP / (1 - resist) per layer')
print('PASSED' if not fails else 'FAILED')
for m in ok: print('  ok  ', m)
for m in fails: print('  FAIL', m)
sys.exit(1 if fails else 0)
