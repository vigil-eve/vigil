#!/usr/bin/env python3
"""Builds vigil_log_patterns.json: the machine-readable patterns file the log reader uses.

Usage: python3 build_log_patterns.py [overlay_signals.json] [out.json]

Input: overlay_signals.json (the owner's overlay review, 2026-12-08) plus the decisions of 2026-12-09.
Output: one JSON file with
  - file and line formats (game logs, chat logs), encodings, header fields
  - how a raw line is cleaned before matching
  - every signal: what it does on the overlay (colour, light, word, status, gauge, voice,
    context, travel) and the regexes that recognise it
  - timers and rules (each marked decided or open)

Regexes use the syntax shared by Python `re` and Rust `regex` (named groups (?P<name>...),
no look-around, no back-references). Patterns are tried in file order; the first match wins.
No log text is stored here: only patterns, written from masked templates.
"""
import json, re, sys

src = sys.argv[1] if len(sys.argv) > 1 else 'overlay_signals.json'
out = sys.argv[2] if len(sys.argv) > 2 else 'vigil_log_patterns.json'
review = json.load(open(src, encoding='utf-8'))
signals = {s['id']: s for s in review['signals']}

QUAL = r'(?P<quality>Hits|Penetrates|Smashes|Grazes|Glances Off|Wrecks|Barely Scratches)(?: \((?P<deflected>\d+) deflected\))?'
NUM = r'[\d][\d,.]*'
def WHO(n):
    """Pilot block: name, optional [corp][alliance] and ship (NPCs have just a name)."""
    return rf'(?P<{n}>[^\[]+?)(?: \[(?P<corp>[^\]]+)\](?:\[(?P<alliance>[^\]]+)\])?(?: (?P<ship>[^-].*?))?)?'

META = set('\\.^$|?*+()[]{}')
def esc(text):
    return ''.join('\\' + c if c in META else c for c in text)

def lit(text):
    """Exact sentence (no names in it)."""
    return '^' + esc(text) + '$'

def pre(text):
    """Sentence start (rest of the line may vary)."""
    return '^' + esc(text)

# Each entry: (signal id, source, tag or None for any, regex, extra)
# source: game = Gamelogs line message, chat = Chatlogs message from "EVE System".
# extra may hold 'colour' (first <color=...> of the raw line must equal it) and 'note'.
P = []
def add(sid, src, tag, rx, **extra):
    P.append(dict(signal=sid, source=src, tag=tag, regex=rx, **extra))

# ---- combat: damage and effects (colour checks split in/out where text is the same)
add('dmg_pilot', 'game', 'combat', r'^(?P<amount>\d+) from (?P<pilot>[^\[\]()]+?)\[(?P<corp>[^\]]+)\](?:\[(?P<alliance>[^\]]+)\])?\((?P<ship>[^)]+)\) - (?P<weapon>.+) - ' + QUAL + '$', colour='0xffcc0000')
add('dmg_npc', 'game', 'combat', r'^(?P<amount>\d+) from (?P<source>.+?) - ' + QUAL + '$', colour='0xffcc0000',
    note='Also catches the rare player line without corp/ship; treated as damage either way.')
add('dmg_out', 'game', 'combat', r'^(?P<amount>\d+) to (?P<target>.+?) - (?P<weapon>.+) - ' + QUAL + '$')
add('dmg_out', 'game', 'combat', r'^Your (?P<weapon>.+?) misses (?P<target>.+?) completely(?: - .+)?$')
add('miss_in', 'game', 'combat', r'^(?P<attacker>.+?) misses you completely(?: - (?P<weapon>.+))?$')
add('tackle_out', 'game', 'combat', r'^Warp scramble attempt from you to ' + WHO('target') + '$', kind='scram')
add('tackle_out', 'game', 'combat', r'^Warp disruption attempt from you to ' + WHO('target') + '$', kind='point')
BR = r'(?P<attackerShip>[^\[]+?) \[(?P<attacker>[^\]]+)\](?: \[[^\]]*\])*'
add('scram', 'game', 'combat', r'^Warp scramble attempt from ' + BR + r' - to you!$', note='Older wording (seen Jan-Mar 2026): ship, then [pilot] [corp] [alliance].')
add('disrupt', 'game', 'combat', r'^Warp disruption attempt from ' + BR + r' - to you!$', note='Older wording.')
add('tackle_seen', 'game', 'combat', r'^Warp (?P<kind>scramble|disruption) attempt from ' + BR + r' - to (?P<victimShip>[^\[]+?) \[(?P<victim>[^\]]+)\](?: \[[^\]]*\])* -$',
    note='Older wording: one pilot tackling another, neither of them you (194 lines, Jan-Mar 2026).')
