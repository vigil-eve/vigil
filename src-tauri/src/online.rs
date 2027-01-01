//! The Online features gate (docs/design/SETTINGS.md, "Online features"; PRIVACY.md): the only
//! place in Vigil that makes a network request. Every request goes through `Client`, which
//! refuses:
//! - a request Vigil makes by itself (`Why::Background`) while the switch is off;
//! - any address whose host is not in `HOSTS`. Each of them is in PRIVACY.md.
//!
//! A new call needs the owner's OK, a PRIVACY.md entry and a test (CLAUDE.md). The tests below
//! fail if an HTTP client is used anywhere else.
//!
//! `send` also keeps the services' limits for all of Vigil (limits.rs, docs/design/NETWORK.md):
//! zKillboard one request at a time and spaced out, ESI's shared pauses, and ESI's
//! compatibility date on every ESI request.

use crate::limits;
use reqwest::blocking::{RequestBuilder, Response};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// How Vigil names itself to the services it asks (ESI and zKillboard want a contact).
pub const USER_AGENT: &str = concat!("Vigil/", env!("CARGO_PKG_VERSION"), " (+https://github.com/vigil-eve; flailleeve@gmail.com)");

/// The only hosts Vigil talks to, over https (`*`: any name before the rest). GitHub serves
/// the updates: github.com sends on to its file servers, on githubusercontent.com.
/// zKillboard's live feed is on its own name, r2z2.zkillboard.com (not covered by "zkillboard.com").
pub const HOSTS: [&str; 7] = [
    "esi.evetech.net",
    "zkillboard.com",
    "r2z2.zkillboard.com",
    "api.eve-scout.com",
    "login.eveonline.com",
    "github.com",
    "*.githubusercontent.com",
];
/// The ESI behaviour Vigil was built and tested against (`X-Compatibility-Date`). Before 0.1.3
/// Vigil sent none, which ESI answers as 2020-01-01. Move it on purpose only, after checking
/// ESI's changes for every route Vigil asks (docs/design/NETWORK.md).
pub const ESI_COMPATIBILITY_DATE: &str = "2020-01-01";
const ESI_HOST: &str = "esi.evetech.net";
const ZKILL_HOST: &str = "zkillboard.com";
const R2Z2_HOST: &str = "r2z2.zkillboard.com";
/// A whole download may take this long.
const FILE_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// Who asked for a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Vigil itself: refused while the switch is off.
    Background,
    /// The pilot, with a click, at that moment (signing in or out with EVE): not gated.
    Click,
}

/// Why there is no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoAnswer {
    /// The switch is off: nothing was sent, or the answer was thrown away.
    Off,
    /// Network trouble, or an address that is not allowed.
    Failed,
    /// Not sent: the service asked Vigil to wait (zKillboard's 429, ESI's limits). Ask again
    /// later; nothing went out.
    Busy,
}

/// The switch. Off until the settings are read, so nothing can go out before that.
pub struct Gate(AtomicBool);

static GATE: Gate = Gate::new();

impl Gate {
    pub const fn new() -> Gate {
        Gate(AtomicBool::new(false))
    }

    pub fn set(&self, on: bool) {
        self.0.store(on, Ordering::SeqCst);
    }

    pub fn on(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    fn lets(&self, why: Why) -> bool {
        why == Why::Click || self.on()
    }
}

/// Follows the setting.
pub fn set(on: bool) {
    GATE.set(on);
}

/// Online features are on.
pub fn on() -> bool {
    GATE.on()
}

fn allowed(url: &reqwest::Url) -> bool {
    url.scheme() == "https" && url.host_str().is_some_and(|h| HOSTS.iter().any(|p| p.strip_prefix('*').map_or(h == *p, |end| h.ends_with(end))))
}

/// The HTTP client every part of Vigil uses.
pub struct Client {
    http: reqwest::blocking::Client,
    gate: &'static Gate,
    allowed: fn(&reqwest::Url) -> bool,
}

impl Client {
    pub fn new() -> Option<Client> {
        Client::with(&GATE, allowed)
    }

