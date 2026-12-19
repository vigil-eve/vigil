//! Optional EVE sign-in, per character ("Sign in for extras"; CLAUDE.md rule 7).
//!
//! Desktop PKCE flow (no client secret anywhere):
//! 1. Vigil makes a one-time code (`verifier`) and a random `state`, and opens EVE's login page
//!    in the user's browser with the code's hash and the fixed scopes.
//! 2. For that one sign-in only, Vigil listens on 127.0.0.1 at the callback port. It takes one
//!    `/callback` request whose `state` matches, then stops (or gives up after 5 minutes).
//! 3. The code is traded for tokens at login.eveonline.com. The access token is a JWT signed by
//!    CCP: its signature (CCP's published keys), issuer, audience and expiry are checked, and it
//!    names the character.
//! 4. The refresh token goes to the system's credential store (Windows Credential Manager),
//!    under the character's ID. Access tokens stay in memory. CCP may hand out a new refresh
//!    token on every refresh; the new one is stored each time.
//!
//! Settings keep only which character IDs are signed in (and their names), never a token.
//! Nothing here logs a URL, the client ID or a token.

use crate::online::{Client, NoAnswer, Why};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const AUTHORIZE: &str = "https://login.eveonline.com/v2/oauth/authorize";
const TOKEN: &str = "https://login.eveonline.com/v2/oauth/token";
const REVOKE: &str = "https://login.eveonline.com/v2/oauth/revoke";
const JWKS: &str = "https://login.eveonline.com/oauth/jwks";
const ISSUERS: [&str; 2] = ["login.eveonline.com", "https://login.eveonline.com"];

/// The only scopes Vigil asks for (CLAUDE.md rule 7). Never add one without the owner.
pub const SCOPES: [&str; 8] = [
    "esi-location.read_location.v1",
    "esi-location.read_ship_type.v1",
    "esi-location.read_online.v1",
    "esi-ui.write_waypoint.v1",
    "esi-characters.read_contacts.v1",
    "esi-corporations.read_contacts.v1",
    "esi-alliances.read_contacts.v1",
    "esi-universe.read_structures.v1",
];

/// How long Vigil waits for the browser to come back.
const WAIT: Duration = Duration::from_secs(5 * 60);
/// Refresh an access token this long before it runs out.
const EARLY: i64 = 60_000;
/// The credential store entry: one per character ID.
const VAULT_SERVICE: &str = "Vigil EVE sign-in";

// ---- configuration ------------------------------------------------------------------------------

/// `config/esi_sso.json`, read when Vigil is built (the client ID is not secret, but it is
/// kept out of the code and out of logs).
#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub client_id: String,
    pub callback_url: String,
}

const CONFIG_JSON: &str = include_str!("../../config/esi_sso.json");

impl Config {
    /// The built-in config; `None` while the client ID is still the placeholder.
    pub fn built_in() -> Option<Config> {
        Config::parse(CONFIG_JSON)
    }

    fn parse(json: &str) -> Option<Config> {
        let c: Config = serde_json::from_str(json).ok()?;
        let placeholder = c.client_id.trim().is_empty() || c.client_id.contains("PASTE");
        (!placeholder && c.port().is_some()).then_some(c)
    }

    /// The callback's port and path (`http://localhost:7781/callback` → 7781, "/callback").
    fn port(&self) -> Option<u16> {
        let rest = self.callback_url.strip_prefix("http://localhost:")?;
        rest.split('/').next()?.parse().ok()
    }

    fn path(&self) -> String {
        let rest = self.callback_url.strip_prefix("http://localhost:").unwrap_or("");
        rest.find('/').map_or("/".into(), |i| rest[i..].to_string())
    }
}

// ---- PKCE and the login page --------------------------------------------------------------------