add('scram', 'game', 'combat', r'^Warp scramble attempt from ' + WHO('attacker') + r' to you!?$')
add('disrupt', 'game', 'combat', r'^Warp disruption attempt from ' + WHO('attacker') + r' to you!?$')
add('tackle_seen', 'game', 'combat', r'^Warp (?P<kind>scramble|disruption) attempt from ' + WHO('attacker') + r' to (?P<victim>[^\[]+?)(?: \[.*)?$',
    note='Current wording: one pilot (or an NPC) tackling another pilot, neither of them you (1,209 lines in the owner\'s logs to 2026-12-27). EVE always writes "you" for the listener.')
add('jam', 'game', 'combat', r"^(?:You're |You are )?jammed by (?P<attacker>.+?)(?: -)* - (?P<module>.+)$")
add('neut', 'game', 'combat', r'^(?P<amount>' + NUM + r') GJ energy neutralized (?P<source>.+?) - (?P<module>.+)$', colour='0xffe57f7f')
add('neut_out', 'game', 'combat', r'^(?P<amount>' + NUM + r') GJ energy neutralized (?P<target>.+?) - (?P<module>.+)$', colour='0xff7fffff')
add('nos', 'game', 'combat', r'^[+-]?(?P<amount>' + NUM + r') GJ energy drained (?P<dir>from|to) ' + WHO('pilot') + r' - (?P<module>.+)$')
add('reps', 'game', 'combat', r'^(?P<amount>\d+) remote (?P<kind>shield boosted|armor repaired|hull repaired) (?P<dir>by|to) ' + WHO('pilot') + r' - (?P<module>.+)$')
add('cap_chain', 'game', 'combat', r'^(?P<amount>' + NUM + r') remote capacitor transmitted (?P<dir>by|to) ' + WHO('pilot') + r' - (?P<module>.+)$')

