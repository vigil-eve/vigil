#!/usr/bin/env python3
"""Runs vigil_log_patterns.json over the sanitised fixtures and compares with expected.json.

Usage: python3 test_fixtures.py <fixtures dir> [vigil_log_patterns.json]
Exit code 0 when every line gives the expected signal and groups. This is the reference the
Rust log reader's tests must also pass.
"""
import json, os, re, sys

fx = sys.argv[1] if len(sys.argv) > 1 else 'fixtures'
doc = json.load(open(sys.argv[2] if len(sys.argv) > 2 else 'vigil_log_patterns.json', encoding='utf-8'))
exp = json.load(open(os.path.join(fx, 'expected.json'), encoding='utf-8'))
PATS = [(p, re.compile(p['regex'])) for p in doc['patterns']]
TAG = re.compile(r'<[^>]*>'); COL = re.compile(r'<color=(0x[0-9a-fA-F]{8})>')

def classify(source, tag, msg):
    m = COL.match(msg); col = m[1].lower() if m else ''
    text = re.sub(r'\s+', ' ', TAG.sub('', msg).replace('\xa0', ' ')).strip()
    for p, rx in PATS:
        if p['source'] != source or (p.get('tag') and p['tag'] != tag) or (p.get('colour') and p['colour'].lower() != col):
            continue
        mo = rx.search(text)
        if mo:
            return p['signal'], {k: v for k, v in mo.groupdict().items() if v is not None}
    return None, {}

fails, n, seen = [], 0, set()
for f in exp['files']:
    path = os.path.join(fx, f['file'])
    fmt = doc['files'][f['kind']]
    base = os.path.basename(path)
    if not re.match(fmt['name'], base):
        fails.append(f'{base}: file name does not match')
    raw = open(path, 'rb').read()
    text = raw.decode('utf-16') if raw[:2] == b'\xff\xfe' else raw.decode('utf-8')
    rows = text.splitlines()
    lis = [re.match(fmt['header']['listener'], r) for r in rows]
    lis = [m['character'] for m in lis if m]
    if lis != [f['listener']]:
        fails.append(f'{base}: listener {lis}')
    line_rx = re.compile(fmt['line'])
    got = [line_rx.match(r.lstrip('﻿')) for r in rows]
    got = [g for g in got if g]
    if len(got) != len(f['lines']):
        fails.append(f'{base}: {len(got)} lines parsed, {len(f["lines"])} expected')
    for i, (g, e) in enumerate(zip(got, f['lines'])):
        n += 1
        if f['kind'] == 'chat':
            sig, groups = classify('chat', None, g['message']) if g['sender'] == fmt['systemSender'] else (None, {})
        else:
            sig, groups = classify('game', g['tag'], g['message'])
        seen.add(sig)
        bad = [k for k, v in e['groups'].items() if groups.get(k) != v]
        if sig != e['signal'] or bad:
            fails.append(f'{base} line {i + 1}: got {sig} {groups}, expected {e["signal"]} {e["groups"]}')

all_ids = {s['id'] for s in doc['signals']}
print(f'{n} lines checked, {len(fails)} failures; {len(all_ids & seen)}/{len(all_ids)} signals covered')
print('signals without a fixture line:', sorted(all_ids - seen))
for x in fails:
    print('FAIL', x)
sys.exit(1 if fails else 0)
