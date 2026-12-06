//! The worker's side: a `Host` and the messages to and from the page.

use std::cell::RefCell;
use std::rc::Rc;

use ludwie::audio::Stereo;
use ludwie::export;
use ludwie_api::{Command, ReleaseDetails, Reply};
use ludwie_session::host::{Host, Recording, SoundAsk};
use ludwie_session::listen::Listen;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{DedicatedWorkerGlobalScope, MessageEvent};

use crate::crew::{self, Crew, Said};
use crate::due::Due;

struct Engine {
    host: Host,
    scope: DedicatedWorkerGlobalScope,
    /// when the render on its way comes (`due`): the commands that come before it are made first, and it renders them
    /// all at once
    due: Due,
    /// the timer of the render on its way, cleared when a render due sooner takes its place
    timer: Option<i32>,
    /// the crew making the tracks of the next render, which waits for it
    crew: Option<Crew>,
    /// how many workers a crew has (none after one failed: the engine makes the tracks itself)
    crew_size: usize,
    /// the files of the song's instruments are being fetched, and the render waits for them
    fetching: bool,
    /// the files that could not be fetched, which are not asked for again: each pack's and its path in it (every kit
    /// has a `bd/0.ogg`)
    missing: std::collections::BTreeSet<(String, String)>,
    /// a phone's asks for sounds of the song that came while its files were being fetched, answered once they are in
    asks: Vec<serde_json::Value>,
    /// whether a song has rendered, after which the fuller packs (`more`) come
    rendered: bool,
    /// whether the page holds the fuller packs back (`{"more_sounds": "ask"}`: a visitor on mobile data who has not said
    /// yes) until it lets them come (`{"more_sounds": "go"}`)
    held: bool,
    /// whether the fuller packs were asked for: once
    widened: bool,
}

type Shared = Rc<RefCell<Engine>>;

pub fn start() {
    std::panic::set_hook(Box::new(|info| web_sys::console::error_1(&format!("ludwie engine: {info}").into())));
    let scope: DedicatedWorkerGlobalScope = js_sys::global().unchecked_into();
    if crew::member(&scope) {
        crew::serve(scope);
        return;
    }
    let engine = Rc::new(RefCell::new(Engine {
        host: Host::new(js_sys::Date::now() as u64),
        scope: scope.clone(),
        due: Due::default(),
        timer: None,
        crew: None,
        crew_size: crew::size(&scope),
        fetching: false,
        missing: Default::default(),
        asks: Vec::new(),
        rendered: false,
        held: false,
        widened: false,
    }));
    let e = engine.clone();
    let onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |m: MessageEvent| receive(&e, &m));
    scope.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
    onmessage.forget();
    // the page holds what it sends until the engine says something, so the first song draws on the packs
    wasm_bindgen_futures::spawn_local(async move {
        packs(&scope).await;
        let state = engine.borrow().host.state();
        let library = serde_json::json!({ "instruments": instruments() });
        post(&scope, &serde_json::json!({ "state": state, "sounds": Host::sounds(), "library": library }), None);
    });
}

/// The bytes at `url` (relative to the engine's own script), or why there are none.
async fn fetched(scope: &DedicatedWorkerGlobalScope, url: &str) -> Result<Vec<u8>, String> {
    body(scope.fetch_with_str(url), url).await
}