# ---- notify / other game lines
add('blocked', 'game', None, lit('External factors are preventing your warp and/or jump drive from responding to this command.'))
add('bubble', 'game', None, r"^You are within a warp disruption zone\. Get (?P<metres>" + NUM + r") meters from (?:(?P<owner>.+)'s )?(?P<source>.+) to warp\.$")
add('boosts', 'game', None, r'^Your (?P<module>.+) has applied bonuses to (?P<count>\d+) fleet members?\.$')
add('mining', 'game', None, r'^You mined (?P<units>' + NUM + r') units of (?P<ore>.+?)\.?$')
add('mining', 'game', None, r'^Additional (?P<units>' + NUM + r') units depleted from (?P<cloud>.+) as residue\.?$', kind='residue')
add('hold_full', 'game', None, r"^Your (?P<module>.+) has completed operations\. Ship's cargo hold is full\.$")
add('depleted', 'game', None, r'^(?P<module>.+) deactivates as its target has been depleted\.$')
add('reload', 'game', None, r'^Loading the (?P<charge>.+) into the (?P<module>.+); this will take approximately (?P<seconds>\d+) seconds\.$')
add('no_ammo', 'game', None, r'^(?P<module>.+) has run out of charges\.?$')
add('cap_low', 'game', None, r'^(?P<module>.+) requires (?P<need>' + NUM + r') units of charge\. The capacitor has only (?P<have>' + NUM + r') units\.$')
add('bounty', 'game', None, r'^(?P<isk>' + NUM + r') ISK added to next bounty payout')
add('decloak', 'game', None, r'^Your cloak deactivates due to proximity to (?:a nearby )?(?P<object>.+?)\.$')
add('decloak', 'game', None, r'^Your cloak deactivates due to a pulse from (?:a )?(?P<object>.+?)\.$', note='From SMT; not yet seen in the owner\'s logs.')
add('gate_jump', 'game', None, r'^Jumping from (?P<from>.+) to (?P<to>.+)$')
add('undock', 'game', None, r'^Undocking from (?P<station>.+) to (?P<system>.+) solar system\.$')
add('docking', 'game', None, lit('You cannot do that while docking.'))
add('docking', 'game', None, lit('Setting course to docking perimeter'))
add('docking', 'game', None, r'^Docking operation already in progress\.\s*Estimated time left: (?P<seconds>\d+) seconds\.$')
add('undocking_wait', 'game', None, r"^Can't do that while undocking\.\s*You should be squeezed out in (?P<seconds>\d+) seconds\.$")
add('dock_denied', 'game', None, pre('The station denies you permission to dock'))
add('fleet_warp', 'game', None, r'^Following (?P<pilot>.+) in warp$')
add('regroup', 'game', None, r'^Regrouping to (?P<pilot>.+)$')
add('stop', 'game', None, lit('Ship stopping'))
add('speed', 'game', None, r'^Speed changed to (?P<speed>' + NUM + r') m/s$')
add('autopilot', 'game', None, r'^Autopilot (?P<action>jumping to|warping to) (?P<system>.+)$')
add('autopilot', 'game', None, r'^Autopilot (?P<action>approaching target|engaged|disabled)(?: - (?P<reason>.+))?$')
add('hole_info', 'game', None, pre('A recent transit through this wormhole has polarized your secondary coils'), kind='polarized')
add('hole_closed', 'game', None, lit('As you pass through the wormhole you realize that it collapses behind you.'))
add('phenomena', 'game', None, lit('Local spatial phenomena may cause strange effects on your ship systems.'))
add('space_info', 'game', None, r'^The destination system is (?P<security>-?' + NUM + r') security status', kind='security')
add('space_info', 'game', None, r'^This system is affected by (?P<faction>.+) Insurgency\.', kind='insurgency')
add('space_info', 'chat', None, r"^Attention all capsuleers: Sansha's .+ forces have staged an incursion of the (?P<constellation>.+?) constellation\.", kind='incursion')
add('selfd', 'game', None, r'^Your (?P<ship>.+) will self-destruct in (?P<time>.+)$')
add('selfd_done', 'game', None, r'^Your (?P<ship>.+) self-destructs\.$')
add('selfd_done', 'game', None, r'^(?P<ship>.+) belonging to (?P<pilot>.+) self-destructs\.$')
add('selfd_other', 'game', None, r'^(?P<pilot>.+) has initiated self-destruct of their (?P<ship>.+), it will explode in (?P<seconds>\d+) seconds\.$')
add('clone', 'game', None, lit('Starting clone jumping'))
add('eject', 'game', None, lit('Disembarking from ship'))
add('fleet_boss', 'game', None, pre('You have just been promoted to boss in your fleet'))
add('fleet', 'game', None, r'^Are you sure you want to join the fleet commanded by (?P<pilot>.+)\?$')
add('fleet', 'game', None, r'^(?P<pilot>.+) has rejected your invitation to join the fleet\.$')
add('fleet', 'game', None, r'^Are you sure you want to make (?P<pilot>.+) the fleet boss\?$')
add('space_info', 'game', None, r'^(?P<pilot>.+) wants you to join their fleet, do you accept\?', kind='fleet invite')
add('social', 'game', None, r'^(?P<pilot>.+) is inviting you to a conversation\.$')
add('downtime', 'game', None, pre('Dear players, the servers are down'))
add('motd', 'chat', None, lit('Channel MOTD cleared.'))
add('motd', 'chat', None, r'^Channel MOTD: (?P<text>.*)$')
add('local', 'chat', None, r'^Channel changed to Local : (?P<system>.+?)\*?$')
# drones last among notify: "<drones> engaging <target>" is a loose shape
add('drones', 'game', 'notify', r'^(?P<drones>.+?) engaging (?P<target>.+)$')

