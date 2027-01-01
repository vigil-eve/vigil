//! Vigil desktop app: start-up screen, then the character tile overlay and the travel window.
//!
//! Reads only `Documents\EVE\logs` (file names, and the contents of recent Gamelogs and
//! Chatlogs), the titles and sizes of EVE windows, and what the pilot copies while an EVE
//! window is in front (clip.rs: parsed, never stored as text). Never sends input to an EVE client
//! (bringing one to the front is a plain focus change). Network: every request goes through the
//! Online features gate (online.rs) and is listed in PRIVACY.md.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod credits;
mod clients;
mod clip;
mod engine;
mod intel_board;
mod evescout;
mod fits;
mod limits;
mod links;
mod live;
mod local;
mod map;
mod mapper;
mod online;
mod presence;
mod preview;
mod r2z2;
mod safety;
mod threat_view;
mod settings;
mod share;
mod site;
mod sites;
mod sso;
mod trip;
mod updater;
mod voice;
mod wh_groups;
mod websites;
mod zkill;

use clients::WindowMode;
use engine::Engine;
use serde::{Deserialize, Serialize};
use settings::Settings;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State};

struct AppState {
    /// EVE's logs folder in use this run (Documents\EVE\logs, or the one picked in settings).
    logs_dir: PathBuf,
    /// The trips folder in use this run (next to the settings, or the one picked).
    trips_folder: PathBuf,
    /// Hidden with Vigil's show/hide hotkey (every window).
    hidden: AtomicBool,
    /// The overlay steps aside (every client minimized, or EVE not in front): the External
    /// Mapper window hides too.
    aside: AtomicBool,
    /// The address the External Mapper window was opened on.
    mapper_url_shown: Mutex<String>,
    /// The zKillboard window's page (zkill.rs): set by a click on a zKillboard link, none while
    /// it is closed. It is not saved: the window opens only with a click.
    zkill_page: Mutex<Option<tauri::Url>>,
    /// Tiles for every character in the logs instead of running clients only.
    tiles_from_logs: bool,
    settings_path: PathBuf,
    /// The one copy of the settings; windows send changes through `update_settings`.
    settings: Mutex<Settings>,
    /// Made by the ready check (which reads the backlog), taken when the overlay starts.
    engine: Mutex<Option<Engine>>,
    started: AtomicBool,
    /// Where the overlay has something to click (x, y, width, height in CSS pixels inside the
    /// window). Elsewhere clicks pass through to EVE.
    hit_rects: Mutex<Vec<[f64; 4]>>,
    /// Live numbers for the travel window (ESI, zKillboard).
    live: Arc<Mutex<live::Live>>,
    /// The latest copy of each kind per character, parsed (clipboard reading).
    copies: Arc<Mutex<clip::Copies>>,
    /// Latest Local lookups (ESI, zKillboard).
    local: Arc<Mutex<local::Views>>,
    /// The Local lookup thread, once the overlay has started.
    local_asks: Mutex<Option<std::sync::mpsc::Sender<local::Ask>>>,
    /// Rykki's Guide, shipped with Vigil (read once at start), or why it could not be read.
    rykki: Result<sites::Sites, String>,
    /// The site guide shipped with Vigil (read once at start), or why it could not be read.
    site_guide: Result<sites::Guide, String>,
    /// Every site name of both guides, to read Locations copies (clip.rs).
    pub site_names: sites::Names,
    /// The latest copied fit per character, worked out (fits.json).
    fits: Arc<Mutex<fits::Fits>>,
    /// Optional EVE sign-in (tokens in the credential store).
    sso: Arc<sso::Sso>,
    /// What ESI says about signed-in characters (docked, ship, online).
    presence: Arc<Mutex<presence::Presence>>,
    /// The latest threat levels, by system name.
    threat: Mutex<threat_view::ThreatView>,
    /// Thera and Turnur connections (EVE-Scout), fetched while a destination is set.
    scout: Arc<Mutex<evescout::Scout>>,
    /// Paths and tiles from the log loop, for the trip log.
    trip: Arc<Mutex<trip::Feed>>,
    /// The voice pack (read once at start) and the speech queue's thread.
    voice_pack: Arc<voice::Pack>,
    voice: Mutex<voice::Asks>,
    /// Known wormhole groups (read once at start), or why the list could not be read.
    wh_groups: Result<wh_groups::WhGroups, String>,
    /// The intel reports showing now (memory only: what was said is never stored).
    intel: Mutex<Vec<intel_board::Shown>>,
    /// This start is the first of a newer version: its number.
    updated: Option<String>,
}

/// What the start-up screen shows.
#[derive(Serialize)]
struct Ready {
    version: &'static str,
    logs_dir: String,
    logs_found: bool,
    characters: Vec<String>,
    /// Running clients with a character logged in.
    clients: usize,
    /// Running clients still at character selection.
    at_selection: usize,
    /// Running clients that cover their whole screen with no frame.
    fill_screen: usize,
    /// Window tracking works on this system (Windows only for now).
    tracking: bool,
    /// What is missing from the voice pack (empty = complete).
    voice_missing: Vec<String>,
    /// Why the known wormhole group list could not be read (`None` = it was).
    wh_groups_problem: Option<String>,
    /// Why the site guide could not be read (`None` = it was).
    site_guide_problem: Option<String>,
    /// Why Rykki's Guide data could not be read (`None` = it was).
    rykki_problem: Option<String>,
    /// The Online features switch.
    online: bool,
    /// The new version, at the first start after an update.
    updated: Option<String>,
}

#[tauri::command]
async fn ready_check(state: State<'_, AppState>) -> Result<Ready, String> {
    let mut engine = Engine::new(&state.logs_dir, state.tiles_from_logs)?;
    // Intel settings before the first read, so recent reports in the logs are not missed.
    if let Ok(s) = state.settings.lock() {
        engine.intel_settings = intel_board::IntelSettings::of(&s);
    }
    let running = clients::snapshot();
    engine.step(SystemTime::now(), &running);
    let characters = engine.log_characters();
    *state.engine.lock().map_err(|e| e.to_string())? = Some(engine);
    Ok(Ready {
        version: env!("CARGO_PKG_VERSION"),
        logs_dir: state.logs_dir.display().to_string(),
        logs_found: state.logs_dir.is_dir(),
        characters,
        clients: running.list.iter().filter(|c| c.character.is_some()).count(),
        at_selection: running.list.iter().filter(|c| c.character.is_none()).count(),
        fill_screen: running.list.iter().filter(|c| c.mode == WindowMode::FillsScreen).count(),
        tracking: cfg!(windows),
        voice_missing: state.voice_pack.missing.clone(),
        wh_groups_problem: state.wh_groups.as_ref().err().cloned(),
        site_guide_problem: state.site_guide.as_ref().err().cloned(),
        rykki_problem: state.rykki.as_ref().err().cloned(),
        online: online::on(),
        updated: state.updated.clone(),
    })
}

