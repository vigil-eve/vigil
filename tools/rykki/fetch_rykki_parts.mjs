// Runs extract_rykki.js (unchanged) in Node instead of a browser console, and saves its parts as
// P1.json..P8.json in the folder given. Used by tools/data_check.py and the weekly data check
// (.github/workflows/data-check.yml). Also writes source.json with the sheet's own "Updated at".
//
// Usage (from the repo root): node tools/rykki/fetch_rykki_parts.mjs <folder outside the repo>
// Needs Node 18 or later (fetch and crypto.subtle are built in).
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const out = process.argv[2];
if (!out) {
  console.error("usage: node tools/rykki/fetch_rykki_parts.mjs <folder>");
  process.exit(2);
}
const here = dirname(fileURLToPath(import.meta.url));
const code = readFileSync(join(here, "extract_rykki.js"), "utf8");

// The extractor is written for a browser console: top-level await and a `window` to leave its
// results on. Run it as the body of an async function, with a `window` of its own.
const window = {};
const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;
await new AsyncFunction("window", code)(window);

mkdirSync(out, { recursive: true });
for (const [k, v] of Object.entries(window.PARTS)) writeFileSync(join(out, `${k}.json`), v, "utf8");

// The sheet's own "Updated at" line (first row of the C1 tab), for the file's meta and the PR.
const KEY = code.match(/const KEY = '([^']+)'/)[1];
const c1 = await (await fetch(`https://docs.google.com/spreadsheets/d/e/${KEY}/pub?gid=0&single=true&output=tsv`)).text();
const m = c1.match(/Updated at:\s*([^\t\r\n]+)/);
let updatedAt = null;
if (m) {
  const d = new Date(m[1].replace(/\s*\(.*\)\s*$/, ""));
  updatedAt = isNaN(d) ? m[1].trim() : d.toISOString().replace(/\.\d{3}Z$/, "Z");
}
writeFileSync(join(out, "source.json"), JSON.stringify({ updatedAt }), "utf8");
console.log(`parts written to ${out}; sheet updated at ${updatedAt}`);
