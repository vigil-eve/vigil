#!/usr/bin/env python3
"""Builds Vigil data files from CCP's SDE (JSONL). Usage: build_sde_files.py <sde dir> <out dir>"""
import json, sys, os, collections, math
SDE, OUT = sys.argv[1], sys.argv[2]; os.makedirs(OUT, exist_ok=True)
def load(n): return [json.loads(l) for l in open(os.path.join(SDE, n + '.jsonl'), encoding='utf-8')]
en = lambda x: (x or {}).get('en') if isinstance(x, dict) else x
meta = json.loads(open(os.path.join(SDE, '_sde.jsonl')).readline())
src = dict(source='CCP Static Data Export (JSONL)', buildNumber=meta['buildNumber'], releaseDate=meta['releaseDate'])
def dump(name, obj):
    p = os.path.join(OUT, name); json.dump(obj, open(p, 'w', encoding='utf-8'), ensure_ascii=False, separators=(',', ':')); return p

regions = {r['_key']: r for r in load('mapRegions')}
cons = {c['_key']: c for c in load('mapConstellations')}
systems = load('mapSolarSystems')
gates = load('mapStargates')
gate_dest = collections.defaultdict(set)
for g in gates: gate_dest[g['solarSystemID']].add(g['destination']['solarSystemID'])

# ---- #1 known-space map (every system with stargates, plus Pochven and others reachable by gate)
ks = []
for s in systems:
    sid = s['_key']
    if sid >= 31000000: continue  # wormhole space is in vigil_wormhole_systems.json
    ks.append(dict(id=sid, name=en(s['name']), constellationID=s['constellationID'], regionID=s['regionID'],
                   security=round(s['securityStatus'], 4), securityClass=s.get('securityClass'),
                   gates=sorted(gate_dest.get(sid, [])), planets=len(s.get('planetIDs', [])),
                   hub=bool(s.get('hub')), border=bool(s.get('border')), regional=bool(s.get('regional')),
                   pos=[round(s['position'][k] / 9.4607e15, 3) for k in 'xyz']))
kreg = sorted({x['regionID'] for x in ks}); kcon = sorted({x['constellationID'] for x in ks})
dump('vigil_kspace_map.json', dict(src, note='Known space (system IDs below 31000000). pos is in light years. Wormhole systems are in vigil_wormhole_systems.json.',
     regions=[dict(id=r, name=en(regions[r]['name']), factionID=regions[r].get('factionID')) for r in kreg],
     constellations=[dict(id=c, name=en(cons[c]['name']), regionID=cons[c]['regionID']) for c in kcon],
     systems=ks))

# ---- #2 region layouts from CCP's position2D (normalised 0..1000 per region)
layouts = []
byreg = collections.defaultdict(list)
for s in systems:
    if 'position2D' in s: byreg[s['regionID']].append(s)
for r, ss in sorted(byreg.items()):
    xs = [s['position2D']['x'] for s in ss]; ys = [s['position2D']['y'] for s in ss]
    x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys); span = max(x1 - x0, y1 - y0) or 1
    ids = {s['_key'] for s in ss}
    nodes = [dict(id=s['_key'], x=round((s['position2D']['x'] - x0) / span * 1000, 1), y=round((y1 - s['position2D']['y']) / span * 1000, 1)) for s in ss]
    edges = sorted({tuple(sorted((a, b))) for a in ids for b in gate_dest.get(a, []) if b in ids})
    out_links = sorted({(a, b) for a in ids for b in gate_dest.get(a, []) if b not in ids})
    layouts.append(dict(regionID=r, name=en(regions[r]['name']), nodes=nodes, edges=[list(e) for e in edges], exits=[list(e) for e in out_links]))
dump('vigil_region_layouts.json', dict(src, note="CCP position2D, scaled so the region fits 0..1000 (y down). edges = gates inside the region; exits = gates to other regions.", regions=layouts))