/// START (or the 15 s countdown): run the log loop and swap the start-up screen for the
/// overlay. The overlay shows itself once it has placed its tiles.
#[tauri::command]
fn start_overlay(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if state.started.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let mut engine = match state.engine.lock().map_err(|e| e.to_string())?.take() {
        Some(engine) => engine,
        None => Engine::new(&state.logs_dir, state.tiles_from_logs)?,
    };
    // The trip in progress (under an hour since its last event): its paths come back.
    let (paths, until) = trip::paths_to_restore(&trips_dir(&state), evescout::now_ms());
    engine.restore_paths(paths, until);
    engine::run(
        engine,
        app.clone(),
        state.live.clone(),
        state.copies.clone(),
        state.fits.clone(),
        state.presence.clone(),
        state.trip.clone(),
    );
    start_trip(&app);
    start_presence(&app, &state);
    start_threat(&app);
    live::run(state.live.clone(), app.clone());
    // zKillboard's live feed (r2z2.rs): its position is kept next to the settings.
    if let Some(dir) = state.settings_path.parent() {
        let asks = app.clone();
        r2z2::run(state.live.clone(), dir.join("r2z2.json"), move || asks.state::<AppState>().aside.load(Ordering::SeqCst));
    }
    let (wants, tells) = (app.clone(), app.clone());
    evescout::run(
        state.scout.clone(),
        move || wants.state::<AppState>().settings.lock().is_ok_and(|s| s.travel_dest.is_some()),
        move || {
            let _ = tells.emit_to("travel", "vigil-scout", ());
        },
    );
    let local = local::run(state.local.clone(), app.clone());
    if let Ok(mut asks) = state.local_asks.lock() {
        *asks = Some(local.clone());
    }
    clip::run(state.copies.clone(), app.clone(), local);
    // A sign-in whose token is no longer in the credential store (removed by hand) is over.
    let sso = state.sso.clone();
    set_signed_in(&app, |m| m.retain(|id, _| id.parse().is_ok_and(|id| sso.has_token(id))));
    show_panels(&app)?;
    if let Some(startup) = app.get_webview_window("startup") {
        startup.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The overlay has placed its tiles: show it, through Tauri so its view of the window stays
/// right. The window is never focusable (tauri.conf.json), so clicks don't take focus.
#[tauri::command]
fn show_overlay(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    // Hidden with the show/hide hotkey: it stays hidden until the hotkey again.
    if state.hidden.load(Ordering::SeqCst) {
        return Ok(());
    }
    let overlay = app.get_webview_window("overlay").ok_or("no overlay window")?;
    overlay.show().map_err(|e| e.to_string())
}
/// A click on a tile: bring that character's client to the front (focus change only).
#[tauri::command]
fn switch_to(character: String) -> Result<(), String> {
    clients::bring_to_front(&character)
}

#[tauri::command]
fn set_hit_rects(state: State<'_, AppState>, rects: Vec<[f64; 4]>) -> Result<(), String> {
    *state.hit_rects.lock().map_err(|e| e.to_string())? = rects;
    Ok(())
}

#[tauri::command]
fn load_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    Ok(state.settings.lock().map_err(|e| e.to_string())?.clone())
}

/// Changes only the settings fields sent, saves, and tells every window ("vigil-settings").
/// Opening or closing the travel and context windows happens here too.
#[tauri::command]
fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut patch: serde_json::Map<String, serde_json::Value>,
) -> Result<Settings, String> {
    // The websites change one at a time, checked (update_website).
    patch.remove("websites");
    let (settings, panels_changed, switched) = {
        let mut current = state.settings.lock().map_err(|e| e.to_string())?;
        let next = current.merge(patch)?;
        let changed = next.travel_open != current.travel_open
            || next.context_open != current.context_open
            || next.trips_open != current.trips_open
            || next.settings_open != current.settings_open
            || next.mapper_open != current.mapper_open
            || next.mapper_url != current.mapper_url;
        let switched = next.online_features != current.online_features;
        // First of all, so no request starts after this.
        online::set(next.online_features);
        *current = next.clone();
        (next, changed, switched)
    };
    if switched {
        online_switched(&app);
    }
    settings.save(&state.settings_path).map_err(|e| e.to_string())?;
    let _ = app.emit("vigil-settings", &settings);
    if panels_changed {
        show_panels(&app)?;
    }
    Ok(settings)
}

/// Online features switched off or on: what came from the network is forgotten (and asked again
/// once on). The windows redraw on "vigil-settings" and the events sent here.
fn online_switched(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Ok(mut live) = state.live.lock() {
        live.forget();
    }
    if let Ok(mut scout) = state.scout.lock() {
        *scout = evescout::Scout::default();
    }
    let _ = app.emit_to("travel", "vigil-scout", ());
    if let Ok(mut presence) = state.presence.lock() {
        presence.forget();
    }
    if let Some(asks) = state.local_asks.lock().ok().and_then(|a| a.clone()) {
        let _ = asks.send(local::Ask::Switched);
    }
}

/// Shows the travel and context windows (at their saved place and size) that are set open,
/// once the overlay has started; hides the others. They never take focus (tauri.conf.json).
fn show_panels(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let settings = state.settings.lock().map_err(|e| e.to_string())?.clone();
    let started = state.started.load(Ordering::SeqCst) && !state.hidden.load(Ordering::SeqCst);
    for (label, open, rect) in [
        ("travel", settings.travel_open, settings.travel_rect),
        ("context", settings.context_open, settings.context_rect),
        ("trips", settings.trips_open, settings.trips_rect),
        ("settings", settings.settings_open, settings.settings_rect),
    ] {
        let window = app.get_webview_window(label).ok_or(format!("no {label} window"))?;
        let open = open && started;
        let visible = window.is_visible().unwrap_or(false);
        if open && !visible {
            if let Some((x, y, w, h)) = rect {
                let _ = window.set_position(PhysicalPosition::new(x, y));
                let _ = window.set_size(PhysicalSize::new(w, h));
            }
            window.show().map_err(|e| e.to_string())?;
            if label == "settings" {
                // Re-asserting "on top" puts it above the other always-on-top Vigil windows.
                let _ = window.set_always_on_top(true);
            }
        } else if !open && visible {
            window.hide().map_err(|e| e.to_string())?;
        }
    }
    mapper::sync(app);
    zkill::sync(app);
    websites::sync(app);
    Ok(())
}

/// Changes one External Website (EXTERNAL_WEBSITES.md): Settings (address, letters, colour) and its
/// tab on the main tile (open). Checked in websites::apply; an empty address closes its window.
#[tauri::command]
fn update_website(app: AppHandle, state: State<'_, AppState>, index: usize, patch: serde_json::Map<String, serde_json::Value>) -> Result<Settings, String> {
    set_website(&app, &state, index, patch)
}

fn set_website(app: &AppHandle, state: &AppState, index: usize, patch: serde_json::Map<String, serde_json::Value>) -> Result<Settings, String> {
    let settings = {
        let mut current = state.settings.lock().map_err(|e| e.to_string())?;
        let next = websites::apply(&current, index, patch)?;
        *current = next.clone();
        next
    };
    settings.save(&state.settings_path).map_err(|e| e.to_string())?;
    let _ = app.emit("vigil-settings", &settings);
    websites::sync(app);
    Ok(settings)
}

/// CLEAR WEBSITE SIGN-INS: after Windows' confirmation dialog, closes the four website windows and
/// deletes their web data folders (sign-ins, cookies). The External Mapper's and zKillboard's are
/// left alone. Returns how many folders were deleted; none if cancelled.
#[tauri::command]
async fn clear_websites(app: AppHandle) -> Result<usize, String> {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let mut dialog = app
        .dialog()
        .message("Close the website windows and delete their sign-ins and cookies? The External Mapper and zKillboard keep theirs. This cannot be undone.")
        .title("Clear website sign-ins")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom("Clear website sign-ins".into(), "Cancel".into()));
    if let Some(window) = app.get_webview_window("settings") {
        dialog = dialog.parent(&window);
    }
    if !dialog.blocking_show() {
        return Ok(0);
    }
    let state = app.state::<AppState>();
    for i in 0..websites::COUNT {
        set_website(&app, &state, i, serde_json::Map::from_iter([("open".to_owned(), serde_json::Value::Bool(false))]))?;
    }
    // Closing happens on the main thread; then WebView2 lets go of the folders.
    std::thread::sleep(std::time::Duration::from_millis(500));
    websites::delete_dirs(&websites::data_dirs(&app))
}

// ---- The site windows: External Mapper (EXTERNAL_MAPPER.md) and zKillboard (ZKILL_WINDOW.md) ------
// Called only by a window's own header page (mapper-bar, zkill-bar), which says which window: the
// remote pages have no IPC at all. Checked in each command, not by a capability: giving Tauri an
// app command list would put all of Vigil's commands under it.

fn site_of(webview: &tauri::Webview) -> Result<&'static site::Site, String> {
    site::by_bar(webview.label()).ok_or_else(|| "only a site window's header".to_string())
}

/// The header's host name ("wanderer.ltd", "zkillboard.com").
#[tauri::command]
fn site_host(state: State<'_, AppState>, webview: tauri::Webview) -> Result<String, String> {
    if site_of(&webview)?.window == zkill::WINDOW {
        return Ok(zkill::HOST.into());
    }
    if websites::index_of_bar(webview.label()).is_some() {
        return Ok(website_header(state, webview)?.host);
    }
    Ok(state.settings.lock().ok().and_then(|s| mapper::valid_url(&s.mapper_url)).and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default())
}

