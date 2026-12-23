//! The web page's side of sharing (docs/design/SHARE.md, level 2): Vigil's own d-scan analysis
//! and link code, run in the browser. One call in, one answer out, both JSON; nothing is kept.
//! There is no network here: the page looks up Local names itself.

use copies::{dscan, Copy};
use serde::Deserialize;
use serde_json::{json, Value};
use share::local::{OrgIn, PilotIn};
use share::{Head, Local};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
enum Ask {
    /// What a pasted text is.
    Read { text: String },
    Dscan { text: String, jspace: bool, #[serde(flatten)] to: To },
    Local { pilots: Vec<Pilot>, esi_failed: bool, #[serde(flatten)] to: To },
}

/// Where and when, and the page the link opens.
#[derive(Deserialize)]
struct To {
    viewer: String,
    at: i64,
    system: Option<u32>,
}

#[derive(Deserialize)]
struct Pilot {
    name: String,
    id: Option<u32>,
    corp: Option<Org>,
    alliance: Option<Org>,
    wh: bool,
}

#[derive(Deserialize)]
struct Org {
    id: u32,
    name: Option<String>,
    ticker: Option<String>,
    #[serde(default)]
    npc: bool,
}

impl From<Org> for OrgIn {
    fn from(o: Org) -> OrgIn {
        OrgIn { id: o.id, name: o.name, ticker: o.ticker, npc: o.npc }
    }
}

fn dictionary() -> &'static dscan::Dictionary {
    static DICT: std::sync::OnceLock<dscan::Dictionary> = std::sync::OnceLock::new();
    DICT.get_or_init(|| {
        dscan::Dictionary::from_json(
            include_str!(concat!(env!("OUT_DIR"), "/vigil_dscan_dictionary.json")),
            include_str!(concat!(env!("OUT_DIR"), "/vigil_npc_names.json")),
        )
        .expect("built-in d-scan data")
    })
}

/// Answers one request; `{"error": …}` when it makes no sense.
pub fn answer(ask: &str) -> String {
    let out = match serde_json::from_str::<Ask>(ask) {
        Ok(Ask::Read { text }) => read(&text),
        Ok(Ask::Dscan { text, jspace, to }) => match copies::parse(&text) {
            Some(Copy::Dscan { rows }) => {
                let report = dscan::analyse(&rows, dictionary(), jspace);
                json!({ "link": share::dscan_link(&to.viewer, &Head::new(to.at, to.system), &report) })
            }
            _ => json!({ "error": "not a d-scan" }),
        },
        Ok(Ask::Local { pilots, esi_failed, to }) => {
            let pilots: Vec<PilotIn> = pilots
                .into_iter()
                .map(|p| PilotIn { name: p.name, id: p.id, corp: p.corp.map(Into::into), alliance: p.alliance.map(Into::into), stats: None, wh: p.wh })
                .collect();
            json!({ "link": Local::new(&pilots, esi_failed, false).link(&to.viewer, &Head::new(to.at, to.system)) })
        }
        Err(e) => json!({ "error": e.to_string() }),
    };
    out.to_string()
}

fn read(text: &str) -> Value {
    match copies::parse(text) {
        Some(Copy::Dscan { rows }) => json!({ "kind": "dscan", "n": rows.len() }),
        Some(Copy::Local { pilots }) => json!({ "kind": "local", "n": pilots.len(), "names": pilots }),
        Some(Copy::Probes { .. }) => json!({ "kind": "probes" }),
        Some(Copy::Fit(_)) => json!({ "kind": "fit" }),
        // `parse` never gives one (it needs the site guides, which this page doesn't have).
        Some(Copy::Locations { .. }) | None => json!({ "kind": null }),
    }
}

/// The page's way in: it writes the request in memory from `take`, calls `ask`, then reads the
/// answer where `ask` says (address in the high 32 bits, length in the low ones) and gives both
/// back with `give`.
#[cfg(target_arch = "wasm32")]
mod page {
    #[no_mangle]
    pub extern "C" fn take(len: usize) -> *mut u8 {
        Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
    }

    /// # Safety
    /// `at` and `len` come from `take` or `ask`, once.
    #[no_mangle]
    pub unsafe extern "C" fn give(at: *mut u8, len: usize) {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(at, len)) });
    }

    /// # Safety
    /// `at` and `len` come from `take`.
    #[no_mangle]
    pub unsafe extern "C" fn ask(at: *const u8, len: usize) -> u64 {
        let text = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(at, len) });
        let out = super::answer(&text).into_bytes().into_boxed_slice();
        let n = out.len() as u64;
        (Box::into_raw(out) as *mut u8 as u64) << 32 | n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(v: Value) -> Value {
        serde_json::from_str(&answer(&v.to_string())).unwrap()
    }

    #[test]
    fn it_tells_what_was_pasted() {
        assert_eq!(ask(json!({ "op": "read", "text": "Test Pilot Alpha\r\nTest Pilot Bravo" }))["n"], 2);
        assert_eq!(ask(json!({ "op": "read", "text": "11995\tSecret\tOnyx\t12 km" }))["kind"], "dscan");
        assert_eq!(ask(json!({ "op": "read", "text": "" }))["kind"], Value::Null);
        assert!(ask(json!({ "op": "nothing" }))["error"].is_string());
    }

    /// The small data gives the same analysis as the app's full files.
    #[test]
    fn a_dscan_is_the_same_as_in_the_app() {
        let full = dscan::Dictionary::from_json(include_str!("../../../data/sde/vigil_dscan_dictionary.json"), include_str!("../../../data/sde/vigil_npc_names.json")).unwrap();
        let types: Value = serde_json::from_str(include_str!("../../../data/sde/vigil_dscan_dictionary.json")).unwrap();
        let npcs: Value = serde_json::from_str(include_str!("../../../data/sde/vigil_npc_names.json")).unwrap();
        let rows: Vec<copies::DscanRow> = types["types"].as_array().unwrap().iter().chain(npcs["npcs"].as_array().unwrap())
            .map(|t| copies::DscanRow { type_id: t["id"].as_u64().unwrap() as u32, type_name: t["name"].as_str().unwrap_or("").into(), km: None })
            .collect();
        for jspace in [false, true] {
            assert_eq!(dscan::analyse(&rows, &full, jspace), dscan::analyse(&rows, dictionary(), jspace));
        }
    }
}
