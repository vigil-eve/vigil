#!/usr/bin/env python3
"""Independent checks of the Vigil SDE files against facts known from the game. Usage: verify_sde_files.py <out dir>"""
import json, sys, os
D = sys.argv[1]; L = lambda n: json.load(open(os.path.join(D, n), encoding='utf-8'))
km, rl, sh, dd, npc, iw = (L(n) for n in ('vigil_kspace_map.json', 'vigil_region_layouts.json', 'vigil_ship_types.json',
                                         'vigil_dscan_dictionary.json', 'vigil_npc_names.json', 'vigil_intel_dictionary.json'))
fails = []
def ck(c, m): print(('PASS ' if c else 'FAIL ') + m); c or fails.append(m)
S = {s['name']: s for s in km['systems']}; byid = {s['id']: s for s in km['systems']}
ck(S['Jita']['id'] == 30000142 and S['Jita']['security'] > 0.9, 'Jita id 30000142, high-sec')
ck(S['Perimeter']['id'] in S['Jita']['gates'], 'Jita gates to Perimeter')
ck(S['Amarr']['regionID'] == 10000043, 'Amarr in Domain')
ck(S['Tama']['security'] < 0.45 and S['Tama']['security'] >= 0.05, 'Tama low-sec')
ck(S['HED-GP']['security'] < 0, 'HED-GP null-sec')
ck(all(a in byid[b]['gates'] for a in byid for b in byid[a]['gates'] if b in byid), 'every gate link is two-way')
ck(all(s['id'] < 31000000 for s in km['systems']), 'no wormhole systems in known-space file')
ck(5000 < len(km['systems']) < 6000, f"system count plausible ({len(km['systems'])})")
R = {r['name']: r for r in rl['regions']}
ck('The Forge' in R and any(n['id'] == 30000142 for n in R['The Forge']['nodes']), 'The Forge layout contains Jita')
ck(all(0 <= n['x'] <= 1000.01 and 0 <= n['y'] <= 1000.01 for r in rl['regions'] for n in r['nodes']), 'layout coordinates in 0..1000')
X = {s['name']: s for s in sh['ships']}
ck(X['Rifter']['size'] == 'frigate' and X['Rifter']['signatureRadius'] == 35, 'Rifter frigate, sig 35 m')
ck(X['Raven']['size'] == 'battleship', 'Raven battleship')
ck(X['Sabre']['size'] == 'destroyer' and X['Sabre']['group'] == 'Interdictor', 'Sabre interdictor')
ck(X['Naglfar']['size'] == 'capital' and X['Avatar']['size'] == 'supercapital', 'Naglfar capital, Avatar titan')
ck(X['Tengu']['size'] == 'cruiser' and X['Tengu']['group'] == 'Strategic Cruiser', 'Tengu strategic cruiser')
ck(all(s['size'] != 'other' or 'Yacht' in s['group'] for s in sh['ships']), 'only yachts left unsized')
ck(1.0 < X['Rifter']['alignTime'] < 5, f"Rifter base align plausible ({X['Rifter']['alignTime']} s)")
T = {t['name']: t for t in dd['types']}
ck(T.get('Core Scanner Probe I', {}).get('vigilClass') == 'probe', 'Core Scanner Probe I is a probe')
ck(T.get('Mobile Depot', {}).get('vigilClass') == 'depot', 'Mobile Depot is a depot')
ck(any(t['vigilClass'] == 'wormhole' and t['name'].startswith('Wormhole') for t in dd['types']), 'wormhole types present')
N = {n['name']: n for n in npc['npcs']}
ck(N.get('Vigilant Sentinel Arkonor', {}).get('family') == 'sleeper' or any(n['family'] == 'sleeper' and 'Sentinel' in n['name'] for n in npc['npcs']), 'sleeper NPCs present')
ck(any(n['family'] == 'drifter' for n in npc['npcs']), 'drifter NPCs present')
W = {w['word'] for w in iw['words']}
ck({'jita', 'sabre', 'interdictor', 'clr', 'nv'} <= W, 'intel dictionary has systems, ships, groups and shorthand')
print('\n' + ('VERIFY PASSED' if not fails else f'VERIFY FAILED: {len(fails)}'))
sys.exit(1 if fails else 0)
