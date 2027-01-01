//! The links in Settings › About: the setup guide, and Licences and acknowledgements
//! (SETTINGS.md, section 12).
//! The window sends a name; only the addresses listed here can open, in the default browser.
//! zKillboard's opens in the zKillboard window instead (zkill.rs).

use tauri::AppHandle;

const LINKS: [(&str, &str); 20] = [
    ("vigil", "https://github.com/vigil-eve/vigil"),
    ("guide", "https://vigil-eve.github.io/vigil/guide/"),
    ("haruspex", "https://github.com/mogglemoss/haruspex"),
    ("eveshipfit", "https://github.com/EVEShipFit/dogma-engine"),
    ("eve-o-preview", "https://github.com/Proopai/eve-o-preview"),
    ("eve-x-preview", "https://github.com/g0nzo83/EVE-X-Preview"),
    ("sde", "https://developers.eveonline.com/static-data"),
    ("esi", "https://developers.eveonline.com/docs/services/esi/overview/"),
    ("dla", "https://developers.eveonline.com/license-agreement"),
    ("zkillboard", "https://zkillboard.com/"),
    ("eve-scout", "https://www.eve-scout.com/"),
    ("eveapex", "https://eveapex.com/"),
    (
        "rykki",
        "https://docs.google.com/spreadsheets/d/e/2PACX-1vSaCHnBRDw8Ki6nuamMzQv3InN978Zh7F6RcwlYdJHnlQkDrrdz5zrG3Of_8eoyxeqJimMHt9-7GjLn/pubhtml",
    ),
    ("eveuni", "https://wiki.eveuniversity.org"),
    ("expo-catalog", "https://github.com/grimmy0/expo-catalog"),
    ("anoikis", "https://anoik.is/"),
    ("wanderer", "https://github.com/wanderer-industries/wanderer"),
    ("elevenlabs", "https://elevenlabs.io/"),
    ("barlow", "https://github.com/jpt/barlow"),
    ("tauri", "https://tauri.app/"),
];

fn url(name: &str) -> Option<&'static str> {
    LINKS.iter().find(|(n, _)| *n == name).map(|(_, u)| *u)
}

/// Opens one of the credited projects' pages in the browser.
#[tauri::command]
pub fn open_credit(app: AppHandle, name: &str) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    if name == "zkillboard" {
        crate::zkill::open(&app, crate::zkill::Page::Home);
        return Ok(());
    }
    app.opener().open_url(url(name).ok_or("unknown link")?, None::<&str>).map_err(|e| e.to_string())
}

/// Opens THIRD_PARTY_LICENSES.html, the copy that comes with Vigil, in the default browser.
/// A local file: nothing is fetched.
#[tauri::command]
pub fn open_licences(app: AppHandle) -> Result<(), String> {
    use tauri::Manager;
    use tauri_plugin_opener::OpenerExt;
    let path = app.path().resource_dir().map_err(|e| e.to_string())?.join("THIRD_PARTY_LICENSES.html");
    if !path.exists() {
        return Err("the licences file is missing".into());
    }
    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every link in the settings text has an address, and every address is used.
    #[test]
    fn links_match_the_settings_text() {
        let text = include_str!("../../src/settings.ts");
        let used: Vec<&str> = text.split("${link(\"").skip(1).filter_map(|s| s.split('"').next()).collect();
        for name in &used {
            assert!(url(name).is_some(), "no address for {name}");
        }
        for (name, address) in LINKS {
            assert!(used.contains(&name), "{name} is not in the text");
            assert!(address.starts_with("https://"));
            // The README credits the same sources (it is Vigil's own page, so not itself).
            assert!(name == "vigil" || include_str!("../../README.md").contains(address), "{name} is not in the README");
        }
        assert_eq!(url("https://evil.example"), None);
    }

    /// The licences file is built by tools/build_licences.py, bundled, and opened from About.
    #[test]
    fn licences_file_is_bundled_and_linked() {
        let file = include_str!("../../THIRD_PARTY_LICENSES.html");
        assert!(file.contains("<h2>Rust crates") && file.contains("@tauri-apps/api"));
        // A local page: no scripts and nothing loaded from elsewhere.
        assert!(!file.contains("<script") && !file.contains("src=") && !file.contains("<link"));
        assert!(include_str!("../tauri.conf.json").contains(r#""../THIRD_PARTY_LICENSES.html": "THIRD_PARTY_LICENSES.html""#));
        assert!(include_str!("../../src/settings.ts").contains("data-licences>THIRD_PARTY_LICENSES.html"));
    }
}