/// The header's ← button.
#[tauri::command]
fn site_back(app: AppHandle, webview: tauri::Webview) -> Result<(), String> {
    if let Some(page) = app.get_webview(site_of(&webview)?.page) {
        let _ = page.eval("history.back()");
    }
    Ok(())
}

/// The header's ⟳ button.
#[tauri::command]
fn site_reload(app: AppHandle, webview: tauri::Webview) -> Result<(), String> {
    if let Some(page) = app.get_webview(site_of(&webview)?.page) {
        let _ = page.reload();
    }
    Ok(())
}

/// A double click on the header: fold the window to it, or unfold it.
#[tauri::command]
fn site_fold(app: AppHandle, webview: tauri::Webview, folded: bool) -> Result<(), String> {
    site_of(&webview)?.fold(&app, folded).map_err(|e| e.to_string())
}

/// What a website window's header shows: its tab's letters and colours, and the host.
#[derive(serde::Serialize)]
struct WebsiteHeader {
    letters: String,
    host: String,
    border: &'static str,
    fill: &'static str,
}

#[tauri::command]
fn website_header(state: State<'_, AppState>, webview: tauri::Webview) -> Result<WebsiteHeader, String> {
    let i = websites::index_of_bar(webview.label()).ok_or("only a website window's header")?;
    let w = state.settings.lock().map_err(|e| e.to_string())?.websites[i].clone();
    let (border, fill) = w.palette();
    let host = websites::valid_url(&w.url).and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default();
    Ok(WebsiteHeader { letters: w.shown_letters(), host, border, fill })
}

/// A website window's header: its × (`open: false`) and its place and size (`rect`), for that
/// website only.
#[tauri::command]
fn website_window(app: AppHandle, state: State<'_, AppState>, webview: tauri::Webview, mut patch: serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
    let i = websites::index_of_bar(webview.label()).ok_or("only a website window's header")?;
    patch.retain(|k, v| k == "rect" || (k == "open" && v == &serde_json::Value::Bool(false)));
    set_website(&app, &state, i, patch).map(|_| ())
}

/// The zKillboard window's × (the mapper's closes through its setting, mapper_open).
#[tauri::command]
fn zkill_close(app: AppHandle, webview: tauri::Webview) -> Result<(), String> {
    if site_of(&webview)?.window != zkill::WINDOW {
        return Err("only the zKillboard window's header".into());
    }
    zkill::close(&app);
    Ok(())
}

/// The zKillboard window's "Open in browser".
#[tauri::command]
fn zkill_in_browser(app: AppHandle, webview: tauri::Webview) -> Result<(), String> {
    if site_of(&webview)?.window != zkill::WINDOW {
        return Err("only the zKillboard window's header".into());
    }
    zkill::open_in_browser(&app);
    Ok(())
}

/// The latest parsed copies (the context window asks when it opens).
#[tauri::command]
fn latest_copies(state: State<'_, AppState>) -> Result<Vec<clip::Copied>, String> {
    Ok(state.copies.lock().map_err(|e| e.to_string())?.all())
}

/// The latest Local lookups, one per character (the context window asks when it opens; then
/// "vigil-local").
#[tauri::command]
fn local_views(state: State<'_, AppState>) -> Result<Vec<local::LocalView>, String> {
    let mut views: Vec<local::LocalView> = state.local.lock().map_err(|e| e.to_string())?.0.values().cloned().collect();
    let side = our_side(&state);
    for v in &mut views {
        mark_view(&state, &side, v);
    }
    Ok(views)
}

/// SHARE and COPY SUMMARY (SHARE.md): puts the link or the summary line of the copy made at `at`
/// on the clipboard. No network call.
#[tauri::command]
fn share_copy(state: State<'_, AppState>, character: &str, at: i64, summary: bool) -> Result<(), String> {
    let (copied, logs) = {
        let copies = state.copies.lock().map_err(|e| e.to_string())?;
        (copies.all().into_iter().find(|c| c.character == character && c.at == at).ok_or("that copy is gone")?, copies.characters())
    };
    let view = state.local.lock().map_err(|e| e.to_string())?.0.get(character).cloned();
    let settings = state.settings.lock().map_err(|e| e.to_string())?.clone();
    let tiles = state.presence.lock().map_err(|e| e.to_string())?.tile_ids().into_iter().collect::<Vec<u64>>();
    let own = share::Own::new(&settings, logs, tiles);
    clip::write(&share::text(&copied, view.as_ref(), &own, state.wh_groups.as_ref().ok(), settings.share_hide_system, summary)?)
}

/// The INTEL tab: the reports showing now.
#[tauri::command]
fn intel_now(state: State<'_, AppState>) -> Vec<intel_board::Shown> {
    state.intel.lock().map(|v| v.clone()).unwrap_or_default()
}

/// Settings › Intel: the chat channels in EVE's logs (file names only).
#[tauri::command]
fn chat_channels(state: State<'_, AppState>) -> Vec<String> {
    engine::chat_channels(&state.logs_dir, SystemTime::now())
}

/// Sets the known wormhole group mark on a Local view's pilots (wh_groups.rs).
fn mark_wh(app: &AppHandle, view: &mut local::LocalView) {
    let state = app.state::<AppState>();
    let side = our_side(&state);
    mark_view(&state, &side, view);
}

fn mark_view(state: &AppState, side: &threat::Side, view: &mut local::LocalView) {
    let friendly = state.settings.lock().map(|s| s.friendly_tags.clone()).unwrap_or_default();
    wh_groups::mark(view, &wh_groups::Marking { list: state.wh_groups.as_ref().ok(), friendly_tags: &friendly, side });
}


/// Site cards for the names a probe scan gave, in `system` (its wormhole class picks the
/// combat sites): in J-space from Rykki's Guide, then the site guide; everywhere else, Thera included, from the site guide.
#[tauri::command]
fn site_cards(state: State<'_, AppState>, names: Vec<String>, system: Option<String>) -> sites::Cards {
    let system = system.and_then(|s| map::Map::get().system(&s));
    let class = system.and_then(|s| s.class.clone());
    let jspace = system.is_some_and(|s| s.space == map::Space::J) && class.as_deref() != Some("thera");
    sites::cards(state.rykki.as_ref().ok(), state.site_guide.as_ref().ok(), &names, jspace, class.as_deref())
}