/// 32 random bytes, as URL-safe base64 (43 characters).
fn random_text() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// The PKCE challenge for a verifier: SHA-256, URL-safe base64 without padding (RFC 7636).
pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Percent-encodes a query value (RFC 3986 unreserved characters kept).
fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Decodes `%XX` and `+` in a query value.
fn dec(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn form(fields: &[(&str, &str)]) -> String {
    fields.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&")
}

/// EVE's login page for this sign-in.
pub fn authorize_url(config: &Config, challenge: &str, state: &str) -> String {
    let scope = SCOPES.join(" ");
    format!(
        "{AUTHORIZE}?{}",
        form(&[
            ("response_type", "code"),
            ("redirect_uri", &config.callback_url),
            ("client_id", &config.client_id),
            ("scope", &scope),
            ("code_challenge", challenge),
            ("code_challenge_method", "S256"),
            ("state", state),
        ])
    )
}

// ---- the callback -------------------------------------------------------------------------------

/// What one request to the local listener was.
#[derive(Debug, PartialEq, Eq)]
pub enum Callback {
    /// EVE sent the code back, for the sign-in with this state.
    Code(String),
    /// The user said no on EVE's page (or EVE sent an error).
    Refused(String),
    /// A callback with the wrong or no state: not ours, ignored.
    Stranger,
    /// Something else (a favicon request, another path): ignored.
    Other,
}

/// Reads the request line (`GET /callback?code=…&state=… HTTP/1.1`).
pub fn read_callback(request_line: &str, path: &str, state: &str) -> Callback {
    let mut parts = request_line.split_whitespace();
    let (Some("GET"), Some(target)) = (parts.next(), parts.next()) else { return Callback::Other };
    let (p, query) = target.split_once('?').unwrap_or((target, ""));
    if p != path {
        return Callback::Other;
    }
    let q: HashMap<String, String> =
        query.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (dec(k), dec(v))).collect();
    if q.get("state").map(String::as_str) != Some(state) {
        return Callback::Stranger;
    }
    if let Some(code) = q.get("code").filter(|c| !c.is_empty()) {
        return Callback::Code(code.clone());
    }
    Callback::Refused(q.get("error_description").or(q.get("error")).cloned().unwrap_or_else(|| "no code".into()))
}

const PAGE_DONE: &str = "<!doctype html><meta charset=utf-8><title>Vigil</title>\
<body style=\"font:16px system-ui;background:#0b1114;color:#d9e4e7;padding:40px\">\
<h2>Vigil: signed in.</h2><p>You can close this tab and go back to EVE.</p>";
const PAGE_REFUSED: &str = "<!doctype html><meta charset=utf-8><title>Vigil</title>\
<body style=\"font:16px system-ui;background:#0b1114;color:#d9e4e7;padding:40px\">\
<h2>Vigil: not signed in.</h2><p>You can close this tab. Everything in Vigil works without sign-in.</p>";

fn answer(stream: &mut TcpStream, status: &str, body: &str) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
}

/// The first line of one HTTP request (reads at most 8 KB, waits at most 5 s).
fn request_line(stream: &mut TcpStream) -> Option<String> {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    while buf.len() < 8192 && !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let text = String::from_utf8_lossy(&buf);
    text.lines().next().map(str::to_owned)
}

