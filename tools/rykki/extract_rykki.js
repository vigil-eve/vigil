// Extracts Vigil's site data from Rykki's Guide 1.5, maintained by Grubu (published Google Sheet).
// Run in a browser tab on https://docs.google.com/spreadsheets/d/e/<KEY>/pubhtml (same origin), e.g. in the DevTools console.
// Produces window.PARTS.P1..P8 (JSON strings) with a SHA-256 prefix each; save them as P1.json..P8.json in a folder outside the repo,
// check the prefixes (sha256sum), then run: python tools/rykki/build_rykki_sites.py <that folder> && python tools/rykki/verify_rykki_sites.py
// Tab IDs (gid) as of 2026-12-08; if the sheet changes, read them from the pubhtml source: items.push({name: "...", gid: "..."}).
const KEY = '2PACX-1vSaCHnBRDw8Ki6nuamMzQv3InN978Zh7F6RcwlYdJHnlQkDrrdz5zrG3Of_8eoyxeqJimMHt9-7GjLn';
const GIDS = {C1: 0, C2: 152271063, C3: 1157002677, C4: 2012494173, C5: 124062662, C6: 1314849064,
  Gas: 141191379, Ore: 1259304327, Drifter: 1813193533, Avenger: 1160985461};
const tsv = {};
for (const [k, v] of Object.entries(GIDS))
  tsv[k] = await (await fetch(`https://docs.google.com/spreadsheets/d/e/${KEY}/pub?gid=${v}&single=true&output=tsv`)).text();

