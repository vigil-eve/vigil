#!/usr/bin/env python3
"""Builds Vigil's wormhole data files from public sources.

Outputs (in --out, default ./out):
  vigil_wormhole_systems.json   every J-space system: IDs, names, class, effect, statics,
                                shattered flag, possible wandering holes, planets, moons, sun
  vigil_wormhole_types.json     every wormhole type: destination, where it appears (static or
                                wandering), mass and lifetime, plus the origin/destination grids

Sources (fetch them into --src first; see SOURCES below):
  SDE      CCP Static Data Export (YAML): mapSolarSystems, mapConstellations, mapRegions,
           mapPlanets, mapMoons-free (moon counts come from anoik), types, typeDogma, groups.
           Authority for IDs, names, classes, planets, type IDs, masses, lifetimes, destinations.
  ANOIK    anoik.is static.json (here via the whdata.json.gz conversion in Amryu/eve-spai, which
           keeps anoik's fields): statics, effects, effect modifier tables, sun, moons,
           anoik's own origin grid.
  WANDERER wanderer-industries/wanderer priv/repo/data: wormholeSystems.json (statics),
           wormholes.json (where each type can appear, static/wandering flags).
  ZKB      zKillboard setup/wh_effects.csv (statics, effects, class) and public/data map files.

Rules:
  - Statics: majority of ANOIK, WANDERER and ZKB (Drifter systems excepted, where ZKB lists
    their wandering set; ANOIK and WANDERER agree there).
  - Masses, lifetimes, destination class, type IDs: SDE dogma (attributes 1381-1385).
  - Where a type can appear: WANDERER (independently identical to whtype.info on 2026-12-08).
  - Shattered: the system has at least one shattered planet (SDE), same as anoik.is.
  - Possible wandering holes of a system: every type flagged 'wandering' that can appear in the
    system's class (shattered variants and the Drifter group included).
"""
import argparse, collections, csv, datetime, gzip, json, os
import yaml

L = yaml.CSafeLoader
CLASS_KEYS = {1: 'c1', 2: 'c2', 3: 'c3', 4: 'c4', 5: 'c5', 6: 'c6', 7: 'hs', 8: 'ls', 9: 'ns',
              12: 'thera', 13: 'c13', 14: 'sentinel', 15: 'barbican', 16: 'vidette',
              17: 'conflux', 18: 'redoubt', 25: 'pochven', -1: 'ks'}
CLASS_LABELS = {'c1': 'Class 1', 'c2': 'Class 2', 'c3': 'Class 3', 'c4': 'Class 4', 'c5': 'Class 5',
                'c6': 'Class 6', 'hs': 'High-sec', 'ls': 'Low-sec', 'ns': 'Null-sec',
                'thera': 'Thera', 'c13': 'Class 13 (shattered, frigates only)',
                'sentinel': 'Drifter: Sentinel MZ', 'barbican': 'Drifter: Liberated Barbican',
                'vidette': 'Drifter: Sanctified Vidette', 'conflux': 'Drifter: Conflux Eyrie',
                'redoubt': 'Drifter: Azdaja Redoubt', 'pochven': 'Pochven',
                'ks': 'Known space (any security)', 'drifter': 'Any Drifter system',
                'jove': 'Jove Observatory systems (k-space)', 'turnur': 'Turnur (low-sec)',
                'tabbetzur': 'Tabbetzur (low-sec)'}
DRIFTER = {'sentinel', 'barbican', 'vidette', 'conflux', 'redoubt'}


def size_label(jump):
    if jump <= 5e6: return 'small'        # frigates and destroyers
    if jump <= 62e6: return 'medium'      # up to battlecruisers
    if jump <= 410e6: return 'large'      # up to battleships
    if jump <= 1e9: return 'very large'   # freighters, Orca
    return 'capital'


def load(src):
    y = lambda n: yaml.load(open(os.path.join(src, 'sde', n + '.yaml'), encoding='utf-8'), Loader=L)
    sde = dict(ss=y('mapSolarSystems'), cons=y('mapConstellations'), reg=y('mapRegions'),
               sde_meta=y('_sde'))
    types = y('types')
    sde['types'] = {k: v for k, v in types.items() if v.get('groupID') in (7, 988)}
    del types
    dogma = y('typeDogma')
    sde['dogma'] = {k: dogma[k] for k in sde['types'] if k in dogma}
    del dogma
    planets = y('mapPlanets')
    sde['planets'] = {k: v for k, v in planets.items() if 31000000 <= v['solarSystemID'] < 32000000}
    del planets
    anoik = json.loads(gzip.open(os.path.join(src, 'anoik', 'whdata.json.gz')).read())
    wand_sys = json.load(open(os.path.join(src, 'wanderer', 'wormholeSystems.json')))
    wand_types = json.load(open(os.path.join(src, 'wanderer', 'wormholes.json')))
    zkb = {int(r['SolarSystemID']): r for r in csv.DictReader(open(os.path.join(src, 'zkb', 'wh_effects.csv')))}
    return sde, anoik, wand_sys, wand_types, zkb


