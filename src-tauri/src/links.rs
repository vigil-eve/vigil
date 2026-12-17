//! Vigil's own links (config/links.json): the Discord invite on the start-up screen and in
//! Settings › About. Opened in the default browser; Vigil makes no call itself.

use serde::Deserialize;
use tauri::AppHandle;

#[derive(Deserialize)]
struct Links {
    discord_invite: String,
}

/// The invite, if it is one: only Discord's own invite addresses are accepted.
fn invite(json: &str) -> Option<String> {
    let url = serde_json::from_str::<Links>(json).ok()?.discord_invite;
    let code = ["https://discord.gg/", "https://discord.com/invite/"].iter().find_map(|p| url.strip_prefix(p))?;
    (!code.is_empty() && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then_some(url)
}

/// The Discord invite; None hides the Discord box and row.
#[tauri::command]
pub fn discord_invite() -> Option<String> {
    invite(include_str!("../../config/links.json"))
}

/// JOIN THE DISCORD: opens the invite in the browser.
#[tauri::command]
pub fn open_discord(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_url(discord_invite().ok_or("no invite")?, None::<&str>).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_discord_invites_are_accepted() {
        let of = |url: &str| invite(&serde_json::json!({ "discord_invite": url }).to_string());
        assert!(of("https://discord.gg/Test123").is_some());
        assert!(of("https://discord.com/invite/test-vigil").is_some());
        for bad in [
            "",
            "https://discord.gg/",
            "http://discord.gg/Test123",
            "https://discord.gg.evil.example/Test123",
            "https://discord.com/channels/1/2",
            "https://discord.gg/../x",
            "https://discord.gg/Test123?x=https://evil.example",
        ] {
            assert_eq!(of(bad), None, "{bad}");
        }
        assert_eq!(invite("{}"), None);
    }

    /// Set in the file: then it must be valid, and the README gives the same address.
    #[test]
    fn the_file_and_the_readme_agree() {
        let file: Links = serde_json::from_str(include_str!("../../config/links.json")).unwrap();
        if !file.discord_invite.is_empty() {
            assert_eq!(discord_invite().as_deref(), Some(file.discord_invite.as_str()));
            assert!(include_str!("../../README.md").contains(&file.discord_invite));
        }
    }
}
