#!/usr/bin/env python3
"""Writes sanitised test log files for Vigil: real EVE line formats, invented pilot and corp names.

Usage: python3 make_fixtures.py <out dir>

Creates <out>/Gamelogs, <out>/Chatlogs and <out>/expected.json. The markup copies the shapes
EVE writes (checked on the owner's logs 2026-12-09); every pilot, corp and alliance name is made up.
Ship, module, NPC and system names are CCP game data. Safe to commit to the repo.
"""
import json, os, sys
from datetime import datetime, timedelta

out = sys.argv[1] if len(sys.argv) > 1 else 'fixtures'
os.makedirs(os.path.join(out, 'Gamelogs'), exist_ok=True)
os.makedirs(os.path.join(out, 'Chatlogs'), exist_ok=True)

GREY = '<color=0x77ffffff>'
def who(name, corp, ally=None, ship=None):
    """Pilot block as in scram/rep/neut lines."""
    s = f'<font size=12><color=0xFFFFFFFF><b>{name}</b> </color></font><font size=12><color=0xFFFFB300>[{corp}]</color></font>'
    if ally:
        s += f'<font size=12>[{ally}]</font>'
    if ship:
        s += f' <font size=12><color=0xFFFFFFFF><b>{ship}</b></color></font>'
    return s
def dmg(colour, amount, word, target, tail):
    return f'<color={colour}><b>{amount}</b> {GREY}<font size=10>{word}</font> <b><color=0xffffffff>{target}</b><font size=10>{GREY} - {tail}'
def remote(amount, what, d, pilot, module, colour='0xffccff66'):
    return f'<color={colour}><b>{amount}</b>{GREY}<font size=10> {what} {d} </font><b><color=0xffffffff>{pilot}</b>{GREY}<font size=10> - {module}</font>'
def tackle(kind, frm, to):
    return f'<color=0xffffffff><b>{kind}</b> {GREY}<font size=10>from</font> <color=0xffffffff><b>{frm}</b> {GREY}<font size=10>to <b><color=0xffffffff></font>{to}'

A = ('Test Pilot Alpha', '90000001')
B = ('Test Pilot Bravo', '90000002')
HOSTILE = who('Hostile One', 'HOSTL', 'XALLY', 'Loki')
start = datetime(2026, 12, 1, 18, 0, 0)