def build(src, out):
    sde, anoik, wand_sys, wand_types, zkb = load(src)
    ss, cons, reg = sde['ss'], sde['cons'], sde['reg']
    en = lambda d: (d.get('name') or {}).get('en')
    report = collections.OrderedDict()

    # ---------- wormhole types ----------
    by_name = collections.defaultdict(list)
    for tid, t in sde['types'].items():
        if t['groupID'] == 988:
            by_name[en(t).replace('Wormhole ', '')].append(tid)
    at = {t['code']: t for t in anoik['types']}
    wt = {t['name']: t for t in wand_types}
    codes = sorted(set(at) | set(wt))
    assert set(at) == set(wt), 'anoik and Wanderer type lists differ'
    report['sde_only_codes_ignored'] = sorted(c for c in by_name if c not in codes)  # QA test holes

    def norm_src(lst):
        m = {'c4-shattered': 'c4 shattered', 'c5-shattered': 'c5 shattered', 'c6-shattered': 'c6 shattered'}
        return sorted({m.get(x, x) for x in lst})

    types = {}
    for c in codes:
        ids = sorted(by_name.get(c, []))
        attrs = {}
        for i in ids:
            a = {d['attributeID']: d['value'] for d in sde['dogma'].get(i, {}).get('dogmaAttributes', [])}
            if a: attrs = a; break
        w = wt[c]
        dest_id = attrs.get(1381)
        dest = CLASS_KEYS.get(int(dest_id)) if dest_id is not None else None
        if c == 'J377': dest = 'turnur'      # SDE says low-sec (8); the hole goes to Turnur only
        if c == 'J492': dest = 'tabbetzur'   # SDE says low-sec (8); the hole goes to Tabbetzur only
        if dest_id is not None and at[c]['dest'] not in (dest, 'ks'):
            report.setdefault('dest_mismatch_sde_vs_anoik', []).append([c, dest, at[c]['dest']])
        respawn = w.get('respawn') or []
        rec = collections.OrderedDict(
            code=c, typeIDs=ids,
            destination=dest if c != 'K162' else None,
            destinationLabel=CLASS_LABELS.get(dest) if c != 'K162' else 'Exit of a hole opened from the other side; destination unknown until scanned or jumped',
            canAppearIn=norm_src(w.get('src') or []),
            anoikOriginClasses=sorted(at[c]['src']),
            static='static' in respawn,
            wandering='wandering' in respawn,
            wandererReverseFlag='reverse' in respawn,
            totalMass=attrs.get(1383), maxJumpMass=attrs.get(1385),
            massRegeneration=attrs.get(1384, 0) if attrs else None,
            lifetimeHours=(attrs[1382] / 60) if 1382 in attrs else None,
        )
        rec['size'] = size_label(rec['maxJumpMass']) if rec['maxJumpMass'] else None
        if c == 'K162':
            rec.update(canAppearIn=[], anoikOriginClasses=[], static=False, wandering=False,
                       note='Appears wherever a hole was opened from the far side. Its mass and lifetime are those of the hole that opened it.')
        types[c] = rec

    # ---------- systems ----------
    pl_by_sys = collections.defaultdict(list)
    for pid, p in sde['planets'].items():
        pl_by_sys[p['solarSystemID']].append((p.get('celestialIndex') or 0, pid, en(sde['types'][p['typeID']]).replace('Planet (', '').rstrip(')')))
    asys = {r[0]: r for r in anoik['systems']}  # [id, class, effect, statics, sun, planets, moons]
    wsys = {r['solarSystemID']: r for r in wand_sys}
    jids = sorted(k for k in ss if 31000000 <= k < 32000000)
    assert set(jids) == set(asys) == set(wsys), 'system lists differ'

    def klass(k):
        s = ss[k]; c = cons[s['constellationID']]; r = reg[c['regionID']]
        return s.get('wormholeClassID') or c.get('wormholeClassID') or r.get('wormholeClassID')

    systems, static_votes = [], []
    for k in jids:
        s = ss[k]; c = cons[s['constellationID']]; r = reg[c['regionID']]
        cid = klass(k); ckey = CLASS_KEYS[cid]
        if ckey != asys[k][1]:
            report.setdefault('class_mismatch_sde_vs_anoik', []).append([k, ckey, asys[k][1]])
        a_st = sorted(asys[k][3]); w_st = sorted(wsys[k].get('statics') or [])
        z_st = sorted(x.strip() for x in zkb[k]['statics'].split(',') if x.strip())
        if ckey in DRIFTER:
            st = a_st if a_st == w_st else None
            rule = 'anoik+wanderer (zKillboard lists the Drifter wandering set)'
        else:
            votes = collections.Counter(tuple(x) for x in (a_st, w_st, z_st))
            best, n = votes.most_common(1)[0]
            st = list(best) if n >= 2 else None
            rule = 'unanimous' if n == 3 else 'majority 2 of 3'
        if st is None:
            raise SystemExit(f'no statics consensus for {k}: {a_st} {w_st} {z_st}')
        if rule == 'majority 2 of 3':
            static_votes.append(dict(system=en(s), id=k, chosen=st, anoik=a_st, wanderer=w_st, zkillboard=z_st))
        effect = asys[k][2]
        if (effect or '') != (wsys[k].get('effectName') or '') or (effect or '') != (zkb[k]['wormholeEffect'] or ''):
            report.setdefault('effect_disagreements', []).append(k)
        planets = sorted(pl_by_sys[k])
        ptypes = collections.Counter(p[2] for p in planets)
        if sorted(ptypes.elements()) != sorted(asys[k][5]):
            report.setdefault('planet_mismatch_sde_vs_anoik', []).append(k)
        shattered = ptypes.get('Shattered', 0) > 0
        keys = {ckey} | ({'drifter'} if ckey in DRIFTER else set()) | ({f'{ckey} shattered'} if shattered else set())
        wander = sorted(t for t, v in types.items() if v['wandering'] and keys & set(v['canAppearIn']))
        alias = zkb[k]['solarSystemName']
        systems.append(collections.OrderedDict(
            id=k, name=en(s), aliases=[alias] if alias and alias != en(s) else [],
            regionID=c['regionID'], regionName=en(r),
            constellationID=s['constellationID'], constellationName=en(c),
            classID=cid, classKey=ckey, classLabel=CLASS_LABELS[ckey],
            effect=effect,
            effectStrengthIndex=(cid - 1) if effect and 1 <= cid <= 6 else None,
            statics=[dict(code=x, destination=types[x]['destination'] if x in types else None) for x in st],
            staticsRule=rule,
            shattered=shattered,
            possibleWandering=wander,
            sun=asys[k][4],
            planetCount=len(planets),
            planetTypes=dict(sorted(ptypes.items())),
            planets=[dict(id=p[1], index=p[0], type=p[2]) for p in planets],
            moonCount=asys[k][6],
            securityStatus=s.get('securityStatus'),
        ))

    # static check: every static must be a known type. Wanderer flags the C13 frigate holes
    # (Q003, C008, Z006, L005, M001, E004, G008) 'wandering' only, although all three sources list
    # them as C13 statics; 'static' below is therefore set from the systems as well.
    for sy in systems:
        for st in sy['statics']:
            t = types.get(st['code'])
            if not t:
                report.setdefault('static_unknown_type', []).append([sy['name'], st['code']])
            elif not t['static']:
                report.setdefault('static_from_systems_only', set()).add((sy['classKey'], st['code']))
    if 'static_from_systems_only' in report:
        report['static_from_systems_only'] = sorted(report['static_from_systems_only'])

    # ---------- grids ----------
    def grid(origin_field, include_static=True):
        g = collections.defaultdict(lambda: collections.defaultdict(list))
        for c, t in types.items():
            if c == 'K162': continue
            for o in t[origin_field]:
                g[o][t['destination']].append(c)
        return {o: {d: sorted(v) for d, v in sorted(ds.items())} for o, ds in sorted(g.items())}

    static_in = collections.defaultdict(set)
    for sy in systems:
        for st in sy['statics']:
            static_in[st['code']].add(sy['classKey'] + (' shattered' if sy['shattered'] else ''))
    for c, t in types.items():
        t['staticInClasses'] = sorted(static_in.get(c, []))
        t['staticSystemCount'] = sum(1 for sy in systems for st in sy['statics'] if st['code'] == c)
        t['static'] = t['static'] or t['staticSystemCount'] > 0

    now = datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')
    sources = collections.OrderedDict(
        sde=dict(what='CCP Static Data Export (Tranquility)', build=sde['sde_meta']['sde']['buildNumber'],
                 released=str(sde['sde_meta']['sde']['releaseDate']), mirror='github.com/EVE-China/sde (Git LFS)',
                 official='https://developers.eveonline.com/static-data'),
        anoik=dict(what='anoik.is static.json, data version ' + str(anoik.get('anoik_version')),
                   via='github.com/Amryu/eve-spai crates/spai-core/assets/whdata.json.gz (commit 2026-11-24)',
                   official='https://anoik.is/static/static.json'),
        wanderer=dict(what='Wanderer mapper data', via='github.com/wanderer-industries/wanderer priv/repo/data (main, 2026-11-19)'),
        zkillboard=dict(what='zKillboard wh_effects.csv', via='github.com/zKillboard/zKillboard setup/ (2026-11-10)'),
    )
    meta_common = dict(built=now, sources=sources, credit='Wormhole statics, effects and modifier tables: anoik.is (Anoikis). EVE data: CCP Games.')

    sys_out = collections.OrderedDict(
        meta=dict(meta_common, file='vigil_wormhole_systems.json', format=1, count=len(systems),
                  fields={
                      'effectStrengthIndex': 'index into each modifier list in effects (0 = class 1 ... 5 = class 6); null outside C1-C6',
                      'statics': 'static holes (always present). destination uses classKey values',
                      'staticsRule': 'unanimous = anoik, Wanderer and zKillboard agree; majority 2 of 3 = see meta.staticsResolved',
                      'possibleWandering': 'wormhole types that can spawn in this system as wandering holes (see vigil_wormhole_types.json)',
                      'shattered': 'true when the system has at least one shattered planet (anoik.is definition)',
                      'planets': 'every planet: SDE planet ID, celestial index (Roman numeral position) and type'},
                  staticsResolved=static_votes),
        classes=CLASS_LABELS,
        effects=anoik['effects'],
        systems=systems)
    typ_out = collections.OrderedDict(
        meta=dict(meta_common, file='vigil_wormhole_types.json', format=1, count=len(types),
                  fields={
                      'destination': 'class key of the far side (see classes)',
                      'canAppearIn': 'classes where this type can spawn (static or wandering). "c4 shattered" = shattered C4 systems only; drifter = Drifter systems; jove = Jove Observatory k-space systems',
                      'anoikOriginClasses': "anoik.is's main origin classes (what its /wormholes grid shows)",
                      'staticInClasses': 'classes where at least one system has this type as a static (computed from the systems file)',
                      'wandererReverseFlag': "Wanderer's 'reverse' flag for this type (kept as published)",
                      'size': 'largest ship class by maxJumpMass: small (frigates/destroyers), medium (to battlecruisers), large (to battleships), very large (freighters, Orca), capital',
                      'masses': 'kilograms; lifetimeHours from SDE maxStableTime'},
                  rules=['Masses, lifetimes, destinations and type IDs from the SDE.',
                         'Where a type can appear from Wanderer (identical to whtype.info, checked 2026-12-08).']),
        classes=CLASS_LABELS,
        types=types,
        gridAnoik=grid('anoikOriginClasses'),
        gridAllOrigins=grid('canAppearIn'))

    os.makedirs(out, exist_ok=True)
    for name, obj in (('vigil_wormhole_systems.json', sys_out), ('vigil_wormhole_types.json', typ_out)):
        with open(os.path.join(out, name), 'w', encoding='utf-8') as f:
            json.dump(obj, f, ensure_ascii=False, indent=1)
    with open(os.path.join(out, 'build_report.json'), 'w') as f:
        json.dump(report, f, indent=1)
    print(json.dumps({k: (len(v) if isinstance(v, list) else v) for k, v in report.items()}))
    print(len(systems), 'systems,', len(types), 'types,', len(static_votes), 'statics resolved by majority')


SOURCES = """
  sde/        https://media.githubusercontent.com/media/EVE-China/sde/main/yaml/<name>.yaml
              (or CCP's own zip: https://developers.eveonline.com/static-data/eve-online-static-data-latest-yaml.zip)
              needed: _sde mapSolarSystems mapConstellations mapRegions mapPlanets types typeDogma
  anoik/      whdata.json.gz from github.com/Amryu/eve-spai (crates/spai-core/assets/)
              or rebuild it from https://anoik.is/static/static.json with that repo's tools/gen_whdata.py
  wanderer/   https://raw.githubusercontent.com/wanderer-industries/wanderer/main/priv/repo/data/{wormholeSystems,wormholes}.json
  zkb/        wh_effects.csv from github.com/zKillboard/zKillboard (setup/)
"""

if __name__ == '__main__':
    ap = argparse.ArgumentParser(description=__doc__ + SOURCES, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--src', default='src'); ap.add_argument('--out', default='out')
    a = ap.parse_args()
    build(a.src, a.out)