/// Waits for EVE's callback on the local port. Gives up after `WAIT` or when `cancel` is set.
fn wait_for_code(listener: &TcpListener, path: &str, state: &str, cancel: &AtomicBool) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let until = Instant::now() + WAIT;
    while Instant::now() < until {
        if cancel.load(Ordering::SeqCst) {
            return Err("Sign-in cancelled.".into());
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let line = request_line(&mut stream).unwrap_or_default();
                match read_callback(&line, path, state) {
                    Callback::Code(code) => {
                        answer(&mut stream, "200 OK", PAGE_DONE);
                        return Ok(code);
                    }
                    Callback::Refused(why) => {
                        answer(&mut stream, "200 OK", PAGE_REFUSED);
                        return Err(format!("EVE did not sign in: {why}."));
                    }
                    Callback::Stranger => answer(&mut stream, "400 Bad Request", "Not this sign-in."),
                    Callback::Other => answer(&mut stream, "404 Not Found", ""),
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("No answer from the browser in 5 minutes.".into())
}

// ---- tokens -------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct TokenAnswer {
    access_token: String,
    expires_in: i64,
    refresh_token: Option<String>,
}

/// The claims Vigil reads from CCP's access token.
#[derive(Debug, Deserialize)]
pub struct Claims {
    /// "CHARACTER:EVE:<id>"
    pub sub: String,
    /// The character's name.
    pub name: String,
    pub aud: serde_json::Value,
}

impl Claims {
    pub fn character_id(&self) -> Option<u64> {
        self.sub.strip_prefix("CHARACTER:EVE:")?.parse().ok()
    }

    fn audience_has(&self, want: &str) -> bool {
        match &self.aud {
            serde_json::Value::String(s) => s == want,
            serde_json::Value::Array(a) => a.iter().any(|v| v.as_str() == Some(want)),
            _ => false,
        }
    }
}

/// Checks a token with a key: signature, expiry, issuer, and that it was given to this app.
pub fn verify_with(
    token: &str,
    key: &jsonwebtoken::DecodingKey,
    alg: jsonwebtoken::Algorithm,
    client_id: &str,
) -> Result<Claims, String> {
    let mut v = jsonwebtoken::Validation::new(alg);
    v.set_issuer(&ISSUERS);
    v.set_audience(&[client_id]);
    v.set_required_spec_claims(&["exp", "iss", "sub", "aud"]);
    let claims = jsonwebtoken::decode::<Claims>(token, key, &v).map_err(|e| format!("token check failed: {e}"))?.claims;
    if !claims.audience_has("EVE Online") || !claims.audience_has(client_id) {
        return Err("token check failed: audience".into());
    }
    if claims.character_id().is_none() {
        return Err("token check failed: not a character".into());
    }
    Ok(claims)
}

// ---- where refresh tokens live ------------------------------------------------------------------

/// The refresh tokens, by character ID. The real one is the system's credential store.
pub trait Vault: Send + Sync {
    fn get(&self, character_id: u64) -> Option<String>;
    fn set(&self, character_id: u64, token: &str) -> Result<(), String>;
    fn delete(&self, character_id: u64);
}

/// Windows Credential Manager (through `keyring`).
pub struct CredentialVault;

impl Vault for CredentialVault {
    fn get(&self, id: u64) -> Option<String> {
        keyring::Entry::new(VAULT_SERVICE, &id.to_string()).ok()?.get_password().ok()
    }
    fn set(&self, id: u64, token: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(VAULT_SERVICE, &id.to_string()).map_err(|e| e.to_string())?;
        entry.set_password(token).map_err(|e| e.to_string())
    }
    fn delete(&self, id: u64) {
        if let Ok(entry) = keyring::Entry::new(VAULT_SERVICE, &id.to_string()) {
            let _ = entry.delete_credential();
        }
    }
}

/// In memory, for tests.
#[cfg(test)]
#[derive(Default)]
pub struct MemoryVault(pub Mutex<HashMap<u64, String>>);

#[cfg(test)]
impl Vault for MemoryVault {
    fn get(&self, id: u64) -> Option<String> {
        self.0.lock().ok()?.get(&id).cloned()
    }
    fn set(&self, id: u64, token: &str) -> Result<(), String> {
        self.0.lock().map_err(|e| e.to_string())?.insert(id, token.to_owned());
        Ok(())
    }
    fn delete(&self, id: u64) {
        if let Ok(mut m) = self.0.lock() {
            m.remove(&id);
        }
    }
}

// ---- the sign-in state --------------------------------------------------------------------------

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// What the overlay's menu shows.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SsoView {
    /// False while the client ID is not set up in this build.
    pub available: bool,
    /// The sign-in waiting for the browser: the tile's character (as named in the logs).
    pub waiting_for: Option<String>,
    /// The last sign-in's outcome, in plain words.
    pub message: Option<String>,
}