# Fixed sentences from the review that have no names in them: exact matches.
handled_ids = {p['signal'] for p in P}
for sid, s in signals.items():
    for e in s['events']:
        t = e['t']
        if '<' in t or ' N ' in f' {t} ' or 'N:N' in t or t.startswith('N '):
            continue
        rx = lit(t)
        if not any(p['signal'] == sid and re.search(p['regex'], t) for p in P):
            add(sid, e['src'], None, rx)
# Fixed-text lines whose templates contain names/numbers but are not covered above:
add('space_info', 'game', None, pre('For initiating combat your security status has been adjusted by'), kind='security change')
add('space_info', 'chat', None, r'^You are no longer in an incursion area\.', kind='incursion')
add('fleet', 'game', None, r"^Hold a sec, haven't finished talking with the fleet yet\.")
add('scan', 'game', None, r'^Probes are at an unsafe incoming trajectory')
add('cloak_state', 'game', None, r'^Your cloaking systems are unable to activate due to your ship being within')
add('jumping', 'game', None, r'^You cannot activate the (?P<module>.+) while your ship is jumping$')
add('fleet', 'game', None, r'^You cannot view the contents of the (?P<item>.+) because it does not belong to you')
add('navy', 'game', None, r'^You have entered (?P<faction>\w+) space (?P<pilot>.+)\. Since you have proven to be an enemy')
add('navy', 'game', None, r'^(?P<pilot>.+): You have foolishly engaged in criminal activity within sight of sentry guns')
add('navy', 'game', None, r'^(?P<pilot>.+), criminals are not welcome here\.')
add('navy', 'game', None, r"^Criminal activity is prohibited by .+'s terms of service, (?P<pilot>.+)\.")
add('navy', 'game', None, r'^Enemies of the (?P<faction>.+) are not welcome here')
add('space_info', 'game', None, r'^You corporation or alliance is currently involved in a formal war\.', kind='war')
add('fleet', 'game', None, r'^The channel (?P<channel>.+) does not exist, do you want to create it\?$')

# ---- what each signal does (owner review 2026-12-08, then 2026-12-09 decisions)
DAMAGE_COLOUR = 'RED from the first hit of any incoming damage (players, NPCs, structures); stays RED while hits keep landing'
DAMAGE_VOICE = '"Under attack", said once when damage starts; not repeated until the fight has ended'
overrides = {
    ('dmg_pilot', 'colour'): DAMAGE_COLOUR, ('dmg_pilot', 'voice'): DAMAGE_VOICE,
    ('dmg_npc', 'colour'): DAMAGE_COLOUR, ('dmg_npc', 'voice'): DAMAGE_VOICE,
}
out_signals = []
for sid, s in signals.items():
    eff = dict(s['effects'])
    for (oid, k), v in overrides.items():
        if oid == sid:
            eff[k] = v
    out_signals.append(dict(id=sid, name=s['name'], effects=eff))
out_signals.append(dict(id='tackle_seen', name='Someone else tackled (not you, not by you)', effects={},
    note='Found 2026-12-09 in the older wording; was counted as a scram on you in the 2026-12-08 review. Ignored (owner, 2026-12-09). The current wording was still read as a scram or point on you until 2026-12-28.'))
missing = [s['id'] for s in out_signals if not any(p['signal'] == s['id'] for p in P)]
assert not missing, missing