    fn with(gate: &'static Gate, allowed: fn(&reqwest::Url) -> bool) -> Option<Client> {
        let redirects = reqwest::redirect::Policy::custom(move |a| {
            if a.previous().len() < 10 && allowed(a.url()) { a.follow() } else { a.stop() }
        });
        let http = reqwest::blocking::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(20))
            .redirect(redirects)
            .build()
            .ok()?;
        Some(Client { http, gate, allowed })
    }

    pub fn get(&self, url: impl AsRef<str>) -> Request<'_> {
        Request { client: self, builder: self.http.get(url.as_ref()), gap: limits::ZKILL_GAP }
    }

    pub fn post(&self, url: impl AsRef<str>) -> Request<'_> {
        Request { client: self, builder: self.http.post(url.as_ref()), gap: limits::ZKILL_GAP }
    }
}

pub struct Request<'a> {
    client: &'a Client,
    builder: RequestBuilder,
    /// zKillboard: least time since the last zKillboard request started (ms).
    gap: i64,
}

/// Which service's limits a request is under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Service {
    Esi,
    Zkill,
    /// zKillboard's live feed: its own state, never the zKillboard API queue.
    R2z2,
    Other,
}

fn service(url: &reqwest::Url) -> Service {
    match url.host_str() {
        Some(ESI_HOST) => Service::Esi,
        Some(ZKILL_HOST) => Service::Zkill,
        Some(R2Z2_HOST) => Service::R2z2,
        _ => Service::Other,
    }
}

/// What every request to a service carries: ESI's compatibility date, on ESI only.
fn prepare(request: &mut reqwest::blocking::Request) {
    if service(request.url()) == Service::Esi {
        request.headers_mut().insert("X-Compatibility-Date", reqwest::header::HeaderValue::from_static(ESI_COMPATIBILITY_DATE));
    }
}

impl Request<'_> {
    pub fn header(self, name: &str, value: &str) -> Self {
        Request { builder: self.builder.header(name, value), ..self }
    }

    pub fn bearer(self, token: &str) -> Self {
        Request { builder: self.builder.bearer_auth(token), ..self }
    }

    pub fn body(self, body: String) -> Self {
        Request { builder: self.builder.body(body), ..self }
    }

    /// zKillboard: wait at least this long (ms) after the last zKillboard request started (and
    /// until it has ended).
    pub fn spaced(self, gap: i64) -> Self {
        Request { gap, ..self }
    }

    /// Sends it, if the gate and the service's limits let it through. zKillboard: waits for its
    /// turn. Switched off while waiting: the answer is thrown away.
    pub fn send(self, why: Why) -> Result<Reply, NoAnswer> {
        let Client { http, gate, allowed } = self.client;
        if !gate.lets(why) {
            return Err(NoAnswer::Off);
        }
        let mut request = self.builder.build().map_err(|_| NoAnswer::Failed)?;
        if !allowed(request.url()) {
            return Err(NoAnswer::Failed);
        }
        prepare(&mut request);
        let url = request.url().to_string();
        let which = service(request.url());
        let mut turn = None;
        match which {
            Service::Esi if limits::esi_wait(&url) > 0 => return Err(NoAnswer::Busy),
            Service::Zkill => turn = Some(limits::zkill_turn(self.gap).ok_or(NoAnswer::Busy)?),
            Service::R2z2 if limits::r2z2_wait() > 0 => return Err(NoAnswer::Busy),
            _ => {}
        }
        // Switched off while waiting for the turn: nothing goes.
        if !gate.lets(why) {
            return Err(NoAnswer::Off);
        }
        let reply = http.execute(request).map(Reply::read).map_err(|_| NoAnswer::Failed);
        if let Ok(r) = &reply {
            match which {
                Service::Esi => limits::esi_note(&url, &r.esi_headers()),
                Service::Zkill => turn.iter_mut().for_each(|t| t.answered(r.status, r.header("retry-after"))),
                Service::R2z2 => limits::r2z2_note(r.status, r.header("retry-after").as_deref()),
                Service::Other => {}
            }
        }
        drop(turn);
        if !gate.lets(why) {
            return Err(NoAnswer::Off);
        }
        reply
    }

    /// A file of at most `limit` bytes. Switched off on the way: the download stops.
    pub fn send_file(self, why: Why, limit: u64) -> Result<Vec<u8>, NoAnswer> {
        let gate = self.client.gate;
        let mut r = Request { builder: self.builder.timeout(FILE_TIMEOUT), ..self }.start(why)?;
        if !r.status().is_success() {
            return Err(NoAnswer::Failed);
        }
        let (mut file, mut part) = (Vec::new(), [0u8; 64 * 1024]);
        loop {
            let n = r.read(&mut part);
            if !gate.lets(why) {
                return Err(NoAnswer::Off);
            }
            match n {
                Ok(0) => return Ok(file),
                Ok(n) if file.len() as u64 + n as u64 <= limit => file.extend_from_slice(&part[..n]),
                _ => return Err(NoAnswer::Failed),
            }
        }
    }

    fn start(self, why: Why) -> Result<Response, NoAnswer> {
        let Client { http, gate, allowed } = self.client;
        if !gate.lets(why) {
            return Err(NoAnswer::Off);
        }
        let request = self.builder.build().map_err(|_| NoAnswer::Failed)?;
        if !allowed(request.url()) {
            return Err(NoAnswer::Failed);
        }
        http.execute(request).map_err(|_| NoAnswer::Failed)
    }
}

