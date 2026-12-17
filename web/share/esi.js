// EVE's public ESI: the only place this page asks anything.

const WHO = "Vigil share viewer (+https://github.com/vigil-eve/vigil)";

/** ESI asks clients to stop for a while. */
export class Busy extends Error {}

/** Asks ESI; gives the answer's JSON, or null when ESI does not know (404). Throws Busy when
 *  ESI asks to slow down, and an Error when it cannot be reached. `body`: a list, sent as POST. */
export async function esi(path, body, ask = fetch) {
  const headers = { "X-User-Agent": WHO };
  if (body) headers["Content-Type"] = "application/json";
  const r = await ask(`https://esi.evetech.net${path}`, {
    method: body ? "POST" : "GET",
    headers,
    body: body && JSON.stringify(body),
    credentials: "omit",
    referrerPolicy: "no-referrer",
  });
  if (r.status === 404) return null;
  const left = r.headers?.get("x-esi-error-limit-remain");
  if (r.status === 420 || r.status === 429 || (left != null && Number(left) <= 10)) throw new Busy("ESI is busy");
  if (!r.ok) throw new Error(`ESI answered ${r.status}`);
  return r.json();
}