/// Opens a site guide site's wiki page in the browser (the address comes from the guide, not
/// from the window; only EVE University wiki pages).
#[tauri::command]
fn open_wiki_page(app: AppHandle, state: State<'_, AppState>, site: &str) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let url = state.site_guide.as_ref().ok().and_then(|g| g.wiki_page(site)).ok_or("no wiki page")?;
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

/// Which site guide this is, for Settings › About (`None` = missing).
#[tauri::command]
fn site_guide_version(state: State<'_, AppState>) -> Option<String> {
    state.site_guide.as_ref().ok().map(|g| g.version.clone())
}

/// Each character's copied fit, worked out (the overlay asks when it starts; then
/// "vigil-fits").
#[tauri::command]
fn fits_now(state: State<'_, AppState>) -> Result<std::collections::BTreeMap<String, fits::FitStats>, String> {
    Ok(state.fits.lock().map_err(|e| e.to_string())?.by_character.clone())
}

/// Opens a pilot's zKillboard page in the zKillboard window (zkill.rs; the URL is built there,
/// from the ID).
#[tauri::command]
fn open_zkill_pilot(app: AppHandle, character_id: u64) {
    zkill::open(&app, zkill::Page::Pilot(character_id));
}

/// The travel window's route: by stargates or a Thera/Turnur shortcut (`evescout`), with
/// its safety warnings; with `avoid`, around possible gate camps (and the points EVE needs
/// to fly that detour).
#[derive(Serialize)]
struct RouteView {
    #[serde(flatten)]
    plan: evescout::Answer,
    warnings: Vec<safety::Warning>,
    /// Camp systems the route goes around.
    avoided: Vec<String>,
    /// For a detour: the systems to give EVE (up to a wormhole, if any).
    eve: Option<Vec<String>>,
}

/// The route from `from` through `via` to `to` (known space), and a Thera or Turnur
/// shortcut when one saves enough jumps; `holes` is the shortcut in use. The main's ship
/// (signed in) says whether it fits through. Also asks zKillboard about the route's systems
/// (route safety).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn route(
    state: State<'_, AppState>,
    from: String,
    via: Vec<String>,
    to: String,
    safer: bool,
    holes: Vec<String>,
    avoid: bool,
    character_id: Option<String>,
) -> RouteView {
    let map = map::Map::get();
    let now = evescout::now_ms();
    let prefer = if safer { map::Prefer::Safer } else { map::Prefer::Shortest };
    let ship_mass = character_id
        .and_then(|id| state.presence.lock().ok()?.view().get(&id)?.ship_type_id)
        .and_then(presence::ship_mass);
    let links = state.scout.lock().ok().and_then(|s| s.links().map(<[_]>::to_vec));
    // EVE-Scout's list not known (not asked yet, or Online features off): a shortcut in use is
    // neither shown nor closed.
    let holes = if links.is_some() { holes } else { Vec::new() };
    let links = links.unwrap_or_default();
    let side = our_side(&state);
    let run = |avoid: &std::collections::HashSet<u32>| evescout::plan(map, &from, &via, &to, prefer, &links, &holes, avoid, ship_mass, now);
    fn shown(a: &evescout::Answer) -> Option<&map::Route> {
        a.shortcut.as_ref().filter(|s| s.in_use).map(|s| &s.route).or(a.route.as_ref())
    }

    let Ok(mut live) = state.live.lock() else {
        return RouteView { plan: run(&Default::default()), warnings: Vec::new(), avoided: Vec::new(), eve: None };
    };
    let mut plan = run(&Default::default());
    let mut warnings = shown(&plan).map(|r| safety::warnings(map, r, &live, &side, now)).unwrap_or_default();
    let mut ask: Vec<u32> = shown(&plan).map(|r| safety::to_ask(map, r, &live)).unwrap_or_default();
    let mut avoided = Vec::new();
    let mut eve = None;
    let camps = if avoid { safety::camp_ids(map, &warnings, &from, &to) } else { Default::default() };
    if !camps.is_empty() {
        plan = run(&camps);
        avoided = warnings.iter().filter(|w| map.system(&w.system).is_some_and(|s| camps.contains(&s.id))).map(|w| w.system.clone()).collect();
        if let Some(r) = shown(&plan) {
            warnings = safety::warnings(map, r, &live, &side, now);
            ask.extend(safety::to_ask(map, r, &live));
            let cut = r.systems.iter().position(|s| s.hole).unwrap_or(r.systems.len());
            let stops: Vec<String> = r.systems[..cut].iter().map(|s| s.name.clone()).collect();
            if stops.len() >= 2 {
                eve = Some(map.eve_points(&stops, prefer));
            }
        }
    }
    // The camps avoided stay asked about, so the detour holds while they last.
    ask.extend(camps);
    live.want_route(ask);
    RouteView { plan, warnings, avoided, eve }
}

/// No route now (none set, or in a wormhole): zKillboard is not asked about route systems.
#[tauri::command]
fn route_off(state: State<'_, AppState>) {
    if let Ok(mut live) = state.live.lock() {
        live.want_route([]);
    }
}

/// Known-space system names starting with `prefix` (the destination box).
#[tauri::command]
fn suggest_systems(prefix: String) -> Vec<String> {
    map::Map::get().suggest(&prefix, 8)
}