# (tag, message, expected signal or None, expected groups)
ALPHA = [
    (None, 'Undocking from Jita IV - Moon 4 - Caldari Navy Assembly Plant to Jita solar system.', 'undock', {'system': 'Jita'}),
    ('notify', "Can't do that while undocking.You should be squeezed out in 8 seconds.", 'undocking_wait', {'seconds': '8'}),
    ('notify', 'Session change already in progress.', None, {}),
    (None, 'Jumping from Jita to Perimeter', 'gate_jump', {'from': 'Jita', 'to': 'Perimeter'}),
    ('notify', 'Autopilot jumping to Urlen', 'autopilot', {'action': 'jumping to', 'system': 'Urlen'}),
    ('notify', 'Autopilot disabled - No waypoints set', 'autopilot', {'action': 'disabled'}),
    ('notify', 'Following Test Pilot Bravo in warp', 'fleet_warp', {'pilot': 'Test Pilot Bravo'}),
    ('notify', 'Regrouping to Test Pilot Bravo', 'regroup', {'pilot': 'Test Pilot Bravo'}),
    ('notify', 'Ship stopping', 'stop', {}),
    ('notify', 'Speed changed to 120 m/s', 'speed', {'speed': '120'}),
    ('notify', 'If you go through this wormhole you may end up in the far reaches of space, where CONCORD will not be able to help you!', 'hole_info', {}),
    ('notify', 'A recent transit through this wormhole has polarized your secondary coils, making it unsafe to re-enter right now. The polarity charge should dissipate within 3 minutes and 10 seconds.', 'hole_info', {}),
    ('notify', 'Local spatial phenomena may cause strange effects on your ship systems.', 'phenomena', {}),
    ('notify', 'Your cloak deactivates due to proximity to a nearby Fullerite-C84.', 'decloak', {'object': 'Fullerite-C84'}),
    ('notify', 'Drones engaging Guristas Annihilator', 'drones', {'target': 'Guristas Annihilator'}),
    ('combat', dmg('0xffcc0000', 87, 'from', 'Guristas Annihilator', 'Smashes'), 'dmg_npc', {'amount': '87', 'source': 'Guristas Annihilator', 'quality': 'Smashes'}),
    ('combat', dmg('0xff00ffff', 350, 'to', 'Guristas Annihilator', 'Hammerhead II - Hits (120 deflected)'), 'dmg_out', {'amount': '350', 'deflected': '120', 'quality': 'Hits'}),
    ('combat', "Your 'Augmented' Hammerhead misses Guristas Annihilator completely - 'Augmented' Hammerhead", 'dmg_out', {'target': 'Guristas Annihilator'}),
    ('combat', 'Guristas Annihilator misses you completely - Inferno Torpedo', 'miss_in', {'attacker': 'Guristas Annihilator'}),
    ('notify', '1,250,000 ISK added to next bounty payout (payment adjusted)', 'bounty', {'isk': '1,250,000'}),
    ('combat', dmg('0xffcc0000', 412, 'from', 'Hostile One[HOSTL](Loki)', 'Heavy Assault Missile Launcher II - Penetrates'), 'dmg_pilot', {'pilot': 'Hostile One', 'corp': 'HOSTL', 'ship': 'Loki', 'quality': 'Penetrates'}),
    ('combat', dmg('0xffcc0000', 95, 'from', 'Hostile Two[HOSTL][XALLY](Sabre)', '200mm AutoCannon II - Grazes'), 'dmg_pilot', {'pilot': 'Hostile Two', 'alliance': 'XALLY', 'ship': 'Sabre'}),
    ('combat', tackle('Warp scramble attempt', HOSTILE, 'you!'), 'scram', {}),
    ('combat', tackle('Warp disruption attempt', HOSTILE, 'you!'), 'disrupt', {}),
    ('combat', tackle('Warp scramble attempt', 'you', who('Hostile One', 'HOSTL', 'XALLY', 'Loki')), 'tackle_out', {}),
    ('combat', tackle('Warp disruption attempt', 'you', who('Hostile Two', 'HOSTL', None, 'Sabre')), 'tackle_out', {}),
    ('notify', 'External factors are preventing your warp and/or jump drive from responding to this command.', 'blocked', {}),
    ('notify', 'You are within a warp disruption zone. Get 20000.0 meters from Warp Disrupt Probe to warp.', 'bubble', {'metres': '20000.0', 'source': 'Warp Disrupt Probe'}),
    ('notify', "You are within a warp disruption zone. Get 15000.0 meters from Hostile Two's Mobile Small Warp Disruptor I to warp.", 'bubble', {'owner': 'Hostile Two'}),
    ('combat', f"{GREY}<font size=10>You're</font> <color=0xffffffff><b>jammed</b> {GREY}<font size=10>by</font> <color=0xffffffff><b><font size=12><color=0xFFFFB300> <u><b>Hostile Three</b></u></color></font><font size=12><color=0xFFFFFF66> [<b>HOSTL</b>]</color></font> [<b>XALLY</b>]  [Falcon]<color=0xFFFFFFFF><b> -</b>{GREY}<font size=10> - Multispectral ECM II</font>", 'jam', {'module': 'Multispectral ECM II'}),
    ('combat', remote('120 GJ', 'energy neutralized', '', 'Hostile Four', 'Heavy Energy Neutralizer II', '0xffe57f7f').replace('neutralized  </font>', 'neutralized </font>'), 'neut', {'amount': '120', 'module': 'Heavy Energy Neutralizer II'}),
    ('combat', remote('45 GJ', 'energy neutralized', '', 'Hostile One', 'Small Energy Neutralizer II', '0xff7fffff').replace('neutralized  </font>', 'neutralized </font>'), 'neut_out', {'amount': '45'}),
    ('combat', remote('+18 GJ', 'energy drained', 'from', who('Hostile One', 'HOSTL'), 'Small Energy Nosferatu II', '0xff7fffff'), 'nos', {'amount': '18', 'dir': 'from'}),
    ('combat', remote('-22 GJ', 'energy drained', 'to', who('Hostile Four', 'HOSTL'), 'Medium Energy Nosferatu II', '0xffe57f7f'), 'nos', {'amount': '22', 'dir': 'to'}),
    ('combat', remote(310, 'remote shield boosted', 'by', who('Test Pilot Bravo', 'TESTC', None, 'Scimitar'), 'Large Remote Shield Booster II'), 'reps', {'kind': 'shield boosted', 'dir': 'by'}),
    ('combat', remote(280, 'remote armor repaired', 'to', who('Test Pilot Bravo', 'TESTC', None, 'Guardian'), 'Large Remote Armor Repairer II'), 'reps', {'kind': 'armor repaired', 'dir': 'to'}),
    ('combat', remote(351, 'remote capacitor transmitted', 'by', who('Test Pilot Bravo', 'TESTC', None, 'Guardian'), 'Large Remote Capacitor Transmitter II'), 'cap_chain', {'amount': '351', 'dir': 'by'}),
    ('notify', 'Your <b>Shield Command Burst II</b> has applied bonuses to <b>5</b> fleet members.', 'boosts', {'count': '5'}),
    ('notify', 'Your <b>Shield Command Burst II</b> has applied bonuses to <b>1</b> fleet member.', 'boosts', {'count': '1'}),
    ('mining', f'{GREY}You mined <font size=12><color=#ff8dc169>1250{GREY}<font size=10> units of <color=0xffffffff><font size=12>Fullerite-C50', 'mining', {'units': '1250', 'ore': 'Fullerite-C50'}),
    ('mining', 'Additional 15 units depleted from Harvestable Cloud as residue', 'mining', {'units': '15'}),
    ('notify', "Your Gas Cloud Scoop II has completed operations. Ship's cargo hold is full.", 'hold_full', {'module': 'Gas Cloud Scoop II'}),
    ('notify', 'Gas Cloud Scoop II deactivates as its target has been depleted.', 'depleted', {}),
    ('notify', 'Loading the Scourge Heavy Assault Missile into the Heavy Assault Missile Launcher II; this will take approximately 10 seconds.', 'reload', {'seconds': '10'}),
    ('notify', 'Heavy Assault Missile Launcher II has run out of charges', 'no_ammo', {}),
    ('notify', 'Heavy Energy Neutralizer II requires 600 units of charge. The capacitor has only 212 units.', 'cap_low', {'need': '600', 'have': '212'}),
    ('notify', 'Your cloak deactivates due to a pulse from a Mobile Observatory.', 'decloak', {'object': 'Mobile Observatory'}),
    ('notify', 'As you pass through the wormhole you realize that it collapses behind you.', 'hole_closed', {}),
    ('notify', 'The station denies you permission to dock for the moment due to your recent acts of aggression.', 'dock_denied', {}),
    ('notify', 'Setting course to docking perimeter', 'docking', {}),
    ('notify', 'Docking operation already in progress.Estimated time left: 6 seconds.', 'docking', {'seconds': '6'}),
    ('notify', 'Please wait...', None, {}),
    ('notify', 'This system is affected by Guristas Pirates Insurgency. System effects may apply.', 'space_info', {'faction': 'Guristas Pirates'}),
    ('question', 'The destination system is -0.4 security status. This is extremely dangerous and CONCORD police can not guarantee your safety there. Do you want to proceed?', 'space_info', {'security': '-0.4'}),
    ('notify', 'Your Tengu will self-destruct in 2 minutes', 'selfd', {'ship': 'Tengu'}),
    ('notify', 'Hostile One has initiated self-destruct of their Loki, it will explode in 120 seconds.', 'selfd_other', {'pilot': 'Hostile One'}),
    ('notify', 'Your Capsule self-destructs.', 'selfd_done', {}),
    ('notify', 'Starting clone jumping', 'clone', {}),
    ('notify', 'Disembarking from ship', 'eject', {}),
    ('notify', "You have just been promoted to boss in your fleet and therefore your fleet's advert in the Fleet Finder has been updated.", 'fleet_boss', {}),
    ('question', 'Are you sure you want to join the fleet commanded by Test Pilot Bravo?', 'fleet', {'pilot': 'Test Pilot Bravo'}),
    ('notify', 'Hostile One is inviting you to a conversation.', 'social', {'pilot': 'Hostile One'}),
    ('notify', 'Network communication between your computer and the EVE Online server has been interrupted.', 'disconnect', {}),
    ('notify', 'Dear players, the servers are down for 30 minutes each day for maintenance and updates. The daily downtime will begin in 15 minutes at 11:00 The servers will be back up again shortly. Please make sure your characters are out of harm\'s way before the servers close.', 'downtime', {}),
]
ALPHA += [
    ('notify', 'You cannot warp while you are cloaked.', 'cloak_state', {}),
    ('notify', "Can't navigate while jumping", 'jumping', {}),
    ('notify', 'Hostile One, criminals are not welcome here. Leave now or be destroyed.', 'navy', {'pilot': 'Hostile One'}),
    ('notify', 'No scan signatures detected', 'scan', {}),
    ('combat', tackle('Warp scramble attempt', HOSTILE, 'you!'), 'scram', {'attacker': 'Hostile One', 'corp': 'HOSTL', 'alliance': 'XALLY', 'ship': 'Loki'}),
    ('combat', tackle('Warp disruption attempt', 'you', who('Hostile Two', 'HOSTL', None, 'Sabre')), 'tackle_out', {'target': 'Hostile Two', 'ship': 'Sabre'}),
]
ALPHA += [
    ('combat', f'<color=0xffffffff><b>Warp scramble attempt</b> {GREY}<font size=10>from</font> <color=0xffffffff><b>Sabre [Hostile Two] [HOSTL] [XALLY]</b> {GREY}<font size=10>- to <b><color=0xffffffff></font>you!', 'scram', {'attacker': 'Hostile Two', 'attackerShip': 'Sabre'}),
    ('combat', f'<color=0xffffffff><b>Warp disruption attempt</b> {GREY}<font size=10>from</font> <color=0xffffffff><b>Sabre [Hostile Two] [HOSTL]</b> {GREY}<font size=10>- to <b><color=0xffffffff></font>Tengu [Test Pilot Bravo] [TESTC] -', 'tackle_seen', {'attacker': 'Hostile Two', 'victim': 'Test Pilot Bravo'}),
    # Current wording, someone else tackled (fleet members, NPCs): not a scram on you.
    ('combat', tackle('Warp disruption attempt', HOSTILE, who('Test Pilot Bravo', 'TESTC', None, 'Hurricane')), 'tackle_seen', {'attacker': 'Hostile One', 'victim': 'Test Pilot Bravo'}),
    ('combat', tackle('Warp scramble attempt', 'Guristas Annihilator', who('Test Pilot Bravo', 'TESTC', None, 'Hurricane')), 'tackle_seen', {'attacker': 'Guristas Annihilator', 'victim': 'Test Pilot Bravo'}),
]
BRAVO = [
    (None, 'Jumping from Perimeter to Jita', 'gate_jump', {'from': 'Perimeter', 'to': 'Jita'}),
    ('combat', remote(310, 'remote shield boosted', 'to', who('Test Pilot Alpha', 'TESTC', None, 'Tengu'), 'Large Remote Shield Booster II'), 'reps', {'dir': 'to', 'pilot': 'Test Pilot Alpha', 'corp': 'TESTC', 'ship': 'Tengu'}),
    ('notify', 'You cannot do that while warping.', 'in_warp', {}),
]
# chat: (channel file, sender, message, expected signal, groups)
CHAT = [
    ('Local', 'EVE System', 'Channel changed to Local : Jita', 'local', {'system': 'Jita'}),
    ('Local', 'Hostile One', 'o7', None, {}),
    ('Local', 'EVE System', 'Channel changed to Local : J100001', 'local', {'system': 'J100001'}),
    ('Local', 'EVE System', 'Connection to chat server lost', 'disconnect', {}),
    ('Local', 'EVE System', 'Reconnected to chat server', 'reconnect', {}),
    ('Fleet', 'EVE System', 'Channel MOTD: <b>Form up on Test Pilot Bravo</b>', 'motd', {}),
    ('Fleet', 'EVE System', 'Channel MOTD cleared.', 'motd', {}),
]