/// the bytes of the response `fetch` promises for `url`, or why there are none
async fn body(fetch: js_sys::Promise, url: &str) -> Result<Vec<u8>, String> {
    let why = |e: JsValue| format!("{url}: {}", e.as_string().unwrap_or_else(|| format!("{e:?}")));
    let response: web_sys::Response =
        wasm_bindgen_futures::JsFuture::from(fetch).await.map_err(why)?.dyn_into().map_err(why)?;
    if !response.ok() {
        return Err(format!("{url}: {} {}", response.status(), response.status_text()));
    }
    let buffer = wasm_bindgen_futures::JsFuture::from(response.array_buffer().map_err(why)?).await.map_err(why)?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

/// The web studio's sample packs beside the engine (`packs/index.json` names them, each with an index of its own),
/// handed to it as installed: songs then draw their instruments, whose files are fetched as a song needs them
/// (`fetch_files`). Without them (a page served without its packs), every sound is synthesized.
async fn packs(scope: &DedicatedWorkerGlobalScope) {
    let Ok(list) = fetched(scope, "packs/index.json").await else { return };
    let v: serde_json::Value = serde_json::from_slice(&list).unwrap_or_default();
    // the browser fetches the indexes side by side, each from when it is asked for
    let pending: Vec<(&str, String, js_sys::Promise)> = v["packs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p.as_str())
        .map(|name| {
            let url = format!("packs/{name}/index.json");
            let fetch = scope.fetch_with_str(&url);
            (name, url, fetch)
        })
        .collect();
    for (name, url, fetch) in pending {
        let index = body(fetch, &url)
            .await
            .and_then(|b| serde_json::from_slice::<ludwie_packs::PackIndex>(&b).map_err(|e| e.to_string()));
        match index {
            Ok(ix) => ludwie_packs::provide(ix),
            Err(why) => web_sys::console::warn_1(&format!("ludwie engine: no pack {name}: {why}").into()),
        }
    }
}

/// Whether the song's instruments play files it has not fetched yet: if so they are fetched, all at once, and handed to
/// the engine, and the render comes once they are in (one that cannot be fetched is not asked for again).
fn fetch_files(engine: &Shared) -> bool {
    let mut e = engine.borrow_mut();
    if e.fetching {
        return true;
    }
    let wanted: Vec<(String, String, String)> = ludwie_packs::wanted(&e.host.instruments())
        .into_iter()
        .filter(|(pack, path, _)| !e.missing.contains(&(pack.clone(), path.clone())))
        .collect();
    if wanted.is_empty() {
        return false;
    }
    e.fetching = true;
    let (later, scope) = (engine.clone(), e.scope.clone());
    wasm_bindgen_futures::spawn_local(async move {
        // the browser fetches them side by side, each from when it is asked for; each is handed over as it comes
        let pending: Vec<_> = wanted.into_iter().map(|w| (scope.fetch_with_str(&w.2), w)).collect();
        let mut missing = Vec::new();
        for (fetch, (pack, path, url)) in pending {
            let got = body(fetch, &url)
                .await
                .and_then(|b| ludwie_packs::provide_file(&pack, &path, b).map_err(|e| format!("{e:#}")));
            if let Err(why) = got {
                web_sys::console::warn_1(&format!("ludwie engine: {why}").into());
                missing.push((pack, path));
            }
        }
        let mut e = later.borrow_mut();
        e.fetching = false;
        e.missing.extend(missing);
        let asks = std::mem::take(&mut e.asks);
        drop(e);
        for ask in &asks {
            sound(&later.borrow(), ask);
        }
        schedule(&later);
    });
    true
}

/// whether track `name` of `project` plays a sampled instrument, whose files only the engine holds
fn sampled(project: &ludwie::model::Project, name: &str) -> bool {
    project
        .tracks
        .iter()
        .find(|t| t.name == name)
        .is_some_and(|t| t.sound.each().iter().any(|s| matches!(s, ludwie::model::Sound::Instrument { .. })))
}

fn receive(engine: &Shared, m: &MessageEvent) {
    let data = m.data();
    let Some(text) = js_sys::Reflect::get(&data, &"json".into()).ok().and_then(|j| j.as_string()) else { return };
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    if let Some(secs) = v["playhead"].as_f64() {
        engine.borrow_mut().host.set_playhead(secs, v["playing"].as_bool().unwrap_or(false));
        return;
    }
    // the page holds the fuller packs back (a visitor on mobile data who has not said yes) or lets them come
    if let Some(say) = v["more_sounds"].as_str() {
        engine.borrow_mut().held = say != "go";
        widen(engine);
        return;
    }
    if let Some(w) = v.get("window") {
        window(engine, w["from"].as_f64().unwrap_or(0.0), w["secs"].as_f64().unwrap_or(1.0));
        return;
    }
    if v.get("reference").is_some() {
        post(&engine.borrow().scope, &serde_json::json!({ "reference": Host::reference() }), None);
        return;
    }
    if let Some(ask) = v.get("sound") {
        // played before the song's files are in, an instrument would sound nothing
        if fetch_files(engine) {
            engine.borrow_mut().asks.push(ask.clone());
        } else {
            sound(&engine.borrow(), ask);
        }
        return;
    }
    if let Some(ask) = v.get("encode") {
        let samples = js_sys::Reflect::get(&data, &"audio".into())
            .ok()
            .and_then(|a| a.dyn_into::<js_sys::Float32Array>().ok())
            .map(|a| a.to_vec())
            .unwrap_or_default();
        encode(&engine.borrow().scope, ask, &samples);
        return;
    }
    // the song as a project, with the release the page keeps for it (its details, and the artwork as the bytes)
    if let Some(ask) = v.get("project") {
        let e = engine.borrow();
        let id = ask["id"].as_u64().unwrap_or(0);
        let details = serde_json::from_value::<Option<ReleaseDetails>>(ask["release"].clone()).ok().flatten();
        let artwork = bytes_of(&data);
        match e.host.project(details.as_ref().map(|d| (d, artwork.as_deref()))) {
            Ok(zip) => {
                let json = serde_json::json!({ "encoded": { "id": id, "extension": ludwie::song::PROJECT_EXTENSION, "mime": "application/octet-stream" } });
                post_bytes(&e.scope, &json, js_sys::Uint8Array::from(zip.as_slice()));
            }
            Err(why) => post(&e.scope, &serde_json::json!({ "encoded": { "id": id, "error": why } }), None),
        }
        return;
    }
    // the artwork the page keeps, the file itself: what it is, and the preview Publish shows, or why it is none
    if let Some(ask) = v.get("artwork") {
        let version = ask["version"].as_u64().unwrap_or(0);
        let e = engine.borrow();
        let said = bytes_of(&data)
            .ok_or_else(|| "no artwork came".to_string())
            .and_then(|a| ludwie_session::release::artwork(&a));
        match said {
            Ok((label, png)) => post_bytes(
                &e.scope,
                &serde_json::json!({ "artwork": { "version": version, "label": label } }),
                js_sys::Uint8Array::from(png.as_slice()),
            ),
            Err(why) => post(&e.scope, &serde_json::json!({ "artwork": { "version": version, "error": why } }), None),
        }
        return;
    }
    // the radio's page samples as the studio demo does: which of a search's finds are worth fetching for a role, and
    // after a song, the recordings it plays, which it credits
    if let Some(ask) = v.get("choose") {
        let results = ask["results"].as_array().cloned().unwrap_or_default();
        let (genre, role) = (ask["genre"].as_str().unwrap_or_default(), ask["role"].as_str().unwrap_or_default());
        let chosen = ludwie_session::host::worth_trying(genre, role, &results);
        post(&engine.borrow().scope, &serde_json::json!({ "chosen": { "id": ask["id"], "recordings": chosen } }), None);
        return;
    }
    if let Some(ask) = v.get("sampled_from") {
        let e = engine.borrow();
        let found = e.host.sampled_from();
        post(&e.scope, &serde_json::json!({ "sampled_from": { "id": ask["id"], "found": found } }), None);
        return;
    }
    if let Some(r) = v.get("recording") {
        let id = v["id"].as_u64().unwrap_or(0);
        let bytes = bytes_of(&data).unwrap_or_default();
        let made = serde_json::from_value::<Recording>(r.clone())
            .map_err(|e| format!("no recording the engine knows: {e}"))
            .and_then(|r| engine.borrow_mut().host.sample(r, bytes));
        let sampled = match made {
            Ok(p) => serde_json::json!({ "id": id, "ok": true, "prepared": p }),
            Err(why) => serde_json::json!({ "id": id, "ok": false, "why": why }),
        };
        let e = engine.borrow();
        post(&e.scope, &serde_json::json!({ "sampled": sampled, "state": e.host.state() }), None);
        return;
    }
    if let Some(l) = v.get("listen") {
        let bytes = bytes_of(&data).unwrap_or_default();
        let (what, reply) = match serde_json::from_value::<Listen>(l.clone()) {
            Ok(l) => {
                // a remake goes a stage a turn (`render`), so that a stop sent meanwhile is read between them, and
                // answers once it is made or stopped
                let started = engine.borrow_mut().host.start_listen(&l, bytes);
                let Some(reply) = started else {
                    let e = engine.borrow();
                    post(&e.scope, &serde_json::json!({ "state": e.host.state() }), None);
                    drop(e);
                    schedule(engine);
                    return;
                };
                (l.what().to_string(), reply)
            }
            Err(e) => {
                let why = format!("nothing the engine listens for: {e}");
                ("listen".to_string(), Reply { ok: false, message: why, version: 0 })
            }
        };
        let heard = engine.borrow_mut().host.take_listened();
        // a project opened brings the release it carries, its artwork as the message's bytes
        let release = engine.borrow_mut().host.take_opened_release();
        let e = engine.borrow();
        let mut answer = serde_json::json!({ "what": what, "reply": reply, "heard": heard, "state": e.host.state() });
        match release {
            Some((details, artwork)) => {
                answer["release"] = serde_json::to_value(&details).unwrap_or_default();
                match artwork {
                    Some(a) => post_bytes(&e.scope, &answer, js_sys::Uint8Array::from(a.as_slice())),
                    None => post(&e.scope, &answer, None),
                }
            }
            None => post(&e.scope, &answer, None),
        }
        drop(e);
        schedule(engine);
        return;
    }
    let what = v["what"].as_str().unwrap_or_default().to_string();
    let reply = match serde_json::from_value::<Command>(v["command"].clone()) {
        Ok(c) => engine.borrow_mut().host.command(c),
        Err(e) => Reply { ok: false, message: format!("{what} is no command the engine knows: {e}"), version: 0 },
    };
    let e = engine.borrow();
    post(&e.scope, &serde_json::json!({ "what": what, "reply": reply, "state": e.host.state() }), None);
    drop(e);
    schedule(engine);
}

/// A window of the song as it is now for the studio's live mix (`Host::live_window`), as a server sends one: the
/// version of the song it is of, its first sample and the rate, and its samples, interleaved; or why there is none.
fn window(engine: &Shared, from: f64, secs: f64) {
    let made = engine.borrow_mut().host.live_window(from, secs);
    let e = engine.borrow();
    match made {
        Ok((version, start, x)) => {
            let json =
                serde_json::json!({ "window": { "version": version, "start": start, "rate": ludwie::config::SR } });
            post(&e.scope, &json, Some(js_sys::Float32Array::from(x.interleaved().as_slice())));
        }
        Err(why) => post(&e.scope, &serde_json::json!({ "window": { "refused": why } }), None),
    }
}

/// a sound of the song for a phone playing along: the sounds asked for, one after another in one array, with their
/// names and lengths in frames, or why there are none
fn sound(e: &Engine, ask: &serde_json::Value) {
    let id = ask["id"].as_u64().unwrap_or(0);
    let made =
        serde_json::from_value::<SoundAsk>(ask.clone()).map_err(|e| e.to_string()).and_then(|a| e.host.sound(&a));
    match made {
        Ok(sounds) => {
            let names: Vec<&str> = sounds.iter().map(|(n, _)| n.as_str()).collect();
            let frames: Vec<usize> = sounds.iter().map(|(_, x)| x.len()).collect();
            let all: Vec<f32> = sounds.iter().flat_map(|(_, x)| x.interleaved()).collect();
            let json = serde_json::json!({ "sound": { "id": id, "names": names, "frames": frames } });
            post(&e.scope, &json, Some(js_sys::Float32Array::from(all.as_slice())));
        }
        Err(err) => post(&e.scope, &serde_json::json!({ "sound": { "id": id, "error": err } }), None),
    }
}

/// a render as a file in the format the page asked for (`spec`, `flac:16`), here rather than in the page, which
/// would stop for the seconds a song takes to encode: its bytes, or why there are none
fn encode(scope: &DedicatedWorkerGlobalScope, ask: &serde_json::Value, samples: &[f32]) {
    let id = ask["id"].as_u64().unwrap_or(0);
    let made =
        ask["spec"].as_str().unwrap_or_default().parse::<export::Spec>().map_err(|e| e.to_string()).and_then(|spec| {
            let tags = export::tags(ask["title"].as_str().unwrap_or_default());
            export::encode(&Stereo::from_interleaved(samples), &spec, &tags)
                .map(|bytes| (spec, bytes))
                .map_err(|e| format!("{e:#}"))
        });
    match made {
        Ok((spec, bytes)) => {
            let json =
                serde_json::json!({ "encoded": { "id": id, "extension": spec.extension(), "mime": spec.mime() } });
            post_bytes(scope, &json, js_sys::Uint8Array::from(bytes.as_slice()));
        }
        Err(why) => post(scope, &serde_json::json!({ "encoded": { "id": id, "error": why } }), None),
    }
}

/// A render soon, when the song is newer than its render and none is on its way, or the next candidate of a mutation
/// or an evolution, or the next stage of a remake. After a change only to the mix it waits until the changes have
/// stopped a moment (`Host::waits`), while the studio hears them by windows (`window`), which a render under way would
/// hold up.
fn schedule(engine: &Shared) {
    let mut e = engine.borrow_mut();
    if !(e.host.stale() || e.host.breeding() || e.host.remaking().is_some()) {
        return;
    }
    // a change only to the mix waits; any other renders at once, in place of a mix's wait set before it
    let ms = e.host.waits().map_or(30, |w| w.as_millis() as i32 + 1);
    in_a_while(engine, &mut e, ms);
}

/// `render` in `ms` milliseconds, unless the render on its way comes as soon or sooner; one due later gives way
fn in_a_while(engine: &Shared, e: &mut Engine, ms: i32) {
    if !e.due.want(js_sys::Date::now(), f64::from(ms)) {
        return;
    }
    if let Some(timer) = e.timer.take() {
        e.scope.clear_timeout_with_handle(timer);
    }
    let later = engine.clone();
    let render = Closure::once_into_js(move || render(&later));
    e.timer = e.scope.set_timeout_with_callback_and_timeout_and_arguments_0(render.unchecked_ref(), ms).ok();
}

fn render(engine: &Shared) {
    {
        let mut e = engine.borrow_mut();
        e.due.fired();
        e.timer = None;
    }
    // a remake a stage a turn, with the messages that came meanwhile (a stop) between them: its answer, once it is made
    // or stopped, is the one a recording listened to gives
    let remaking = engine.borrow().host.remaking().map(str::to_string);
    if let Some(what) = remaking {
        let mut e = engine.borrow_mut();
        let done = match e.host.step_listen() {
            Some(reply) => {
                let heard = e.host.take_listened();
                serde_json::json!({ "what": what, "reply": reply, "heard": heard, "state": e.host.state() })
            }
            None => serde_json::json!({ "state": e.host.state() }),
        };
        post(&e.scope, &done, None);
        drop(e);
        schedule(engine);
        return;
    }
    // nothing plays an instrument before its files are in: the render comes once they are
    if fetch_files(engine) {
        return;
    }
    let mut e = engine.borrow_mut();
    // a candidate a turn, with the messages that came meanwhile (a stop, an edit) between them, once the song is heard
    if !e.host.stale() && e.host.breeding() {
        let what = e.host.breeding_command().unwrap_or_default();
        let done = match e.host.step() {
            Some(reply) => serde_json::json!({ "bred": what, "reply": reply, "state": e.host.state() }),
            None => serde_json::json!({ "state": e.host.state() }),
        };
        post(&e.scope, &done, None);
        drop(e);
        schedule(engine);
        return;
    }
    // a change only to the mix that came since it was scheduled puts it off again
    if let Some(wait) = e.host.waits() {
        in_a_while(engine, &mut e, wait.as_millis() as i32 + 1);
        return;
    }
    // the song's first bars first, to play while the rest renders: the commands that come meanwhile are made before it
    if let Some(preview) = e.host.preview() {
        let state = serde_json::json!({ "state": e.host.state() });
        post(&e.scope, &state, Some(js_sys::Float32Array::from(preview.samples.as_slice())));
        drop(e);
        schedule(engine);
        return;
    }
    // the render waits for a crew making its tracks; one making none the song still needs stops. The crew makes the
    // tracks of synths and drums: the instruments' files are the engine's alone, and it plays them itself
    let make = e.host.to_make().map(|mut m| {
        let project = m.project.clone();
        m.tracks.retain(|(name, _, _)| !sampled(&project, name));
        m
    });
    if let Some(crew) = e.crew.take() {
        if make.as_ref().is_some_and(|m| crew.makes_any_of(m)) {
            e.crew = Some(crew);
            return;
        }
        crew.end();
    }
    if let Some(make) = make.filter(|m| m.tracks.len() >= 2 && e.crew_size >= 2) {
        let heard = {
            let engine = engine.clone();
            move |i: usize, data: JsValue| heard(&engine, i, &data)
        };
        if let Some(crew) = crew::start(&make, e.crew_size, heard) {
            e.crew = Some(crew);
            return;
        }
        e.crew_size = 0;
    }
    let Some(done) = e.host.render() else { return };
    let state = serde_json::json!({ "state": e.host.state() });
    e.rendered |= done.is_ok();
    match done {
        Ok(audio) => post(&e.scope, &state, Some(js_sys::Float32Array::from(audio.samples.as_slice()))),
        Err(_) => post(&e.scope, &state, None),
    }
    drop(e);
    // the first song has rendered: the rest of the packs' instruments come now, in the time the songs leave
    widen(engine);
    // what came while it rendered
    schedule(engine);
}

/// The fuller packs asked for (`more`), once a song has rendered and unless the page holds them back
fn widen(engine: &Shared) {
    let mut e = engine.borrow_mut();
    if e.rendered && !e.held && !e.widened {
        e.widened = true;
        let (scope, later) = (e.scope.clone(), engine.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let packs = more(&scope).await;
            ahead(&later, &packs).await;
        });
    }
}

/// how many of the fuller packs' files are fetched at once, beside a song's own
const AHEAD_AT_ONCE: usize = 4;

/// The fuller packs' files (`packs`, whose indexes `more` handed over), fetched in the time the songs leave, a few at a
/// time and only while no render waits for files of its own, so that whichever instrument a later song draws its files
/// are already in the browser's cache and come at once: the library arrives from the first song on, not one song's
/// instruments at a time. They are not decoded here, which would hold every sample of the library in memory; a song
/// decodes those it plays. The page is told how much of it is here (`{"library": {"instruments", "ready_mb",
/// "of_mb"}}`). The page's hold on the fuller packs (mobile data) holds these back too.
async fn ahead(engine: &Shared, packs: &[String]) {
    let scope = engine.borrow().scope.clone();
    let files: Vec<(String, u64)> = ludwie_packs::installed()
        .iter()
        .filter(|p| packs.contains(&p.name))
        .flat_map(|p| p.files.iter().filter(|f| !f.url.is_empty()).map(|f| (f.url.clone(), f.size)))
        .collect();
    let of: u64 = files.iter().map(|(_, size)| size).sum();
    let mut ready = 0u64;
    for chunk in files.chunks(AHEAD_AT_ONCE) {
        while {
            let e = engine.borrow();
            e.fetching || e.held
        } {
            pause(&scope, 500).await;
        }
        let pending: Vec<_> = chunk.iter().map(|(url, size)| (scope.fetch_with_str(url), url, *size)).collect();
        for (fetch, url, size) in pending {
            match body(fetch, url).await {
                Ok(_) => ready += size,
                Err(why) => web_sys::console::warn_1(&format!("ludwie engine: not fetched ahead: {why}").into()),
            }
        }
        let mb = |bytes: u64| (bytes as f64 / 1_048_576.0 * 10.0).round() / 10.0;
        let library = serde_json::json!({ "instruments": instruments(), "ready_mb": mb(ready), "of_mb": mb(of) });
        post(&scope, &serde_json::json!({ "library": library }), None);
    }
}

/// a promise kept after `ms` milliseconds
async fn pause(scope: &DedicatedWorkerGlobalScope, ms: i32) {
    let wait = js_sys::Promise::new(&mut |done, _| {
        let _ = scope.set_timeout_with_callback_and_timeout_and_arguments_0(&done, ms);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(wait).await;
}

/// how many instruments the packs handed to the engine hold
fn instruments() -> usize {
    ludwie_packs::installed().iter().map(|p| p.instruments.len()).sum()
}

/// The fuller packs beside the engine (`packs-more/index.json` names them): each pack's index, every instrument of it
/// the site may pass on, fetched one after another once a song has rendered and handed over in place of the smaller
/// pack of its name, so that each song after draws on more instruments than the first; their files come as a song
/// plays them, as the others' do. After each, the page is told how many instruments the engine has
/// (`{"library": {"instruments"}}`), and once all are in, its sounds again (`{"sounds"}`). The packs handed over, by
/// name.
async fn more(scope: &DedicatedWorkerGlobalScope) -> Vec<String> {
    let Ok(list) = fetched(scope, "packs-more/index.json").await else { return Vec::new() };
    let v: serde_json::Value = serde_json::from_slice(&list).unwrap_or_default();
    let names: Vec<String> =
        v["packs"].as_array().into_iter().flatten().filter_map(|p| p.as_str()).map(String::from).collect();
    let mut handed = Vec::new();
    for name in names {
        let url = format!("packs-more/{name}/index.json");
        let index = fetched(scope, &url)
            .await
            .and_then(|b| serde_json::from_slice::<ludwie_packs::PackIndex>(&b).map_err(|e| e.to_string()));
        match index {
            Ok(ix) => {
                ludwie_packs::provide(ix);
                post(scope, &serde_json::json!({ "library": { "instruments": instruments() } }), None);
                handed.push(name);
            }
            Err(why) => web_sys::console::warn_1(&format!("ludwie engine: no more of {name}: {why}").into()),
        }
    }
    post(scope, &serde_json::json!({ "sounds": Host::sounds() }), None);
    handed
}

/// What worker `i` of the crew posted (`data`; null when it failed): a track it made is kept for the render, and once
/// the crew has made them all it stops, and the render that waited for it comes. A crew that fails stops too, and the
/// engine makes the tracks itself from then on.
fn heard(engine: &Shared, i: usize, data: &JsValue) {
    let mut guard = engine.borrow_mut();
    let e = &mut *guard;
    let Some(crew) = e.crew.as_mut() else { return };
    match crew.hear(i, data) {
        Some(Said::Made(m)) => e.host.made(&m.name, m.key, m.sound, m.level),
        Some(Said::Failed(why)) => {
            web_sys::console::warn_1(&format!("ludwie engine: {why}; it makes the tracks itself").into());
            e.crew_size = 0;
            if let Some(c) = e.crew.take() {
                c.end();
            }
        }
        Some(Said::Ready) | None => return,
    }
    if e.crew.as_ref().is_some_and(|c| c.done())
        && let Some(c) = e.crew.take()
    {
        c.end();
    }
    if e.crew.is_none() {
        drop(guard);
        schedule(engine);
    }
}

pub(crate) fn post(scope: &DedicatedWorkerGlobalScope, json: &serde_json::Value, audio: Option<js_sys::Float32Array>) {
    let msg = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&msg, &"json".into(), &json.to_string().into());
    let sent = match audio {
        Some(samples) => {
            let _ = js_sys::Reflect::set(&msg, &"audio".into(), &samples);
            scope.post_message_with_transfer(&msg, &js_sys::Array::of1(&samples.buffer()))
        }
        None => scope.post_message(&msg),
    };
    if let Err(e) = sent {
        web_sys::console::error_1(&e);
    }
}

/// the bytes a message from the page hands over (a recording, the artwork), if it hands any
fn bytes_of(data: &JsValue) -> Option<Vec<u8>> {
    js_sys::Reflect::get(data, &"bytes".into())
        .ok()
        .and_then(|b| b.dyn_into::<js_sys::Uint8Array>().ok())
        .map(|b| b.to_vec())
}

/// `json` and a file's `bytes`, handed over to the page rather than copied
fn post_bytes(scope: &DedicatedWorkerGlobalScope, json: &serde_json::Value, bytes: js_sys::Uint8Array) {
    let msg = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&msg, &"json".into(), &json.to_string().into());
    let _ = js_sys::Reflect::set(&msg, &"bytes".into(), &bytes);
    if let Err(e) = scope.post_message_with_transfer(&msg, &js_sys::Array::of1(&bytes.buffer())) {
        web_sys::console::error_1(&e);
    }
}
