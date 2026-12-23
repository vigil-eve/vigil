# Network: what Vigil asks, how often, and the limits it keeps

Every request goes through the Online features gate (`src-tauri/src/online.rs`), which also keeps
the services' limits for all of Vigil (`src-tauri/src/limits.rs`). What is sent and why is in
PRIVACY.md. Every request names Vigil: `Vigil/<version> (+https://github.com/vigil-eve; <contact>)`,
with gzip.

Rules checked on 2026-12-19 against:
- zKillboard: https://zkillboard.com/api/docs/ and https://zkillboard.com/llms.txt;
- ESI: developers.eveonline.com (best practices, rate limiting, overview);
- EVE-Scout: `https://api.eve-scout.com/ui/openapi.yaml`.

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
- `src-tauri/src/limits.rs`: the shared zKillboard queue and the shared ESI state, with their tests.
- Each caller keeps its own cache times: live.rs, local.rs, presence.rs, evescout.rs.
