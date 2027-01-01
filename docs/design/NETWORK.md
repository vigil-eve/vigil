# Network: what Vigil asks, how often, and the limits it keeps

Every request goes through the Online features gate (`src-tauri/src/online.rs`), which also keeps
the services' limits for all of Vigil (`src-tauri/src/limits.rs`). What is sent and why is in
PRIVACY.md. Every request names Vigil: `Vigil/<version> (+https://github.com/vigil-eve; <contact>)`,
with gzip.

Rules checked on 2026-12-19 against:
- zKillboard: https://zkillboard.com/api/docs/ and https://zkillboard.com/llms.txt;
- ESI: developers.eveonline.com (best practices, rate limiting, overview);
- EVE-Scout: `https://api.eve-scout.com/ui/openapi.yaml`;
- R2Z2 (zKillboard's live feed): the archives section of https://zkillboard.com/api/api.json and
  https://zkillboard.com/llms.txt (checked 2027-01-01).

Check them again before changing anything here.

## zKillboard

| What | Who asks | How often |
|---|---|---|
| `/api/kills/solarSystemID/{id}/pastSeconds/7200/`: where the pilot's characters are (threat level) | live.rs | Kept for the answer's `max-age` |
| `/api/kills/solarSystemID/{id}/pastSeconds/3600/`: route systems with kills (route safety, at most 10) | live.rs | Kept for the answer's `max-age` |
| `/api/kills/solarSystemID/{id}/pastSeconds/21600/`: J-space systems on a path | live.rs | Kept for the answer's `max-age` |
| `/api/stats/corporationID/{id}/`: corporations in the threat level | live.rs | Kept for the answer's `max-age` |
| `/api/stats/characterID/{id}/`: the first 50 pilots of a copied Local, never the pilot's own or their corp/alliance mates | local.rs | Kept for the answer's `max-age` |

- **Cache:** every answer is kept for its `Cache-Control: max-age`, 1 hour when absent, never less
  than 10 minutes. Real answers carry `max-age=3600` and come from Cloudflare's cache: asking again
  within the hour gives the same data. A failure is asked again after 5 minutes.
- **One queue for all of Vigil:** one request at a time, never in parallel. A request starts only
  when the last one has ended **and** the gap has passed since the last one **started** (owner,
  2026-12-23; before, the gap counted from the end): 2 s for the travel window's requests, 0.5 s
  for a Local copy (owner, 2026-12-20, down from 1 s). Each request then costs the gap or the
  answer time, whichever is longer. A Local of 50 new pilots fills in in about 25 s. While a Local
  is being looked up, the travel window's requests wait until it is done (they need 2 s between
  starts).
- **ESI does not hold zKillboard back:** a Local's tickers are asked on a second thread while
  zKillboard goes on.
- **429:** one shared pause for its `Retry-After` (60 s when absent, no cap). Nothing is sent until
  it ends; Local's pilots stay "Waiting" meanwhile, and the lookup wakes when the queue says the
  next request may start (checking at least every second for a newer copy).
- **Errors in a 200:** an answer with a JSON `error` field is a failure.
- API paths end with a slash. zKillboard publishes no thresholds and may change them without
  notice: these limits are kept even when nothing goes wrong.

## R2Z2: zKillboard's live feed

Owner, 2027-01-01. So a kill in a system a character is in reaches the threat level within seconds
of reaching zKillboard, instead of after the system query's hour (r2z2.rs).

| What | Who asks | How often |
|---|---|---|
| `r2z2.zkillboard.com/ephemeral/sequence.json`: the pointer | r2z2.rs | At start without a recent position, when lost, after a long backlog; at most every 5 minutes |
| `r2z2.zkillboard.com/ephemeral/{sequence}.json`: one kill per file | r2z2.rs | In order, one at a time: 0.2 s apart while catching up; at the live edge, see below |

- **When:** only while an EVE client runs, a character's system is known, Online features is on,
  and the overlay has not stepped aside for 5 minutes.
- **Files:** read one, add 1, read the next, 5 a second at most (R2Z2 allows 15). Each holds the
  ESI killmail and zKillboard's `zkb` (the same record as the system query's), its upload time and
  sequence number. Measured 2027-01-01: about 720 bytes gzipped, about 20 kills a minute, so some
  1,500 to 2,500 requests and 2 to 4 MB an hour with the waits and headers. Files are kept at least
  24 hours.
- **The live edge (404):** wait 6 s and ask for the **same** number again, ×1.5 each time up to
  30 s; never skip ahead or go back to the pointer for it.
