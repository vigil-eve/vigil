#!/usr/bin/env python3
"""Checks vigil_log_patterns.json against real EVE logs. Prints counts only, never log text.

Usage: python3 check_log_patterns.py <logs dir> [vigil_log_patterns.json] [overlay_signals.json]

For each signal: lines matched now vs the count in the owner's reviewed catalogue.
Also: combat lines no pattern matched (by colour), and lines that more than one
signal could match (first match wins, so these show the order matters).
"""
import collections, glob, json, os, re, sys

logs = sys.argv[1]
pfile = sys.argv[2] if len(sys.argv) > 2 else 'vigil_log_patterns.json'
sfile = sys.argv[3] if len(sys.argv) > 3 else 'overlay_signals.json'
doc = json.load(open(pfile, encoding='utf-8'))
review = json.load(open(sfile, encoding='utf-8'))
expected = {s['id']: sum(e['n'] for e in s['events']) for s in review['signals']}

pats = []
idx = collections.Counter()
for p in doc['patterns']:
    i = idx[p['signal']]; idx[p['signal']] += 1
    pats.append((p['signal'], i, p['source'], p.get('tag'), re.compile(p['regex']), (p.get('colour') or '').lower()))

TAG = re.compile(r'<[^>]*>')
COL = re.compile(r'<color=(0x[0-9a-fA-F]{8})>')
def clean(msg):
    m = COL.match(msg)
    col = m[1].lower() if m else ''
    t = re.sub(r'\s+', ' ', TAG.sub('', msg).replace('\xa0', ' ')).strip()
    return t, col

hits = collections.Counter(); per_pat = collections.Counter(); overlap = collections.Counter()
unmatched_combat = collections.Counter(); lines = collections.Counter()

def match(source, tag, text, col):
    found = []
    for sid, i, src, ptag, rx, pcol in pats:
        if src != source or (ptag and ptag != tag) or (pcol and pcol != col):
            continue
        if rx.search(text):
            found.append((sid, i))
    if found:
        hits[found[0][0]] += 1; per_pat[found[0]] += 1
        others = sorted({f[0] for f in found[1:]} - {found[0][0]})
        for o in others:
            overlap[(found[0][0], o)] += 1
    return found

LINE = re.compile(doc['files']['game']['line'])
for f in glob.glob(os.path.join(logs, 'Gamelogs', '*.txt')):
    for line in open(f, encoding='utf-8', errors='replace'):
        mo = LINE.match(line.rstrip('\n'))
        if not mo:
            continue
        lines['game'] += 1
        text, col = clean(mo['message'])
        if not match('game', mo['tag'], text, col) and mo['tag'] == 'combat':
            unmatched_combat[col or 'none'] += 1

CLINE = re.compile(doc['files']['chat']['line'])
for f in glob.glob(os.path.join(logs, 'Chatlogs', '*.txt')):
    raw = open(f, 'rb').read()
    try:
        txt = raw.decode('utf-16') if raw[:2] in (b'\xff\xfe', b'\xfe\xff') else raw.decode('utf-8', 'replace')
    except UnicodeDecodeError:
        continue
    for line in txt.splitlines():
        mo = CLINE.match(line.lstrip('﻿'))
        if not mo or mo['sender'].strip() != doc['files']['chat']['systemSender']:
            continue
        lines['chat system'] += 1
        text, col = clean(mo['message'])
        match('chat', None, text, col)

print('lines read:', dict(lines))
print(f"{'signal':16} {'matched':>8} {'catalogue':>9}  diff")
bad = 0
for s in doc['signals']:
    sid = s['id']; got = hits[sid]; exp = expected.get(sid, 0)
    flag = '' if exp == 0 or abs(got - exp) <= max(2, exp * 0.02) else '  <-- check'
    bad += bool(flag)
    print(f'{sid:16} {got:8} {exp:9}  {got - exp:+d}{flag}')
print('\npatterns never matched:', [f'{sid}#{i}' for sid, i, *_ in pats if per_pat[(sid, i)] == 0])
print('combat lines matched by no pattern, by colour:', dict(unmatched_combat))
print('lines another signal could also match (winner, other): count')
for k, v in overlap.most_common(20):
    print('  ', k, v)
print('\nsignals to check:', bad)