doc = dict(
    name='Vigil log patterns',
    version=1,
    built='2026-12-09',
    sources=['overlay_signals.json (owner review 2026-12-08)', 'owner decisions 2026-12-09 (damage = under attack, voice once per fight)'],
    regexSyntax='Python re / Rust regex common subset: named groups (?P<name>...), no look-around, no back-references',
    files=dict(
        game=dict(folder='Gamelogs', name=r'^(?P<date>\d{8})_(?P<time>\d{6})_(?P<characterId>\d+)\.txt$', encoding='utf-8',
                  header=dict(listener=r'^\s*Listener:\s*(?P<character>.+?)\s*$', started=r'^\s*Session Started:\s*(?P<started>.+?)\s*$'),
                  line=r'^\[ (?P<y>\d{4})\.(?P<mo>\d\d)\.(?P<d>\d\d) (?P<h>\d\d):(?P<mi>\d\d):(?P<s>\d\d) \] \((?P<tag>[^)]*)\) (?P<message>.*)$',
                  note='Timestamps are EVE time (UTC). Tags seen: combat, notify, mining, hint, info, question, None.'),
        chat=dict(folder='Chatlogs', name=r'^(?P<channel>.+)_(?P<date>\d{8})_(?P<time>\d{6})(?:_(?P<characterId>\d+))?\.txt$', encoding='utf-16 (read the byte order mark; fall back to utf-8)',
                  header=dict(channelId=r'^\s*Channel ID:\s*(?P<value>.+?)\s*$', channelName=r'^\s*Channel Name:\s*(?P<value>.+?)\s*$',
                              listener=r'^\s*Listener:\s*(?P<character>.+?)\s*$', started=r'^\s*Session started:\s*(?P<started>.+?)\s*$'),
                  line=r'^\[ (?P<y>\d{4})\.(?P<mo>\d\d)\.(?P<d>\d\d) (?P<h>\d\d):(?P<mi>\d\d):(?P<s>\d\d) \] (?P<sender>.+?) > (?P<message>.*)$',
                  systemSender='EVE System',
                  note='Strip a leading U+FEFF from lines. Only "EVE System" lines are matched here; other senders are chat (intel reading uses them).'),
        reading=dict(method='poll every 250-500 ms, keep a byte offset per file (a file watcher misses lines: Windows does not update the size of files EVE keeps open)',
                     ignoreOlderThanHours=26, character='from the header Listener line; the character ID is also in the file name'),
    ),
    clean=dict(steps=[
        'remember the first <color=0x........> value of the raw message (needed for colour checks)',
        'remove every markup tag: <[^>]*>',
        'replace U+00A0 (no-break space) with a space',
        'collapse runs of whitespace to one space and trim',
    ], colourRule='A pattern with "colour" only matches when the remembered colour equals it (case-insensitive). '
                  'Damage in = 0xffcc0000, damage out = 0xff00ffff, neut on you = 0xffe57f7f, neut by you = 0xff7fffff (checked 2026-12-08).'),
    matching='Try the patterns list in order; first match wins (e.g. tackle_out before scram, dmg_pilot before dmg_npc). "tag" null = any tag. Unmatched lines are ignored.',
    rules=dict(
        underAttack=dict(status='decided 2026-12-09', rule='Any line of dmg_pilot or dmg_npc puts the character under attack: tile RED, voice "Under attack" once.'),
        fightEnd=dict(status='decided 2026-12-09', seconds=60, rule='The fight ends after 60 s with no incoming damage, scram, point, jam or neut on that character. '
                      'Then the "Under attack" callout re-arms and the combat estimates reset.'),
        redHold=dict(status='decided 2026-12-09', seconds=10, rule='The tile stays RED until 10 s pass with no incoming hit, then falls back to ORANGE (if an effect is still active) or its normal colour.'),
        effectHold=dict(status='decided 2026-12-09', seconds=20, rule='Scram, point, jam and neut lights stay on for 20 s after their last line (EVE logs each cycle, not the end of the effect).'),
        newSystem=dict(status='decided 2026-12-07', rule='A Local change with no gate_jump line in the 10 s before it = NEW SYSTEM (wormhole); with one = JUMPED.'),
        docked=dict(status='open', rule='EVE writes no "docked" line. The tile dims after a docking line; how to confirm docking completed needs a test capture.'),
        dedupe=dict(status='decided 2026-11-29', rule='Intel lines with the same text from several clients within 5 s count once.'),
    ),
    signals=out_signals,
    patterns=P,
    notMapped=['"<N> target locks broken by <pilot> - <module>" (ECM burst on you, 5 lines): not in the reviewed list; ignored for now.'],
    ignored='All other game and chat lines (about 500 kinds, e.g. "Session change already in progress.") are ignored.',
)
json.dump(doc, open(out, 'w', encoding='utf-8'), ensure_ascii=False, indent=1)
print(len(out_signals), 'signals,', len(P), 'patterns ->', out)