- **Start:** from the saved position (`r2z2.json` next to the settings, written every minute, when
  reading stops and when Vigil quits) if it is under 10 minutes old; else the pointer, once. The
  pointer lags (it moves every 51 kills and comes from Cloudflare's cache), so a start from it is
  a minute or three behind and catches up in seconds.
- **Backlog:** 300 files in a row uploaded more than 10 minutes ago: start again from the pointer
  instead of catching up.
- **Lost:** 10 minutes without a new file: the pointer again (at most every 5 minutes), going on
  from the newer of the two numbers.
- **Failure** (no answer, or a status other than 200, 404 and 429): 10 s, doubling up to 10 min.
  A file that cannot be read is skipped.
- **429 (`temporarily_blocked`):** every R2Z2 request stops for its `Retry-After` or the backoff,
  whichever is longer: 10 minutes, doubling up to an hour (limits.rs).
- **Apart from the zKillboard API queue:** another host (`r2z2.zkillboard.com`, its own entry in
  `online::HOSTS`) and its own state in limits.rs. Reading the feed never waits for, slows or
  pauses Local, the travel window, route kills or corporation stats, and a block on one does not
  touch the other.
- **Filter:** only kills in a system a character is in are kept, in memory, for the threat level's
  2 hours, one entry per killmail ID (a reprocessed kill under a new number counts once). Every
  other kill is dropped at once: not stored, not logged.
- Kills reach zKillboard a few minutes after they happen (about 4 minutes in the middle,
  measured 2027-01-01); the feed adds seconds on top.

## ESI

| What | Who asks | How often |
|---|---|---|
| `/universe/system_kills`, `/universe/system_jumps` | live.rs | At `Expires`, with the ETag (304: unchanged) |
| `/corporations/{id}/`, `/alliances/{id}/`: names and tickers | live.rs, local.rs | At `Expires`, with the ETag |
| `/universe/ids/`, `/characters/affiliation/`, `/universe/names/` (POST): a copied Local | local.rs | When Local is copied; kept 10 minutes |
| `/characters/{id}/online/`, `/location/`, `/ship/` (signed in) | presence.rs | 60 s, 10 s, 10 s while the client runs |
| `/characters/{id}/`, contacts (character, corporation, alliance), stations, structures | presence.rs | 1 hour, 5 minutes, once, 1 hour |
| `/ui/autopilot/waypoint/` (POST, signed in) | main.rs | When a route is set or changed |

- **One shared state for all of Vigil** (ESI counts per IP, or per application and character):
  - **Error limit:** fewer than 20 errors left (`X-ESI-Error-Limit-Remain`), or a 420: all of ESI
    waits until the error window resets (`X-ESI-Error-Limit-Reset`, 60 s when absent).
  - **429:** the route's rate-limit group (`X-Ratelimit-Group`, learnt from earlier answers)
    waits its `Retry-After` (60 s when absent); all of ESI waits when the group is not known.
  - **Few tokens left:** when `X-Ratelimit-Remaining` is at most a tenth of the bucket
    (`X-Ratelimit-Limit`, for example `150/15m`), that group is slowed to one request per
    window / tokens until tokens come back.
  - A held-back request is not sent: it is asked again later, never at once in a loop.
- **Compatibility date:** every ESI request carries `X-Compatibility-Date: 2020-01-01`
  (`online::ESI_COMPATIBILITY_DATE`). Before 0.1.3 Vigil sent none, which ESI answers as
  2020-01-01: that is the behaviour Vigil was built and tested on. Newer dates change some answers
  (for example `/corporations/{id}/` gains fields). Move the date only on purpose: read ESI's
  changes for every route above, test, then bump it in one commit.
- Bulk lookups use the POST routes (500 names, 1000 IDs a request).

## EVE-Scout

| What | Who asks | How often |
|---|---|---|
| `/v2/public/signatures`: Thera and Turnur connections | evescout.rs | Only while a destination is set: the answer's `max-age` (5 minutes today, at least 1 minute) |

- Public endpoints may be used by third-party tools; no published rate limit.
- Sends the last ETag (`If-None-Match`); 304 keeps the list.
- **429:** waits its `Retry-After` (60 s when absent). A failure waits a minute.
- Contact: Sky Diamond (listed in the OpenAPI file).

## GitHub (updates)

`releases/latest/download/latest.json` at start (after about 5 s) and every 4 hours; the installer
only when it is newer (updater.rs).

## The zKillboard window

Not a request Vigil makes: the zKillboard window (ZKILL_WINDOW.md) is a web page the pilot opens
with a click, like a browser tab. It loads zkillboard.com and whatever that page loads itself,
outside these limits and outside the Online features gate (CLAUDE.md rule 13: started by a click).

## The share page

`web/share/` calls ESI from the browser (names only), with an `X-User-Agent` header. It is a
separate page, outside this app's limits.

## Where it lives

- `src-tauri/src/online.rs`: the gate, the User-Agent, the compatibility date, and where every
  request passes the limits.
- `src-tauri/src/limits.rs`: the shared zKillboard queue, the shared ESI state and R2Z2's block
  state, with their tests.
- `src-tauri/src/r2z2.rs`: the live feed's reader (schedule, position, filter).
- Each caller keeps its own cache times: live.rs, local.rs, presence.rs, evescout.rs, r2z2.rs.