/// A signed-in character's access token, in memory.
struct Access {
    token: String,
    until: i64,
}

pub struct Sso {
    config: Option<Config>,
    vault: Box<dyn Vault>,
    http: Option<Client>,
    access: Mutex<HashMap<u64, Access>>,
    jwks: Mutex<Option<jsonwebtoken::jwk::JwkSet>>,
    view: Mutex<SsoView>,
    cancel: AtomicBool,
}

/// Why no access token could be had.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessError {
    /// No token for this character in the credential store.
    NotSignedIn,
    /// EVE no longer accepts the token (revoked, or expired after long unused): sign in again.
    Refused,
    /// Network or server trouble: try again later.
    Failed(String),
}

/// A finished sign-in: who it was.
pub struct SignedIn {
    pub character_id: u64,
    pub name: String,
}

impl Sso {
    pub fn new(config: Option<Config>, vault: Box<dyn Vault>) -> Sso {
        let view = SsoView { available: config.is_some(), ..SsoView::default() };
        Sso {
            config,
            vault,
            http: Client::new(),
            access: Mutex::new(HashMap::new()),
            jwks: Mutex::new(None),
            view: Mutex::new(view),
            cancel: AtomicBool::new(false),
        }
    }

    pub fn view(&self) -> SsoView {
        self.view.lock().map(|v| v.clone()).unwrap_or_default()
    }

    fn set_view(&self, waiting_for: Option<String>, message: Option<String>) {
        if let Ok(mut v) = self.view.lock() {
            v.waiting_for = waiting_for;
            v.message = message;
        }
    }

    /// Starts a sign-in for `tile` (the character name the logs give). Returns false when one
    /// is already waiting or sign-in is not set up.
    pub fn begin(&self, tile: &str) -> bool {
        let Ok(mut v) = self.view.lock() else { return false };
        if self.config.is_none() || v.waiting_for.is_some() {
            return false;
        }
        v.waiting_for = Some(tile.to_owned());
        v.message = None;
        self.cancel.store(false, Ordering::SeqCst);
        true
    }

    /// Replaces the outcome line (empty: none).
    pub fn note(&self, message: String) {
        if let Ok(mut v) = self.view.lock() {
            v.message = (!message.is_empty()).then_some(message);
        }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// The whole sign-in, after `begin`: browser, callback, tokens, checks, credential store.
    /// `open` opens the login page in the user's browser. Blocks (run it on its own thread).
    pub fn run(&self, open: impl FnOnce(&str) -> Result<(), String>) -> Result<SignedIn, String> {
        let result = self.run_inner(open);
        let message = match &result {
            Ok(s) => Some(format!("{} is signed in.", s.name)),
            Err(e) => Some(e.clone()),
        };
        self.set_view(None, message);
        result
    }

    fn run_inner(&self, open: impl FnOnce(&str) -> Result<(), String>) -> Result<SignedIn, String> {
        let config = self.config.as_ref().ok_or("Sign-in is not set up in this build.")?;
        let port = config.port().ok_or("Sign-in is not set up in this build.")?;
        let listener = TcpListener::bind(("127.0.0.1", port))
            .map_err(|_| format!("Port {port} is busy: another program uses it. Close it and try again."))?;
        let verifier = random_text()?;
        let state = random_text()?;
        open(&authorize_url(config, &challenge(&verifier), &state)).map_err(|_| "Could not open the browser.".to_string())?;
        let code = wait_for_code(&listener, &config.path(), &state, &self.cancel)?;
        drop(listener);
        let answer = self.token_request(Why::Click, &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("client_id", &config.client_id),
            ("code_verifier", &verifier),
        ])?;
        let claims = self.verify(Why::Click, &answer.access_token)?;
        let id = claims.character_id().ok_or("token check failed")?;
        let refresh = answer.refresh_token.ok_or("EVE gave no refresh token.")?;
        self.vault.set(id, &refresh).map_err(|e| format!("Could not save to Credential Manager: {e}"))?;
        self.keep_access(id, answer.access_token, answer.expires_in);
        Ok(SignedIn { character_id: id, name: claims.name })
    }