# ---- #3 ship types
cats = {c['_key']: c for c in load('categories')}
groups = {g['_key']: g for g in load('groups')}
types = load('types')
dogma = {d['_key']: {a['attributeID']: a['value'] for a in d.get('dogmaAttributes', [])} for d in load('typeDogma')}
SIZE = [  # group name -> size class
 ('Capsule', 'capsule'), ('Shuttle', 'shuttle'), ('Corvette', 'rookie'),
 ('Frigate', 'frigate'), ('Interceptor', 'frigate'), ('Covert Ops', 'frigate'), ('Assault Frigate', 'frigate'), ('Stealth Bomber', 'frigate'),
 ('Electronic Attack Ship', 'frigate'), ('Logistics Frigate', 'frigate'), ('Expedition Frigate', 'frigate'), ('Prototype Exploration Ship', 'frigate'),
 ('Destroyer', 'destroyer'), ('Interdictor', 'destroyer'), ('Command Destroyer', 'destroyer'), ('Tactical Destroyer', 'destroyer'),
 ('Cruiser', 'cruiser'), ('Heavy Assault Cruiser', 'cruiser'), ('Heavy Interdiction Cruiser', 'cruiser'), ('Logistics', 'cruiser'), ('Recon Ship', 'cruiser'),
 ('Force Recon Ship', 'cruiser'), ('Combat Recon Ship', 'cruiser'), ('Strategic Cruiser', 'cruiser'), ('Flag Cruiser', 'cruiser'),
 ('Combat Battlecruiser', 'battlecruiser'), ('Attack Battlecruiser', 'battlecruiser'), ('Command Ship', 'battlecruiser'),
 ('Battleship', 'battleship'), ('Black Ops', 'battleship'), ('Marauder', 'battleship'),
 ('Mining Barge', 'barge'), ('Exhumer', 'barge'), ('Industrial', 'industrial'), ('Hauler', 'industrial'), ('Blockade Runner', 'industrial'),
 ('Deep Space Transport', 'industrial'), ('Expedition Command Ship', 'industrial'), ('Industrial Command Ship', 'capital'),
 ('Carrier', 'capital'), ('Dreadnought', 'capital'), ('Lancer Dreadnought', 'capital'), ('Force Auxiliary', 'capital'), ('Capital Industrial Ship', 'capital'),
 ('Jump Freighter', 'capital'), ('Freighter', 'capital'), ('Command Carrier', 'capital'), ('Supercarrier', 'supercapital'), ('Titan', 'supercapital')]
size_of = dict(SIZE)
ships = []
for t in types:
    g = groups.get(t.get('groupID'))
    if not g or g.get('categoryID') != 6 or not t.get('published'): continue
    gn = en(g['name']); a = dogma.get(t['_key'], {})
    mass = t.get('mass') or a.get(4); agility = a.get(70)
    align = round(-math.log(0.25) * mass * agility / 1e6, 2) if mass and agility else None
    ships.append(dict(id=t['_key'], name=en(t['name']), groupID=g['_key'], group=gn, size=size_of.get(gn, 'other'),
                      mass=mass, signatureRadius=a.get(552), alignTime=align, warpSpeedAU=a.get(600),
                      scanResolution=a.get(564), maxLockRange=a.get(76), raceID=t.get('raceID'), factionID=t.get('factionID')))
ships.sort(key=lambda s: (s['size'], s['group'], s['name']))
dump('vigil_ship_types.json', dict(src, note='Published ships (category 6). size from group. alignTime is base, unfitted, no skills (seconds). signatureRadius in m.', ships=ships))

# ---- #4 d-scan / probe dictionary: every published type that can appear on d-scan or probes, with a Vigil class
DSCAN_CATS = {6: 'ship', 18: 'drone', 87: 'fighter', 22: 'deployable', 23: 'starbase', 65: 'structure', 40: 'sovereignty', 2: 'celestial', 46: 'orbital', 11: 'npc', 25: 'asteroid'}
DSCAN_GROUP_NAMES = {'Cosmic Signature': 'signature', 'Cosmic Anomaly': 'anomaly', 'Wormhole': 'wormhole', 'Scanner Probe': 'probe',
                     'Survey Probe': 'probe', 'Interdiction Probe': 'bubble', 'Mobile Warp Disruptor': 'bubble', 'Wreck': 'wreck',
                     'Cargo Container': 'container', 'Secure Cargo Container': 'container', 'Freight Container': 'container',
                     'Force Field': 'pos shield', 'Mobile Cyno Inhibitor': 'cyno inhibitor', 'Cynosural Field': 'cyno', 'Covert Cynosural Field': 'cyno',
                     'Combat Drone': 'drone', 'Mining Drone': 'drone', 'Logistic Drone': 'drone', 'Electronic Warfare Drone': 'drone',
                     'Mobile Depot': 'depot', 'Mobile Tractor Unit': 'tractor', 'Mobile Siphon Unit': 'siphon', 'Mobile Scan Inhibitor': 'scan inhibitor',
                     'Mobile Observatory': 'observatory', 'Encounter Surveillance System': 'ess', 'Planet': 'planet', 'Moon': 'moon', 'Sun': 'sun',
                     'Stargate': 'stargate', 'Station': 'station', 'Asteroid Belt': 'belt'}
dd = []
for t in types:
    g = groups.get(t.get('groupID'))
    if not g: continue
    gn = en(g['name']); c = g.get('categoryID')
    cls = DSCAN_GROUP_NAMES.get(gn) or DSCAN_CATS.get(c)
    if not cls: continue
    if c == 11: continue  # NPCs go to the NPC file
    if c in (25, 6, 18, 87, 2) and not t.get('published') and cls not in ('wormhole', 'signature', 'anomaly', 'sun', 'planet', 'moon', 'belt', 'stargate'): continue
    dd.append(dict(id=t['_key'], name=en(t['name']), group=gn, category=en(cats[c]['name']), vigilClass=cls,
                   size=size_of.get(gn) if c == 6 else None, published=bool(t.get('published'))))
dump('vigil_dscan_dictionary.json', dict(src, note='Types that can show on directional or probe scan, by name, with a Vigil class. NPCs are in vigil_npc_names.json.', types=dd))

