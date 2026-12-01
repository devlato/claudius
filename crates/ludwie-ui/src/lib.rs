//! ludwie studio: the visual front end of ludwie, written with egui / eframe so the same code runs as a native
//! window and as a web app (wasm32, built with trunk). It is a client of the ludwie server (`ludwie-api` is the
//! wire contract): it long-polls `/api/state`, sends `Command`s to `/api/command` and plays the latest render.
//!
//! Without a server (`--mock`, env `LUDWIE_MOCK=1`, `?mock` on the web, or "Use the demo" in the app) a built-in
//! mock plays the server's part with a generated song, so every panel works offline.

#![forbid(unsafe_code)]

mod app;
mod audio;
mod cmds;
#[cfg(not(target_arch = "wasm32"))]
mod desktop;
#[cfg(any(not(target_arch = "wasm32"), feature = "plan"))]
mod devplan;
mod edits;
mod keep;
mod live;
mod mark;
mod mock;
mod music;
mod native;
mod net;
mod panels;
mod pick;
#[cfg(not(target_arch = "wasm32"))]
mod radio;
mod settings;
mod theme;
mod themes;
mod tour;
mod widgets;

pub use app::Studio;
pub use native::{Assistant, Connected, Native, TakenOver, Update};
pub use net::Connection;

/// The id eframe stores the studio's preferences under (the window's title is the app's name, ludwie).
pub const APP_NAME: &str = "ludwie studio";

/// Where `trunk build --release` (run in this crate) puts the web app: serve this folder at `/` and the API under
/// `/api` on the same origin.
pub const WEB_DIST: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/dist");

/// Opens the studio in a native window and runs until it is closed.
///
/// `server` is the base URL of the ludwie server (`http://127.0.0.1:7878`, or `host:port`); when `None`, env
/// `LUDWIE_SERVER` is used, else `http://127.0.0.1:7878`. `"mock"` (or env `LUDWIE_MOCK=1`) runs against the
/// built-in demo instead of a server. `native` is what the window may do on this computer (connect assistants):
/// `ludwie studio` provides it.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_native(server: Option<String>, native: Option<std::sync::Arc<dyn Native>>) -> eframe::Result<()> {
    run_native_with(Connection::native(server), native)
}

/// The studio's settings file from before claudius became ludwie (design 0031), while ludwie has none of its own:
/// eframe keeps it in a folder named after the window's app id, which was `claudius-studio`. The file stays where it
/// is, and the studio goes on keeping its settings there.
#[cfg(not(target_arch = "wasm32"))]
fn settings_before_the_rename() -> Option<std::path::PathBuf> {
    let now = eframe::storage_dir("ludwie-studio")?.join("app.ron");
    let before = eframe::storage_dir("claudius-studio")?.join("app.ron");
    (!now.exists() && before.exists()).then_some(before)
}

/// Like [`run_native`], with the connection spelled out.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_native_with(connection: Connection, native: Option<std::sync::Arc<dyn Native>>) -> eframe::Result<()> {
    let viewport = eframe::egui::ViewportBuilder::default()
        .with_title("ludwie")
        .with_app_id("ludwie-studio")
        .with_icon(eframe::icon_data::from_png_bytes(icon_png()).unwrap_or_default())
        .with_inner_size([1600.0, 1000.0])
        .with_min_inner_size([1100.0, 680.0]);
    // On a Mac the studio's top bar is the window's title bar: the window's content runs up under a title bar with
    // nothing drawn or written in it, and the window's own buttons sit at the top bar's left, on its middle line
    // (`panels::transport::window_buttons`, `ludwie_macos::window_buttons_at`), which moves and zooms the window as a
    // title bar does (`app::title_bar`).
    #[cfg(target_os = "macos")]
    let viewport = viewport.with_fullsize_content_view(true).with_title_shown(false).with_titlebar_shown(false);
    #[cfg(target_os = "macos")]
    ludwie_macos::window_buttons_at(
        f64::from(panels::transport::TOP_BAR) / 2.0,
        f64::from(panels::transport::BUTTONS_LEFT),
    );
    let options =
        eframe::NativeOptions { viewport, persistence_path: settings_before_the_rename(), ..Default::default() };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            let mut studio = Studio::new(cc, connection);
            studio.native = native;
            Ok(Box::new(studio))
        }),
    )
}

/// Opens the song at `path` in the studio as if it had been chosen with Open: a project (`.ludwie`, or a `.zip` as
/// earlier demos saved them), a blueprint (`.json`) or a script (`.rhai`). For a song the system asks the app to open
/// (a project double-clicked in the Finder or Explorer, or `ludwie studio FILE`): read on a thread of its own, it
/// opens in the window's next frame, or in its first when the window is still to open.
#[cfg(not(target_arch = "wasm32"))]
pub fn open_file(path: &std::path::Path) {
    let path = path.to_path_buf();
    std::thread::spawn(move || pick::take_path(pick::Want::Song, &path));
}

/// The window's icon, from `cargo xtask icons`. eframe puts egui's logo there otherwise, in the Dock too: on a Mac it
/// replaces the app's icon while the studio runs, so the Mac gets the icon on Apple's grid, with its margin.
#[cfg(not(target_arch = "wasm32"))]
fn icon_png() -> &'static [u8] {
    if cfg!(target_os = "macos") {
        include_bytes!("../assets/icon-macos.png")
    } else {
        include_bytes!("../assets/icon.png")
    }
}

/// Starts the studio in the page's `<canvas id="{canvas_id}">`, talking to the page's own origin (or `?server=URL`,
/// or the demo with `?mock`). Used by the trunk build (`index.html` + `main.rs`).
#[cfg(target_arch = "wasm32")]
pub async fn start_web(canvas_id: &str) -> Result<(), wasm_bindgen::JsValue> {
    use wasm_bindgen::JsCast as _;
    let document = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let canvas = document
        .get_element_by_id(canvas_id)
        .ok_or_else(|| format!("no element #{canvas_id}"))?
        .dyn_into::<web_sys::HtmlCanvasElement>()?;
    let connection = Connection::web();
    let fallback = !Connection::web_chosen();
    let result = eframe::WebRunner::new()
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(move |cc| {
                let mut studio = Studio::new(cc, connection);
                studio.fallback_to_demo = fallback;
                Ok(Box::new(studio))
            }),
        )
        .await;
    // the page's outline of the studio (index.html) goes, or says why the studio did not start where it said how much
    // of it had arrived
    if let Some(loading) = document.get_element_by_id("loading") {
        match &result {
            Ok(()) => loading.remove(),
            Err(e) => {
                let why = e
                    .as_string()
                    .or_else(|| e.dyn_ref::<js_sys::Error>().map(|e| String::from(e.message())))
                    .unwrap_or_else(|| format!("{e:?}"));
                loading.set_class_name("failed");
                _ = loading.remove_attribute("aria-busy");
                if let Ok(Some(meter)) = loading.query_selector(".meter b") {
                    _ = meter.remove_attribute("style");
                }
                if let Ok(Some(said)) = loading.query_selector(".said") {
                    _ = said.set_attribute("role", "alert");
                    said.set_text_content(Some(&format!("The studio could not start: {why}")));
                }
            }
        }
    }
    result
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #[test]
    fn the_window_icon_is_a_square_png() {
        let icon = eframe::icon_data::from_png_bytes(super::icon_png()).unwrap();
        assert!(icon.width >= 256 && icon.width == icon.height, "{}x{}", icon.width, icon.height);
    }
}
