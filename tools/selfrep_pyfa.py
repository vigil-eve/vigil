"""Writes pyfa's numbers for the self repair test fits (tests/selfrep/pyfa.json).

pyfa (https://github.com/pyfa-org/Pyfa, GPL-3.0) is Vigil's test reference only: nothing of it
ships with Vigil or is copied into this repo, only the numbers it gives for our own invented fits.
The Rust test in src-tauri/src/fits.rs compares EVEShipFit's engine against them.

To run it again (a new pyfa or a new fit), outside the repo:
1. Download pyfa's source at a release tag and the same release's Windows zip; copy app/eve.db
   from the zip into the source folder.
2. Make a Python venv with sqlalchemy, logbook, roman, pyyaml, packaging, numpy,
   python-dateutil, requests, requests-cache, markdown2, beautifulsoup4, cryptography and
   python-jose (pyfa's pyproject.toml has the versions). wxPython is not needed: pyfa's window is
   never opened, its imports get a stand-in.
3. <venv python> tools/selfrep_pyfa.py <pyfa source folder> tests/selfrep/fits tests/selfrep/pyfa.json <pyfa version>

Every skill at V, no implants, boosters or heat. pyfa's "amount" for an ancillary armor repairer
is without its nanite paste bonus; its HP/s totals include it.
"""

import glob
import json
import os
import sys
from unittest import mock


def main() -> None:
    pyfa, fits, out = (os.path.abspath(a) for a in sys.argv[1:4])
    version = sys.argv[4]
    sys.path.insert(0, pyfa)
    sys._called_from_test = True  # pyfa keeps its saved data in memory
    # pyfa's settings import its window library; the engine itself never uses it.
    for m in ["wx", "wx.lib", "wx.lib.newevent", "wx.adv", "wx.html", "wx.lib.agw", "wx.lib.mixins", "wx.lib.mixins.listctrl", "wx.svg"]:
        sys.modules[m] = mock.MagicMock()
    sys.modules["wx"].lib.newevent.NewEvent = lambda: (mock.MagicMock(), mock.MagicMock())
    sys.modules["wx.lib.newevent"].NewEvent = sys.modules["wx"].lib.newevent.NewEvent
    os.chdir(pyfa)
    import eos.config  # noqa: F401
    import eos.db  # noqa: F401
    import eos.events  # noqa: F401
    from eos.const import FittingModuleState
    from eos.db import getItem
    from eos.saveddata.character import Character
    from eos.saveddata.fit import Fit
    from eos.saveddata.module import Module
    from eos.saveddata.ship import Ship

    local = {
        "Shield Booster": "shieldBonus",
        "Ancillary Shield Booster": "shieldBonus",
        "Armor Repair Unit": "armorDamageAmount",
        "Ancillary Armor Repairer": "armorDamageAmount",
        "Capacitor Booster": None,
    }

    def load(text: str):
        lines = [line.strip() for line in text.splitlines()]
        fit = Fit(Ship(getItem(lines[0][1:-1].split(",")[0].strip())), "test")
        fit.character = Character.getAll5()
        for line in lines[1:]:
            # Blank lines and cargo ("<name> x<count>") do not change the numbers.
            if not line or (" x" in line and line.rsplit(" x", 1)[1].isdigit()):
                continue
            offline = line.endswith("/offline")
            name, _, charge = line.replace("/offline", "").strip().partition(",")
            mod = Module(getItem(name.strip()))
            if charge.strip():
                mod.charge = getItem(charge.strip())
            mod.owner = fit
            fit.modules.append(mod)
            if offline:
                mod.state = FittingModuleState.OFFLINE
            elif mod.isValidState(FittingModuleState.ACTIVE):
                mod.state = FittingModuleState.ACTIVE
            else:
                mod.state = FittingModuleState.ONLINE
        fit.calculateModifiedAttributes()
        return fit

    result = {"pyfa": version, "skills": 5, "fits": {}}
    for path in sorted(glob.glob(os.path.join(fits, "*.txt"))):
        fit = load(open(path, encoding="utf-8").read())
        a = fit.ship.getModifiedItemAttr
        mods = []
        for m in fit.modules:
            if m.item is None or m.item.group.name not in local or m.state != FittingModuleState.ACTIVE:
                continue
            cycle = m.rawCycleTime / 1000.0
            d = {
                "module": m.item.name,
                "cycle_s": cycle,
                "cap_per_cycle": m.getModifiedItemAttr("capacitorNeed") or 0.0,
                "reload_s": (m.reloadTime or 0) / 1000.0,
                "charges_per_load": m.numCharges,
            }
            attr = local[m.item.group.name]
            if attr:
                d["amount"] = m.getModifiedItemAttr(attr)
            elif m.charge is not None:
                d["cap_per_charge"] = m.charge.attributes["capacitorBonus"].value
            else:
                d["cap_per_charge"] = None  # a cap booster with no charge loaded
            mods.append(d)
        tank = fit.tank
        result["fits"][os.path.basename(path)] = {
            "ship": fit.ship.item.name,
            "shield": a("shieldCapacity"),
            "armor": a("armorHP"),
            "hull": a("hp"),
            "capacitor": a("capacitorCapacity"),
            "cap_recharge_s": a("rechargeRate") / 1000.0,
            "shield_recharge_s": a("shieldRechargeRate") / 1000.0,
            "passive_shield_peak": tank["passiveShield"],
            "shield_rep_hp_s": tank["shieldRepair"],
            "armor_rep_hp_s": tank["armorRepair"],
            "cap_stable": bool(fit.capStable),
            # Percent when stable, else seconds until empty.
            "cap_state": fit.capState,
            "modules": mods,
        }
    with open(out, "w", encoding="utf-8", newline="\n") as f:
        json.dump(result, f, indent=1)
        f.write("\n")


if __name__ == "__main__":
    main()