/// Sends a route to EVE: writes its waypoints, then the destination, into a signed-in
/// character's autopilot (ESI, only for a route the user set or changed; CLAUDE.md rule 1).
/// The first call clears the client's other waypoints. The outcome comes as "vigil-waypoints".
#[tauri::command]
fn set_in_eve(app: AppHandle, state: State<'_, AppState>, character_id: String, systems: Vec<String>) -> Result<(), String> {
    if !online::on() {
        return Err("Online features off: not sent to EVE".into());
    }
    let id: u64 = character_id.parse().map_err(|_| "bad character id")?;
    let map = map::Map::get();
    let ids: Vec<u32> = systems
        .iter()
        .map(|n| map.system(n).filter(|s| s.space == map::Space::K).map(|s| s.id))
        .collect::<Option<_>>()
        .ok_or("Only known-space systems can be set in EVE.")?;
    if ids.is_empty() || ids.len() > 50 {
        return Err("Nothing to set.".into());
    }
    let sso = state.sso.clone();
    std::thread::Builder::new()
        .name("vigil-waypoints".into())
        .spawn(move || {
            let result = (|| -> Result<(), String> {
                let token = sso.access_token(id).map_err(|e| match e {
                    sso::AccessError::Failed(_) => "Could not reach EVE's login server.".to_string(),
                    _ => "This character is not signed in.".to_string(),
                })?;
                let client = online::Client::new().ok_or("Could not reach ESI.")?;
                for (i, sys) in ids.iter().enumerate() {
                    let url = format!(
                        "https://esi.evetech.net/ui/autopilot/waypoint/?add_to_beginning=false&clear_other_waypoints={}&destination_id={sys}",
                        i == 0
                    );
                    // Gated: Vigil also sends routes without a click (a shortcut closed, a camp moved).
                    let r = client.post(url).bearer(&token).send(online::Why::Background).map_err(|e| match e {
                        online::NoAnswer::Off => "Online features off: not sent to EVE".to_string(),
                        online::NoAnswer::Failed => "Could not reach ESI.".to_string(),
                        online::NoAnswer::Busy => "ESI asked Vigil to wait: try again in a minute.".to_string(),
                    })?;
                    if !r.ok() {
                        return Err(format!("ESI refused the waypoint ({}).", r.status));
                    }
                }
                Ok(())
            })();
            let msg = match result {
                Ok(()) => serde_json::json!({ "ok": true, "message": "Sent to EVE." }),
                Err(e) => serde_json::json!({ "ok": false, "message": e }),
            };
            let _ = app.emit_to("travel", "vigil-waypoints", msg);
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Opens a corporation's zKillboard page in the zKillboard window (built from the ID).
#[tauri::command]
fn open_zkill_corp(app: AppHandle, corp_id: u64) {
    zkill::open(&app, zkill::Page::Corp(corp_id));
}

/// Opens a kill on zKillboard in the zKillboard window (built from the ID).
#[tauri::command]
fn open_zkill_kill(app: AppHandle, kill_id: u64) {
    zkill::open(&app, zkill::Page::Kill(kill_id));
}

/// The live numbers now (the travel window asks once when it opens; then "vigil-live").
#[tauri::command]
fn live_now(state: State<'_, AppState>) -> Result<live::LiveView, String> {
    let now = SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    Ok(state.live.lock().map_err(|e| e.to_string())?.view(map::Map::get(), now))
}

/// Opens a system's zKillboard page in the zKillboard window (built from the ID).
#[tauri::command]
fn open_zkill(app: AppHandle, system_id: u32) -> Result<(), String> {
    map::Map::get().by_id(system_id).ok_or("unknown system")?;
    zkill::open(&app, zkill::Page::System(system_id));
    Ok(())
}

/// The context window's arrival briefing details for one system (None if unknown).
#[tauri::command]
fn system_brief(name: String) -> Option<map::Brief> {
    map::Map::get().brief(&name).cloned()
}

/// A known-space region for the travel window's map (None for an unknown region).
#[tauri::command]
fn region_map(region_id: u32) -> Option<map::RegionMap> {
    map::Map::get().region(region_id)
}

// ---- optional EVE sign-in ----------------------------------------------------------------------

/// The sign-in menu's state (waiting, last outcome, set up or not).
#[tauri::command]
fn sso_view(state: State<'_, AppState>) -> sso::SsoView {
    state.sso.view()
}

/// Changes who is signed in (settings), saves, and tells every window.
fn set_signed_in(app: &AppHandle, change: impl FnOnce(&mut std::collections::BTreeMap<String, String>)) {
    let state = app.state::<AppState>();
    let Ok(mut current) = state.settings.lock() else { return };
    change(&mut current.signed_in);
    let settings = current.clone();
    drop(current);
    if let Ok(mut p) = state.presence.lock() {
        p.set_signed(settings.signed_in.keys().filter_map(|id| id.parse().ok()));
    }
    let _ = settings.save(&state.settings_path);
    let _ = app.emit("vigil-settings", &settings);
}

/// Starts asking ESI about signed-in characters. Sends "vigil-presence" on a change, drops a
/// fit when ESI shows another ship type, and ends a sign-in EVE no longer accepts.
fn start_presence(app: &AppHandle, state: &AppState) {
    let on_change = app.clone();
    let on_end = app.clone();
    presence::run(
        state.presence.clone(),
        state.sso.clone(),
        move |view, ships, friends| {
            let state = on_change.state::<AppState>();
            let names = state.settings.lock().map(|s| s.signed_in.clone()).unwrap_or_default();
            let by_name: Vec<(&str, u32)> =
                ships.iter().filter_map(|(id, t)| Some((names.get(&id.to_string())?.as_str(), *t))).collect();
            if let Ok(mut fits) = state.fits.lock() {
                if fits.check_ship_types(by_name) {
                    let _ = on_change.emit_to("overlay", "vigil-fits", &fits.by_character);
                }
            }
            let _ = on_change.emit_to("overlay", "vigil-presence", &view);
            let _ = on_change.emit_to("context", "vigil-presence", &view);
            let by_name = friends_by_name(&names, friends);
            let _ = on_change.emit_to("context", "vigil-friends", &by_name);
        },
        move |id| {
            let state = on_end.state::<AppState>();
            let name = state.settings.lock().ok().and_then(|s| s.signed_in.get(&id.to_string()).cloned());
            set_signed_in(&on_end, |m| {
                m.remove(&id.to_string());
            });
            let who = name.unwrap_or_else(|| "A character".into());
            state.sso.note(format!("{who}: EVE no longer accepts the sign-in. Sign in again for extras."));
            let _ = on_end.emit("vigil-sso", state.sso.view());
        },
    );
}

/// Who each signed-in character counts as friendly, by character name (for LOCAL).
fn friends_by_name(
    names: &std::collections::BTreeMap<String, String>,
    friends: std::collections::BTreeMap<u64, presence::Friends>,
) -> std::collections::BTreeMap<String, presence::Friends> {
    friends.into_iter().filter_map(|(id, f)| Some((names.get(&id.to_string())?.clone(), f))).collect()
}

/// Who each signed-in character counts as friendly now (the context window asks once).
#[tauri::command]
fn friends_now(state: State<'_, AppState>) -> Result<std::collections::BTreeMap<String, presence::Friends>, String> {
    let names = state.settings.lock().map_err(|e| e.to_string())?.signed_in.clone();
    let friends = state.presence.lock().map_err(|e| e.to_string())?.friends();
    Ok(friends_by_name(&names, friends))
}

/// The trip log: every 2 s, what is new goes into the current trip file (trips folder next
/// to the settings).
fn start_trip(app: &AppHandle) {
    let app = app.clone();
    let _ = std::thread::Builder::new().name("vigil-trip".into()).spawn(move || {
        let state = app.state::<AppState>();
        let dir = trips_dir(&state);
        let mut journal = trip::Journal::open(&dir, evescout::now_ms());
        let mut recorder = trip::Recorder::default();
        recorder.seed(journal.last_systems());
        recorder.seed_visits(journal.arrivals());
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let snap = trip_snapshot(&state);
            let events = recorder.observe(&snap);
            if events.is_empty() {
                continue;
            }
            let written = journal.write(&events);
            let _ = app.emit_to("trips", "vigil-trip", ());
            match written {
                Ok(true) => recorder.new_trip(),
                Ok(false) => {}
                Err(_e) => {
                    #[cfg(debug_assertions)]
                    eprintln!("trip: could not write: {_e}");
                }
            }
        }
    });
}

/// The trips folder in use this run.
fn trips_dir(state: &AppState) -> PathBuf {
    state.trips_folder.clone()
}

/// Every trip, newest first (the trip report window).
#[tauri::command]
fn trips_list(state: State<'_, AppState>) -> Vec<trip::Summary> {
    trip::list(&trips_dir(&state), evescout::now_ms())
}

/// One trip's report: its stays and route events, in order.
#[tauri::command]
fn trip_report(state: State<'_, AppState>, id: String) -> Option<trip::Report> {
    trip::open_report(&trips_dir(&state), &id, evescout::now_ms())
}

/// Deletes a trip that has ended (only files in the trips folder).
#[tauri::command]
fn trip_delete(state: State<'_, AppState>, id: String) -> Result<(), String> {
    trip::delete(&trips_dir(&state), &id, evescout::now_ms())
}

/// Where exported trip reports go: the folder picked in settings, else Documents\Vigil\exports.
fn exports_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let state = app.state::<AppState>();
    let picked = state.settings.lock().map_err(|e| e.to_string())?.exports_dir.clone();
    match picked {
        Some(dir) => Ok(PathBuf::from(dir)),
        None => default_folder(app, Folder::Exports),
    }
}

/// Saves a trip report page (built by the trip log) as `trip_<trip>.html` in the exports
/// folder; the name comes from a listed trip, never from the page. Returns the file name.
#[tauri::command]
fn trip_export(app: AppHandle, state: State<'_, AppState>, id: String, html: String) -> Result<String, String> {
    if !trip::exists(&trips_dir(&state), &id) {
        return Err("No such trip.".into());
    }
    let dir = exports_dir(&app)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = format!("trip_{id}.html");
    std::fs::write(dir.join(&name), html).map_err(|e| e.to_string())?;
    Ok(name)
}

/// Shows an exported trip report in Explorer (or the exports folder).
#[tauri::command]
fn trip_reveal(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = exports_dir(&app)?;
    let file = dir.join(format!("trip_{id}.html"));
    if trip::exists(&trips_dir(&state), &id) && file.is_file() {
        app.opener().reveal_item_in_dir(&file).map_err(|e| e.to_string())
    } else {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
    }
}

// ---- show/hide hotkey, clear data, version (the settings window) ------------------------------

/// Vigil's own show/hide hotkey ("off" = none). It only registers a key with Windows; nothing
/// is ever sent to EVE (CLAUDE.md rule 1).
fn register_hotkey(app: &AppHandle, accel: &str) -> Result<(), String> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let keys = app.global_shortcut();
    keys.unregister_all().map_err(|e| e.to_string())?;
    if accel.eq_ignore_ascii_case("off") || accel.is_empty() {
        return Ok(());
    }
    keys.register(accel).map_err(|_| format!("{} is taken by another program.", accel.replace('+', " + ")))
}

/// The hotkey: hides every Vigil window, or shows them again.
fn toggle_hidden(app: &AppHandle) {
    let state = app.state::<AppState>();
    let hidden = !state.hidden.load(Ordering::SeqCst);
    state.hidden.store(hidden, Ordering::SeqCst);
    if hidden {
        app.state::<preview::Previews>().unzoom(app);
    }
    if let Some(w) = app.get_webview_window("overlay") {
        if hidden {
            let _ = w.hide();
        } else if state.started.load(Ordering::SeqCst) {
            let _ = w.show();
        }
    }
    let _ = show_panels(app);
}

/// Picks the show/hide hotkey: saved, then registered (an error when another program has it).
#[tauri::command]
fn set_hotkey(app: AppHandle, state: State<'_, AppState>, hotkey: String) -> Result<(), String> {
    let old = state.settings.lock().map_err(|e| e.to_string())?.hotkey.clone();
    if let Err(e) = register_hotkey(&app, &hotkey) {
        // Taken or not a key: the old one stays.
        let _ = register_hotkey(&app, &old);
        return Err(e);
    }
    let settings = {
        let mut s = state.settings.lock().map_err(|e| e.to_string())?;
        s.hotkey = hotkey;
        s.clone()
    };
    settings.save(&state.settings_path).map_err(|e| e.to_string())?;
    let _ = app.emit("vigil-settings", &settings);
    Ok(())
}