# ---- #6 NPC names (category 11 Entity): for d-scan, overview paste, and log masking
npcs = []
for t in types:
    g = groups.get(t.get('groupID'))
    if not g or g.get('categoryID') != 11: continue
    gn = en(g['name']); n = en(t['name']) or ''
    fam = ('sleeper' if 'Sleeper' in gn or n.startswith(('Awakened', 'Emergent', 'Sleepless', 'Vigilant')) else
           'drifter' if 'Drifter' in gn or 'Drifter' in n else 'rogue drone' if 'Drone' in gn and 'Rogue' in gn or 'Rogue Drone' in gn else
           'triglavian' if 'Triglavian' in gn or 'Trig' in gn else 'edencom' if 'EDENCOM' in gn else
           'concord' if 'CONCORD' in gn or 'Concord' in gn else 'faction navy' if 'Navy' in gn or 'Faction' in gn else
           'sentry' if 'Sentry' in gn else 'container' if 'Container' in gn or 'Collidable' in gn else
           'mission' if gn.startswith(('Mission', 'Storyline', 'Homefront', 'FW ')) else 'abyssal' if 'Abyssal' in gn else
           'pirate' if any(p in gn for p in ('Angel', 'Guristas', 'Serpentis', 'Blood', 'Sansha', 'Mordu', 'Rogue', 'Deadspace')) else 'other')
    a = dogma.get(t['_key'], {})
    npcs.append(dict(id=t['_key'], name=n, group=gn, family=fam, signatureRadius=a.get(552), bounty=a.get(481)))
dump('vigil_npc_names.json', dict(src, note='NPC entity types (category 11). family is a rough Vigil grouping from the group name; sleeper site waves are in data/rykki/rykki_sites.json.', npcs=npcs))

# ---- #8 intel dictionary: words pilots type in intel channels, mapped to meaning, built from SDE names + standard shorthand
SHORT = {'clr': 'clear', 'clear': 'clear', 'nv': 'no visual', 'no vis': 'no visual', 'red': 'hostile', 'neut': 'neutral', 'gate': 'on gate',
         'camp': 'gate camp', 'bubble': 'warp bubble', 'bubbled': 'warp bubble', 'cyno': 'cyno lit', 'hics': 'heavy interdictor', 'dic': 'interdictor',
         'dics': 'interdictor', 'hic': 'heavy interdictor', 'ceptor': 'interceptor', 'inty': 'interceptor', 'logi': 'logistics',
         'bomber': 'stealth bomber', 'cov ops': 'covert ops', 'cloaky': 'cloaked ship', 'afk': 'AFK cloaker', 'blops': 'black ops',
         'dread': 'dreadnought', 'carrier': 'carrier', 'fax': 'force auxiliary', 'super': 'supercarrier', 'titan': 'titan', 'roll': 'rolling a hole',
         'rolled': 'hole rolled', 'crit': 'hole critical', 'eol': 'hole end of life', 'frig hole': 'frigate-only hole', 'static': 'static hole',
         'k162': 'outgoing side of a hole', 'wh': 'wormhole', 'sig': 'signature', 'anom': 'anomaly', 'probes': 'combat probes out',
         'dscan': 'directional scan', 'spike': 'local count jumped', 'docked': 'docked', 'tethered': 'tethered on structure', 'pos': 'POS',
         'drifter': 'Drifter', 'sleepers': 'Sleepers', 'ess': 'ESS', 'jb': 'jump bridge', 'ansi': 'jump bridge', 'fleet': 'fleet', 'gang': 'small gang',
         'solo': 'solo pilot', 'smartbomb': 'smartbombing', 'sb': 'smartbomb', 'pod': 'capsule', 'podded': 'capsule killed', 'tackled': 'tackled',
         'point': 'warp disruptor', 'scram': 'warp scrambler', 'neuts': 'energy neutralisers'}
words = [dict(word=k, meaning=v, kind='shorthand') for k, v in sorted(SHORT.items())]
for s in ships:
    words.append(dict(word=s['name'].lower(), meaning=s['name'], kind='ship', typeID=s['id'], size=s['size'], group=s['group']))
for g in sorted({s['group'] for s in ships}):
    words.append(dict(word=g.lower(), meaning=g, kind='ship group'))
for x in ks:
    words.append(dict(word=x['name'].lower(), meaning=x['name'], kind='system', systemID=x['id']))
dump('vigil_intel_dictionary.json', dict(src, note='Lookup for intel-channel parsing: shorthand (Vigil list), ship names and groups, known-space system names (wormhole J-names come from vigil_wormhole_systems.json).', words=words))

rep = dict(src, counts=dict(kspaceSystems=len(ks), regions=len(kreg), constellations=len(kcon), gates=len(gates), regionLayouts=len(layouts),
           ships=len(ships), shipSizes=collections.Counter(s['size'] for s in ships), dscanTypes=len(dd), npcs=len(npcs),
           npcFamilies=collections.Counter(n['family'] for n in npcs), intelWords=len(words)))
json.dump(rep, open(os.path.join(OUT, 'sde_build_report.json'), 'w'), indent=1, default=dict)
print(json.dumps(rep, indent=1, default=dict))