/// An answer, read to its end.
#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    headers: reqwest::header::HeaderMap,
    pub body: String,
}

impl Reply {
    fn read(r: Response) -> Reply {
        let (status, headers) = (r.status().as_u16(), r.headers().clone());
        Reply { status, headers, body: r.text().unwrap_or_default() }
    }

    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn header(&self, name: &str) -> Option<String> {
        self.headers.get(name).and_then(|v| v.to_str().ok()).map(str::to_owned)
    }

    fn esi_headers(&self) -> limits::EsiHeaders {
        limits::EsiHeaders {
            status: self.status,
            error_limit_remain: self.header("x-esi-error-limit-remain"),
            error_limit_reset: self.header("x-esi-error-limit-reset"),
            retry_after: self.header("retry-after"),
            group: self.header("x-ratelimit-group"),
            limit: self.header("x-ratelimit-limit"),
            remaining: self.header("x-ratelimit-remaining"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    /// A local server that counts connections; `before` runs before each answer.
    fn server(before: impl Fn() + Send + 'static) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let asked = Arc::new(AtomicUsize::new(0));
        let n = asked.clone();
        std::thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                n.fetch_add(1, Ordering::SeqCst);
                let _ = s.read(&mut [0u8; 2048]);
                before();
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi");
            }
        });
        (url, asked)
    }