/// CLEAR TRIP LOG: after Windows' confirmation dialog, deletes every trip that has ended (the
/// one in progress stays, as in the trip log). Returns how many were deleted; none if cancelled.
#[tauri::command]
async fn clear_trips(app: AppHandle) -> Result<usize, String> {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let mut dialog = app
        .dialog()
        .message("Delete every trip in the trip log? The trip in progress stays. This cannot be undone.")
        .title("Clear trip log")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom("Clear trip log".into(), "Cancel".into()));
    if let Some(window) = app.get_webview_window("settings") {
        dialog = dialog.parent(&window);
    }
    if !dialog.blocking_show() {
        return Ok(0);
    }
    let state = app.state::<AppState>();
    let n = trip::clear_ended(&trips_dir(&state), evescout::now_ms());
    let _ = app.emit_to("trips", "vigil-trip", ());
    Ok(n)
}

// ---- voice -------------------------------------------------------------------------------------

/// An event's clip (overlay: callouts, tile words, fit words), for the main or an alt.
#[tauri::command]
fn voice_say(state: State<'_, AppState>, clip: String, main: bool) {
    if let Ok(asks) = state.voice.lock() {
        let _ = asks.send(voice::Ask::Say { clip, main });
    }
}

/// A ▶ button in the settings window: `clip` in `voice`, or the voice's sample clip.
#[tauri::command]
fn voice_preview(state: State<'_, AppState>, voice: String, clip: Option<String>) {
    if let Ok(asks) = state.voice.lock() {
        let _ = asks.send(voice::Ask::Preview { voice, clip: clip.unwrap_or_else(|| voice::SAMPLE.into()) });
    }
}

#[derive(Serialize)]
struct VoiceInfo {
    /// Every voice Vigil ships: id, name, and whether its files are all there.
    voices: Vec<(String, String, bool)>,
    /// What is missing (empty = the pack is complete).
    missing: Vec<String>,
    /// The alert clips of the chosen voice (else of a voice that is there), in pack order.
    clips: Vec<voice::ClipView>,
    /// The audio outputs (besides the system default).
    devices: Vec<String>,
}

/// Settings › Voice: the voices, the alerts table's rows and the audio outputs.
#[tauri::command]
fn voice_info(state: State<'_, AppState>) -> VoiceInfo {
    let pack = &state.voice_pack;
    let chosen = state.settings.lock().map(|s| s.voice_name.clone()).unwrap_or_default();
    let clips = pack.voices.get(&chosen).or_else(|| pack.voices.values().next()).map(|v| v.alerts()).unwrap_or_default();
    VoiceInfo {
        voices: voice::VOICES.iter().map(|(id, name)| ((*id).into(), (*name).into(), pack.voices.contains_key(*id))).collect(),
        missing: pack.missing.clone(),
        clips,
        devices: voice::devices(),
    }
}

/// PRIVACY.md as built into Vigil (Settings › About › Privacy): no network, no browser.
#[tauri::command]
fn privacy_text() -> &'static str {
    include_str!("../../PRIVACY.md")
}

/// The version shown in Settings › About, e.g. "0.1.0".
#[tauri::command]
fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

// ---- folders (the settings window) ------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Folder {
    Logs,
    Trips,
    Exports,
}

/// Each folder as the settings window shows it.
#[derive(Serialize)]
struct FolderView {
    which: &'static str,
    /// The folder chosen (the default if none was picked).
    path: String,
    /// Picked by the pilot (not the default).
    custom: bool,
    /// Chosen but not in use until Vigil starts again (logs, trips).
    restart: bool,
    /// EVE's logs folder: whether Chatlogs and Gamelogs are there, in plain words.
    ok: Option<bool>,
    status: Option<String>,
}

fn default_folder(app: &AppHandle, which: Folder) -> Result<PathBuf, String> {
    let docs = || app.path().document_dir().map_err(|e| e.to_string());
    Ok(match which {
        Folder::Logs => docs()?.join("EVE").join("logs"),
        Folder::Trips => app.state::<AppState>().settings_path.parent().map(|p| p.join("trips")).unwrap_or_default(),
        Folder::Exports => docs()?.join("Vigil").join("exports"),
    })
}

fn picked(settings: &mut Settings, which: Folder) -> &mut Option<String> {
    match which {
        Folder::Logs => &mut settings.logs_dir,
        Folder::Trips => &mut settings.trips_dir,
        Folder::Exports => &mut settings.exports_dir,
    }
}

#[tauri::command]
fn folders(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<FolderView>, String> {
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?.clone();
    let mut out = Vec::new();
    for (which, name, in_use) in [
        (Folder::Logs, "logs", Some(state.logs_dir.clone())),
        (Folder::Trips, "trips", Some(state.trips_folder.clone())),
        (Folder::Exports, "exports", None),
    ] {
        let choice = picked(&mut settings, which).clone();
        let path = match &choice {
            Some(p) => PathBuf::from(p),
            None => default_folder(&app, which)?,
        };
        let restart = in_use.is_some_and(|u| u != path);
        let (ok, status) = if which == Folder::Logs {
            let (chat, game) = (path.join("Chatlogs").is_dir(), path.join("Gamelogs").is_dir());
            let how = if choice.is_some() { "" } else { "found automatically · " };
            match (chat, game) {
                (true, true) => (Some(true), Some(format!("✓ {how}Chatlogs and Gamelogs present"))),
                (true, false) => (Some(false), Some("Gamelogs is missing: no combat, tackle or jump lines".into())),
                (false, true) => (Some(false), Some("Chatlogs is missing: no Local or system changes".into())),
                (false, false) => (Some(false), Some("No EVE logs here: pick the folder with Chatlogs and Gamelogs".into())),
            }
        } else {
            (None, None)
        };
        out.push(FolderView { which: name, path: path.display().to_string(), custom: choice.is_some(), restart, ok, status });
    }
    Ok(out)
}

/// Saves a folder choice (`None` = back to the default) and tells every window.
fn set_folder(app: &AppHandle, which: Folder, dir: Option<PathBuf>) -> Result<(), String> {
    let state = app.state::<AppState>();
    let default = default_folder(app, which)?;
    let settings = {
        let mut s = state.settings.lock().map_err(|e| e.to_string())?;
        *picked(&mut s, which) = dir.filter(|d| *d != default).map(|d| d.display().to_string());
        s.clone()
    };
    settings.save(&state.settings_path).map_err(|e| e.to_string())?;
    let _ = app.emit("vigil-settings", &settings);
    Ok(())
}

/// BROWSE: Windows' folder picker. EVE's logs folder must hold Gamelogs or Chatlogs.
/// Returns false when the pilot cancelled.
#[tauri::command]
async fn pick_folder(app: AppHandle, which: Folder) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let start = {
        let state = app.state::<AppState>();
        let chosen = picked(&mut state.settings.lock().map_err(|e| e.to_string())?.clone(), which).clone();
        match chosen {
            Some(p) => PathBuf::from(p),
            None => default_folder(&app, which)?,
        }
    };
    let title = match which {
        Folder::Logs => "EVE's logs folder (the one with Gamelogs and Chatlogs)",
        Folder::Trips => "Folder for trip files",
        Folder::Exports => "Folder for exported trip reports",
    };
    let mut dialog = app.dialog().file().set_title(title);
    if start.is_dir() {
        dialog = dialog.set_directory(&start);
    }
    if let Some(window) = app.get_webview_window("settings") {
        dialog = dialog.set_parent(&window);
    }
    let Some(chosen) = dialog.blocking_pick_folder() else { return Ok(false) };
    let dir = chosen.into_path().map_err(|e| e.to_string())?;
    if which == Folder::Logs && !dir.join("Gamelogs").is_dir() && !dir.join("Chatlogs").is_dir() {
        return Err("That folder has no Gamelogs or Chatlogs folder in it.".into());
    }
    set_folder(&app, which, Some(dir))?;
    Ok(true)
}

/// DEFAULT: back to the default folder.
#[tauri::command]
fn folder_default(app: AppHandle, which: Folder) -> Result<(), String> {
    set_folder(&app, which, None)
}

/// OPEN: the folder in use, in Explorer (trips and exports are made if missing).
#[tauri::command]
fn open_folder(app: AppHandle, state: State<'_, AppState>, which: Folder) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = match which {
        Folder::Logs => state.logs_dir.clone(),
        Folder::Trips => state.trips_folder.clone(),
        Folder::Exports => exports_dir(&app)?,
    };
    if which != Folder::Logs {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    } else if !dir.is_dir() {
        return Err("That folder is not there.".into());
    }
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

