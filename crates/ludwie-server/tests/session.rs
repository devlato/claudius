use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use ludwie_api::{Command, State};
use ludwie_server::{App, Options, Render, Settings, http};
use tower::ServiceExt;

fn app() -> Arc<App> {
    App::new(Settings {
        library: false,
        ears: false,
        auto_render: true,
        file_roots: None,
        voice: None,
        samples: false,
        gather: false,
        songs: None,
        render: Default::default(),
    })
}

/// a session that renders only when asked, for a test of edits alone
fn quiet() -> Arc<App> {
    App::new(Settings {
        library: false,
        ears: false,
        auto_render: false,
        file_roots: None,
        voice: None,
        samples: false,
        gather: false,
        songs: None,
        render: Default::default(),
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_edits_renders_and_undoes() {
    let app = app();
    let r = app.command(Command::NewSong {
        genre: "house".into(),
        seed: Some(4),
        bpm: Some(122.0),
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    });
    assert!(r.ok, "{}", r.message);
    let st = app.settled(Duration::from_secs(240)).await;
    let render = st.render.clone().expect("a render");
    assert!(render.version >= st.song_version && render.seconds > 60.0 && !render.waveform.is_empty());
    assert!(st.verdict.as_ref().is_some_and(|v| v.total > 50.0));
    assert!(app.audio_path(render.version, "wav").is_some());

    let r = app.command(Command::RunScript { code: "tempo(128); solo(\"kick\");".into() });
    assert!(r.ok, "{}", r.message);
    let st = app.state();
    let song = st.song.clone().unwrap();
    assert_eq!(song.bpm, 128.0);
    assert!(song.tracks.iter().any(|t| t.name == "kick" && t.solo));
    assert!(st.undo_label.is_some());
    // a render of the old song is now stale
    assert!(st.render.as_ref().is_none_or(|r| r.version < st.song_version) || st.busy.is_some());
    let only: Vec<String> =
        ludwie::compose::arrange(&app.blueprint().unwrap()).tracks.iter().map(|t| t.name.clone()).collect();
    assert_eq!(only, ["kick"]);

    let bad = app.command(Command::SetSection {
        index: 0,
        name: None,
        bars: None,
        energy: None,
        layers: None,
        prog: Some("Z".into()),
        variant: None,
        filter_in: None,
        build: None,
        build_style: None,
        build_amount: None,
        build_bars: None,
        gap: None,
        gap_beats: None,
        impact: None,
        fills: None,
        source: None,
        take: None,
    });
    assert!(!bad.ok && bad.message.contains("no progression 'Z'"), "{}", bad.message);

    assert!(app.command(Command::Undo).ok);
    assert_eq!(app.state().song.unwrap().bpm, 122.0);
    assert!(app.command(Command::Redo).ok);
    assert_eq!(app.state().song.unwrap().bpm, 128.0);
    let st = app.settled(Duration::from_secs(240)).await;
    assert!(st.busy.is_none() && st.render.is_some_and(|r| r.version >= st.song_version));
}

#[test]
fn a_song_changes_its_genre_keeping_its_form_and_undo_brings_the_genre_back() {
    let app = quiet();
    let new = Command::NewSong {
        genre: "house".into(),
        seed: Some(3),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    let before = app.state().song.unwrap();
    let r = app.command(Command::ChangeGenre { genre: "lofi".into(), seed: Some(1) });
    assert!(r.ok && r.message.starts_with("changed from house to lofi"), "{}", r.message);
    let after = app.state().song.unwrap();
    // its sections, each as long as it was: at lofi's tempo, under half house's, in half as many bars
    let form = |s: &ludwie_api::SongView| s.sections.iter().map(|x| x.name.clone()).collect::<Vec<_>>();
    assert_eq!((after.genre.as_str(), after.key.as_str(), form(&after)), ("lofi", before.key.as_str(), form(&before)));
    let bars = |s: &ludwie_api::SongView| s.sections.iter().map(|x| x.bars).collect::<Vec<_>>();
    assert!(bars(&after).iter().zip(bars(&before)).all(|(a, b)| *a == b.div_ceil(2)), "{:?}", bars(&after));
    assert!(app.command(Command::Undo).ok);
    assert_eq!(app.state().song.unwrap().genre, "house");
    let r = app.command(Command::ChangeGenre { genre: "polka".into(), seed: None });
    assert!(!r.ok && r.message.contains("polka"), "{}", r.message);
}

#[test]
fn tracks_are_added_and_removed() {
    let app = App::new(Settings {
        library: false,
        ears: false,
        auto_render: false,
        file_roots: None,
        voice: None,
        samples: false,
        gather: false,
        songs: None,
        render: Default::default(),
    });
    let new = Command::NewSong {
        genre: "house".into(),
        seed: Some(4),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    let add = |name: &str, kind: &str, role: Option<&str>, sound: Option<&str>| {
        app.command(Command::AddTrack {
            name: name.into(),
            kind: kind.into(),
            role: role.map(String::from),
            sound: sound.map(String::from),
        })
    };
    let r = add("lead2", "part", Some("lead"), Some("saw_lead"));
    assert!(r.ok, "{}", r.message);
    let song = app.state().song.unwrap();
    let part = song.parts.iter().find(|p| p.name == "lead2").expect("the new part");
    assert_eq!((part.role.as_str(), part.preset.as_str()), ("lead", "saw_lead"));
    assert!(song.sections.iter().any(|s| s.layers.contains(&"lead2".to_string())));
    let r = add("conga", "drum", None, Some("tom"));
    assert!(r.ok, "{}", r.message);
    let song = app.state().song.unwrap();
    let lane = song.drums.iter().find(|d| d.lane == "conga").expect("the new lane");
    assert!(lane.variants.iter().all(|(_, steps)| steps.iter().all(|v| *v == 0.0)), "a new lane is silent");
    // a name the song has, or of two words, and a kind there is not
    for (name, kind, says) in
        [("lead2", "part", "already has a track"), ("my lead", "part", "one word"), ("x", "loop", "not 'loop'")]
    {
        let r = add(name, kind, Some("lead"), None);
        assert!(!r.ok && r.message.contains(says), "{name}: {}", r.message);
    }
    let r = app.command(Command::RemoveTrack { name: "lead2".into() });
    assert!(r.ok, "{}", r.message);
    let song = app.state().song.unwrap();
    assert!(!song.layers.contains(&"lead2".to_string()));
    assert!(song.sections.iter().all(|s| !s.layers.contains(&"lead2".to_string())));
    assert!(app.command(Command::Undo).ok);
    assert!(app.state().song.unwrap().parts.iter().any(|p| p.name == "lead2"));
    assert!(!app.command(Command::RemoveTrack { name: "nope".into() }).ok);
}

#[test]
fn a_parts_notes_are_written_out_and_given_back() {
    let app = App::new(Settings {
        library: false,
        ears: false,
        auto_render: false,
        file_roots: None,
        voice: None,
        samples: false,
        gather: false,
        songs: None,
        render: Default::default(),
    });
    let new = Command::NewSong {
        genre: "house".into(),
        seed: Some(4),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    let lead = |app: &App| app.state().song.unwrap().parts.into_iter().find(|p| p.name == "lead").unwrap();
    let before = lead(&app);
    let cycle = before.cycles.first().expect("the lead plays a progression").clone();
    assert!(!cycle.written && !cycle.notes.is_empty() && cycle.beats >= 16.0, "{cycle:?}");
    let mut notes = cycle.notes.clone();
    notes[0].p += 1;
    notes.push(ludwie_api::NoteView { t: 0.5, d: 0.25, p: 84, v: 0.6 });
    let set = |notes| Command::SetNotes { part: "lead".into(), prog: cycle.prog.clone(), notes };
    let r = app.command(set(Some(notes.clone())));
    assert!(r.ok, "{}", r.message);
    let written = lead(&app).cycles.into_iter().find(|c| c.prog == cycle.prog).unwrap();
    assert!(written.written);
    let mut sorted = notes.clone();
    sorted.sort_by(|a, b| a.t.total_cmp(&b.t).then(a.p.cmp(&b.p)));
    assert_eq!(written.notes, sorted, "the notes as they were sent, in order");
    let bad = app.command(Command::SetNotes { part: "nope".into(), prog: "A".into(), notes: Some(Vec::new()) });
    assert!(!bad.ok && bad.message.contains("no part 'nope'"), "{}", bad.message);
    assert!(app.command(set(None)).ok);
    assert_eq!(lead(&app).cycles, before.cycles, "the theory engine writes what it wrote");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shared_session_keeps_to_its_folders() {
    let inside = std::env::temp_dir().join(format!("ludwie-roots-{}", std::process::id()));
    let outside = std::env::temp_dir().join(format!("ludwie-outside-{}", std::process::id()));
    std::fs::create_dir_all(&inside).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("song.rhai"), "tempo(100);").unwrap();
    std::fs::write(inside.join("song.rhai"), "tempo(100);").unwrap();
    let app = App::new(Settings {
        library: false,
        ears: false,
        auto_render: false,
        file_roots: Some(vec![inside.clone()]),
        voice: None,
        samples: false,
        gather: false,
        songs: None,
        render: Default::default(),
    });
    assert!(
        app.command(Command::NewSong {
            genre: "lofi".into(),
            seed: Some(1),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None
        })
        .ok
    );
    let r = app.command(Command::Load { path: outside.join("song.rhai").display().to_string() });
    assert!(!r.ok && r.message.contains("outside the folders"), "{}", r.message);
    let r = app.command(Command::Load { path: inside.join("song.rhai").display().to_string() });
    assert!(r.ok, "{}", r.message);
    // outside the folders, a missing file gets the same answer as one that exists: no telling which files are there
    let r = app.command(Command::Load { path: outside.join("missing.rhai").display().to_string() });
    assert!(!r.ok && r.message.contains("outside the folders"), "{}", r.message);
    let r = app.command(Command::Load { path: inside.join("missing.rhai").display().to_string() });
    assert!(!r.ok && r.message.contains("does not exist"), "{}", r.message);
    let r = app.command(Command::Save { stems: false, path: Some(outside.join("saved").display().to_string()) });
    assert!(!r.ok && r.message.contains("outside the folders"), "{}", r.message);
    let r = app.command(Command::Save { stems: false, path: Some(inside.join("../escape").display().to_string()) });
    assert!(!r.ok, "{}", r.message);
    let wav = outside.join("x.wav");
    std::fs::write(&wav, b"RIFF").unwrap();
    let r = app
        .command(Command::RunScript { code: format!("track(\"v\", note(\"c4\").s({:?}))", wav.display().to_string()) });
    assert!(!r.ok && r.message.contains("outside the folders"), "{}", r.message);
    let r = app.command(Command::SetRelease {
        details: Default::default(),
        artwork: Some(outside.join("x.wav").display().to_string()),
    });
    assert!(!r.ok && r.message.contains("outside the folders"), "artwork is read as any file is: {}", r.message);
    std::fs::remove_dir_all(&inside).ok();
    std::fs::remove_dir_all(&outside).ok();
}

#[test]
fn packs_install_only_on_the_computer_ludwie_runs_on() {
    let shared = App::new(Settings {
        library: false,
        ears: false,
        auto_render: false,
        file_roots: Some(vec![std::env::temp_dir()]),
        voice: None,
        samples: false,
        gather: false,
        songs: None,
        render: Default::default(),
    });
    let r = shared.command(Command::InstallPacks { names: Vec::new() });
    assert!(!r.ok && r.message.contains("shared ludwie"), "{}", r.message);
    let local = app();
    let r = local.command(Command::InstallPacks { names: vec!["nope".into()] });
    assert!(!r.ok && r.message.contains("no pack nope"), "{}", r.message);
    // an opt-in pack, on an unclear licence, is never installed from here
    let r = local.command(Command::InstallPacks { names: vec!["tidal-drum-machines".into()] });
    assert!(!r.ok && r.message.contains("--accept-licence"), "{}", r.message);
    assert!(local.state().busy.is_none());
}

/// a mono 16-bit WAV file of `samples` at `rate`
fn wav_of(samples: &[i16], rate: u32) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data as usize);
    w.extend(b"RIFF");
    w.extend((36 + data).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend(1u16.to_le_bytes());
    w.extend(1u16.to_le_bytes());
    w.extend(rate.to_le_bytes());
    w.extend((rate * 2).to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend(16u16.to_le_bytes());
    w.extend(b"data");
    w.extend(data.to_le_bytes());
    w.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    w
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_said_to_the_palette_is_heard_from_a_wav_file_alone() {
    let router = http::router(quiet(), &Options::default());
    let post = |content_type: &str, body: Vec<u8>| {
        Request::post("/api/hear")
            .header(header::HOST, "localhost")
            .header(header::CONTENT_TYPE, content_type)
            .body(Body::from(body))
            .unwrap()
    };
    let (s, _, _) = call(&router, post("text/plain", b"mute the drums".to_vec())).await;
    assert_eq!(s, StatusCode::UNSUPPORTED_MEDIA_TYPE, "a cross-site form cannot send one");
    let (s, _, b) = call(&router, post("audio/wav", b"mute the drums".to_vec())).await;
    assert!(s == StatusCode::UNPROCESSABLE_ENTITY && b.contains("no WAV file"), "{s} {b}");
    let (s, _, b) = call(&router, post("audio/wav", wav_of(&vec![0; 48_000 * 31], 48_000))).await;
    assert!(s == StatusCode::UNPROCESSABLE_ENTITY && b.contains("30 s at most"), "{s} {b}");
    // silence, as a microphone the system keeps from ludwie gives: nothing heard, and no model fetched for it
    let (s, _, b) = call(&router, post("audio/wav", wav_of(&vec![0; 24_000], 48_000))).await;
    let heard: ludwie_api::Heard = serde_json::from_str(&b).unwrap();
    assert!(s == StatusCode::OK && heard == ludwie_api::Heard::default(), "{s} {b}");
}

async fn call(router: &axum::Router, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, String) {
    let res = router.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let body = axum::body::to_bytes(res.into_body(), 1 << 24).await.unwrap();
    (status, headers, String::from_utf8_lossy(&body).into_owned())
}

#[tokio::test(flavor = "multi_thread")]
async fn the_engines_speed_shows_at_api_metrics_in_prometheus_text() {
    let app = app();
    assert!(
        app.command(Command::NewSong {
            genre: "house".into(),
            seed: Some(2),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        })
        .ok
    );
    app.settled(Duration::from_secs(240)).await.render.expect("a render");
    let router = http::router(app.clone(), &Options::default());
    let get = Request::get("/api/metrics").header(header::HOST, "localhost").body(Body::empty()).unwrap();
    let (status, headers, body) = call(&router, get).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers[header::CONTENT_TYPE].to_str().unwrap().starts_with("text/plain; version=0.0.4"));
    let version = format!("ludwie_build_info{{version=\"{}\"}} 1\n", env!("CARGO_PKG_VERSION"));
    assert!(body.contains(&version), "{body}");
    let renders = body.lines().find_map(|l| l.strip_prefix("ludwie_render_total ")).expect("renders counted");
    assert!(renders.parse::<f64>().unwrap() >= 1.0, "{body}");
    assert!(body.contains("# TYPE ludwie_render_speed gauge\n"), "{body}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_web_studio_comes_compressed_and_its_hashed_files_cached() {
    let web = std::env::temp_dir().join(format!("ludwie-web-{}", std::process::id()));
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<!doctype html><title>studio</title>".repeat(20)).unwrap();
    let wasm = "ludwie-ui-ee34c356f0e05a_bg.wasm";
    std::fs::write(web.join(wasm), vec![0u8; 4096]).unwrap();
    std::fs::write(web.join("take.wav"), vec![0u8; 4096]).unwrap();
    let router = http::router(app(), &Options { web: Some(web.clone()), ..Default::default() });
    let get = |path: &str| {
        Request::get(path)
            .header(header::HOST, "localhost")
            .header(header::ACCEPT_ENCODING, "br, gzip")
            .body(Body::empty())
            .unwrap()
    };
    let res = router.clone().oneshot(get(&format!("/{wasm}"))).await.unwrap();
    assert_eq!(res.headers()[header::CONTENT_ENCODING], "br");
    assert_eq!(res.headers()[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
    let res = router.clone().oneshot(get("/")).await.unwrap();
    assert_eq!(res.headers()[header::CONTENT_ENCODING], "br");
    assert_eq!(res.headers()[header::CACHE_CONTROL], "no-cache");
    let res = router.clone().oneshot(get("/take.wav")).await.unwrap();
    assert!(res.headers().get(header::CONTENT_ENCODING).is_none(), "audio is sent as it is");
    let res = router.clone().oneshot(get("/api/hello")).await.unwrap();
    assert!(res.headers().get(header::CACHE_CONTROL).is_none(), "the API says nothing about caching");
    std::fs::remove_dir_all(&web).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_http_api_guards_itself() {
    let router = http::router(app(), &Options::default());
    let get = |path: &str, host: &str| Request::get(path).header(header::HOST, host).body(Body::empty()).unwrap();
    let (s, h, b) = call(&router, get("/api/hello", "127.0.0.1:7878")).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert!(b.contains("\"ludwie\""));
    assert_eq!(h.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");
    assert_eq!(h.get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
    let (s, _, _) = call(&router, get("/api/hello", "evil.example")).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let post = Request::post("/api/command")
        .header(header::HOST, "localhost:7878")
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from(r#"{"cmd":"undo"}"#))
        .unwrap();
    let (s, _, _) = call(&router, post).await;
    assert_eq!(s, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let post = Request::post("/api/command")
        .header(header::HOST, "localhost:7878")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"cmd":"nope"}"#))
        .unwrap();
    let (s, _, b) = call(&router, post).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{b}");
    let (s, _, b) = call(&router, get("/api/state", "localhost")).await;
    assert_eq!(s, StatusCode::OK);
    let st: State = serde_json::from_str(&b).unwrap();
    assert!(!st.genres.is_empty());

    let locked = http::router(app(), &Options { token: Some("s3cret".into()), ..Default::default() });
    let (s, _, _) = call(&locked, get("/api/hello", "localhost")).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, h, _) = call(&locked, get("/api/hello?token=s3cret", "localhost")).await;
    assert_eq!(s, StatusCode::OK);
    assert!(h.get(header::SET_COOKIE).is_some());
    let (s, _, _) = call(
        &locked,
        Request::get("/api/hello")
            .header(header::HOST, "localhost")
            .header(header::AUTHORIZATION, "Bearer s3cret")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _, _) = call(&locked, get("/api/hello?token=", "localhost")).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // a blank token leaves the server shut, not open, and serve refuses to start with one
    let blank = http::router(app(), &Options { public: true, token: Some(String::new()), ..Default::default() });
    let (s, _, _) = call(&blank, get("/api/hello?token=", "evil.example")).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    assert!(Options { token: Some(" ".into()), ..Default::default() }.check().is_err());
    assert!(Options { public: true, ..Default::default() }.check().is_err());
    assert!(Options { public: true, token: Some("s3cret".into()), ..Default::default() }.check().is_ok());
}

fn sse_json(body: &str) -> serde_json::Value {
    let line =
        body.lines().filter_map(|l| l.strip_prefix("data: ")).find(|l| l.trim_start().starts_with('{')).unwrap_or(body);
    serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {body}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn assistants_work_over_mcp() {
    let router = http::router(app(), &Options::default());
    let mcp = |body: serde_json::Value, session: Option<&str>| {
        let mut r = Request::post("/mcp")
            .header(header::HOST, "127.0.0.1:7878")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "application/json, text/event-stream");
        if let Some(s) = session {
            r = r.header("mcp-session-id", s);
        }
        r.body(Body::from(body.to_string())).unwrap()
    };
    let init = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}});
    let (s, h, b) = call(&router, mcp(init, None)).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(sse_json(&b)["result"]["serverInfo"]["name"], "ludwie");
    let session = h.get("mcp-session-id").and_then(|v| v.to_str().ok()).map(String::from);
    let sid = session.as_deref();
    call(&router, mcp(serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}), sid)).await;

    let (_, _, b) =
        call(&router, mcp(serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}), sid)).await;
    let tools: Vec<String> = sse_json(&b)["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    for t in [
        "new_song",
        "get_song",
        "run_script",
        "listen",
        "mutate",
        "evolve",
        "undo",
        "script_reference",
        "save",
        "export",
        "publish",
        "find_sound",
    ] {
        assert!(tools.iter().any(|x| x == t), "{t} missing from {tools:?}");
    }

    let call_tool = |id: u32, name: &str, args: serde_json::Value| {
        mcp(
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}}),
            sid,
        )
    };
    let (_, _, b) = call(&router, call_tool(3, "new_song", serde_json::json!({"genre": "techno", "seed": 2}))).await;
    let r = sse_json(&b);
    let mut text = r["result"]["content"][0]["text"].as_str().unwrap_or_default().to_string();
    assert_ne!(r["result"]["isError"], true, "{b}");
    // a song made and heard in longer than a call lasts (45 s, as on a slow machine) is given by status once it is
    // done, as an assistant follows it
    let mut id = 100;
    while text.contains("`new_song` is still going") {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let (_, _, b) = call(&router, call_tool(id, "status", serde_json::json!({}))).await;
        let said = sse_json(&b)["result"]["content"][0]["text"].as_str().unwrap_or_default().to_string();
        if let Some((_, done)) = said.split_once("`new_song` is done:\n") {
            text = done.to_string();
        }
        id += 1;
        assert!(id < 1100, "new_song was never done: {said}");
    }
    assert!(text.contains("techno") && text.contains("verdict"), "{text}");

    // a sound by what it is: the drum voices answer "kick", each with its kind
    let (_, _, b) = call(&router, call_tool(98, "find_sound", serde_json::json!({"query": "kick"}))).await;
    let found = sse_json(&b)["result"]["content"][0]["text"].as_str().unwrap_or_default().to_string();
    assert!(found.lines().next().is_some_and(|l| l.contains("kick") && l.contains("(drum")), "{found}");

    // checked for release, it has no artwork, and nobody has said how it was made
    let (_, _, b) = call(&router, call_tool(99, "publish", serde_json::json!({"artist": "Ana Lima"}))).await;
    let text = sse_json(&b)["result"]["content"][0]["text"].as_str().unwrap_or_default().to_string();
    assert!(
        text.contains("problem(s)") && text.contains("-- artwork") && text.contains("how the song was made"),
        "{text}"
    );

    let (_, _, b) = call(
        &router,
        call_tool(4, "run_script", serde_json::json!({"code": "track(\"x\", s(\"nope*4\"))", "listen": false})),
    )
    .await;
    let r = sse_json(&b);
    assert_eq!(r["result"]["isError"], true, "{b}");
    assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("unknown sound 'nope'"));

    let (_, _, b) = call(&router, call_tool(5, "get_song", serde_json::json!({}))).await;
    let text = sse_json(&b)["result"]["content"][0]["text"].as_str().unwrap().to_string();
    assert!(text.contains("script:") && text.contains("form(["), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn saves_during_a_render_wait_for_it_and_write_everything_with_each_tracks_stem_only_where_asked() {
    let app = app();
    let base = std::env::temp_dir().join(format!("ludwie-save-{}", std::process::id()));
    let dirs = [base.join("a"), base.join("b")];
    let _ = std::fs::remove_dir_all(&base);
    let new = Command::NewSong {
        genre: "lofi".into(),
        seed: Some(2),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    // the new song's render is running: both saves wait for it instead of being dropped or replacing each other
    assert!(app.state().busy.is_some());
    // the first with each track's stem, the second without: a stem is as big as the song's WAV and a third again
    for (dir, stems) in dirs.iter().zip([true, false]) {
        let r = app.command(Command::Save { stems, path: Some(dir.display().to_string()) });
        assert!(r.ok && r.message.contains("once the current job"), "{}", r.message);
        assert!(dir.join("blueprint.json").is_file() && dir.join("song.rhai").is_file());
    }
    let st = app.settled(Duration::from_secs(240)).await;
    assert_eq!(st.log.iter().filter(|l| l.starts_with("saved ")).count(), 2, "{:?}", st.log);
    for dir in &dirs {
        for file in
            ["song.wav", "song.mp3", "project.json", "verdict.json", "report.json", "song.rhai", "blueprint.json"]
        {
            assert!(dir.join(file).is_file(), "{file} is missing in {}", dir.display());
        }
        // each file whole, and no part of one left behind
        let names: Vec<String> =
            std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(names.iter().all(|n| !n.ends_with(".part")), "{names:?}");
    }
    assert!(std::fs::read_dir(dirs[0].join("stems")).is_ok_and(|d| d.count() > 3));
    assert!(!dirs[1].join("stems").exists());
    // the stems went into the folder that asked for them, and the studio did not ask: none are kept for it
    assert!(st.render.as_ref().is_some_and(|r| r.stems.is_empty()), "{:?}", st.render.map(|r| r.stems));
    std::fs::remove_dir_all(&base).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_song_goes_back_to_before_a_change_and_opens_again_with_its_history() {
    let app = quiet();
    let dir = std::env::temp_dir().join(format!("ludwie-history-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let new = Command::NewSong {
        genre: "house".into(),
        seed: Some(3),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    let bpm = app.state().song.unwrap().bpm;
    for b in [100.0, 101.0, 102.0] {
        assert!(app.command(Command::SetTempo { bpm: b }).ok);
    }
    let st = app.state();
    let kinds: Vec<&str> = st.history.iter().map(|d| d.kind.as_str()).collect();
    assert_eq!(kinds, ["edit"; 4], "the latest first: {:?}", st.history);
    assert_eq!(st.history[3].said.split(':').next(), Some("a new song"), "{}", st.history[3].said);
    let first = st.history.iter().find(|d| d.label == "tempo 100").unwrap().id.clone();
    // back to before the first tempo: it and the two since undone, each for redo to bring back
    let r = app.command(Command::GoBack { to: first.clone() });
    assert!(r.ok && r.message.contains("back to before tempo 100"), "{}", r.message);
    let st = app.state();
    assert_eq!((st.song.unwrap().bpm, st.redo_label.as_deref()), (bpm, Some("tempo 100")));
    assert!(!st.history.iter().find(|d| d.id == first).unwrap().can_go_back, "undone, so redo's to bring back");
    assert!(!app.command(Command::GoBack { to: first.clone() }).ok);
    assert!(!app.command(Command::GoBack { to: "a change".into() }).ok);
    assert!(app.command(Command::Redo).ok);
    // saved with its history, and opened in another session: undo goes on from where it was
    assert!(app.command(Command::Save { stems: false, path: Some(dir.display().to_string()) }).ok);
    assert!(std::fs::read_to_string(dir.join("history.jsonl")).unwrap().lines().count() >= 6);
    let other = quiet();
    let r = other.command(Command::Load { path: dir.display().to_string() });
    assert!(r.ok && r.message.contains("with its history"), "{}", r.message);
    let st = other.state();
    assert_eq!((st.song.as_ref().unwrap().bpm, st.undo_label.as_deref()), (100.0, Some("tempo 100")));
    assert_eq!(st.redo_label.as_deref(), Some("tempo 101"));
    assert!(other.command(Command::Undo).ok);
    assert_eq!(other.state().song.unwrap().bpm, bpm);
    // the save's render, which writes its audio into the folder, before the folder goes
    app.settled(Duration::from_secs(240)).await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn edits_made_together_are_one_change_undo_takes_back_at_once_and_none_is_made_when_one_fails() {
    let app = quiet();
    let new = Command::NewSong {
        genre: "house".into(),
        seed: Some(3),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    let song = |app: &App| app.state().song.map(|s| (s.bpm, s.key)).unwrap();
    let was = song(&app);
    let said = "Change the tempo to 131 BPM and the key to D minor";
    let both = vec![Command::SetTempo { bpm: 131.0 }, Command::SetKey { key: "D minor".into() }];
    let r = app.command(Command::Together { said: said.into(), commands: both });
    assert!(r.ok, "{}", r.message);
    assert_eq!(song(&app), (131.0, "D minor".to_string()));
    let st = app.state();
    assert_eq!((st.history.len(), st.history[0].label.as_str()), (2, said), "one change: {:?}", st.history);
    assert_eq!(st.undo_label.as_deref(), Some(said));
    assert!(app.command(Command::Undo).ok);
    assert_eq!(song(&app), was, "undo takes both back");
    // a key no song is in: the tempo before it is not made either, and redo still brings back what was undone
    let wrong = vec![Command::SetTempo { bpm: 140.0 }, Command::SetKey { key: "the key of H".into() }];
    let r = app.command(Command::Together { said: "faster, in H".into(), commands: wrong });
    assert!(!r.ok && r.message.contains("none of it made"), "{}", r.message);
    assert_eq!(song(&app), was);
    assert_eq!(app.state().redo_label.as_deref(), Some(said));
    let r = app.command(Command::Together { said: "undo".into(), commands: vec![Command::Undo] });
    assert!(!r.ok && r.message.contains("no edit"), "{}", r.message);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_render_exports_by_command_and_as_a_download() {
    let app = app();
    let new = Command::NewSong {
        genre: "techno".into(),
        seed: Some(5),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    let st = app.settled(Duration::from_secs(240)).await;
    let v = st.render.as_ref().expect("a render").version;
    assert!(st.exports.iter().any(|f| f.spec == "flac:16" && f.label == "FLAC, 16-bit, 44.1 kHz" && f.lossless));

    // by command, into a folder
    let dir = std::env::temp_dir().join(format!("ludwie-export-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let r = app.command(Command::Export {
        formats: vec!["mp3:192".into(), "opus".into()],
        path: Some(dir.display().to_string()),
    });
    assert!(r.ok, "{}", r.message);
    let mut files: Vec<String> =
        std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    files.sort();
    assert!(files.len() == 2 && files[0].ends_with(".mp3") && files[1].ends_with(".opus"), "{files:?}");
    let r = app.command(Command::Export { formats: vec!["mp3:300".into()], path: Some(dir.display().to_string()) });
    assert!(!r.ok && r.message.contains("MP3 takes"), "{}", r.message);

    // as a download, named after the address
    let router = http::router(app.clone(), &Options::default());
    let get = |path: String| Request::get(path).header(header::HOST, "localhost").body(Body::empty()).unwrap();
    let res = router.clone().oneshot(get(format!("/api/export/{v}/night-bus.flac?format=flac:16"))).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()[header::CONTENT_TYPE], "audio/flac");
    assert_eq!(res.headers()[header::CONTENT_DISPOSITION], "attachment; filename=\"night-bus.flac\"");
    let body = axum::body::to_bytes(res.into_body(), 1 << 28).await.unwrap();
    let d = ludwie_decode::decode_bytes(body.to_vec(), "flac").unwrap();
    assert_eq!((d.rate, d.channels), (44_100, 2));
    let (s, _, b) = call(&router, get(format!("/api/export/{v}/x.mp3?format=flac"))).await;
    assert!(s == StatusCode::BAD_REQUEST && b.contains("makes .flac files, not .mp3"), "{s} {b}");
    let (s, _, _) = call(&router, get(format!("/api/export/{}/x.mp3", v + 1000))).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_song_goes_out_as_a_project_file_by_command_and_as_a_download() {
    let app = quiet();
    let router = http::router(app.clone(), &Options::default());
    let get = |path: &str| Request::get(path).header(header::HOST, "localhost").body(Body::empty()).unwrap();
    let (s, _, b) = call(&router, get("/api/project")).await;
    assert!(s == StatusCode::NOT_FOUND && b.contains("no song"), "{s} {b}");
    let new = Command::NewSong {
        genre: "techno".into(),
        seed: Some(5),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    let details = ludwie_api::ReleaseDetails { artist: "Mira".into(), ..Default::default() };
    assert!(app.command(Command::SetRelease { details: Box::new(details), artwork: None }).ok);
    assert!(app.set_artwork_bytes(cover(64)).ok);

    // by command, into a folder, with no render: the song, and its release
    let dir = std::env::temp_dir().join(format!("ludwie-export-project-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let r = app.command(Command::Export { formats: vec!["project".into()], path: Some(dir.display().to_string()) });
    assert!(r.ok && r.message.contains("wrote the project file"), "{}", r.message);
    let file = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "ludwie"))
        .expect("a project file");
    let (bp, held) = ludwie::song::read_project(&std::fs::read(&file).unwrap(), "x.ludwie").unwrap();
    assert_eq!(bp.genre, "techno");
    let (release, artwork) = ludwie::publish::from_project(&held).expect("its release");
    assert_eq!((release.artist.as_str(), artwork), ("Mira", Some(cover(64))));

    // as a download, named after the song
    let res = router.clone().oneshot(get("/api/project")).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let name = file.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(res.headers()[header::CONTENT_DISPOSITION], format!("attachment; filename=\"{name}\"").as_str());
    let body = axum::body::to_bytes(res.into_body(), 1 << 28).await.unwrap();
    assert!(ludwie::song::read_project(&body, &name).is_ok(), "the download is the project");
    std::fs::remove_dir_all(&dir).ok();
}

/// An assistant's `export` of the project alone writes it at once and renders nothing: a project file plays nothing
/// (Bugbot on #480: it waited for a whole render, and failed with it).
#[tokio::test(flavor = "multi_thread")]
async fn an_assistants_project_export_renders_nothing() {
    let app = quiet();
    let new = Command::NewSong {
        genre: "techno".into(),
        seed: Some(5),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    assert!(app.state().render.is_none(), "a quiet session renders only when asked");
    let router = http::router(app.clone(), &Options::default());
    let mcp = |body: serde_json::Value, session: Option<&str>| {
        let mut r = Request::post("/mcp")
            .header(header::HOST, "127.0.0.1:7878")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "application/json, text/event-stream");
        if let Some(s) = session {
            r = r.header("mcp-session-id", s);
        }
        r.body(Body::from(body.to_string())).unwrap()
    };
    let init = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}});
    let (_, h, _) = call(&router, mcp(init, None)).await;
    let session = h.get("mcp-session-id").and_then(|v| v.to_str().ok()).map(String::from);
    let sid = session.as_deref();
    call(&router, mcp(serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}), sid)).await;

    let dir = std::env::temp_dir().join(format!("ludwie-mcp-project-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let args = serde_json::json!({"formats": ["project"], "path": dir.display().to_string()});
    let req = serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "export", "arguments": args}});
    let (_, _, b) = call(&router, mcp(req, sid)).await;
    let r = sse_json(&b);
    let text = r["result"]["content"][0]["text"].as_str().unwrap_or_default();
    assert!(r["result"]["isError"] != true && text.contains("wrote the project file"), "{b}");
    assert!(app.state().render.is_none(), "nothing rendered for a project file");
    std::fs::remove_dir_all(&dir).ok();
}

/// An assistant asks the studio to play the song for the person: from a section, from a bar, or to stop, each a request
/// of its own in the state, which a studio follows once. A section or a bar the song does not have is refused, as is
/// playing before there is a song, and a refusal asks nothing of the studio.
#[test]
fn a_song_is_played_for_the_person_from_a_section_or_a_bar_or_stopped() {
    let app = quiet();
    let play = |section: Option<&str>, bar: Option<f64>, stop: bool| Command::Play {
        section: section.map(String::from),
        bar,
        stop,
    };
    assert!(!app.command(play(None, None, false)).ok, "no song yet");
    let new = Command::NewSong {
        genre: "techno".into(),
        seed: Some(5),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    let song = app.state().song.unwrap();
    let bar = 4.0 * 60.0 / song.bpm;
    let second = &song.sections[1];
    let r = app.command(play(Some(&second.name), None, false));
    assert!(r.ok && r.message.contains(&format!("from {}", second.name)), "{}", r.message);
    assert!(r.message.contains("no studio follows"), "no studio has asked for the song: {}", r.message);
    let p = app.state().play_request.unwrap();
    assert_eq!((p.id, p.stop), (1, false));
    assert!((p.secs - f64::from(second.start_bar) * bar).abs() < 1e-9, "{} s", p.secs);
    assert!(app.command(play(None, Some(17.0), false)).ok);
    assert!((app.state().play_request.unwrap().secs - 16.0 * bar).abs() < 1e-9);
    assert!(app.command(play(None, None, true)).ok);
    let p = app.state().play_request.unwrap();
    assert_eq!((p.id, p.stop), (3, true));
    let r = app.command(play(Some("nowhere"), None, false));
    assert!(!r.ok && r.message.contains("no section 'nowhere'"), "{}", r.message);
    let r = app.command(play(None, Some(10_000.0), false));
    assert!(!r.ok && r.message.contains("no bar 10000"), "{}", r.message);
    assert_eq!(app.state().play_request.unwrap().id, 3, "a refusal asks nothing of the studio");
}

/// a square cover with hard edges, as a PNG
fn cover(side: u32) -> Vec<u8> {
    let img = image::RgbImage::from_fn(side, side, |x, y| {
        let v = if (x / 120 + y / 120).is_multiple_of(2) { 40 } else { 210 };
        image::Rgb([v, 90, 255 - v])
    });
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn a_release_is_checked_and_its_kit_written_and_kept_with_the_song() {
    let app = app();
    let new = Command::NewSong {
        genre: "lofi".into(),
        seed: Some(6),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    // a folder of the test's own: a song without one would release into ~/Music/ludwie
    let dir = std::env::temp_dir().join(format!("ludwie-release-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(app.command(Command::Save { stems: false, path: Some(dir.display().to_string()) }).ok);
    let st = app.settled(Duration::from_secs(240)).await;
    let release = st.release.expect("a release for the song");
    assert_eq!(release.song_title, st.song.as_ref().unwrap().title);
    assert!(release.made_options.iter().any(|(m, _)| m == "assisted"));
    assert_eq!(release.checked, 0, "renders check a release only once something is given for it");
    assert!(!dir.join("release.json").exists(), "nor does saving the song keep one");

    let details = ludwie_api::ReleaseDetails {
        artist: "Ana Lima".into(),
        writers: vec!["Ana Lima".into()],
        made: Some("assisted".into()),
        ..release.details
    };
    let r = app.command(Command::SetRelease { details: Box::new(details), artwork: None });
    assert!(r.ok, "{}", r.message);
    let release = app.state().release.unwrap();
    assert!(!release.ready && release.checked > 0);
    let problems: Vec<&str> =
        release.checks.iter().filter(|c| c.level == "problem").map(|c| c.about.as_str()).collect();
    assert_eq!(problems, ["artwork"], "{:?}", release.checks);
    let r = app.command(Command::WriteKit { path: None });
    assert!(!r.ok && r.message.contains("add the artwork"), "{}", r.message);

    // the artwork comes as the file itself
    let router = http::router(app.clone(), &Options::default());
    let post = |content_type: &str| {
        Request::post("/api/release/artwork")
            .header(header::HOST, "localhost")
            .header(header::CONTENT_TYPE, content_type)
            .body(Body::from(cover(3000)))
            .unwrap()
    };
    let (s, _, _) = call(&router, post("text/plain")).await;
    assert_eq!(s, StatusCode::UNSUPPORTED_MEDIA_TYPE, "a cross-site form cannot send artwork");
    let (s, _, b) = call(&router, post("image/png")).await;
    assert!(s == StatusCode::OK && b.contains("3000 × 3000 PNG"), "{s} {b}");
    let release = app.state().release.unwrap();
    assert!(release.ready, "{:?}", release.checks);
    let get = |path: &str| Request::get(path).header(header::HOST, "localhost").body(Body::empty()).unwrap();
    let res = router.clone().oneshot(get("/api/release/preview.png")).await.unwrap();
    assert_eq!(res.headers()[header::CONTENT_TYPE], "image/png");
    let png = axum::body::to_bytes(res.into_body(), 1 << 24).await.unwrap();
    assert_eq!(image::load_from_memory(&png).unwrap().width(), 512);

    // the kit goes into the song's folder, and the details and the artwork stay with the song
    let r = app.command(Command::WriteKit { path: None });
    assert!(r.ok, "{}", r.message);
    assert!(dir.join("release/release.txt").is_file() && dir.join("artwork.png").is_file());
    let kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("release.json")).unwrap()).unwrap();
    assert_eq!((kept["made"].as_str(), kept["artwork"].as_str()), (Some("assisted"), Some("artwork.png")));
    assert!(app.state().release.unwrap().kit.is_some_and(|k| k.ends_with("release")));

    // another song starts afresh, and opening this one again brings its release back
    let new = Command::NewSong {
        genre: "house".into(),
        seed: Some(3),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    assert_eq!(app.state().release.unwrap().artwork, None);
    assert!(app.command(Command::Load { path: dir.display().to_string() }).ok);
    let release = app.state().release.unwrap();
    assert_eq!(release.details.artist, "Ana Lima");
    assert_eq!(release.artwork.as_deref(), Some("3000 × 3000 PNG"));
    app.settled(Duration::from_secs(240)).await;
    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_take_sent_over_http_plays_and_goes_with_the_song() {
    let app = app();
    let new = Command::NewSong {
        genre: "house".into(),
        seed: Some(5),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    // a short song: each save renders the stems of every track
    let short = r#"form([sec("intro", 4, "*"), sec("drop", 4, "*"), sec("outro", 4, "*")]);"#;
    let r = app.command(Command::RunScript { code: short.into() });
    assert!(r.ok, "{}", r.message);
    // folders of the test's own: a song without one keeps its takes in ~/Music/ludwie
    let scratch = |what: &str| std::env::temp_dir().join(format!("ludwie-takes-{what}-{}", std::process::id()));
    let (dir, other, moved) = (scratch("song"), scratch("saved"), scratch("moved"));
    for d in [&dir, &other, &moved] {
        let _ = std::fs::remove_dir_all(d);
    }
    assert!(app.command(Command::Save { stems: false, path: Some(dir.display().to_string()) }).ok);
    let st = app.settled(Duration::from_secs(240)).await;
    let from = st.song.unwrap().sections[1].name.clone();

    // two seconds of a tone, sent as the studio sends a take: the WAV file itself
    let n = 2 * ludwie::config::SR as usize;
    let l: Vec<f32> = (0..n).map(|i| (i as f32 * 0.03).sin() * 0.4).collect();
    let wav = dir.join("take.wav");
    ludwie::audio::save_wav(&wav, &ludwie::audio::Stereo { l: l.clone(), r: l }, true).unwrap();
    let bytes = std::fs::read(&wav).unwrap();
    std::fs::remove_file(&wav).unwrap();
    let router = http::router(app.clone(), &Options::default());
    let post = |content_type: &str, query: &str| {
        Request::post(format!("/api/takes?{query}"))
            .header(header::HOST, "localhost")
            .header(header::CONTENT_TYPE, content_type)
            .body(Body::from(bytes.clone()))
            .unwrap()
    };
    let (s, _, _) = call(&router, post("text/plain", &format!("from={from}"))).await;
    assert_eq!(s, StatusCode::UNSUPPORTED_MEDIA_TYPE, "a cross-site form cannot send a take");
    let (s, _, b) = call(&router, post("audio/wav", "from=nowhere")).await;
    assert!(s == StatusCode::OK && b.contains("no section 'nowhere'"), "{s} {b}");
    let (s, _, b) = call(&router, post("audio/wav", &format!("from={from}&name=vox&role=vocal"))).await;
    assert!(s == StatusCode::OK && b.contains("vox: a take of"), "{s} {b}");
    let song = app.state().song.unwrap();
    let vox = song.tracks.iter().find(|t| t.name == "vox").expect("the take is a track");
    assert_eq!((vox.kind.as_str(), vox.role.as_str()), ("take", "vocal"));
    assert!(song.sections[1].layers.iter().any(|l| l == "vox"));
    let kept: Vec<_> = std::fs::read_dir(dir.join("takes")).unwrap().flatten().collect();
    assert_eq!(kept.len(), 1, "kept in the song's folder");
    let st = app.settled(Duration::from_secs(240)).await;
    let vox = st.song.unwrap().tracks.into_iter().find(|t| t.name == "vox").unwrap();
    assert!(vox.loudness.is_some_and(|l| l > -40.0), "it plays: {:?}", vox.loudness);

    // the take by its name where a recording's path goes, and a name the song keeps nothing by refused, saying what it
    // keeps
    let r = app.command(Command::Analyze { path: "take:vox".into() });
    assert!(r.ok, "{}", r.message);
    let r = app.command(Command::Analyze { path: "take:nope".into() });
    assert!(!r.ok && r.message.contains("no recording called 'nope' (it keeps vox"), "{}", r.message);

    // the take is one held note (229 Hz): as notes, a part plays it, and the take goes quiet
    let r = app.command(Command::TranscribeTake {
        take: "vox".into(),
        sounds: vec!["pluck".into()],
        name: None,
        role: None,
        chromatic: false,
        keep_take: false,
        style: None,
    });
    assert!(r.ok && r.message.starts_with("1 note from vox"), "{}", r.message);
    // how it is sung: one note, 29 cents under A#3, by the take's name or as the file kept for it, in a key
    let hear = |take: Option<&str>, path: Option<String>, key: Option<&str>| {
        app.command(Command::AssessVoice { take: take.map(String::from), path, key: key.map(String::from) })
    };
    let r = hear(Some("vox"), None, None);
    assert!(
        r.ok && r.message.starts_with("1 note, 0% within 25 cents of the note meant and 100% within 50"),
        "{}",
        r.message
    );
    assert!(r.message.contains("furthest off: A#3 at 0.0 s (-29 cents)"), "{}", r.message);
    let file = kept[0].path().display().to_string();
    assert!(hear(None, Some(file.clone()), Some("A# minor")).ok);
    for (r, says) in [
        (hear(Some("nope"), None, None), "no take called 'nope' (takes: vox)"),
        (hear(None, Some(file), Some("H minor")), "cannot read the key 'H minor'"),
        (hear(None, None, None), "name a take of the song or an audio file to hear"),
    ] {
        assert!(!r.ok && r.message.starts_with(says), "{}", r.message);
    }
    // tuned hard, first in its chain, and the song renders with it; then untuned
    let tune = |track: &str, speed: Option<f32>, scale: Option<&str>, off: bool| Command::Tune {
        track: track.into(),
        strength: None,
        speed_ms: speed,
        humanize: speed.map(|_| 0.0),
        vibrato: speed.map(|_| 0.0),
        scale: scale.map(String::from),
        off,
    };
    let muted = |m: bool| Command::SetMix {
        track: "vox".into(),
        level_db: None,
        pan: None,
        reverb: None,
        delay: None,
        duck: None,
        drive_db: None,
        muted: Some(m),
        solo: None,
        bus: None,
    };
    assert!(app.command(muted(false)).ok);
    let r = app.command(tune("vox", Some(0.0), None, false));
    assert!(
        r.ok && r.message.starts_with("vox: tuned to the song's chords, each note brought on at once, keeping 0 cents"),
        "{}",
        r.message
    );
    let st = app.settled(Duration::from_secs(240)).await;
    let vox = st.song.unwrap().tracks.into_iter().find(|t| t.name == "vox").unwrap();
    assert_eq!(vox.fx[0]["fx"], "tune");
    assert_eq!((vox.fx[0]["speed_ms"].as_f64(), vox.fx[0]["scale"].as_str()), (Some(0.0), Some("chords")));
    assert!(vox.loudness.is_some_and(|l| l > -40.0), "it plays, tuned: {:?}", vox.loudness);
    let r = app.command(tune("vox", None, Some("C D E"), false));
    assert!(
        r.ok && r.message.contains("tuned to C D E, each note brought on at once"),
        "the rest as it was: {}",
        r.message
    );
    for (r, says) in [
        (app.command(tune("vox", None, Some("C H"), false)), "a tuner goes to chords, key, chromatic or notes"),
        (app.command(tune("nope", None, None, false)), "no track 'nope'"),
    ] {
        assert!(!r.ok && r.message.starts_with(says), "{}", r.message);
    }
    assert!(app.command(tune("vox", None, None, true)).message.starts_with("vox: tuned no longer"));
    let vox = app.state().song.unwrap().tracks.into_iter().find(|t| t.name == "vox").unwrap();
    assert!(vox.fx.iter().all(|e| e["fx"] != "tune"), "{:?}", vox.fx);
    assert!(app.command(muted(true)).ok, "quiet again, as its notes left it");
    let song = app.state().song.unwrap();
    let melody = song.tracks.iter().find(|t| t.name == "melody").expect("a part for the melody");
    assert_eq!(melody.kind, "part");
    assert!(song.tracks.iter().any(|t| t.name == "vox" && t.muted));
    app.settled(Duration::from_secs(240)).await;

    // a chord played on a keyboard, from the first section: a part of its own
    let first = song.sections[0].name.clone();
    let chord: Vec<ludwie_api::NoteView> =
        [60, 64, 67].iter().map(|&p| ludwie_api::NoteView { t: 0.0, d: 4.0, p, v: 0.8 }).collect();
    let add = Command::AddNotes {
        from: first,
        notes: chord,
        sounds: vec!["epiano".into()],
        name: None,
        role: Some("keys".into()),
        style: None,
        request: None,
    };
    let r = app.command(add);
    assert!(r.ok && r.message.starts_with("3 notes from the start of intro"), "{}", r.message);
    assert!(app.state().song.unwrap().tracks.iter().any(|t| t.name == "played" && t.role == "keys"));
    app.settled(Duration::from_secs(240)).await;

    // saved elsewhere, the song takes its take along; that folder moved, opening it finds the take there
    assert!(app.command(Command::Save { stems: false, path: Some(other.display().to_string()) }).ok);
    app.settled(Duration::from_secs(240)).await;
    assert_eq!(std::fs::read_dir(other.join("takes")).unwrap().count(), 1);
    std::fs::rename(&other, &moved).unwrap();
    let r = app.command(Command::Load { path: moved.display().to_string() });
    assert!(r.ok, "{}", r.message);
    let bp = app.blueprint().unwrap();
    let files = bp.files();
    assert!(files.iter().any(|f| std::path::Path::new(f).starts_with(&moved)), "{files:?}");
    app.settled(Duration::from_secs(240)).await;
    for d in [&dir, &moved] {
        std::fs::remove_dir_all(d).ok();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_song_renamed_takes_its_folder_and_its_history_along_and_stays_one_project() {
    let songs = std::env::temp_dir().join(format!("ludwie-rename-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&songs);
    std::fs::create_dir_all(&songs).unwrap();
    let app = App::new(Settings {
        library: false,
        ears: false,
        auto_render: false,
        file_roots: None,
        voice: None,
        samples: false,
        gather: false,
        songs: Some(songs.clone()),
        // what this test checks is the folder, the history and the saves, not the sound; the delay keeps a save in
        // flight while the song is renamed below
        render: Render::StandIn(Duration::from_secs(1)),
    });
    let new = Command::NewSong {
        genre: "house".into(),
        seed: Some(4),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    // a new song is in no project's folder yet, and has changes to save (design 0026)
    let st = app.state();
    assert!(st.unsaved && st.folder.is_none(), "{} {:?}", st.unsaved, st.folder);
    // before it is saved, only its title
    let r = app.command(Command::RenameSong { title: "  First Light ".into() });
    assert!(r.ok && r.message == "renamed the song to First Light", "{}", r.message);
    assert!(app.command(Command::Save { stems: false, path: None }).ok);
    let st = app.state();
    assert!(!st.unsaved && st.folder.as_deref().is_some_and(|f| f.ends_with("house-first-light-4")), "{:?}", st.folder);
    // and it is the project worked on most recently
    let first = st.recent.first().map(|p| (p.title.as_str(), p.folder.ends_with("house-first-light-4")));
    assert_eq!(first, Some(("First Light", true)), "{:?}", st.recent);
    let st = app.settled(Duration::from_secs(240)).await;
    // what the studio plays of a save is the save's own song.mp3
    let played = app.audio_path(st.render.expect("a render").version, "mp3").unwrap();
    let kept = std::fs::read(songs.join("house-first-light-4").join("song.mp3")).unwrap();
    assert!(std::fs::read(&played).unwrap() == kept, "{}", played.display());
    // the songs' folders, without the list of recent projects kept beside them (`.recent.json`)
    let folders = || {
        let mut v: Vec<String> = std::fs::read_dir(&songs)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| !name.starts_with('.'))
            .collect();
        v.sort();
        v
    };
    assert!(songs.join(".recent.json").is_file(), "the list of recent projects is kept in the songs folder");
    assert_eq!(folders(), ["house-first-light-4"]);
    // saved, its folder moves with it, its history in it, and it is saved there under the new title
    let r = app.command(Command::RenameSong { title: "Night Drive".into() });
    assert!(
        r.ok && r.message.contains("its folder moved to") && r.message.ends_with("and saved there"),
        "{}",
        r.message
    );
    app.settled(Duration::from_secs(240)).await;
    assert_eq!(folders(), ["house-night-drive-4"]);
    let dir = songs.join("house-night-drive-4");
    let saved =
        ludwie::model::Blueprint::from_json(&std::fs::read_to_string(dir.join("blueprint.json")).unwrap()).unwrap();
    assert_eq!(saved.title, "Night Drive");
    let history = std::fs::read_to_string(dir.join("history.jsonl")).unwrap();
    assert!(history.contains("First Light") && history.contains("Night Drive"), "both names in its history");
    let st = app.state();
    assert!(!st.unsaved, "moved, and saved there");
    // the recent projects follow it to its new folder, and the folder it left holds no song to list
    let recent: Vec<(&str, bool)> =
        st.recent.iter().map(|p| (p.title.as_str(), p.folder.ends_with("house-night-drive-4"))).collect();
    assert_eq!(recent, [("Night Drive", true)]);
    // undone, it is still the one project: saved again into the folder it lives in
    assert!(app.command(Command::Undo).ok);
    let st = app.state();
    assert_eq!(st.song.unwrap().title, "First Light");
    assert!(st.unsaved, "its folder holds the song before the undo");
    assert!(app.command(Command::Save { stems: false, path: None }).ok);
    assert!(!app.state().unsaved);
    app.settled(Duration::from_secs(240)).await;
    assert_eq!(folders(), ["house-night-drive-4"], "no second folder");
    // and exported into it too, whatever its title says now
    assert!(app.command(Command::Render { stems: false }).ok);
    app.settled(Duration::from_secs(240)).await;
    let r = app.command(Command::Export { formats: vec!["flac:16".into()], path: None });
    assert!(r.ok, "{}", r.message);
    assert_eq!(folders(), ["house-night-drive-4"], "exported where it lives: {}", r.message);
    let flac = std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".flac"));
    assert!(flac, "{}", r.message);
    // renamed while a save still renders, the save goes where the folder went: one project still, and the save in
    // flight, of the song as it was, never puts the old title back over the new one while the rename's save renders
    assert!(app.command(Command::Save { stems: false, path: None }).ok);
    let r = app.command(Command::RenameSong { title: "Morning Run".into() });
    assert!(r.ok && r.message.contains("its folder moved to"), "{}", r.message);
    let dir = songs.join("house-morning-run-4");
    let title = || {
        let json = std::fs::read_to_string(dir.join("blueprint.json")).unwrap();
        ludwie::model::Blueprint::from_json(&json).unwrap().title
    };
    let until = std::time::Instant::now() + Duration::from_secs(240);
    while app.state().cancellable && std::time::Instant::now() < until {
        assert_eq!(title(), "Morning Run", "the save in flight wrote the old title over the rename's");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    app.settled(Duration::from_secs(240)).await;
    assert_eq!(folders(), ["house-morning-run-4"], "the save in flight wrote into the folder's new place");
    assert!(dir.join("song.wav").is_file(), "its audio in it");
    assert_eq!(title(), "Morning Run");
    // a title another song's folder holds is refused, and nothing changes
    std::fs::create_dir_all(songs.join("house-taken-4")).unwrap();
    let r = app.command(Command::RenameSong { title: "Taken".into() });
    assert!(!r.ok && r.message.contains("another song's folder"), "{}", r.message);
    assert_eq!(app.state().song.unwrap().title, "Morning Run");
    let r = app.command(Command::RenameSong { title: "   ".into() });
    assert!(!r.ok && r.message.contains("some words"), "{}", r.message);
    let _ = std::fs::remove_dir_all(&songs);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rename_whose_save_fails_leaves_the_song_unsaved() {
    let songs = std::env::temp_dir().join(format!("ludwie-rename-fails-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&songs);
    std::fs::create_dir_all(&songs).unwrap();
    let app = App::new(Settings {
        library: false,
        ears: false,
        auto_render: false,
        file_roots: None,
        voice: None,
        samples: false,
        gather: false,
        songs: Some(songs.clone()),
        render: Default::default(),
    });
    let new = Command::NewSong {
        genre: "house".into(),
        seed: Some(5),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    assert!(app.command(Command::RenameSong { title: "First Light".into() }).ok);
    assert!(app.command(Command::Save { stems: false, path: None }).ok);
    app.settled(Duration::from_secs(240)).await;
    let folder = songs.join("house-first-light-5");
    assert!(folder.join("blueprint.json").is_file() && !app.state().unsaved);
    // the score's place in the folder taken by a folder of files, so that the save after the move cannot write it
    std::fs::remove_file(folder.join("blueprint.json")).unwrap();
    std::fs::create_dir_all(folder.join("blueprint.json")).unwrap();
    std::fs::write(folder.join("blueprint.json").join("in the way"), b"x").unwrap();
    let r = app.command(Command::RenameSong { title: "Night Drive".into() });
    assert!(!r.ok && r.message.contains("its folder moved to"), "{}", r.message);
    let st = app.state();
    assert!(st.folder.as_deref().is_some_and(|f| f.ends_with("house-night-drive-5")), "{:?}", st.folder);
    // the folder moved, but the song in it under its new title was never written there: it still has changes to save
    assert!(st.unsaved, "a rename whose save failed marked the song saved");
    std::fs::remove_dir_all(&songs).ok();
}

#[tokio::test]
async fn files_a_studio_read_open_and_are_listened_to_by_their_contents() {
    let app = app();
    let new = |genre: &str, seed| Command::NewSong {
        genre: genre.into(),
        seed: Some(seed),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new("house", 5)).ok);
    let title = app.state().song.unwrap().title;
    // a song's own files, as a studio reads them on its computer: its blueprint and its script
    let dir = std::env::temp_dir().join(format!("ludwie-open-text-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(app.command(Command::Save { stems: false, path: Some(dir.display().to_string()) }).ok);
    let blueprint = std::fs::read_to_string(dir.join("blueprint.json")).unwrap();
    let script = std::fs::read_to_string(dir.join("song.rhai")).unwrap();
    assert!(app.command(new("techno", 9)).ok);
    let r = app.command(Command::OpenText { name: "blueprint.json".into(), text: blueprint });
    assert!(r.ok && r.message.contains("opened blueprint.json"), "{}", r.message);
    assert_eq!(app.state().song.unwrap().title, title, "the blueprint opens the song it holds");
    // a script runs on the open song, as a script file that `load` opens does
    assert!(app.command(new("house", 6)).ok);
    let r = app.command(Command::OpenText { name: "Song.RHAI".into(), text: script });
    assert!(r.ok && r.message.contains("opened Song.RHAI"), "{}", r.message);
    let r = app.command(Command::OpenText { name: "notes.JSON".into(), text: "{ not a song".into() });
    assert!(!r.ok && r.message.starts_with("cannot open notes.JSON"), "{}", r.message);
    let _ = std::fs::remove_dir_all(&dir);

    // eight seconds of a beat at 120 BPM, sent as the file itself: listened to, kept to play until another is, and
    // remade on its skeleton
    let sr = ludwie::config::SR as usize;
    let l: Vec<f32> = (0..8 * sr)
        .map(|i| {
            let t = (i % (sr / 2)) as f32 / sr as f32;
            (std::f32::consts::TAU * 60.0 * t).sin() * (-t * 18.0).exp() * 0.8
        })
        .collect();
    let file = std::env::temp_dir().join(format!("ludwie-beat-{}.wav", std::process::id()));
    ludwie::audio::save_wav(&file, &ludwie::audio::Stereo { l: l.clone(), r: l }, true).unwrap();
    let wav = std::fs::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    let router = http::router(app.clone(), &Options::default());
    let post = |path: &str, content_type: &str, bytes: &[u8]| {
        Request::post(path)
            .header(header::HOST, "localhost")
            .header(header::CONTENT_TYPE, content_type)
            .body(Body::from(bytes.to_vec()))
            .unwrap()
    };
    let (s, _, _) = call(&router, post("/api/analyze?name=beat.wav", "text/plain", &wav)).await;
    assert_eq!(s, StatusCode::UNSUPPORTED_MEDIA_TYPE, "a cross-site form cannot send a recording");
    let (s, _, b) = call(&router, post("/api/analyze?name=beat.wav", "audio/wav", &wav)).await;
    let reply: ludwie_api::Reply = serde_json::from_str(&b).unwrap();
    assert!(s == StatusCode::OK && reply.ok && reply.message.contains(" BPM (pulse clarity"), "{s} {b}");
    // what was heard, as the studio shows it while the recording plays, which it fetches by the answer's id
    let heard = serde_json::from_str::<ludwie_api::Analyzed>(&b).unwrap().heard.expect("what was heard");
    // a lone kick every half second is 120 BPM, or half or twice that: without the ears' stems, either
    let tempo = [60.0, 120.0, 240.0].iter().any(|t| (heard.bpm - t).abs() < 1.0);
    assert!(tempo && heard.name == "beat.wav" && !heard.bars.is_empty(), "{heard:?}");
    let audio = heard.audio.clone().expect("the recording, kept to play");
    assert_eq!(audio.tracks.first().map(String::as_str), Some("recording"));
    let get = |path: String| Request::get(path).header(header::HOST, "localhost").body(Body::empty()).unwrap();
    let (s, _, b) = call(&router, get(format!("/api/listened/{}/recording", audio.id))).await;
    assert!(s == StatusCode::OK && b.starts_with("RIFF"), "{s}");
    let (s, _, _) = call(&router, get(format!("/api/listened/{}/recording", audio.id + 1))).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "only the recording analyzed last plays");
    let r = app.command(Command::SongLike { genre: Some("techno".into()), seed: Some(4) });
    assert!(r.ok && r.message.starts_with("a techno song like beat.wav: at "), "{}", r.message);
    assert_eq!(app.state().song.map(|s| (s.genre, s.seed)), Some(("techno".into(), 4)));
    // the parts of the recording heard last, by name wherever a command takes a recording: without the ears, the
    // recording itself alone
    let first = app.state().song.map(|s| s.sections[0].name.clone()).unwrap();
    let take = |path: &str| Command::AddTake {
        path: path.into(),
        from: first.clone(),
        name: None,
        role: None,
        start: None,
        end: None,
    };
    let r = app.command(take("stems:recording"));
    assert!(r.ok, "{}", r.message);
    let r = app.command(take("stems:vocals"));
    assert!(!r.ok && r.message.contains("beat.wav heard last has no part 'vocals': it has recording"), "{}", r.message);
    // a file without a name says its format by its first bytes; one that is not audio says what is wanted
    let (_, _, b) = call(&router, post("/api/analyze", "application/octet-stream", &wav)).await;
    assert!(serde_json::from_str::<ludwie_api::Reply>(&b).unwrap().ok, "{b}");
    let (_, _, b) = call(&router, post("/api/analyze", "application/octet-stream", b"hello")).await;
    assert!(b.contains("send the recording as the file itself"), "{b}");
    let (_, _, b) = call(&router, post("/api/analyze?name=notes.txt", "application/octet-stream", b"hello")).await;
    assert!(b.contains("cannot read notes.txt"), "{b}");
    let (s, _, b) =
        call(&router, post("/api/remake?name=beat.wav&genre=techno&seed=3&sampled=false", "audio/wav", &wav)).await;
    let reply: ludwie_api::Reply = serde_json::from_str(&b).unwrap();
    assert!(s == StatusCode::OK && reply.ok && reply.message.starts_with("remade beat.wav as techno"), "{b}");
    let song = app.state().song.unwrap();
    assert_eq!((song.genre.as_str(), song.seed), ("techno", 3));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_take_an_assistant_asks_for_is_answered_by_the_take_sent_for_it() {
    use ludwie_api::TakeStatus;
    let app = app();
    let ask = |from: &str, role: Option<&str>, note: &str| Command::RequestTake {
        from: from.into(),
        role: role.map(String::from),
        name: None,
        note: note.into(),
    };
    let r = app.command(ask("drop", None, ""));
    assert!(!r.ok && r.message.contains("no song yet"), "{}", r.message);
    let new = Command::NewSong {
        genre: "house".into(),
        seed: Some(5),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    // a folder of the test's own, for the take it sends: a song without one keeps its takes in ~/Music/ludwie
    let short = r#"form([sec("intro", 4, "*"), sec("drop", 4, "*"), sec("outro", 4, "*")]);"#;
    assert!(app.command(Command::RunScript { code: short.into() }).ok);
    let folder = std::env::temp_dir().join(format!("ludwie-asked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    assert!(app.command(Command::Save { stems: false, path: Some(folder.display().to_string()) }).ok);
    app.settled(Duration::from_secs(240)).await;
    let from = app.state().song.unwrap().sections[1].name.clone();
    assert!(app.command(ask("nowhere", None, "")).message.contains("no section 'nowhere'"));
    assert!(app.command(ask(&from, Some("kazoo"), "")).message.contains("not 'kazoo'"));

    // asked, and the person says not now: once
    let r = app.command(ask(&from, Some("vocal"), "the hook, softly"));
    assert!(r.ok && r.message.contains("(request 1)"), "{}", r.message);
    let t = app.state().take_request.unwrap();
    assert_eq!(
        (t.id, t.status, t.note.as_str(), t.role.as_deref()),
        (1, TakeStatus::Waiting, "the hook, softly", Some("vocal"))
    );
    assert!(app.command(Command::CancelTakeRequest { id: 1 }).ok);
    assert_eq!(app.state().take_request.unwrap().status, TakeStatus::Cancelled);
    assert!(app.command(Command::CancelTakeRequest { id: 1 }).message.contains("answered already"));
    assert!(app.command(Command::CancelTakeRequest { id: 7 }).message.contains("no take request 7"));

    // asked again, and answered by the notes played for it, once ludwie keeps them
    assert!(app.command(ask(&from, Some("keys"), "")).ok);
    let notes = |from: &str| Command::AddNotes {
        from: from.into(),
        notes: vec![ludwie_api::NoteView { t: 0.0, d: 1.0, p: 60, v: 0.8 }],
        sounds: vec!["epiano".into()],
        name: None,
        role: Some("keys".into()),
        style: None,
        request: Some(2),
    };
    assert!(!app.command(notes("nowhere")).ok);
    assert_eq!(app.state().take_request.unwrap().status, TakeStatus::Waiting, "not by notes ludwie refused");
    let r = app.command(notes(&from));
    assert!(r.ok, "{}", r.message);
    let t = app.state().take_request.unwrap();
    assert_eq!((t.id, t.status, t.answer.as_deref()), (2, TakeStatus::Taken, Some(r.message.as_str())));

    // an assistant asks over MCP, waits, and has the take the studio sent for it
    let router = http::router(app.clone(), &Options::default());
    let mcp = |body: serde_json::Value, session: Option<&str>| {
        let mut r = Request::post("/mcp")
            .header(header::HOST, "127.0.0.1:7878")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "application/json, text/event-stream");
        if let Some(s) = session {
            r = r.header("mcp-session-id", s);
        }
        r.body(Body::from(body.to_string())).unwrap()
    };
    let init = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}});
    let (_, h, _) = call(&router, mcp(init, None)).await;
    let session = h.get("mcp-session-id").and_then(|v| v.to_str().ok()).map(String::from);
    let sid = session.as_deref();
    call(&router, mcp(serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}), sid)).await;
    let tool = |id: u32, name: &str, args: serde_json::Value| {
        mcp(
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}}),
            sid,
        )
    };
    let text = |b: &str| sse_json(b)["result"]["content"][0]["text"].as_str().unwrap_or_default().to_string();
    let (_, _, b) =
        call(&router, tool(2, "request_take", serde_json::json!({"from": from, "role": "vocal", "note": "the hook"})))
            .await;
    let asked = text(&b);
    assert!(
        asked.contains("(request 3)") && asked.contains("/?record=3") && asked.contains("wait_for_take"),
        "{asked}"
    );
    let (_, _, b) = call(&router, tool(3, "wait_for_take", serde_json::json!({"id": 3, "seconds": 1}))).await;
    assert!(text(&b).contains("has not sent the take yet (request 3)"), "{b}");

    // two seconds of a tone, sent as the studio sends a take recorded for the request, while the assistant waits
    let n = 2 * ludwie::config::SR as usize;
    let l: Vec<f32> = (0..n).map(|i| (i as f32 * 0.03).sin() * 0.4).collect();
    let file = std::env::temp_dir().join(format!("ludwie-asked-{}.wav", std::process::id()));
    ludwie::audio::save_wav(&file, &ludwie::audio::Stereo { l: l.clone(), r: l }, true).unwrap();
    let wav = std::fs::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    let studio = router.clone();
    let query = format!("/api/takes?from={from}&role=vocal&request=3");
    let sent = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(800)).await;
        let req = Request::post(query)
            .header(header::HOST, "localhost")
            .header(header::CONTENT_TYPE, "audio/wav")
            .body(Body::from(wav))
            .unwrap();
        call(&studio, req).await
    });
    let (_, _, b) = call(&router, tool(4, "wait_for_take", serde_json::json!({"id": 3, "seconds": 60}))).await;
    let waited = text(&b);
    assert!(waited.starts_with("the take arrived: take1: a take of"), "{waited}");
    let (s, _, b) = sent.await.unwrap();
    assert!(s == StatusCode::OK && b.contains("take1: a take of"), "{s} {b}");
    assert_eq!(app.state().take_request.unwrap().status, TakeStatus::Taken);
    let (_, _, b) = call(&router, tool(5, "wait_for_take", serde_json::json!({"id": 2}))).await;
    assert!(text(&b).contains("gave way to request 3"), "{b}");
    assert_eq!(std::fs::read_dir(folder.join("takes")).unwrap().count(), 1, "the take is kept with the song");
    std::fs::remove_dir_all(&folder).unwrap();
}

/// sixteen bars of `i VI III VII` in A minor at 96 BPM as sine triads, a kick on one and three and a noise snare on two
/// and four, quiet for eight bars and loud for eight
fn a_recording() -> ludwie::audio::Stereo {
    let (sr, bar) = (ludwie::config::SR as f64, 2.5);
    let n = (16.0 * bar * sr) as usize;
    let (roots, thirds) = ([57.0, 53.0, 48.0, 55.0], [3.0, 4.0, 4.0, 4.0]);
    let mut seed = 9u32;
    let l: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f64 / sr;
            let b = (t / bar) as usize;
            let loud = if b >= 8 { 1.0 } else { 0.45 };
            let tone = |m: f64| (std::f64::consts::TAU * 440.0 * 2f64.powf((m - 69.0) / 12.0) * t).sin();
            let (root, third) = (roots[b % 4], thirds[b % 4]);
            let mut v = 0.12 * loud * (tone(root) + tone(root + third) + tone(root + 7.0));
            let beat = t / (bar / 4.0);
            let (k, into) = (beat as usize % 4, beat.fract() * bar / 4.0);
            if (k == 0 || k == 2) && into < 0.12 {
                v += 0.6 * (std::f64::consts::TAU * 55.0 * into).sin() * (1.0 - into / 0.12);
            }
            if (k == 1 || k == 3) && into < 0.08 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                v += 0.3 * loud * (seed as f64 / u32::MAX as f64 * 2.0 - 1.0) * (1.0 - into / 0.08);
            }
            v as f32
        })
        .collect();
    ludwie::audio::Stereo { l: l.clone(), r: l }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_recording_is_reworked_all_through_or_flipped_on_its_hook_and_kept_with_the_songs() {
    let songs = std::env::temp_dir().join(format!("ludwie-remix-songs-{}", std::process::id()));
    let app = App::new(Settings {
        library: false,
        ears: false,
        auto_render: false,
        file_roots: None,
        voice: None,
        samples: false,
        gather: false,
        songs: Some(songs.clone()),
        render: Default::default(),
    });
    let file = std::env::temp_dir().join(format!("ludwie-remix-{}.wav", std::process::id()));
    ludwie::audio::save_wav(&file, &a_recording(), true).unwrap();
    let path = file.display().to_string();
    let remake = |sampled, flip, rebuild| Command::Remake {
        path: path.clone(),
        genre: Some("boom_bap".into()),
        seed: Some(3),
        bpm: None,
        sampled,
        flip,
        rebuild,
    };
    // reworked: all of it, through
    let r = app.command(remake(None, None, None));
    assert!(r.ok && r.message.starts_with(&format!("reworked {path} as boom_bap")), "{}", r.message);
    assert!(r.message.contains("reworked from 'ludwie-remix-"), "{}", r.message);
    let song = app.blueprint().unwrap();
    assert!(song.loops.iter().any(|l| l.name == "original"), "{:?}", song.loops);
    assert!(song.form.iter().all(|s| s.layers.iter().any(|l| l == "original")), "{:?}", song.form);
    let kept = songs.join("takes").join(format!("ludwie-remix-{}", std::process::id()));
    assert_eq!(std::fs::read_dir(&kept).unwrap().count(), 1, "the recording, kept in {kept:?}");
    // flipped: a new song on its hook and pieces of it
    let r = app.command(remake(None, Some(true), None));
    assert!(r.ok && r.message.starts_with(&format!("remixed {path} as boom_bap")), "{}", r.message);
    assert!(r.message.contains("remixed from 'ludwie-remix-"), "{}", r.message);
    let song = app.blueprint().unwrap();
    assert!(["sample", "flip"].iter().all(|n| song.loops.iter().any(|l| l.name == *n)), "{:?}", song.loops);
    assert!(std::fs::read_dir(&kept).unwrap().count() >= 4, "its hook, a verse passage and a flip of it in {kept:?}");
    // on its skeleton only, when asked: none of its sound
    let r = app.command(remake(Some(false), None, None));
    assert!(r.ok && r.message.starts_with(&format!("remade {path} as boom_bap")), "{}", r.message);
    assert!(!app.blueprint().unwrap().loops.iter().any(|l| l.name == "flip"));
    // rebuilt: every part of it on ludwie's sounds, none of its audio but its voice
    let r = app.command(remake(None, None, Some(true)));
    assert!(r.ok && r.message.starts_with(&format!("rebuilt {path} as boom_bap")), "{}", r.message);
    assert!(r.message.contains("rebuilt from 'ludwie-remix-"), "{}", r.message);
    assert!(app.blueprint().unwrap().loops.iter().all(|l| l.name == "vocals"));
    std::fs::remove_file(&file).unwrap();
    std::fs::remove_dir_all(&songs).unwrap();
}

/// A remake stops between its steps (the parts, the listening, the remake) when the studio sends a stop, as the New song
/// window does when it is closed while it works, and the song stays as it was; a stop sent before it began is not
/// for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_remake_stops_between_its_steps_and_the_song_stays_as_it_was() {
    let songs = std::env::temp_dir().join(format!("ludwie-remake-stop-songs-{}", std::process::id()));
    let app = App::new(Settings {
        library: false,
        ears: false,
        auto_render: false,
        file_roots: None,
        voice: None,
        samples: false,
        gather: false,
        songs: Some(songs.clone()),
        render: Default::default(),
    });
    let file = std::env::temp_dir().join(format!("ludwie-remake-stop-{}.wav", std::process::id()));
    ludwie::audio::save_wav(&file, &a_recording(), true).unwrap();
    let path = file.display().to_string();
    let remake = || Command::Remake {
        path: path.clone(),
        genre: Some("boom_bap".into()),
        seed: Some(3),
        bpm: None,
        sampled: None,
        flip: None,
        rebuild: None,
    };
    // a stop sent before the remake began is not for it
    assert!(app.command(Command::Cancel).ok);
    let r = app.command(remake());
    assert!(r.ok && r.message.starts_with(&format!("reworked {path} as boom_bap")), "{}", r.message);
    let before = serde_json::to_string(&app.blueprint()).unwrap();
    // one sent while it works stops it after the step under way
    let working = {
        let (app, r) = (app.clone(), remake());
        std::thread::spawn(move || app.command(r))
    };
    let until = std::time::Instant::now() + std::time::Duration::from_secs(300);
    loop {
        let busy = app.state().busy.unwrap_or_default();
        if ["taking ", "listening to ", "remaking "].iter().any(|w| busy.starts_with(w)) {
            break;
        }
        assert!(!working.is_finished() && std::time::Instant::now() < until, "the remake shows on the busy line");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(app.command(Command::Cancel).ok);
    let r = working.join().unwrap();
    assert!(!r.ok && r.message.starts_with("stopped: ludwie-remake-stop-"), "{}", r.message);
    assert!(r.message.ends_with("was not remade, and the song stays as it was"), "{}", r.message);
    assert_eq!(serde_json::to_string(&app.blueprint()).unwrap(), before, "the song stays as it was");
    std::fs::remove_file(&file).unwrap();
    let _ = std::fs::remove_dir_all(&songs);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_recording_sent_as_a_file_has_its_voice_put_through_the_song_as_sample_song_does() {
    // what the studio's Add a recording sends of a file chosen on its computer for its vocals: the voice's own way in,
    // which says that there is no song to put it through yet, rather than a way the sampler does not know
    let app = app();
    let router = http::router(app.clone(), &Options::default());
    let wav = ludwie::audio::wav_bytes(&ludwie::audio::Stereo::zeros(48_000 * 2));
    let req = Request::post("/api/sample?name=recording.wav&how=vocals")
        .header(header::HOST, "localhost")
        .header(header::CONTENT_TYPE, "audio/wav")
        .body(Body::from(wav))
        .unwrap();
    let (s, _, b) = call(&router, req).await;
    assert!(s == StatusCode::OK && b.contains("then put a recording's voice through it"), "{s}: {b}");
    assert!(!b.contains("no way 'vocals'"), "{b}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_recordings_vocals_are_sampled_into_the_song_and_kept_with_it() {
    let app = app();
    let new = Command::NewSong {
        genre: "house".into(),
        seed: Some(5),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    let short = r#"form([sec("intro", 4, "*"), sec("drop", 8, "*"), sec("break", 4, "pad"), sec("drop", 8, "*")]);"#;
    assert!(app.command(Command::RunScript { code: short.into() }).ok);
    // a folder of the test's own: a song without one keeps what it samples in ~/Music/ludwie
    let folder = std::env::temp_dir().join(format!("ludwie-sampled-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    assert!(app.command(Command::Save { stems: false, path: Some(folder.display().to_string()) }).ok);
    app.settled(Duration::from_secs(240)).await;
    // sixteen seconds at 120 BPM: a sung A3 in the middle in the third bar and again in the fifth, each with a rest
    // round it, so that each is a phrase sung whole in a bar; a hat to the left all through
    let (sr, n) = (ludwie::config::SR as usize, 16 * ludwie::config::SR as usize);
    let (mut l, mut r) = (vec![0f32; n], vec![0f32; n]);
    let mut phase = 0f64;
    for i in 0..n {
        if i % (sr / 4) < sr / 50 {
            l[i] += if i % 2 == 0 { 0.2 } else { -0.2 };
        }
        if (43 * sr / 10..57 * sr / 10).contains(&i) || (83 * sr / 10..97 * sr / 10).contains(&i) {
            let t = i as f64 / sr as f64;
            phase += std::f64::consts::TAU * 220.0 * (1.0 + 0.01 * (t * 5.0 * std::f64::consts::TAU).sin()) / sr as f64;
            let v = (phase.sin() * 0.4 + (2.0 * phase).sin() * 0.15) as f32;
            l[i] += v;
            r[i] += v;
        }
    }
    let file = folder.join("recording.wav");
    ludwie::audio::save_wav(&file, &ludwie::audio::Stereo { l, r }, true).unwrap();
    let ask = |sections: Vec<String>| Command::SampleSong {
        path: file.display().to_string(),
        count: Some(2),
        bars: Some(2),
        find: None,
        sections,
        how: None,
        every: None,
        kinds: Vec::new(),
        start: None,
        end: None,
    };
    let r = app.command(ask(vec!["nowhere".into()]));
    assert!(!r.ok && r.message.contains("no section or kind 'nowhere'"), "{}", r.message);
    let r = app.command(Command::SampleSong {
        path: file.display().to_string(),
        count: None,
        bars: None,
        find: None,
        sections: Vec::new(),
        how: Some("slices".into()),
        every: None,
        kinds: Vec::new(),
        start: None,
        end: None,
    });
    assert!(!r.ok && r.message.starts_with("no way 'slices' to sample a recording"), "{}", r.message);
    let r = app.command(Command::SampleSong {
        path: file.display().to_string(),
        count: None,
        bars: None,
        find: None,
        sections: Vec::new(),
        how: None,
        every: Some("3".into()),
        kinds: Vec::new(),
        start: None,
        end: None,
    });
    assert!(!r.ok && r.message.starts_with("no '3' for how often a phrase plays"), "{}", r.message);
    let r = app.command(ask(Vec::new()));
    assert!(r.ok, "{}", r.message);
    let said: Vec<&str> = r.message.lines().collect();
    assert!(said[0].starts_with("sampled ") && said[0].contains(" into the song: vox1"), "{said:?}");
    assert!(said[1].starts_with("vox1: bars ") && said[1].contains("% sung"), "{said:?}");
    // the drops, where the lead sings, have it once each, the reply says why
    let once =
        "once in each of the drops and hooks (drop, drop2), from the first bar, as a lead or a voice sings there";
    assert!(r.message.contains(once), "{}", r.message);
    let st = app.state();
    let song = st.song.unwrap();
    assert!(song.tracks.iter().any(|t| t.name == "vox1" && t.role == "vocal"), "{:?}", song.tracks);
    let drop = song.sections.iter().find(|s| s.name == "drop").unwrap();
    assert!(drop.layers.iter().any(|l| l == "vox1"));
    // the phrases are kept with the song, and the same recording sent as a file samples it again into the break
    let kept = std::fs::read_dir(folder.join("takes")).unwrap().count();
    assert!(kept >= 1, "{kept}");
    let router = http::router(app.clone(), &Options::default());
    let wav = std::fs::read(&file).unwrap();
    let req = Request::post("/api/sample?name=recording.wav&count=1&bars=2&sections=break&every=4")
        .header(header::HOST, "localhost")
        .header(header::CONTENT_TYPE, "audio/wav")
        .body(Body::from(wav))
        .unwrap();
    let (s, _, b) = call(&router, req).await;
    assert!(
        s == StatusCode::OK && b.contains("every 4 bars from the first bar in the sections asked for (break)"),
        "{b}"
    );
    let song = app.state().song.unwrap();
    assert!(song.sections.iter().find(|s| s.name == "break").unwrap().layers.iter().any(|l| l.starts_with("vox")));
    // undone, the phrases go
    assert!(app.command(Command::Undo).ok && app.command(Command::Undo).ok);
    assert!(!app.state().song.unwrap().tracks.iter().any(|t| t.name.starts_with("vox")));
    // its drums as the Sample window offers them first, asked for by their kind; a kind that is none says the kinds
    let kind = |kinds: &[&str]| Command::SampleSong {
        path: file.display().to_string(),
        count: None,
        bars: None,
        find: None,
        sections: Vec::new(),
        how: None,
        every: None,
        kinds: kinds.iter().map(|k| k.to_string()).collect(),
        start: None,
        end: None,
    };
    let r = app.command(kind(&["break"]));
    assert!(r.ok && r.message.starts_with("sampled a drum break of recording.wav into the song"), "{}", r.message);
    let r = app.command(kind(&["riff"]));
    assert!(!r.ok && r.message.starts_with("no kind of piece 'riff'"), "{}", r.message);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_track_is_played_by_layers_of_sounds_seen_and_set_as_a_rack() {
    use serde_json::json;
    let app = app();
    let new = Command::NewSong {
        genre: "house".into(),
        seed: Some(5),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    let before = app.state().song.unwrap().tracks.into_iter().find(|t| t.name == "bass").unwrap();
    let layers = vec![
        json!({"sound": "sub_bass", "band": [0, 100], "duck": 0.8}),
        json!({"sound": "reese", "band": [100, 0], "level": -3, "fx": [{"fx": "saturate", "kind": "hard", "drive_db": 9}]}),
    ];
    let r = app.command(Command::SetLayers { track: "bass".into(), layers: layers.clone() });
    assert!(r.ok && r.message.starts_with("bass: 2 layers at once"), "{}", r.message);
    // the studio sees the layers as the command takes them, and the sound in words
    let bass = app.state().song.unwrap().tracks.into_iter().find(|t| t.name == "bass").unwrap();
    assert_eq!(bass.layers[0], json!({"sound": "sub_bass", "band": [0.0, 100.0], "duck": 0.8}));
    assert_eq!((&bass.layers[1]["level"], &bass.layers[1]["fx"][0]["fx"]), (&json!(-3.0), &json!("saturate")));
    assert!(bass.sound.starts_with("a rack of synth patch 'sub_bass' under 100 Hz + synth patch 'reese' above 100 Hz"));
    // what the script refuses is not sent into the song, and says why
    let wrong = app.command(Command::SetLayers { track: "bass".into(), layers: vec![json!({"sound": "nope"})] });
    assert!(!wrong.ok && wrong.message.contains("unknown sound 'nope'"), "{}", wrong.message);
    // undone, the bass plays the sound it had again
    assert!(app.command(Command::Undo).ok);
    let bass = app.state().song.unwrap().tracks.into_iter().find(|t| t.name == "bass").unwrap();
    assert_eq!((&bass.sound, &bass.layers), (&before.sound, &before.layers));
    // a pattern of several sounds racks one by its label, and shows it under that label
    assert!(app.command(Command::RunScript { code: r#"track("beat", s("bd*4, [~ cp]*2"));"#.into() }).ok);
    let clap = vec![json!({"sound": "cp"}), json!({"sound": "hh", "band": [6000, 0], "level": -8})];
    assert!(app.command(Command::SetLayers { track: "beat.cp".into(), layers: clap }).ok);
    let beat = app.state().song.unwrap().tracks.into_iter().find(|t| t.name == "beat").unwrap();
    assert_eq!(beat.label_layers.len(), 1, "{:?}", beat.label_layers);
    assert_eq!((beat.label_layers[0].0.as_str(), beat.label_layers[0].1.len()), ("cp", 2));
}

#[tokio::test(flavor = "multi_thread")]
async fn chains_of_effects_are_seen_and_set_as_the_graph_sets_them() {
    use serde_json::json;
    let app = app();
    let new = Command::NewSong {
        genre: "house".into(),
        seed: Some(5),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    // the song as the studio sees it carries every chain, as the song keeps it, and every track's bus
    let song = app.state().song.unwrap();
    assert!(song.mix.buses.iter().any(|(b, fx)| b == "drums" && !fx.is_empty()), "{:?}", song.mix.buses);
    assert!(!song.mix.master.is_empty() && song.mix.reverb["fx"] == "reverb" && song.mix.delay["fx"] == "delay");
    assert!(song.tracks.iter().all(|t| !t.bus.is_empty()));
    let template = |name: &str| {
        let (_, t) = ludwie_api::EFFECT_TEMPLATES.iter().find(|(n, _)| *n == name).unwrap();
        serde_json::from_str::<serde_json::Value>(t).unwrap()
    };
    let set = |target: &str, fx: Vec<serde_json::Value>| app.command(Command::SetFx { target: target.into(), fx });
    // a track's chain, a bus of the song's own, a send's effect
    let r = set("track:lead", vec![json!({"fx": "saturate", "kind": "tape", "drive_db": 6}), template("parallel")]);
    assert!(r.ok && r.message == "track:lead: 2 effects", "{}", r.message);
    let lead = app.state().song.unwrap().tracks.into_iter().find(|t| t.name == "lead").unwrap();
    assert_eq!((lead.fx.len(), &lead.fx[1]["fx"]), (2, &json!("parallel")));
    let to_glue = Command::SetMix {
        track: "chords".into(),
        level_db: None,
        pan: None,
        reverb: None,
        delay: None,
        duck: None,
        drive_db: None,
        muted: None,
        solo: None,
        bus: Some("glue".into()),
    };
    assert!(app.command(to_glue).ok);
    assert!(set("bus:glue", vec![template("compressor")]).ok);
    assert!(set("send:delay", vec![template("delay")]).ok);
    let song = app.state().song.unwrap();
    assert_eq!(song.tracks.iter().find(|t| t.name == "chords").unwrap().bus, "glue");
    assert!(song.graph_text().contains("  glue bus -> compressor -18 dB, 3:1 -> master"), "{}", song.graph_text());
    // what is not a chain or an effect is refused, and says why
    let says = |target: &str, fx: Vec<serde_json::Value>, words: &str| {
        let r = set(target, fx);
        assert!(!r.ok && r.message.contains(words), "{target}: {}", r.message);
    };
    says("track:nobody", vec![], "no track 'nobody'");
    says("lead", vec![], "'lead' is no chain of effects");
    says("send:delay", vec![template("delay"), template("delay")], "the delay send feeds one effect, not 2");
    says("track:lead", vec![json!({"fx": "revrb"})], "track:lead's effect 1: unknown variant `revrb`");
    // every effect the studio offers to add is one ludwie plays, by the name it shows
    for (name, t) in ludwie_api::EFFECT_TEMPLATES {
        let e: ludwie::fx::Effect = serde_json::from_str(t).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(e.name(), *name);
    }
    // (an effect switched off is not one to add: it is how one already there is kept and not heard)
    for name in ludwie::fx::EFFECT_NAMES.iter().filter(|n| !["tape_stop", "stutter", "reverse", "off"].contains(n)) {
        assert!(ludwie_api::EFFECT_TEMPLATES.iter().any(|(n, _)| n == name), "no template for {name}");
    }
    // a chain set is one undo step
    assert!(app.command(Command::Undo).ok);
    assert!(app.state().song.unwrap().mix.delay != song.mix.delay);
}

#[test]
fn the_studio_offers_the_styles_the_engine_plays() {
    assert_eq!(ludwie::take::STYLES, ludwie_api::NOTE_STYLES);
}

#[test]
fn the_studio_reads_and_writes_steps_as_scripts_do() {
    use ludwie::theory::rhythm::Hit;
    assert_eq!((ludwie::script::STEP_ACCENT, ludwie::script::STEP_GHOST), (ludwie_api::ACCENT, ludwie_api::GHOST));
    for i in 1..=100 {
        let v = i as f32 / 100.0;
        let (steps, _) = ludwie::script::hits_to_steps(&[Hit::new(0.0, v)], 1);
        assert_eq!(steps.chars().next(), Some(ludwie_api::step_char(v)), "velocity {v}");
    }
    for c in "Xxo123456789".chars() {
        let (hits, _) = ludwie::script::steps_to_hits(&c.to_string(), 16);
        assert_eq!(hits.first().map(|h| h.v), ludwie_api::step_velocity(c), "'{c}'");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pitch_check_sung_back_becomes_the_voice_tune_sings_as() {
    use ludwie_api::TakeStatus;
    let home = std::env::temp_dir().join(format!("ludwie-voice-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let kept = home.join("voice.json");
    // a voice kept before is the session's from the start (one App only: each clears this process' renders)
    std::fs::create_dir_all(&home).unwrap();
    let before = ludwie::voice::singer::Voice { notes: 3, ..Default::default() };
    std::fs::write(&kept, serde_json::to_string(&before).unwrap()).unwrap();
    let settings = Settings {
        library: false,
        ears: false,
        auto_render: false,
        file_roots: None,
        voice: Some(kept.clone()),
        samples: false,
        gather: false,
        songs: None,
        render: Default::default(),
    };
    let app = App::new(settings);
    assert!(app.state().voice.is_some_and(|v| v.starts_with("range C3-C5")), "the kept voice");
    let r = app.command(Command::RequestPitchCheck { low: Some(60), high: Some(55), note: String::new() });
    assert!(!r.ok && r.message.contains("at least a fifth apart"), "{}", r.message);
    let r = app.command(Command::RequestPitchCheck { low: None, high: None, note: "so that I can tune you".into() });
    assert!(r.ok && r.message.contains("six phrases of four notes"), "{}", r.message);
    let check = app.state().pitch_check.expect("a pitch check");
    assert_eq!((check.notes.len(), check.answers.len(), check.status), (24, 6, TakeStatus::Waiting));
    assert!(check.notes.iter().all(|n| (57..=69).contains(&n.p)), "{:?}", check.notes);
    // sung back an octave down and 20 cents flat, a beat a note in each gap
    let (sr, beat) = (ludwie::config::SR as f64, 60.0 / check.bpm);
    let mut l = vec![0f32; (check.beats * beat * sr) as usize];
    let mut phase = 0f64;
    for (i, (a, _)) in check.answers.iter().enumerate() {
        for k in 0..4 {
            let p = check.notes[i * 4 + k].p as f64 - 12.2;
            let at = ((a + k as f64) * beat * sr) as usize;
            for j in 0..(0.85 * beat * sr) as usize {
                let hz =
                    440.0 * 2f64.powf((p + 0.1 * (j as f64 / sr * std::f64::consts::TAU * 5.5).sin() - 69.0) / 12.0);
                phase += std::f64::consts::TAU * hz / sr;
                l[at + j] = ((phase.sin() + 0.5 * (2.0 * phase).sin()) * 0.3) as f32;
            }
        }
    }
    let file = home.join("answers.wav");
    ludwie::audio::save_wav(&file, &ludwie::audio::Stereo { l: l.clone(), r: l }, true).unwrap();
    let wav = std::fs::read(&file).unwrap();
    let router = http::router(app.clone(), &Options::default());
    let post = |query: String| {
        Request::post(format!("/api/pitch-check?{query}"))
            .header(header::HOST, "localhost")
            .header(header::CONTENT_TYPE, "audio/wav")
            .body(Body::from(wav.clone()))
            .unwrap()
    };
    let (_, _, b) = call(&router, post("id=99".into())).await;
    assert!(b.contains("no pitch check 99"), "{b}");
    let (s, _, b) = call(&router, post(format!("id={}", check.id))).await;
    let reply: ludwie_api::Reply = serde_json::from_str(&b).unwrap();
    assert!(s == StatusCode::OK && reply.ok, "{b}");
    assert!(reply.message.contains("of 24 notes sung back (1 octave below the notes played)"), "{}", reply.message);
    let st = app.state();
    assert_eq!(st.pitch_check.as_ref().map(|c| c.status), Some(TakeStatus::Taken));
    assert!(st.voice.as_deref().is_some_and(|v| v.contains("flat by ")), "{:?}", st.voice);
    let (_, _, b) = call(&router, post(format!("id={}", check.id))).await;
    assert!(b.contains("answered already"), "{b}");
    // the voice heard is kept in place of the one before
    let voice: ludwie::voice::singer::Voice = serde_json::from_str(&std::fs::read_to_string(&kept).unwrap()).unwrap();
    assert!(voice.notes >= 20 && voice.bias.iter().all(|b| (b + 0.2).abs() < 0.08), "{voice:?}");
    // a take tuned from here on is sung as the check heard it
    assert!(
        app.command(Command::NewSong {
            genre: "house".into(),
            seed: Some(2),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None
        })
        .ok
    );
    let tune = Command::Tune {
        track: "kick".into(),
        strength: None,
        speed_ms: None,
        humanize: None,
        vibrato: None,
        scale: None,
        off: false,
    };
    let r = app.command(tune);
    assert!(r.ok && r.message.ends_with("as your pitch check heard you sing"), "{}", r.message);
    let kick = app.state().song.unwrap().tracks.into_iter().find(|t| t.name == "kick").unwrap();
    assert!(kick.fx[0]["voice"]["bias"].is_array(), "{:?}", kick.fx[0]);
    // one asked for and not sung now
    assert!(app.command(Command::RequestPitchCheck { low: None, high: None, note: String::new() }).ok);
    let id = app.state().pitch_check.unwrap().id;
    assert!(app.command(Command::CancelPitchCheck { id }).ok);
    assert_eq!(app.state().pitch_check.map(|c| c.status), Some(TakeStatus::Cancelled));
    assert!(!app.command(Command::CancelPitchCheck { id }).ok);
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_steps_trig_is_set_shown_kept_and_cleared() {
    use ludwie_api::TrigView;
    let app = app();
    assert!(
        app.command(Command::NewSong {
            genre: "house".into(),
            seed: Some(3),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None
        })
        .ok
    );
    let lane = app.state().song.unwrap().drums.iter().find(|d| d.lane.contains("hat")).unwrap().lane.clone();
    let set = |trig: Option<TrigView>| Command::SetTrig { lane: lane.clone(), variant: "main".into(), step: 2, trig };
    let roll = TrigView { ratchet: 3, ramp: 1.0, cond: "1:2".into(), ..TrigView::default() };
    let r = app.command(set(Some(roll.clone())));
    assert!(r.ok && r.message.contains("only 1:2, 3 strokes swelling"), "{}", r.message);
    let shown = |app: &App| {
        let d = app.state().song.unwrap().drums.into_iter().find(|d| d.lane == lane).unwrap();
        d.trigs.into_iter().find(|(v, _)| v == "main").map(|(_, t)| t).unwrap_or_default()
    };
    assert_eq!(shown(&app), vec![(2, roll.clone())]);
    // a trig given whole replaces the one there: what is back at its default goes back
    let lighter = TrigView { prob: 0.5, ..TrigView::default() };
    assert!(app.command(set(Some(lighter.clone()))).ok);
    assert_eq!(shown(&app), vec![(2, lighter)]);
    assert!(app.command(set(Some(roll.clone()))).ok);
    // the view and the engine's trig are the same JSON, every setting set
    let every = TrigView {
        prob: 0.25,
        cond: "!last".into(),
        ratchet: 5,
        ramp: -0.5,
        flam: 12.0,
        nudge: -0.125,
        pitch: -7,
        decay: 0.5,
        tone: 0.75,
        pan: 0.5,
    };
    let engine: ludwie::theory::rhythm::Trig = serde_json::from_value(serde_json::to_value(&every).unwrap()).unwrap();
    assert_eq!(serde_json::from_value::<TrigView>(serde_json::to_value(engine).unwrap()).unwrap(), every);
    // a step played softer keeps its trig; a trig of nothing clears it
    let softer = Command::SetDrumStep { lane: lane.clone(), variant: "main".into(), step: 2, velocity: 0.5 };
    assert!(app.command(softer).ok);
    assert_eq!(shown(&app), vec![(2, roll)]);
    assert!(app.command(set(None)).ok);
    assert!(shown(&app).is_empty());
    let bad = Command::SetTrig {
        lane: lane.clone(),
        variant: "main".into(),
        step: 2,
        trig: Some(TrigView { cond: "often".into(), ..TrigView::default() }),
    };
    assert!(app.command(bad).message.contains("not 'often'"));
    let r = app.command(Command::SetTrig { lane: "bongo".into(), variant: "main".into(), step: 0, trig: None });
    assert!(!r.ok && r.message.contains("no drum lane 'bongo'"), "{}", r.message);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lane_takes_its_own_time_and_a_recordings_groove() {
    let app = app();
    assert!(
        app.command(Command::NewSong {
            genre: "house".into(),
            seed: Some(3),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None
        })
        .ok
    );
    let lanes: Vec<String> = app.state().song.unwrap().drums.iter().map(|d| d.lane.clone()).collect();
    let hat = lanes.iter().find(|l| l.contains("hat")).unwrap().clone();
    let set = Command::SetLane {
        lane: hat.clone(),
        length: Some(12),
        speed: Some(0.75),
        swing: Some(0.62),
        groove: Some("dilla".into()),
        groove_amount: Some(0.5),
        late_ms: Some(-6.0),
    };
    let r = app.command(set);
    assert!(
        r.ok && r
            .message
            .contains("12 steps round, at 0.75 speed, swing 0.62, in the dilla groove (50%), 6 ms ahead of the beat"),
        "{}",
        r.message
    );
    let lane = |app: &App| app.state().song.unwrap().drums.into_iter().find(|d| d.lane == hat).unwrap();
    let d = lane(&app);
    assert_eq!(
        (d.length, d.speed, d.swing, d.groove.as_deref(), d.groove_amount, d.late_ms),
        (Some(12), 0.75, Some(0.62), Some("dilla"), 0.5, -6.0)
    );
    let too_far = Command::SetLane {
        lane: hat.clone(),
        length: None,
        speed: None,
        swing: None,
        groove: None,
        groove_amount: None,
        late_ms: Some(120.0),
    };
    let r = app.command(too_far);
    assert!(!r.ok && r.message.contains("late is -80 to 80"), "{}", r.message);
    assert_eq!(ludwie::theory::rhythm::GROOVES, ludwie_api::GROOVES);
    // a recording's groove: eight bars of sixteenths at 100 BPM, the off-beats 0.06 beats late, by path and as a file
    let (sr, spb) = (ludwie::config::SR as f64, 0.6);
    let n = (8.0 * 4.0 * spb * sr) as usize + 4_800;
    let mut l = vec![0f32; n];
    for k in 0..8 * 16 {
        let b = k as f64 / 4.0 + if k % 2 == 1 { 0.06 } else { 0.0 };
        let at = (0.1 * sr + b * spb * sr) as usize;
        for i in 0..240.min(n - at) {
            l[at + i] += 0.5 * (-(i as f32) / 40.0).exp() * if i % 2 == 0 { 1.0 } else { -1.0 };
        }
    }
    let file = std::env::temp_dir().join(format!("ludwie-swung-{}.wav", std::process::id()));
    ludwie::audio::save_wav(&file, &ludwie::audio::Stereo { l: l.clone(), r: l }, true).unwrap();
    let r = app.command(Command::ExtractGroove {
        path: file.display().to_string(),
        name: None,
        lanes: Vec::new(),
        bpm: None,
    });
    assert!(r.ok && r.message.contains("at 62% swing") && r.message.contains(&lanes.join(", ")), "{}", r.message);
    let swung = format!("ludwie-swung-{}", std::process::id());
    assert_eq!(lane(&app).groove.as_deref(), Some(swung.as_str()), "every lane plays in it");
    assert_eq!(app.state().song.unwrap().grooves, vec![swung.clone()]);
    let r = app.command(Command::ExtractGroove {
        path: file.display().to_string(),
        name: Some("x".into()),
        lanes: vec!["bongo".into()],
        bpm: None,
    });
    assert!(!r.ok && r.message.contains("no drum lane 'bongo'"), "{}", r.message);
    let r = app.command(Command::ExtractGroove {
        path: file.display().to_string(),
        name: None,
        lanes: Vec::new(),
        bpm: Some(400.0),
    });
    assert!(!r.ok && r.message.contains("a groove's tempo is 40 to 250 BPM, not 400"), "{}", r.message);
    let router = http::router(app.clone(), &Options::default());
    let wav = std::fs::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    let post = |query: &str, kind: &str, bytes: Vec<u8>| {
        Request::post(format!("/api/groove?{query}"))
            .header(header::HOST, "localhost")
            .header(header::CONTENT_TYPE, kind)
            .body(Body::from(bytes))
            .unwrap()
    };
    let (s, _, _) = call(&router, post("name=loop.wav", "text/plain", wav.clone())).await;
    assert_eq!(s, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    // a tempo given, or written in the file's name, is the one it is measured at (here an octave off, to tell)
    let (s, _, b) =
        call(&router, post(&format!("name=Loop%20A.wav&lanes={hat}&bpm=50"), "audio/wav", wav.clone())).await;
    assert!(
        s == StatusCode::OK
            && b.contains("groove loop_a, heard in Loop A.wav at 50 BPM")
            && b.contains(&format!("; {hat} play in it")),
        "{b}"
    );
    assert_eq!(lane(&app).groove.as_deref(), Some("loop_a"));
    let (s, _, b) = call(&router, post("name=Loop%20B%20200bpm.wav", "audio/wav", wav)).await;
    let at: f64 = b.split(" at ").nth(1).and_then(|r| r.split(" BPM").next()).and_then(|n| n.parse().ok()).unwrap();
    assert!(s == StatusCode::OK && (at / 200.0 - 1.0).abs() < 0.02, "{b}");
    let silent = ludwie::audio::Stereo::zeros(48_000 * 2);
    let quiet = std::env::temp_dir().join(format!("ludwie-quiet-{}.wav", std::process::id()));
    ludwie::audio::save_wav(&quiet, &silent, true).unwrap();
    let r = app.command(Command::ExtractGroove {
        path: quiet.display().to_string(),
        name: None,
        lanes: Vec::new(),
        bpm: None,
    });
    assert!(!r.ok && r.message.contains("too few drum hits"), "{}", r.message);
    std::fs::remove_file(&quiet).unwrap();
}

/// `bars` bars of a kit at `bpm`, from `lead` seconds in: a kick on 1 and 3, a snare on 2 and 4, a hat on every off-beat
fn beat(bars: usize, bpm: f64, lead: f64) -> ludwie::audio::Stereo {
    use ludwie::dsp::filter::butter;
    let sr = ludwie::config::SR as f64;
    let spb = 60.0 / bpm;
    let n = ((lead + bars as f64 * 4.0 * spb) * sr) as usize + 24_000;
    let mut l = vec![0f32; n];
    let mut rng = ludwie::rng::Rng::new(5);
    let fade = |i: usize, len: usize| ((len - i) as f32 / 480.0).min(1.0);
    let mut noise = |lo: f64, hi: f64, len: usize| {
        let mut x: Vec<f32> = (0..len).map(|_| rng.f32() * 2.0 - 1.0).collect();
        butter(&mut x, true, lo, sr, 4);
        butter(&mut x, false, hi, sr, 4);
        x
    };
    for b in 0..bars * 4 {
        let at = |beat: f64| ((lead + (b as f64 + beat) * spb) * sr) as usize;
        if b % 2 == 0 {
            let (len, mut ph) = (14_400, 0f32);
            for i in 0..len {
                let t = i as f32 / sr as f32;
                ph += std::f32::consts::TAU * (50.0 + 100.0 * (-t / 0.03).exp()) / sr as f32;
                l[at(0.0) + i] += 0.9 * ph.sin() * (-t / 0.15).exp() * fade(i, len);
            }
        } else {
            let x = noise(1000.0, 6000.0, 9_600);
            for (i, v) in x.iter().enumerate() {
                l[at(0.0) + i] += 0.6 * v * (-(i as f32 / sr as f32) / 0.08).exp() * fade(i, x.len());
            }
        }
        let x = noise(7000.0, 20_000.0, 4_800);
        for (i, v) in x.iter().enumerate() {
            l[at(0.5) + i] += 0.35 * v * (-(i as f32 / sr as f32) / 0.03).exp() * fade(i, x.len());
        }
    }
    ludwie::audio::Stereo { l: l.clone(), r: l }
}

#[tokio::test(flavor = "multi_thread")]
async fn drums_played_on_pads_and_a_scratch_join_the_song() {
    use ludwie_api::{HitView, ScratchMove};
    let app = app();
    let song = Command::NewSong {
        genre: "house".into(),
        seed: Some(3),
        bpm: Some(100.0),
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(song).ok);
    let from = app.state().song.unwrap().sections[0].name.clone();
    // a bar played twice, a little late the second time; the hat's offbeat only once
    let mut hits = Vec::new();
    for (round, late) in [(0.0, 0.0), (4.0, 0.03)] {
        for (lane, t) in [("kick", 0.0), ("clap", 1.0), ("kick", 2.0), ("clap", 3.0)] {
            hits.push(HitView { lane: lane.into(), t: round + t + late, v: 0.9 });
        }
    }
    hits.push(HitView { lane: "hat".into(), t: 0.5, v: 0.5 });
    let played = Command::AddHits {
        from: from.clone(),
        hits,
        bars: Some(1),
        variant: Some("played".into()),
        grid: None,
        start: None,
        beats: Some(8.0),
    };
    let r = app.command(played);
    assert!(r.ok, "{}", r.message);
    assert!(r.message.contains("1 bar as their played patterns"), "{}", r.message);
    assert!(r.message.contains("1 steps into hat (1 by chance)"), "{}", r.message);
    let song = app.state().song.unwrap();
    let steps = |lane: &str| -> Vec<usize> {
        let d = song.drums.iter().find(|d| d.lane == lane).unwrap();
        let v = &d.variants.iter().find(|(n, _)| n == "played").unwrap().1;
        (0..16).filter(|&i| v[i] > 0.0).collect()
    };
    assert_eq!((steps("kick"), steps("clap"), steps("hat")), (vec![0, 8], vec![4, 12], vec![2]));
    // a scratch on the clap: forward, back, a cut, forward again
    let moves =
        [(0.0, 0.0, 1.0), (0.2, 0.3, 1.0), (0.4, 0.05, 1.0), (0.4, 0.05, 0.0), (0.6, 0.2, 0.0), (0.8, 0.5, 1.0)]
            .map(|(t, at, fader)| ScratchMove { t, at, fader, press: 0.0 })
            .to_vec();
    // the record is cut from a section the clap plays in
    let song = app.state().song.unwrap();
    let bar = song.sections.iter().find(|s| s.layers.iter().any(|l| l == "clap")).unwrap().start_bar;
    let scratch = |track: &str, moves: Vec<ScratchMove>| Command::AddScratch {
        from: from.clone(),
        track: track.into(),
        bar,
        bars: None,
        moves,
        name: None,
        role: None,
        recording: None,
    };
    let r = app.command(scratch("clap", moves.clone()));
    assert!(r.ok, "{}", r.message);
    let song = app.state().song.unwrap();
    let take = song.tracks.iter().find(|t| t.name == "scratch1").expect("the scratch is a take");
    assert_eq!(take.role, "lead");
    let r = app.command(scratch("nothing", moves));
    assert!(!r.ok && r.message.contains("no track 'nothing' to scratch"), "{}", r.message);
    let r = app.command(scratch("clap", Vec::new()));
    assert!(!r.ok && r.message.contains("two moves at least"), "{}", r.message);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_beat_played_or_beatboxed_becomes_the_drum_lanes() {
    let app = app();
    let song = Command::NewSong {
        genre: "house".into(),
        seed: Some(3),
        bpm: Some(100.0),
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(song).ok);
    let from = app.state().song.unwrap().sections[0].name.clone();
    let file = std::env::temp_dir().join(format!("ludwie-played-beat-{}.wav", std::process::id()));
    ludwie::audio::save_wav(&file, &beat(4, 100.0, 0.005), true).unwrap();
    let take = Command::AddTake {
        path: file.display().to_string(),
        from,
        name: Some("beat".into()),
        role: Some("drums".into()),
        start: None,
        end: None,
    };
    let r = app.command(take);
    assert!(r.ok, "{}", r.message);
    let drums =
        |bars: Option<u32>, take: Option<&str>, path: Option<String>, variant: Option<&str>| Command::TranscribeDrums {
            take: take.map(String::from),
            path,
            bars,
            variant: variant.map(String::from),
            bpm: None,
            keep_take: false,
        };
    let r = app.command(drums(Some(1), Some("beat"), None, None));
    assert!(r.ok, "{}", r.message);
    assert!(r.message.contains("beat into drums, 1 bar as their main patterns"), "{}", r.message);
    assert!(
        r.message.contains("kick 2 steps into kick, snare 2 steps into clap, hat 4 steps into hat"),
        "{}",
        r.message
    );
    assert!(r.message.ends_with("; the take is muted"), "{}", r.message);
    let song = app.state().song.unwrap();
    let steps = |lane: &str, variant: &str| -> Vec<usize> {
        let d = song.drums.iter().find(|d| d.lane == lane).unwrap();
        let v = &d.variants.iter().find(|(n, _)| n == variant).unwrap().1;
        (0..16).filter(|&i| v[i] > 0.0).collect()
    };
    assert_eq!(
        (steps("kick", "main"), steps("clap", "main"), steps("hat", "main")),
        (vec![0, 8], vec![4, 12], vec![2, 6, 10, 14])
    );
    assert!(song.tracks.iter().find(|t| t.name == "beat").unwrap().muted, "the take goes quiet");
    // the same beat as a file: its tempo heard, its own downbeat, into a variant of its own
    let r = app.command(drums(Some(1), None, Some(file.display().to_string()), Some("played")));
    assert!(r.ok && r.message.contains("as their played patterns"), "{}", r.message);
    let song = app.state().song.unwrap();
    let played =
        |lane: &str| song.drums.iter().find(|d| d.lane == lane).unwrap().variants.iter().any(|(n, _)| n == "played");
    assert!(played("kick") && played("clap") && played("hat"));
    for (c, says) in [
        (drums(Some(3), Some("beat"), None, None), "a beat's pattern is 1, 2 or 4 bars, not 3"),
        (drums(None, Some("vox"), None, None), "no take called 'vox' (takes: beat)"),
        (drums(None, None, None, None), "transcribe_drums wants a take, or the path of a recording"),
    ] {
        let r = app.command(c);
        assert!(!r.ok && r.message.contains(says), "{}", r.message);
    }
    std::fs::remove_file(&file).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_whole_recording_added_as_a_take_is_trimmed_and_undone_whole() {
    let app = app();
    let song = Command::NewSong {
        genre: "house".into(),
        seed: Some(3),
        bpm: Some(100.0),
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(song).ok);
    let from = app.state().song.unwrap().sections[0].name.clone();
    let file = std::env::temp_dir().join(format!("ludwie-whole-song-{}.wav", std::process::id()));
    ludwie::audio::save_wav(&file, &beat(8, 100.0, 0.0), true).unwrap();
    let add = Command::AddTake {
        path: file.display().to_string(),
        from,
        name: Some("song".into()),
        role: None,
        start: None,
        end: None,
    };
    assert!(app.command(add).ok);
    let seconds = || app.state().song.unwrap().tracks.iter().find(|t| t.name == "song").and_then(|t| t.seconds);
    let whole = seconds().expect("a take says how long it is");
    let r = app.command(Command::TrimTake { track: "song".into(), start: 1.2, end: Some(5.2) });
    assert!(r.ok && r.message.starts_with("song: 1.20 to 5.20 s of its recording"), "{}", r.message);
    assert!((seconds().unwrap() - 4.0).abs() < 1e-3, "{:?}", seconds());
    assert!(app.command(Command::Undo).ok);
    assert!((seconds().unwrap() - whole).abs() < 1e-3, "undone, the whole of it is back");
    let r = app.command(Command::TrimTake { track: "vox".into(), start: 0.0, end: None });
    assert!(!r.ok && r.message.contains("no take called 'vox' (takes: song)"), "{}", r.message);
    std::fs::remove_file(&file).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_library_recording_a_take_comes_from_is_credited_and_one_no_search_found_is_turned_down() {
    use ludwie::model::Sound;
    let app = app();
    let song = Command::NewSong {
        genre: "house".into(),
        seed: Some(3),
        bpm: Some(100.0),
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(song).ok);
    let from = app.state().song.unwrap().sections[0].name.clone();
    let unknown = Command::AddTake {
        path: "library:freesound:1".into(),
        from: from.clone(),
        name: None,
        role: None,
        start: None,
        end: None,
    };
    let r = app.command(unknown);
    assert!(!r.ok && r.message.contains("no recording 'freesound:1' among the searches"), "{}", r.message);
    // a recording a library offered, downloaded with its credit beside it, as `library:<id>` downloads one
    let dir = std::env::temp_dir().join(format!("ludwie-library-take-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("rain.wav");
    ludwie::audio::save_wav(&file, &beat(2, 100.0, 0.0), true).unwrap();
    let found = serde_json::json!({
        "id": "freesound:629052", "source": "openverse", "provider": "freesound", "title": "Rain",
        "creator": "Someone", "licence": "by", "licence_name": "CC BY 4.0",
        "licence_url": "https://creativecommons.org/licenses/by/4.0/", "page": "https://freesound.org/s/629052/",
        "audio": "https://example.org/rain.wav", "filetype": "wav", "seconds": 4.8
    });
    std::fs::write(dir.join("rain.wav.json"), found.to_string()).unwrap();
    let add = Command::AddTake {
        path: file.display().to_string(),
        from,
        name: Some("rain".into()),
        role: None,
        start: None,
        end: None,
    };
    assert!(app.command(add).ok);
    let bp = app.blueprint().unwrap();
    let Sound::Loop { path, .. } = &bp.loops.iter().find(|l| l.name == "rain").unwrap().sound else {
        panic!("a recording")
    };
    let credited = ludwie::take::credited(std::path::Path::new(path));
    assert_eq!(credited.recordings.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["freesound:629052"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn pieces_are_offered_to_hear_drawn_again_and_kept_treated() {
    let app = app();
    let song = Command::NewSong {
        genre: "trip_hop".into(),
        seed: Some(1),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(song).ok);
    // sixteen seconds at 120 BPM: a hat to the left all through, and a sung A3 in the middle from 4 s to 12 s
    let sr = ludwie::config::SR as usize;
    let mut x = ludwie::audio::Stereo::zeros(16 * sr);
    let mut phase = 0f64;
    for i in 0..x.len() {
        if i % (sr / 4) < sr / 50 {
            x.l[i] += if i % 7 < 3 { 0.3 } else { -0.3 };
        }
        if (4 * sr..12 * sr).contains(&i) {
            phase += std::f64::consts::TAU * 220.0 / ludwie::config::SRF;
            let v = (phase.sin() * 0.4 + (2.0 * phase).sin() * 0.15) as f32;
            (x.l[i], x.r[i]) = (x.l[i] + v, x.r[i] + v);
        }
    }
    let file = std::env::temp_dir().join(format!("ludwie-pieces-{}.wav", std::process::id()));
    ludwie::audio::save_wav(&file, &x, true).unwrap();
    let path = file.display().to_string();
    let offer = |bars| {
        let (path, kinds) = (path.clone(), vec!["phrase".to_string()]);
        Command::SamplePieces { path, seed: None, count: Some(1), bars, find: None, kinds, start: None, end: None }
    };
    // a phrase is cut whole: eight seconds of a voice never go in two bars
    let r = app.command(offer(Some(2)));
    assert!(
        !r.ok && r.message.contains("no phrase of it is sung whole in 2 bars: the shortest takes"),
        "{}",
        r.message
    );
    let r = app.command(offer(None));
    assert!(r.ok && r.message.starts_with("1 piece of ludwie-pieces-"), "{}", r.message);
    let pieces = app.state().pieces.expect("the studio shows the pieces");
    assert_eq!((pieces.seed, pieces.pieces.len()), (0, 1));
    let p = &pieces.pieces[0];
    for url in [&p.raw, &p.treated] {
        let name = url.strip_prefix("/api/pieces/").expect("a piece's file on this ludwie");
        assert!(app.pieces_file(name).is_some(), "{url} is there to hear");
    }
    assert!(app.pieces_file("../secret.wav").is_none());
    let r = app.command(Command::RedrawPieces { seed: None });
    assert!(r.ok && r.message.contains("take 1"), "{}", r.message);
    assert_eq!(app.state().pieces.unwrap().seed, 1);
    let r = app.command(Command::KeepPieces {
        keep: vec![ludwie_api::KeptPiece { id: 2, ..Default::default() }],
        sections: vec![],
        every: None,
    });
    assert!(!r.ok && r.message.contains("no piece 2 (pieces 1 to 1)"), "{}", r.message);
    let r = app.command(Command::KeepPieces {
        keep: vec![ludwie_api::KeptPiece { id: 1, treated: true, ..Default::default() }],
        sections: vec![],
        every: Some("once".into()),
    });
    let said: Vec<&str> = r.message.lines().collect();
    assert!(
        r.ok && said[0].starts_with("sampled 1 phrase of ") && said[0].ends_with(" into the song: vox1"),
        "{said:?}"
    );
    assert!(said[1].starts_with("vox1:") && said[1].contains(" once in each of the "), "{said:?}");
    assert!(app.state().pieces.is_none(), "kept, the offer goes");
    let bp = app.blueprint().unwrap();
    let vox = bp.loops.iter().find(|l| l.name == "vox1").expect("the piece plays in the song");
    assert!(vox.sampled && vox.mix.fx.len() > 1, "with its treatment: {:?}", vox.mix.fx);
    // its hats as a break: what the piece is and why, and kept, a drum loop
    let breaks = |kinds: &[&str]| {
        let kinds = kinds.iter().map(|k| k.to_string()).collect();
        Command::SamplePieces {
            path: path.clone(),
            seed: None,
            count: None,
            bars: None,
            find: None,
            kinds,
            start: None,
            end: None,
        }
    };
    let r = app.command(breaks(&["break"]));
    assert!(r.ok && r.message.contains(": a ") && r.message.contains("-bar drum break, the drums"), "{}", r.message);
    let offered = app.state().pieces.unwrap().pieces;
    assert!(offered.len() == 1 && offered[0].kind == "break" && !offered[0].about.is_empty(), "{offered:?}");
    let keep = vec![ludwie_api::KeptPiece { id: 1, ..Default::default() }];
    let r = app.command(Command::KeepPieces { keep, sections: vec![], every: None });
    assert!(r.ok && r.message.starts_with("sampled a drum break of "), "{}", r.message);
    let bp = app.blueprint().unwrap();
    assert!(bp.loops.iter().any(|l| l.name == "break" && l.role == "drums" && l.sampled), "{:?}", bp.loops);
    let r = app.command(breaks(&["cowbell"]));
    assert!(!r.ok && r.message.starts_with("no kind of piece 'cowbell'"), "{}", r.message);
    // its sung line is longer than the one bar asked: its break is offered all the same, and why there is no phrase
    let kinds = vec!["phrase".to_string(), "break".to_string()];
    let r = app.command(Command::SamplePieces {
        path: path.clone(),
        seed: None,
        count: None,
        bars: Some(1),
        find: None,
        kinds,
        start: None,
        end: None,
    });
    let view = app.state().pieces.unwrap();
    assert!(r.ok && r.message.contains("\nno phrase: ") && !view.no_phrase.is_empty(), "{}", r.message);
    assert!(view.pieces.iter().all(|p| p.kind == "break"), "{:?}", view.pieces);
    std::fs::remove_file(&file).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_the_demo_saved_opens_as_a_song_folder_of_its_own() {
    use ludwie::model::Sound;
    let songs = std::env::temp_dir().join(format!("ludwie-projects-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&songs);
    let app = App::new(Settings {
        library: false,
        ears: false,
        auto_render: false,
        file_roots: None,
        voice: None,
        samples: false,
        gather: false,
        songs: Some(songs.clone()),
        render: Default::default(),
    });
    // a song whose first drum plays a sample the project holds, as the demo saves one
    let genre = ludwie::genres::get("house").unwrap();
    let mut bp = ludwie::compose::generate(&genre, 3, &ludwie::compose::Options::default(), None);
    let path = "samples/break/house/amen/kick.flac";
    bp.drums[0].sound = Sound::Sample { path: path.into(), root: 60, start: 0.0, end: None, label: "kick".into() };
    let x: Vec<f32> = (0..4800).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
    let flac = ludwie::export::encode(
        &ludwie::audio::Stereo::from_mono(&x),
        &"flac:24".parse().unwrap(),
        &ludwie::export::tags("kick"),
    )
    .unwrap();
    let zip = ludwie::song::pack_project(&bp, &[(path.to_string(), flac)]).unwrap();

    let router = http::router(app.clone(), &Options::default());
    let post = |content_type: &str| {
        Request::post("/api/project?name=Faded%20Engine.zip")
            .header(header::HOST, "localhost")
            .header(header::CONTENT_TYPE, content_type)
            .body(Body::from(zip.clone()))
            .unwrap()
    };
    let (s, _, _) = call(&router, post("text/plain")).await;
    assert_eq!(s, StatusCode::UNSUPPORTED_MEDIA_TYPE, "a cross-site form cannot send a project");
    let (s, _, b) = call(&router, post("application/zip")).await;
    let reply: ludwie_api::Reply = serde_json::from_str(&b).unwrap();
    assert!(s == StatusCode::OK && reply.ok && reply.message.contains("unpacked into"), "{s} {b}");
    let dir = songs.join("faded-engine");
    let opened = app.blueprint().unwrap();
    assert_eq!(opened.title, bp.title);
    let kick = dir.join(path).display().to_string();
    assert!(
        matches!(&opened.drums[0].sound, Sound::Sample { path, .. } if *path == kick),
        "{:?}",
        opened.drums[0].sound
    );

    // a project's path opens it as well, in a folder of its own: a project file, or the zip an earlier demo saved
    let file = songs.join("Faded Engine.zip");
    std::fs::write(&file, &zip).unwrap();
    let r = app.command(Command::Load { path: file.display().to_string() });
    assert!(r.ok && r.message.contains("faded-engine-2"), "{}", r.message);
    assert_eq!(ludwie::song::PROJECT_EXTENSION, ludwie_api::PROJECT_EXTENSION, "one name for a project file");
    let named = songs.join(format!("Faded Engine.{}", ludwie_api::PROJECT_EXTENSION));
    std::fs::write(&named, &zip).unwrap();
    let r = app.command(Command::Load { path: named.display().to_string() });
    assert!(r.ok && r.message.contains("faded-engine-3"), "{}", r.message);
    std::fs::write(&file, b"not a zip").unwrap();
    let r = app.command(Command::Load { path: file.display().to_string() });
    assert!(!r.ok && r.message.contains("is not a zip"), "{}", r.message);
    let _ = std::fs::remove_dir_all(&songs);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_of_the_song_plays_a_fader_moved_since_its_render_and_none_is_had_of_a_tracks_new_sound() {
    let app = quiet();
    let router = http::router(app.clone(), &Options::default());
    let get = |path: &str| Request::get(path).header(header::HOST, "localhost").body(Body::empty()).unwrap();
    let (s, _, b) = call(&router, get("/api/window?from=1")).await;
    assert!(s == StatusCode::CONFLICT && b.contains("no song yet"), "{s} {b}");
    let new = Command::NewSong {
        genre: "lofi".into(),
        seed: Some(2),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    assert!(app.command(new).ok);
    assert!(app.window(1.0, 0.5).unwrap_err().contains("no render yet"));
    assert!(app.command(Command::Render { stems: false }).ok);
    let st = app.settled(Duration::from_secs(240)).await;
    let rendered = st.render.as_ref().map(|r| r.version).unwrap();
    // a part and two seconds into the first section it plays in, a second of it: the render's audio there
    let song = st.song.as_ref().unwrap();
    let loudest = song.tracks.iter().find(|t| !t.muted && t.kind == "part").map(|t| t.name.clone()).unwrap();
    let section = song.sections.iter().find(|s| s.layers.contains(&loudest)).unwrap();
    let at = section.start_bar as f64 * 240.0 / song.bpm + 2.0;
    let (version, start, before) = app.window(at, 1.0).unwrap();
    assert_eq!((version, start, before.len()), (rendered, (at * 48_000.0) as usize, 48_000));
    let wav = app.audio_path(rendered, "wav").unwrap();
    let whole = ludwie::audio::load(&wav).unwrap();
    let off = (0..before.len()).map(|i| (before.l[i] - whole.l[start + i]).abs()).fold(0.0f32, f32::max);
    assert!(off < 1e-5, "a window is the render's audio there, to its 24 bits: {off}");
    // a fader moved: the window plays it straight away, before any render
    let down = Command::SetMix {
        track: loudest.clone(),
        level_db: Some(-30.0),
        pan: None,
        reverb: None,
        delay: None,
        duck: None,
        drive_db: None,
        muted: None,
        solo: None,
        bus: None,
    };
    assert!(app.command(down).ok);
    let (moved, _, after) = app.window(at, 1.0).unwrap();
    assert!(moved > rendered);
    let changed = (0..after.len()).map(|i| (after.l[i] - before.l[i]).abs()).fold(0.0f32, f32::max);
    assert!(changed > 1e-3, "{loudest} 30 dB down is heard: {changed}");
    // over HTTP: the song's version, the first sample and the rate, then the samples, left and right in turn
    let res = router.clone().oneshot(get("/api/window?from=2&secs=0.5")).await.unwrap();
    assert_eq!(res.headers()[header::CONTENT_TYPE], "audio/x-ludwie-window");
    let body = axum::body::to_bytes(res.into_body(), 1 << 24).await.unwrap();
    let word = |i: usize| u64::from_le_bytes(body[i * 8..i * 8 + 8].try_into().unwrap());
    assert_eq!((word(0), word(1), word(2), body.len()), (moved, 96_000, 48_000, 24 + 24_000 * 8));
    // a track's own sound changed (swapped for the next, which always changes it: a variation of its notes may come out
    // the same): no window, until the next render plays it
    let swap = app.command(Command::SwapSound { track: Some(loudest.clone()), to: None, only: None });
    assert!(swap.ok && !swap.message.contains("nothing changed"), "{}", swap.message);
    let why = app.window(at, 1.0).unwrap_err();
    assert!(why.contains(&format!("{loudest} changed its sound")), "{why}");
    assert!(app.command(Command::Render { stems: false }).ok);
    app.settled(Duration::from_secs(240)).await;
    assert!(app.window(at, 1.0).is_ok());
}