    #[test]
    fn nothing_goes_out_while_the_switch_is_off() {
        static G: Gate = Gate::new();
        let (url, asked) = server(|| {});
        let c = Client::with(&G, |_| true).unwrap();
        assert_eq!(c.get(&url).send(Why::Background).err(), Some(NoAnswer::Off), "off until the settings are read");
        assert_eq!(c.post(&url).body("x".into()).send(Why::Background).err(), Some(NoAnswer::Off));
        assert_eq!(asked.load(Ordering::SeqCst), 0, "no connection at all");
        assert_eq!(c.get(&url).send(Why::Click).unwrap().body, "hi", "a click is not gated");
        G.set(true);
        assert!(c.get(&url).send(Why::Background).unwrap().ok(), "on at once");
        assert_eq!(asked.load(Ordering::SeqCst), 2);
        G.set(false);
        assert_eq!(c.get(&url).send(Why::Background).err(), Some(NoAnswer::Off), "off at once");
        assert_eq!(asked.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn an_answer_that_comes_after_switching_off_is_thrown_away() {
        static G: Gate = Gate::new();
        G.set(true);
        let (url, asked) = server(|| G.set(false));
        let c = Client::with(&G, |_| true).unwrap();
        assert_eq!(c.get(&url).send(Why::Background).err(), Some(NoAnswer::Off));
        assert_eq!(asked.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_download_stops_when_switched_off_and_has_a_limit() {
        static G: Gate = Gate::new();
        let (url, _) = server(|| {});
        let c = Client::with(&G, |_| true).unwrap();
        assert_eq!(c.get(&url).send_file(Why::Background, 10).err(), Some(NoAnswer::Off), "never started");
        G.set(true);
        assert_eq!(c.get(&url).send_file(Why::Background, 10).unwrap(), b"hi");
        assert_eq!(c.get(&url).send_file(Why::Background, 1).err(), Some(NoAnswer::Failed), "too big");

        // Half the file comes, then the switch goes off, then the rest would come.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.read(&mut [0u8; 2048]);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nhi");
            G.set(false);
            let _ = s.write_all(b"ho");
        });
        assert_eq!(c.get(&url).send_file(Why::Background, 10).err(), Some(NoAnswer::Off));
    }

    /// zKillboard's live feed is allowed by its own name, and kept apart from the API queue.
    #[test]
    fn r2z2_is_allowed_and_is_its_own_service() {
        let url = |u: &str| reqwest::Url::parse(u).unwrap();
        assert!(allowed(&url(crate::r2z2::POINTER)) && allowed(&url(&crate::r2z2::file_url(101_000_000))));
        assert_eq!(service(&url(crate::r2z2::POINTER)), Service::R2z2);
        assert_eq!(service(&url("https://zkillboard.com/api/kills/solarSystemID/30000142/pastSeconds/7200/")), Service::Zkill);
        for bad in ["https://r2z2.zkillboard.com.example.com/x.json", "https://eve-kill.com/", "https://other.zkillboard.com/", "http://r2z2.zkillboard.com/ephemeral/1.json"] {
            assert!(!allowed(&url(bad)), "{bad}");
        }
    }

    #[test]
    fn only_the_listed_hosts_over_https() {
        let ok = |u: &str| allowed(&reqwest::Url::parse(u).unwrap());
        assert!(ok("https://esi.evetech.net/universe/ids/"));
        assert!(ok(crate::updater::LATEST) && ok("https://release-assets.githubusercontent.com/x"));
        for bad in ["https://evilgithubusercontent.com/", "https://gist.github.com/", "http://github.com/", "http://esi.evetech.net/", "https://example.com/", "https://esi.evetech.net.example.com/", "https://esi.evetech.net@example.com/"] {
            assert!(!ok(bad), "{bad}");
        }
        static G: Gate = Gate::new();
        G.set(true);
        let (url, asked) = server(|| {});
        assert_eq!(Client::with(&G, allowed).unwrap().get(&url).send(Why::Background).err(), Some(NoAnswer::Failed));
        assert_eq!(asked.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn the_compatibility_date_goes_to_esi_only() {
        let c = reqwest::blocking::Client::new();
        let header = |u: &str| {
            let mut r = c.get(u).build().unwrap();
            prepare(&mut r);
            r.headers().get("X-Compatibility-Date").map(|v| v.to_str().unwrap().to_owned())
        };
        assert_eq!(header("https://esi.evetech.net/universe/system_kills").as_deref(), Some(ESI_COMPATIBILITY_DATE));
        for other in ["https://zkillboard.com/api/stats/characterID/1/", "https://api.eve-scout.com/v2/public/signatures", "https://login.eveonline.com/v2/oauth/token", crate::updater::LATEST] {
            assert_eq!(header(other), None, "{other}");
        }
        let d: Vec<&str> = ESI_COMPATIBILITY_DATE.split('-').collect();
        assert!(d.len() == 3 && d[0].len() == 4 && d.iter().all(|p| p.parse::<u32>().is_ok()), "YYYY-MM-DD");
    }

    /// PRIVACY.md and the gate name the same hosts, and the same sign-in permissions.
    #[test]
    fn privacy_md_lists_every_service() {
        let text = include_str!("../../PRIVACY.md");
        let coded = |s: &str| s.split('`').skip(1).step_by(2).map(str::to_owned).collect::<Vec<_>>();
        let mut hosts: Vec<String> =
            text.lines().filter(|l| l.starts_with("| **")).filter_map(|l| Some(coded(l.split('|').nth(1)?))).flatten().collect();
        hosts.sort();
        let mut expected = HOSTS.map(str::to_owned);
        expected.sort();
        assert_eq!(hosts, expected);
        let mut scopes: Vec<String> = coded(text).into_iter().filter(|c| c.starts_with("esi-")).collect();
        scopes.sort();
        let mut expected = crate::sso::SCOPES.map(str::to_owned);
        expected.sort();
        assert_eq!(scopes, expected);
    }

    /// The installer shows the short version. Plain ASCII without backslashes or braces: the MSI
    /// build turns it into RTF without escaping anything.
    #[test]
    fn the_installer_shows_the_privacy_page() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["bundle"]["licenseFile"], "installer/privacy-and-licence.txt");
        assert_eq!(conf["bundle"]["resources"]["../PRIVACY.md"], "PRIVACY.md");
        let text = include_str!("../installer/privacy-and-licence.txt");
        assert!(text.is_ascii() && !text.contains(['\\', '{', '}']));
        for word in ["ESI", "zKillboard", "EVE-Scout", "GitHub", "EVE's login", "Online features", "PRIVACY.md"] {
            assert!(text.contains(word), "{word}");
        }
    }

    fn files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                files(&p, ext, out);
            } else if p.extension().is_some_and(|x| x == ext) {
                out.push(p);
            }
        }
    }

    /// No HTTP client, socket or page request anywhere but here: a call that goes around the
    /// gate fails this test.
    #[test]
    fn no_network_call_goes_around_the_gate() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut rust = Vec::new();
        files(&root.join("src-tauri").join("src"), "rs", &mut rust);
        files(&root.join("crates"), "rs", &mut rust);
        assert!(rust.len() > 30);
        for p in rust.iter().filter(|p| !p.ends_with("src/online.rs")) {
            let text = std::fs::read_to_string(p).unwrap().replace("\r\n", "\n");
            // Test modules may play a server or a browser on this PC.
            let code = text.split("#[cfg(test)]\nmod ").next().unwrap();
            for word in [
                "reqwest", "ureq", "hyper", "isahc", "curl::", "TcpStream::connect", "UdpSocket", "WinHttp", "WinInet", "URLDownload",
                "tauri_plugin_http", "tauri_plugin_updater", "tauri_plugin_websocket", "process::Command",
            ] {
                // updater.rs may use the plugin to check and run an installer, never to fetch one.
                if word == "tauri_plugin_updater" && (p.ends_with("src/updater.rs") || p.ends_with("src/main.rs")) {
                    continue;
                }
                assert!(!code.contains(word), "{word} in {}: use online::Client", p.display());
            }
            for word in [".check()", ".download(", "download_and_install"] {
                assert!(!code.contains(word), "{word} in {}: the updater plugin's own requests", p.display());
            }
            // An outside page in a window: the site windows only (site.rs: the External Mapper and
            // the zKillboard window, opened by the pilot).
            assert!(!code.contains("WebviewUrl::External") || p.ends_with("src/site.rs"), "{}", p.display());
        }
        // The windows' own pages: no request from them, and the CSP would refuse one (a link that
        // waits for a click is fine).
        let mut pages = Vec::new();
        files(&root.join("src"), "ts", &mut pages);
        files(&root.join("src"), "html", &mut pages);
        assert!(pages.len() > 20);
        for p in &pages {
            let text = std::fs::read_to_string(p).unwrap();
            for word in ["fetch(", "XMLHttpRequest", "WebSocket", "EventSource", "sendBeacon", "src=\"http", "url(http", "@import"] {
                assert!(!text.contains(word), "{word} in {}", p.display());
            }
        }
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let csp = conf["app"]["security"]["csp"].as_str().unwrap();
        assert!(csp.contains("default-src 'self'") && csp.contains("connect-src ipc: http://ipc.localhost"));
        assert!(!csp.contains("https:"), "no outside address in the CSP");
    }
}