/// The pilot's side now: own characters, signed-in characters' blues, friendly tags.
fn our_side(state: &AppState) -> threat::Side {
    let (signed_in, friendly) = state.settings.lock().map(|s| (s.signed_in.clone(), s.friendly_tags.clone())).unwrap_or_default();
    let views = state.local.lock();
    let empty = local::Views::default();
    let views = views.as_deref().unwrap_or(&empty);
    state.presence.lock().map(|p| threat_view::side(&p, &signed_in, &friendly, views)).unwrap_or_default()
}

/// Everything the trip log looks at, at this moment.
fn trip_snapshot(state: &AppState) -> trip::Snapshot {
    let map = map::Map::get();
    let (paths, tiles) = state.trip.lock().map(|f| (f.paths.clone(), f.tiles.clone())).unwrap_or_default();
    let (dest, shortcut) = state.settings.lock().map(|s| (s.travel_dest.clone(), !s.travel_holes.is_empty())).unwrap_or_default();
    let side = our_side(state);
    let threat = state
        .threat
        .lock()
        .map(|t| {
            t.systems
                .iter()
                .map(|(name, a)| {
                    let level = serde_json::to_value(a.level).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
                    (name.clone(), (level, serde_json::to_value(&a.reasons).unwrap_or_default()))
                })
                .collect()
        })
        .unwrap_or_default();
    let kills = state
        .live
        .lock()
        .map(|live| {
            tiles
                .iter()
                .filter_map(|t| t.system.clone())
                .filter_map(|name| {
                    let id = map.system(&name)?.id;
                    match live.here_kills(id) {
                        ::threat::Kills::List(k) => Some((name, k.to_vec())),
                        _ => None,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    trip::Snapshot {
        now: evescout::now_ms(),
        paths,
        tiles,
        copies: state.copies.lock().map(|c| c.all()).unwrap_or_default(),
        locals: state.local.lock().map(|l| l.0.clone()).unwrap_or_default(),
        side,
        threat,
        kills,
        dest,
        shortcut,
        intel: state.intel.lock().map(|v| v.clone()).unwrap_or_default(),
    }
}

/// Works out the threat level of every system a character is in, every 2 s, and sends
/// "vigil-threat" to the overlay and the context window when it changes.
fn start_threat(app: &AppHandle) {
    let app = app.clone();
    std::thread::Builder::new()
        .name("vigil-threat".into())
        .spawn(move || {
            let mut last = String::new();
            loop {
                let state = app.state::<AppState>();
                let inputs = threat_view::Inputs {
                    live: &state.live,
                    copies: &state.copies,
                    local: &state.local,
                    presence: &state.presence,
                    signed_in: state.settings.lock().map(|s| s.signed_in.clone()).unwrap_or_default(),
                    friendly: state.settings.lock().map(|s| s.friendly_tags.clone()).unwrap_or_default(),
                };
                // No threat level without zKillboard.
                let view = if online::on() { threat_view::build(&inputs) } else { Default::default() };
                if let Ok(mut s) = state.threat.lock() {
                    *s = view.clone();
                }
                let json = serde_json::to_string(&view).unwrap_or_default();
                if json != last {
                    last = json;
                    let _ = app.emit_to("overlay", "vigil-threat", &view);
                    let _ = app.emit_to("context", "vigil-threat", &view);
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        })
        .expect("start the threat thread");
}

/// The threat level of every system a character is in (the windows ask once; then
/// "vigil-threat").
#[tauri::command]
fn threat_now(state: State<'_, AppState>) -> Result<threat_view::ThreatView, String> {
    Ok(state.threat.lock().map_err(|e| e.to_string())?.clone())
}

/// What ESI says about signed-in characters now (the overlay asks once; then "vigil-presence").
#[tauri::command]
fn presence_now(state: State<'_, AppState>) -> Result<std::collections::BTreeMap<String, presence::CharView>, String> {
    Ok(state.presence.lock().map_err(|e| e.to_string())?.view())
}

/// Signs `character` (a tile's name) in: EVE's login page opens in the browser; the result
/// comes as a "vigil-sso" event.
#[tauri::command]
fn sso_sign_in(app: AppHandle, state: State<'_, AppState>, character: String) -> Result<(), String> {
    let sso = state.sso.clone();
    if !sso.begin(&character) {
        return Err("A sign-in is already waiting, or sign-in is not set up.".into());
    }
    let _ = app.emit("vigil-sso", sso.view());
    std::thread::Builder::new()
        .name("sso".into())
        .spawn(move || {
            use tauri_plugin_opener::OpenerExt;
            let opener = app.clone();
            let result = sso.run(|url| opener.opener().open_url(url, None::<&str>).map_err(|e| e.to_string()));
            if let Ok(who) = result {
                set_signed_in(&app, |m| {
                    m.insert(who.character_id.to_string(), who.name.clone());
                });
                if who.name != character {
                    sso.note(format!("Signed in as {} (not {character}): the extras go to {}.", who.name, who.name));
                }
            }
            let _ = app.emit("vigil-sso", sso.view());
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Stops waiting for the browser.
#[tauri::command]
fn sso_cancel(state: State<'_, AppState>) {
    state.sso.cancel();
}

/// Signs a character out: CCP drops the token, and Vigil forgets it.
#[tauri::command]
fn sso_sign_out(app: AppHandle, state: State<'_, AppState>, character_id: String) -> Result<(), String> {
    let id: u64 = character_id.parse().map_err(|_| "bad character id")?;
    let sso = state.sso.clone();
    set_signed_in(&app, |m| {
        m.remove(&character_id);
    });
    std::thread::Builder::new()
        .name("sso-out".into())
        .spawn(move || {
            sso.sign_out(id);
            sso.note(String::new());
            let _ = app.emit("vigil-sso", sso.view());
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// YES in the power button's "Quit Vigil?". With an update waiting, Vigil's windows close, the
/// update installs and Vigil is not started again (the pilot asked to quit). Only this quit
/// installs: a Windows shutdown or log-off never comes here.
#[tauri::command]
async fn quit(app: AppHandle) {
    if updater::waiting(&app).is_some() {
        hide_all_windows(&app);
        // Returns only if the install failed (logged); nothing waits any more, so the next
        // check downloads it again.
        let _ = updater::install(&app, false);
    }
    app.exit(0);
}

/// RESTART NOW in Settings › About: installs the waiting update and starts Vigil again, as an
/// install at start does. Returns only with an error.
#[tauri::command]
async fn restart_to_update(app: AppHandle) -> Result<(), String> {
    if updater::waiting(&app).is_none() {
        return Err(updater::NOTHING_WAITING.into());
    }
    hide_all_windows(&app);
    let result = updater::install(&app, true);
    // Failed: show the windows again so the pilot is not left with nothing.
    if let Some(win) = app.get_webview_window("overlay") {
        let _ = win.show();
    }
    if let Some(win) = app.get_webview_window("settings") {
        let _ = win.show();
    }
    result
}

/// The version of the update that waits (Settings › About, the power button, UPDATE READY);
/// the event `vigil-update-ready` says the same when a download completes.
#[tauri::command]
fn update_waiting(app: AppHandle) -> Option<String> {
    updater::waiting(&app)
}

/// Nothing of Vigil's stays over the game while the installer runs. The pause lets the web
/// windows (mapper, websites) write their sign-ins before the installer closes Vigil.
fn hide_all_windows(app: &AppHandle) {
    for win in app.windows().values() {
        let _ = win.hide();
    }
    std::thread::sleep(Duration::from_millis(500));
}

/// Extra room around each clickable area, so a pointer at a tile's edge still counts.
const HIT_MARGIN: f64 = 6.0;

/// Lets clicks pass through the overlay except over its tiles: every 50 ms, checks whether
/// the pointer is over a clickable area and turns mouse capture on or off.
fn watch_cursor(app: AppHandle) {
    std::thread::Builder::new()
        .name("vigil-cursor".into())
        .spawn(move || {
            let mut ignoring: Option<bool> = None;
            loop {
                std::thread::sleep(Duration::from_millis(50));
                let Some(win) = app.get_webview_window("overlay") else { continue };
                if !win.is_visible().unwrap_or(false) {
                    continue;
                }
                let (Ok(cursor), Ok(pos), Ok(scale)) = (app.cursor_position(), win.outer_position(), win.scale_factor())
                else {
                    continue;
                };
                let x = (cursor.x - f64::from(pos.x)) / scale;
                let y = (cursor.y - f64::from(pos.y)) / scale;
                let state = app.state::<AppState>();
                let over = state.hit_rects.lock().map(|rects| {
                    rects.iter().any(|r| {
                        x >= r[0] - HIT_MARGIN && x < r[0] + r[2] + HIT_MARGIN && y >= r[1] - HIT_MARGIN && y < r[1] + r[3] + HIT_MARGIN
                    })
                });
                // A zoomed preview (its own window takes no clicks) shrinks back as soon as the
                // pointer leaves the preview it came from, even if the page missed the leave.
                let previews = app.state::<preview::Previews>();
                if let Some(r) = previews.zoom_from() {
                    if !(x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]) {
                        previews.unzoom(&app);
                    }
                }
                let ignore = !over.unwrap_or(true);
                if ignoring != Some(ignore) && win.set_ignore_cursor_events(ignore).is_ok() {
                    ignoring = Some(ignore);
                }
            }
        })
        .expect("start the cursor thread");
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        toggle_hidden(app);
                    }
                })
                .build(),
        )
        .setup(|app| {
            updater::install_waiting(app.handle());
            // VIGIL_LOGS_DIR points Vigil at another folder (demo and tests); tiles then come
            // from the logs, since no EVE client runs for those characters.
            let env_dir = std::env::var_os("VIGIL_LOGS_DIR");
            let tiles_from_logs = env_dir.is_some() || !cfg!(windows);
            let settings_path = app.path().app_config_dir()?.join("settings.json");
            let mut loaded = Settings::load(&settings_path);
            online::set(loaded.online_features);
            let version = env!("CARGO_PKG_VERSION");
            let updated = updater::updated_from(loaded.last_version.as_deref(), version);
            if loaded.last_version.as_deref() != Some(version) {
                loaded.last_version = Some(version.into());
                let _ = loaded.save(&settings_path);
            }
            // EVE's logs: the folder picked in settings (if it is still there), else the default.
            let logs_dir = match (env_dir, loaded.logs_dir.as_deref().map(PathBuf::from).filter(|d| d.is_dir())) {
                (Some(dir), _) => PathBuf::from(dir),
                (None, Some(dir)) => dir,
                (None, None) => app.path().document_dir()?.join("EVE").join("logs"),
            };
            let trips_folder = match &loaded.trips_dir {
                Some(dir) => PathBuf::from(dir),
                None => settings_path.parent().map(|p| p.join("trips")).unwrap_or_default(),
            };
            let fits_path = app.path().app_config_dir()?.join("fits.json");
            // EVEShipFit's data files: bundled with the app; in a debug build also the
            // repository's data/esf (tools/fetch_esf_data.py).
            let mut esf_dirs = Vec::new();
            if let Ok(dir) = app.path().resource_dir() {
                esf_dirs.push(dir.join("esf"));
            }
            #[cfg(debug_assertions)]
            esf_dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/esf"));
            fits::set_data_dirs(esf_dirs);
            let settings = Mutex::new(loaded);
            let voice_pack = Arc::new(voice::Pack::load(voice::pack_dir(app.path().resource_dir().ok()).as_deref()));
            let (voice_asks, voice_heard) = std::sync::mpsc::channel();
            let wh_list = wh_groups::WhGroups::load(&wh_groups::path(app.path().resource_dir().ok()));
            if let Err(e) = &wh_list {
                eprintln!("vigil: known wormhole groups not loaded: {e}");
            }
            let site_guide = sites::Guide::load(&sites::guide_path(app.path().resource_dir().ok()));
            if let Err(e) = &site_guide {
                eprintln!("vigil: site guide not loaded: {e}");
            }
            let rykki = sites::Sites::load(&sites::rykki_path(app.path().resource_dir().ok()));
            if let Err(e) = &rykki {
                eprintln!("vigil: Rykki's Guide data not loaded: {e}");
            }
            let site_names = sites::Names::new(rykki.as_ref().ok(), site_guide.as_ref().ok());
            app.manage(AppState {
                site_names,
                logs_dir,
                trips_folder,
                hidden: AtomicBool::new(false),
                aside: AtomicBool::new(false),
                mapper_url_shown: Mutex::new(String::new()),
                zkill_page: Mutex::new(None),
                tiles_from_logs,
                settings_path,
                settings,
                engine: Mutex::new(None),
                started: AtomicBool::new(false),
                hit_rects: Mutex::new(Vec::new()),
                live: Arc::new(Mutex::new(live::Live::default())),
                copies: Arc::new(Mutex::new(clip::Copies::default())),
                local: Arc::new(Mutex::new(local::Views::default())),
                local_asks: Mutex::new(None),
                rykki,
                site_guide,
                fits: Arc::new(Mutex::new(fits::Fits::load(&fits_path))),
                sso: Arc::new(sso::Sso::new(sso::Config::built_in(), Box::new(sso::CredentialVault))),
                presence: Arc::new(Mutex::new(presence::Presence::default())),
                threat: Mutex::new(threat_view::ThreatView::default()),
                scout: Arc::new(Mutex::new(evescout::Scout::default())),
                trip: Arc::new(Mutex::new(trip::Feed::default())),
                voice_pack: voice_pack.clone(),
                voice: Mutex::new(voice_asks),
                wh_groups: wh_list,
                intel: Mutex::new(Vec::new()),
                updated,
            });
            app.manage(preview::Previews::new());
            app.manage(preview::Sizes::default());
            updater::run(app.handle().clone());
            voice::run(app.handle().clone(), voice_pack, voice_heard);

            // The windows ("create": false in tauri.conf.json) are made only now, after the
            // state above: a page that loads fast would otherwise ask for settings too early.
            for config in app.config().app.windows.clone() {
                tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?.build()?;
            }

            watch_cursor(app.handle().clone());
            // Client previews (CLIENT_PREVIEW.md): waits quietly while they are off.
            preview::run(app.handle().clone());
            let hotkey = app.state::<AppState>().settings.lock().map(|s| s.hotkey.clone()).unwrap_or_default();
            if let Err(_e) = register_hotkey(app.handle(), &hotkey) {
                #[cfg(debug_assertions)]
                eprintln!("hotkey: {_e}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ready_check,
            region_map,
            system_brief,
            local_views,
            open_zkill_pilot,
            open_zkill_corp,
            route,
            route_off,
            trips_list,
            trip_report,
            trip_export,
            trip_reveal,
            trip_delete,
            folders,
            set_hotkey,
            clear_trips,
            app_version,
            privacy_text,
            voice_say,
            voice_preview,
            voice_info,
            site_host,
            site_back,
            site_reload,
            site_fold,
            zkill_close,
            zkill_in_browser,
            update_website,
            website_header,
            website_window,
            clear_websites,
            chat_channels,
            intel_now,
            pick_folder,
            folder_default,
            open_folder,
            suggest_systems,
            set_in_eve,
            open_zkill_kill,
            credits::open_credit,
            credits::open_licences,
            links::discord_invite,
            links::open_discord,
            share_copy,
            site_cards,
            open_wiki_page,
            site_guide_version,
            fits_now,
            live_now,
            latest_copies,
            open_zkill,
            start_overlay,
            show_overlay,
            switch_to,
            set_hit_rects,
            load_settings,
            update_settings,
            sso_view,
            presence_now,
            friends_now,
            threat_now,
            sso_sign_in,
            sso_cancel,
            sso_sign_out,
            quit,
            restart_to_update,
            update_waiting,
            preview::set_previews,
            preview::preview_zoom,
            preview::preview_sizes
        ])
        .build(tauri::generate_context!())
        .expect("error while running Vigil")
        .run(|_, event| {
            // zKillboard's live feed goes on from here next time ("persist your sequence").
            if let tauri::RunEvent::Exit = event {
                r2z2::save_on_quit();
            }
        });
}