    fn keep_access(&self, id: u64, token: String, expires_in: i64) {
        if let Ok(mut a) = self.access.lock() {
            a.insert(id, Access { token, until: now_ms() + expires_in * 1000 });
        }
    }

    /// Signing in is the pilot's click; refreshing a token is Vigil's own call (`why`).
    fn token_request(&self, why: Why, fields: &[(&str, &str)]) -> Result<TokenAnswer, String> {
        let r = self
            .http
            .as_ref()
            .ok_or(NoAnswer::Failed)
            .and_then(|h| h.post(TOKEN).header("Content-Type", "application/x-www-form-urlencoded").body(form(fields)).send(why))
            .map_err(|e| match e {
                NoAnswer::Off => "Online features are off.".to_string(),
                NoAnswer::Failed | NoAnswer::Busy => "Could not reach EVE's login server.".to_string(),
            })?;
        if !r.ok() {
            return Err(format!("EVE's login server said no ({}).", r.status));
        }
        // (A 400 on a refresh means EVE no longer accepts the token: see `access_token`.)
        serde_json::from_str(&r.body).map_err(|_| "EVE's login server sent something unexpected.".to_string())
    }

    /// Checks a token against CCP's published keys (fetched once; again for an unknown key).
    fn verify(&self, why: Why, token: &str) -> Result<Claims, String> {
        let config = self.config.as_ref().ok_or("not set up")?;
        let header = jsonwebtoken::decode_header(token).map_err(|e| format!("token check failed: {e}"))?;
        let kid = header.kid.ok_or("token check failed: no key id")?;
        for fresh in [false, true] {
            let mut jwks = self.jwks.lock().map_err(|e| e.to_string())?;
            if fresh || jwks.is_none() {
                let set: jsonwebtoken::jwk::JwkSet = self
                    .http
                    .as_ref()
                    .and_then(|h| h.get(JWKS).send(why).ok())
                    .filter(|r| r.ok())
                    .and_then(|r| serde_json::from_str(&r.body).ok())
                    .ok_or("Could not get EVE's token keys.")?;
                *jwks = Some(set);
            }
            if let Some(jwk) = jwks.as_ref().and_then(|s| s.find(&kid)) {
                let key = jsonwebtoken::DecodingKey::from_jwk(jwk).map_err(|e| format!("token check failed: {e}"))?;
                return verify_with(token, &key, header.alg, &config.client_id);
            }
        }
        Err("token check failed: unknown key".into())
    }