expected = dict(files=[], note='Invented names; real EVE formats. "signal": null means the line must match nothing.')

def gamelog(char, rows, t0):
    name = f'{t0:%Y%m%d_%H%M%S}_{char[1]}.txt'
    head = ('-' * 60 + '\r\n  Gamelog\r\n' + f'  Listener: {char[0]}\n' + f'  Session Started: {t0:%Y.%m.%d %H:%M:%S}\n' + '-' * 60 + '\r\n')
    body, exp, t = [], [], t0
    for tag, msg, sig, groups in rows:
        t += timedelta(seconds=3)
        body.append(f'[ {t:%Y.%m.%d %H:%M:%S} ] ({tag}) {msg}\r\n')
        exp.append(dict(signal=sig, groups=groups))
    open(os.path.join(out, 'Gamelogs', name), 'w', encoding='utf-8', newline='').write(head + ''.join(body))
    expected['files'].append(dict(file='Gamelogs/' + name, kind='game', listener=char[0], characterId=char[1], lines=exp))

def chatlog(channel, char, rows, t0):
    name = f'{channel}_{t0:%Y%m%d_%H%M%S}_{char[1]}.txt'
    head = ('\r\n\r\n\r\n        ' + '-' * 63 + '\r\n\r\n'
            f'          Channel ID:      {channel.lower()}\r\n          Channel Name:    {channel}\r\n'
            f'          Listener:        {char[0]}\r\n          Session started: {t0:%Y.%m.%d %H:%M:%S}\r\n        ' + '-' * 63 + '\r\n\r\n')
    body, exp, t = [], [], t0
    for _, sender, msg, sig, groups in rows:
        t += timedelta(seconds=2)
        body.append(f'﻿[ {t:%Y.%m.%d %H:%M:%S} ] {sender} > {msg}\r\n')
        exp.append(dict(signal=sig, groups=groups, sender=sender))
    open(os.path.join(out, 'Chatlogs', name), 'wb').write(b'\xff\xfe' + (head + ''.join(body)).encode('utf-16-le'))
    expected['files'].append(dict(file='Chatlogs/' + name, kind='chat', channel=channel, listener=char[0], characterId=char[1], lines=exp))

gamelog(A, ALPHA, start)
gamelog(B, BRAVO, start + timedelta(seconds=1))
for ch in ('Local', 'Fleet'):
    chatlog(ch, A, [r for r in CHAT if r[0] == ch], start)
json.dump(expected, open(os.path.join(out, 'expected.json'), 'w', encoding='utf-8', newline='\n'), ensure_ascii=False, indent=1)
print('fixtures written to', out, '-', sum(len(f['lines']) for f in expected['files']), 'lines')