const num = v => { if (v == null) return null; v = String(v).trim(); if (v === '') return null; const n = Number(v.replace(/[$,%]/g, '')); return isNaN(n) ? v : n; };
const SIG = /^(Relic Signature|Data Signature|Anomaly|Gas Signature|Ore Signature|Combat Signature|Unrated.*|.*Signature)$/;
const sleepers = {}, conflicts = [];
const rowsOf = k => tsv[k].split('\n').map(l => l.replace(/\r$/, '').split('\t'));
function addSleeper(r, H) {
  const name = r[H.Sleeper].trim();
  const st = [r[H.Class], num(r[H.Scram]), num(r[H.Web]), num(r[H.Neut]), num(r[H.RRep]), num(r[H.Sig]), num(r[H.Speed]),
    num(r[H.Distance]), num(r[H.Velocity]), num(r[H.DPS]), num(r[H.Alpha]), num(r[H.EHP])];
  if (sleepers[name] && JSON.stringify(sleepers[name]) !== JSON.stringify(st)) conflicts.push(name); else sleepers[name] = st;
  return name;
}
function parse(k) {
  const R = rowsOf(k); const sites = []; let cur = null, H = null, wave = null, mode = null;
  for (let i = 0; i < R.length; i++) {
    const r = R[i]; const c1 = (r[1] || '').trim();
    if (SIG.test(c1) && i > 0) { cur = {name: (R[i - 1][1] || '').trim(), sig: c1, waves: [], res: []}; const bl = r.findIndex(x => x.trim() === 'Blue Loot'); cur.blueLoot = num(r[bl + 1]); sites.push(cur); continue; }
    if (!cur) continue;
    if (r.some(x => x.trim() === 'Qty')) { H = {}; r.forEach((x, j) => { x = x.trim(); if (x && !(x in H)) H[x] = j; }); const ie = r.findIndex(x => x.trim() === 'ISK/EHP'); cur.iskPerEhp = num(r[ie + 1]); continue; }
    if (/^(Wave|Defenders)/.test(c1)) {
      const t = r.slice(2).map(x => x.replace(/[‎‏]/g, '').trim()).filter(x => x && isNaN(Number(x.replace(/[,$%]/g, ''))));
      wave = {label: c1, note: /^Wave/.test(c1) && t.length ? t.join(' ') : '', eff: [num(r[H.Scram]) || 0, num(r[H.Web]) || 0, num(r[H.Neut]) || 0, num(r[H.RRep]) || 0],
        dps: num(r[H.DPS]), alpha: num(r[H.Alpha]), ehp: num(r[H.EHP]), rows: []};
      cur.waves.push(wave); mode = 'w'; continue;
    }
    if (/^(Gas|Ore)$/.test(c1)) { mode = 'res'; continue; }
    if (mode === 'w' && H && (r[H.Sleeper] || '').trim() && num(r[H.Qty]) != null) {
      const row = [num(r[H.Qty]), addSleeper(r, H)]; if (c1) row.push(c1); wave.rows.push(row);
      const gv = r.findIndex(x => /^(Gas|Ore) Value$/.test(x.trim())); if (gv >= 0) cur.value = num(r[gv + 1]); continue;
    }
    if (mode === 'res' && (r[3] || '').trim()) { const u = num(r[4]); if (u) cur.res.push([r[3].trim(), u, num(r[5]), num(r[6]), num(r[7])]); }
  }
  return sites;
}
function boss(k) {
  const R = rowsOf(k); const out = []; const notes = []; let cur = null;
  for (let i = 0; i < R.length; i++) {
    const r = R[i]; const c1 = (r[1] || '').trim();
    if (r.findIndex(x => x.trim() === 'Qty') >= 0) {
      const H = {}; r.forEach((x, j) => { x = x.trim(); if (x && !(x in H)) H[x] = j; }); const d = R[i + 1]; const bl = r.findIndex(x => x.trim() === 'Blue Loot');
      cur = {name: d[1].trim(), qty: num(d[H.Qty]), cls: d[H.Class].trim(), scram: num(d[H.Scram]), web: num(d[H.Web]), neut: num(d[H.Neut]), rrep: num(d[H.RRep]),
        sig: num(d[H.Sig]), speed: num(d[H.Speed]), orbitDistance: num(d[H.Distance]), orbitVelocity: num(d[H.Velocity]), dps: num(d[H.DPS]), blueLoot: num(r[bl + 1]),
        iskPerEhpMin: num(d[d.findIndex(x => x.trim() === 'ISK/EHP Min') + 1]), iskPerEhpMax: num(R[i + 2][R[i + 2].findIndex(x => x.trim() === 'ISK/EHP Max') + 1]), layers: {}, notes: []};
      out.push(cur); continue;
    }
    if (cur && /^(Shield|Armor|Structure)$/.test(c1)) { cur.layers[c1] = {hp: num(r[2]), resist: {em: num(r[4]), exp: num(r[5]), kin: num(r[6]), therm: num(r[7])}, ehpMin: num(r[8]), ehpMax: num(r[10])}; continue; }
    if (cur && !c1 && typeof num(r[8]) === 'number' && num(r[10]) != null && Object.keys(cur.layers).length) { cur.ehpMin = num(r[8]); cur.ehpMax = num(r[10]); continue; }
    const nIdx = r.findIndex(x => x.trim() === 'Note:'); if (cur && nIdx >= 0) cur.notes.push(r[nIdx + 1].trim());
    if (!cur) { const t = r.map(x => x.trim()).filter(Boolean); if (t.length === 1 && t[0].length > 30) notes.push(t[0]); }
  }
  return {notes, ships: out};
}
const OUT = {}; for (const k of ['C1', 'C2', 'C3', 'C4', 'C5', 'C6', 'Gas', 'Ore']) OUT[k] = parse(k);
const pack = {}; for (const [k, v] of Object.entries(OUT)) pack[k] = v.map(s => {
  const a = [s.name, s.sig, s.blueLoot, s.iskPerEhp, s.value ?? null, s.waves.map(w => [w.label, w.note || '', w.eff, w.dps, w.alpha, w.ehp, w.rows])];
  if (s.res.length) a.push(s.res); return a; });
const parts = {P1: {sleepers}, P2: {C1: pack.C1, C2: pack.C2}, P3: {C3: pack.C3, C4: pack.C4}, P4: {C5: pack.C5}, P5: {C6: pack.C6},
  P6: {Gas: pack.Gas}, P7: {Ore: pack.Ore}, P8: {Drifter: boss('Drifter'), Avenger: boss('Avenger')}};
const h = async t => Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(t)))).map(b => b.toString(16).padStart(2, '0')).join('').slice(0, 12);
window.PARTS = {}; const info = {conflicts};
for (const [k, v] of Object.entries(parts)) { const s = JSON.stringify(v); window.PARTS[k] = s; info[k] = s.length + ' sha256 ' + (await h(s)); }
console.log(info);