    /// A valid access token for a signed-in character, refreshed when it runs out.
    pub fn access_token(&self, id: u64) -> Result<String, AccessError> {
        if let Some(a) = self.access.lock().map_err(|e| AccessError::Failed(e.to_string()))?.get(&id) {
            if now_ms() < a.until - EARLY {
                return Ok(a.token.clone());
            }
        }
        let config = self.config.as_ref().ok_or(AccessError::NotSignedIn)?;
        let refresh = self.vault.get(id).ok_or(AccessError::NotSignedIn)?;
        let answer = self
            .token_request(Why::Background, &[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", &config.client_id)])
            .map_err(|e| if e.contains("(400)") || e.contains("(401)") { AccessError::Refused } else { AccessError::Failed(e) })?;
        let claims = self.verify(Why::Background, &answer.access_token).map_err(AccessError::Failed)?;
        if claims.character_id() != Some(id) {
            return Err(AccessError::Refused);
        }
        if let Some(new) = answer.refresh_token.filter(|r| *r != refresh) {
            self.vault.set(id, &new).map_err(AccessError::Failed)?;
        }
        let token = answer.access_token.clone();
        self.keep_access(id, answer.access_token, answer.expires_in);
        Ok(token)
    }

    /// Drops the in-memory access token (ESI said it is not valid): the next call refreshes.
    pub fn drop_access(&self, id: u64) {
        if let Ok(mut a) = self.access.lock() {
            a.remove(&id);
        }
    }

    /// Forgets a character whose token EVE no longer accepts (no call to CCP).
    pub fn forget(&self, id: u64) {
        self.vault.delete(id);
        self.drop_access(id);
    }

    /// Signs a character out: tells CCP to drop the token, and forgets it here.
    pub fn sign_out(&self, id: u64) {
        if let (Some(config), Some(refresh), Some(http)) = (self.config.as_ref(), self.vault.get(id), self.http.as_ref()) {
            let _ = http
                .post(REVOKE)
                .header("Content-Type", "application/x-www-form-urlencoded")
                .body(form(&[("token_type_hint", "refresh_token"), ("token", &refresh), ("client_id", &config.client_id)]))
                .send(Why::Click);
        }
        self.vault.delete(id);
        if let Ok(mut a) = self.access.lock() {
            a.remove(&id);
        }
    }

    /// Whether the credential store still holds this character's token.
    pub fn has_token(&self, id: u64) -> bool {
        self.vault.get(id).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header};

    #[test]
    fn pkce_challenge_matches_rfc_7636() {
        // RFC 7636, appendix B.
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        let v = random_text().unwrap();
        assert_eq!(v.len(), 43);
        assert_ne!(v, random_text().unwrap());
    }

    #[test]
    fn config_placeholder_means_not_set_up() {
        assert!(Config::parse(r#"{"client_id": "PASTE-CLIENT-ID-HERE", "callback_url": "http://localhost:7781/callback"}"#).is_none());
        let c = Config::parse(r#"{"client_id": "abc123", "callback_url": "http://localhost:7781/callback"}"#).unwrap();
        assert_eq!((c.port(), c.path().as_str()), (Some(7781), "/callback"));
    }

    #[test]
    fn login_url_has_the_fixed_scopes_and_pkce() {
        let c = Config { client_id: "abc123".into(), callback_url: "http://localhost:7781/callback".into() };
        let url = authorize_url(&c, "CHAL", "STATE");
        assert!(url.starts_with("https://login.eveonline.com/v2/oauth/authorize?response_type=code&"));
        assert!(url.contains("redirect_uri=http%3A%2F%2Flocalhost%3A7781%2Fcallback"));
        assert!(url.contains("code_challenge=CHAL&code_challenge_method=S256&state=STATE"));
        assert!(url.contains(&format!("scope={}", SCOPES.join("%20"))));
        assert!(!url.contains("secret"));
    }

    #[test]
    fn callback_lines() {
        let read = |line| read_callback(line, "/callback", "S1");
        assert_eq!(read("GET /callback?code=abc%2Fd&state=S1 HTTP/1.1"), Callback::Code("abc/d".into()));
        assert_eq!(read("GET /callback?state=S1&code=xyz HTTP/1.1"), Callback::Code("xyz".into()));
        assert_eq!(read("GET /callback?code=abc&state=S2 HTTP/1.1"), Callback::Stranger, "wrong state");
        assert_eq!(read("GET /callback?code=abc HTTP/1.1"), Callback::Stranger, "no state");
        assert_eq!(
            read("GET /callback?error=access_denied&error_description=User+cancelled&state=S1 HTTP/1.1"),
            Callback::Refused("User cancelled".into())
        );
        assert_eq!(read("GET /favicon.ico HTTP/1.1"), Callback::Other);
        assert_eq!(read("POST /callback?code=abc&state=S1 HTTP/1.1"), Callback::Other);
        assert_eq!(read(""), Callback::Other);
    }

    #[test]
    fn the_callback_listener_takes_one_matching_request() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let cancel = AtomicBool::new(false);
        let browser = std::thread::spawn(move || {
            let send = |line: &str| {
                let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
                s.write_all(format!("{line}\r\nHost: localhost\r\n\r\n").as_bytes()).unwrap();
                let mut reply = String::new();
                let _ = s.read_to_string(&mut reply);
                reply
            };
            let a = send("GET /favicon.ico HTTP/1.1");
            let b = send("GET /callback?code=evil&state=nope HTTP/1.1");
            let c = send("GET /callback?code=good&state=S1 HTTP/1.1");
            (a, b, c)
        });
        let code = wait_for_code(&listener, "/callback", "S1", &cancel);
        let (a, b, c) = browser.join().unwrap();
        assert_eq!(code, Ok("good".into()));
        assert!(a.starts_with("HTTP/1.1 404") && b.starts_with("HTTP/1.1 400") && c.contains("signed in"));
    }

    #[derive(Serialize)]
    struct TestClaims<'a> {
        sub: &'a str,
        name: &'a str,
        aud: serde_json::Value,
        iss: &'a str,
        exp: u64,
    }

    fn token(claims: &TestClaims) -> String {
        jsonwebtoken::encode(&Header::new(Algorithm::HS256), claims, &EncodingKey::from_secret(b"test").unwrap()).unwrap()
    }

    #[test]
    fn token_checks() {
        let key = DecodingKey::from_secret(b"test").unwrap();
        let exp = (now_ms() / 1000 + 600) as u64;
        let good = TestClaims {
            sub: "CHARACTER:EVE:90000001",
            name: "Test Pilot Alpha",
            aud: serde_json::json!(["abc123", "EVE Online"]),
            iss: "https://login.eveonline.com",
            exp,
        };
        let c = verify_with(&token(&good), &key, Algorithm::HS256, "abc123").unwrap();
        assert_eq!((c.character_id(), c.name.as_str()), (Some(90000001), "Test Pilot Alpha"));

        let other_app = TestClaims { aud: serde_json::json!(["other", "EVE Online"]), ..good };
        assert!(verify_with(&token(&other_app), &key, Algorithm::HS256, "abc123").is_err());
        let old = TestClaims { exp: 1_000_000, aud: serde_json::json!(["abc123", "EVE Online"]), ..other_app };
        assert!(verify_with(&token(&old), &key, Algorithm::HS256, "abc123").is_err(), "expired");
        let issuer = TestClaims { exp, iss: "https://evil.example", ..old };
        assert!(verify_with(&token(&issuer), &key, Algorithm::HS256, "abc123").is_err(), "issuer");
        let not_char = TestClaims { iss: "login.eveonline.com", sub: "CORPORATION:EVE:1", ..issuer };
        assert!(verify_with(&token(&not_char), &key, Algorithm::HS256, "abc123").is_err(), "not a character");
        let ok = TestClaims { sub: "CHARACTER:EVE:5", ..not_char };
        assert!(verify_with(&token(&ok), &DecodingKey::from_secret(b"wrong").unwrap(), Algorithm::HS256, "abc123").is_err(), "signature");
    }

    #[test]
    fn one_sign_in_at_a_time_and_not_without_a_client_id() {
        let off = Sso::new(None, Box::new(MemoryVault::default()));
        assert!(!off.begin("Test Pilot Alpha"));
        assert!(!off.view().available);
        let config = Config { client_id: "abc123".into(), callback_url: "http://localhost:7781/callback".into() };
        let on = Sso::new(Some(config), Box::new(MemoryVault::default()));
        assert!(on.begin("Test Pilot Alpha"));
        assert!(!on.begin("Test Pilot Bravo"));
        assert_eq!(on.view().waiting_for.as_deref(), Some("Test Pilot Alpha"));
    }

    #[test]
    fn memory_vault() {
        let v = MemoryVault::default();
        v.set(1, "r1").unwrap();
        assert_eq!(v.get(1).as_deref(), Some("r1"));
        v.delete(1);
        assert!(v.get(1).is_none());
    }
}
