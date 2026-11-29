#![forbid(unsafe_code)]
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use claudius::compose::{self, Options};
use claudius::ears::Ears;
use claudius::genres::GenreProfile;
use claudius::judge::EarsReport;
use claudius::model::{Blueprint, Project};
use claudius::render::Rendered;
use claudius::theory::scale::Key;
use claudius::{genres, song};

mod args;
mod connect;
mod doctor;
mod export;
mod publish;
mod report;
mod setup;
mod skills;
#[cfg(feature = "studio")]
mod takeover;
mod telemetry;
mod thumbnail;
mod update;

use args::*;
use report::*;

fn seed_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64 % 1_000_000)
}

/// earshot's models (loaded once per run) and the embeddings of any reference tracks
struct Listening {
    ears: Option<Ears>,
    refs: Option<Vec<Vec<f32>>>,
}

fn listen(a: &EarsArgs) -> Listening {
    if a.no_ears {
        return Listening { ears: None, refs: None };
    }
    let t = std::time::Instant::now();
    match Ears::load(a.tags) {
        Ok(e) => {
            let refs = if a.refs.is_empty() {
                None
            } else {
                match e.embed_refs(&a.refs) {
                    Ok(r) => Some(r),
                    Err(err) => {
                        eprintln!("could not read the reference tracks: {err}");
                        None
                    }
                }
            };
            eprintln!(
                "ears loaded in {:.1} s{}",
                t.elapsed().as_secs_f64(),
                refs.as_ref().map(|r| format!(", {} reference tracks", r.len())).unwrap_or_default()
            );
            Listening { ears: Some(e), refs }
        }
        Err(err) => {
            eprintln!("earshot is unavailable ({err}); judging with meters and theory only");
            Listening { ears: None, refs: None }
        }
    }
}

impl Listening {
    fn report(&self, r: &Rendered, genre: Option<&GenreProfile>, realness: bool) -> Option<EarsReport> {
        let e = self.ears.as_ref()?;
        match e.report(&r.master, genre, self.refs.as_deref(), realness) {
            Ok(rep) => Some(rep),
            Err(err) => {
                eprintln!("the ears failed on this render: {err}");
                None
            }
        }
    }
}

/// a random token for a shared session: 128 bits from the operating system, as hex
fn new_token() -> Result<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| anyhow::anyhow!("the operating system gave no randomness for a token: {e}"))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// --token or CLAUDIUS_TOKEN, where a blank one (a variable left empty) counts as none
fn given_token(token: Option<String>) -> Option<String> {
    token.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// where a studio or an assistant's claudius is, that stepped round an older claudius on its port: one found already
/// running (its address), or the session it serves
enum Beside {
    Found(String),
    Serving(std::sync::Arc<claudius_server::App>, std::net::SocketAddr),
}

/// The first of the twenty ports after `port` (which an older claudius holds) where a claudius no older than this one
/// answers, or that this one can serve a session of its own on (made by `app`, once). A port it cannot take is asked
/// again: a studio and `claudius mcp` started at the same moment take the same one, and the one that loses it finds
/// the other there.
fn beside(port: u16, app: &args::AppArgs) -> Result<Beside> {
    use claudius_server::mcp::{Probe, older_than_this, probe};
    let current = |base: &str| matches!(probe(base, &None), Probe::Claudius(v) if !older_than_this(&v));
    let (mut session, mut last) = (None, None);
    for p in port.saturating_add(1)..=port.saturating_add(20) {
        let base = format!("http://127.0.0.1:{p}");
        if current(&base) {
            return Ok(Beside::Found(base));
        }
        let s = session.get_or_insert_with(|| app.app()).clone();
        let options = claudius_server::Options { web: app.web(), ..Default::default() };
        match claudius_server::spawn(s.clone(), std::net::SocketAddr::from(([127, 0, 0, 1], p)), options) {
            Ok(local) => return Ok(Beside::Serving(s, local)),
            Err(_) if current(&base) => return Ok(Beside::Found(base)),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| anyhow::anyhow!("no port free after {port}")))
}

/// a claudius's version as it says it, or "of an early version" when it does not say
fn said_version(v: &str) -> &str {
    if v.is_empty() { "of an early version" } else { v }
}

/// the arguments, with `studio` when claudius was opened as a Mac app: Finder starts the program inside Claudius.app
/// with no arguments (old macOS adds `-psn_...`), where in a terminal the same command prints the help
fn app_args(mut args: Vec<OsString>, exe: Option<&Path>) -> Vec<OsString> {
    let from_finder = args.iter().skip(1).all(|a| a.to_string_lossy().starts_with("-psn_"));
    let in_app = exe.is_some_and(|e| {
        e.parent().is_some_and(|d| d.ends_with("Contents/MacOS"))
            && e.ancestors().any(|a| a.extension().is_some_and(|x| x == "app"))
    });
    if cfg!(target_os = "macos") && from_finder && in_app {
        args.truncate(1);
        args.push("studio".into());
    }
    args
}

/// gather what `g` samples, as `ask` asks, saying what it downloads; a library that does not answer only costs the
/// samples
fn gather(
    g: &GenreProfile,
    ask: &claudius::sampling::Ask,
    ears: Option<&Ears>,
    policy: &claudius_packs::online::Policy,
) -> Vec<claudius::library::prepared::Prepared> {
    let ix = claudius::library::prepared::Index::open();
    match claudius::sampling::gather(g, ask, ears, policy, &ix, &|| false, &mut |s| eprintln!("gathering {s}")) {
        Ok(got) => {
            for n in &got.notes {
                eprintln!("  {n}");
            }
            got.added
        }
        Err(e) => {
            eprintln!("gathering samples for {}: {e:#}", g.name);
            Vec::new()
        }
    }
}

fn samples(cmd: SamplesCmd) -> Result<()> {
    use claudius_packs::online::{self, Query, Source};
    match cmd {
        SamplesCmd::Search { query, sources, limit, licences, json } => {
            let sources = sources
                .iter()
                .map(|s| {
                    Source::parse(s)
                        .ok_or_else(|| anyhow::anyhow!("no library '{s}' (try: openverse, commons, ccmixter)"))
                })
                .collect::<Result<Vec<_>>>()?;
            let got = online::search(&Query { text: query.clone(), sources, policy: licences.policy(), limit })?;
            for (s, e) in &got.failed {
                eprintln!("{} did not answer: {e}", s.name());
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&got.found)?);
            } else if got.found.is_empty() {
                println!("nothing for \"{query}\" under a licence that lets you publish music made with it");
            } else {
                for f in &got.found {
                    let secs = f.seconds.map(|s| format!(", {s:.0} s")).unwrap_or_default();
                    println!("{}  \"{}\" by {}, {}{secs}", f.id, f.title, f.creator, f.licence_name);
                }
                println!("`claudius samples get <id>` downloads one");
            }
        }
        SamplesCmd::Get { id, licences } => {
            let Some(f) = online::recall(&id) else {
                anyhow::bail!("no sound '{id}' among your searches: `claudius samples search` finds it first")
            };
            let path = online::fetch(&f, &licences.policy())?;
            println!("{}", path.display());
            println!("credit: {}", f.credit());
        }
        SamplesCmd::Gather { genre, search, licences, ears } => {
            let g = genres::get(&genre)?;
            if g.sampling.is_none() {
                anyhow::bail!("{} says nothing of what it samples: it gathers none", g.name);
            }
            let listening = listen(&ears);
            let ask = claudius::sampling::Ask {
                search: search.as_deref().and_then(claudius::sampling::words),
                ..claudius::sampling::Ask::all()
            };
            for p in gather(&g, &ask, listening.ears.as_ref(), &licences.policy()) {
                println!("{} {}: {}", g.name, p.role.name(), p.path);
            }
        }
        SamplesCmd::List => {
            let all = online::fetched();
            if all.is_empty() {
                println!("no samples downloaded yet: `claudius samples search`, then `claudius samples get`");
            }
            for (p, f) in all {
                println!("{}  {} ({})", p.display(), f.credit(), f.id);
            }
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args = app_args(std::env::args_os().collect(), std::env::current_exe().ok().as_deref());
    let matches = <Cli as clap::CommandFactory>::command().get_matches_from(args);
    let cli = <Cli as clap::FromArgMatches>::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    let command = matches.subcommand_name().unwrap_or_default().to_string();
    if !telemetry::UNCOUNTED.contains(&command.as_str()) {
        telemetry::watch_panics(command.clone());
        telemetry::record("started", &command, "");
        let measured = command.clone();
        claudius::metrics::set_sink(move |m, speed| telemetry::record_perf(&measured, m.name(), speed));
        let from = command.clone();
        let _ = claudius_server::REPORT.set(Box::new(move |event, detail| telemetry::record(event, &from, detail)));
    }
    let done = run(cli);
    telemetry::flush();
    done
}

fn run(cli: Cli) -> Result<()> {
    match cli.cmd {
        Cmd::Make {
            genre,
            seed,
            bpm,
            key,
            short,
            stems,
            samples,
            sound,
            sample,
            loops,
            sampled,
            unsampled,
            sample_search,
            complexity,
            ears,
            out,
        } => {
            let g = genres::get(&genre)?;
            let seed = seed.unwrap_or_else(seed_now);
            let key = key.map(|k| Key::parse(&k).with_context(|| format!("cannot read key '{k}'"))).transpose()?;
            let opts = Options {
                bpm,
                key,
                short,
                samples,
                loops: sound.library_on(),
                family: loops && sound.library_on(),
                sampled: if unsampled { Some(false) } else { sampled.then_some(true) },
                sample_search: sample_search.as_deref().and_then(claudius::sampling::words),
                complexity,
                ..Default::default()
            };
            let listening = listen(&ears);
            let t = std::time::Instant::now();
            let on = claudius::sampling::sampled(&g, opts.sampled, opts.sample_search.as_deref());
            if on && sound.gathers() {
                // a few new recordings a song, as the studio gathers them
                let ask = claudius::sampling::Ask { seed: Some(seed), search: opts.sample_search.clone(), most: 2 };
                gather(&g, &ask, listening.ears.as_ref(), &claudius_packs::online::Policy::default());
            }
            let lib = sound.library_for(on)?;
            let lib_ref = lib.as_ref().map(|l| l as &dyn compose::Library);
            let mut bp = compose::generate(&g, seed, &opts, lib_ref);
            let mut rng = claudius::rng::Rng::new(seed ^ 0x5a);
            for s in &sample {
                let known = claudius::library::user_entries()
                    .into_iter()
                    .find(|e| std::path::Path::new(&e.path) == s.as_path());
                let (sbpm, beats, skey) = match known {
                    Some(e) if e.tempo > 0.0 => (e.tempo, e.beats, e.key.map(|k| (k, e.minor))),
                    _ => {
                        let x = claudius::audio::load(s)?;
                        let a = claudius::analysis::song::analyze(&x, None);
                        let beats = ((x.secs() / (60.0 / a.bpm) / 4.0).floor().clamp(1.0, 4.0)) * 4.0;
                        (a.bpm, beats, Some((a.key.tonic, a.key.mode.is_minor())))
                    }
                };
                compose::add_sample(&mut bp, &s.to_string_lossy(), sbpm, beats, skey, &mut rng);
            }
            let dir = out.join(format!("{}-{}-{seed}", g.name, song::slug(&bp.title)));
            let f = |_: &Project, r: &Rendered| listening.report(r, Some(&g), true);
            let (_, r, w, v) = song::render_and_write(&bp, &dir, stems, Some(&f))?;
            print_summary(&bp, &r, &w, &v, t.elapsed().as_secs_f64());
        }
        Cmd::Evolve {
            genre,
            from,
            seed,
            start,
            generations,
            population,
            children,
            preview_bars,
            keep,
            samples,
            sound,
            loops,
            ears,
            out,
        } => {
            let g = genres::get(&genre)?;
            let seed = seed.unwrap_or_else(seed_now);
            let listening = listen(&ears);
            let lib = sound.library_for(claudius::sampling::sampled(&g, None, None))?;
            let lib_ref = lib.as_ref().map(|l| l as &dyn compose::Library);
            let opts = Options {
                samples,
                loops: sound.library_on(),
                family: loops && sound.library_on(),
                ..Default::default()
            };
            let initial: Vec<Blueprint> = match &from {
                Some(p) => vec![serde_json::from_str(&std::fs::read_to_string(p)?)?],
                None => (0..start.max(1)).map(|i| compose::generate(&g, seed + i as u64, &opts, lib_ref)).collect(),
            };
            let settings = claudius::evolve::Settings {
                generations,
                population,
                children,
                preview_bars,
                seed,
                crossover: 0.2,
                cancel: None,
            };
            let dir = out.join(format!("evolve-{}-{seed}", g.name));
            std::fs::create_dir_all(&dir)?;
            println!(
                "evolving {} ({} start, {generations} generations x {children} children, {preview_bars}-bar previews{})",
                g.name,
                initial.len(),
                if listening.ears.is_some() { ", with ears" } else { ", without ears" }
            );
            let t = std::time::Instant::now();
            let log = |s: &str| println!("{s}");
            let audition = |_: &Project, r: &Rendered| listening.report(r, Some(&g), false);
            let ears_ref: Option<claudius::evolve::Ears> =
                listening.ears.as_ref().map(|_| &audition as claudius::evolve::Ears);
            let all = claudius::evolve::run(&g, initial, lib_ref, ears_ref, &settings, &log)?;
            std::fs::write(dir.join("evolution.json"), serde_json::to_string_pretty(&all)?)?;
            println!(
                "searched {} candidates in {:.0} s; rendering the best {keep} in full",
                all.len(),
                t.elapsed().as_secs_f64()
            );
            let full = |_: &Project, r: &Rendered| listening.report(r, Some(&g), true);
            for (rank, c) in all.iter().take(keep).enumerate() {
                let d = dir.join(format!("{}-{}-{}", rank + 1, c.id, song::slug(&c.blueprint.title)));
                let (_, r, w, v) = song::render_and_write(&c.blueprint, &d, false, Some(&full))?;
                println!(
                    "#{} {} ({}): preview {:.1}, full song {:.1}",
                    rank + 1,
                    c.id,
                    c.blueprint.title,
                    c.score,
                    v.total
                );
                for l in c.blueprint.lineage.iter().skip(1) {
                    println!("    {l}");
                }
                print_summary(&c.blueprint, &r, &w, &v, 0.0);
            }
        }
        Cmd::Mutate { blueprint, n, seed, ears, out } => {
            let bp = song::read_blueprint(&blueprint)?;
            let g = genres::get(&bp.genre)?;
            let listening = listen(&ears);
            let lib = open_library()?;
            let lib_ref = lib.as_ref().map(|l| l as &dyn compose::Library);
            let mut rng = claudius::rng::Rng::new(seed.unwrap_or_else(seed_now));
            let dir = out.unwrap_or_else(|| {
                blueprint.parent().map(|p| p.join("mutations")).unwrap_or_else(|| PathBuf::from("out/mutations"))
            });
            let f = |_: &Project, r: &Rendered| listening.report(r, Some(&g), false);
            for i in 0..n {
                let (child, what) = claudius::evolve::mutate(&bp, &g, lib_ref, &[], &mut rng);
                let d = dir.join(format!("{}", i + 1));
                let (_, _, w, v) = song::render_and_write(&child, &d, false, Some(&f))?;
                println!("{}: {what} -> {:.1} ({})", i + 1, v.total, w.dir.display());
            }
        }
        Cmd::ChangeGenre { blueprint, genre, seed, ears, out } => {
            let bp = song::read_blueprint(&blueprint)?;
            let g = genres::get(&genre)?;
            let (new, said) = claudius::regenre::change(&bp, &g, seed.unwrap_or_else(seed_now), None);
            let dir = out.unwrap_or_else(|| {
                let song = blueprint.parent().unwrap_or(Path::new("."));
                let name = song.file_name().map_or_else(|| "song".into(), |n| n.to_string_lossy().into_owned());
                song.with_file_name(format!("{name}-{}", g.name.replace('+', "-")))
            });
            let listening = listen(&ears);
            let f = |_: &Project, r: &Rendered| listening.report(r, Some(&g), false);
            let (_, _, w, v) = song::render_and_write(&new, &dir, false, Some(&f))?;
            println!("{said}\n-> {:.1} ({})", v.total, w.dir.display());
        }
        Cmd::Analyze { file, genre, json } => {
            let range = genre.map(|g| genres::get(&g)).transpose()?.map(|g| g.bpm);
            let x = claudius::audio::load(&file)?;
            // its voice and its drums apart, with the ears, for its sections
            let stems = claudius::stems::of(&x, &mut |_| {});
            let a = claudius::analysis::song::analyze_with(&x, stems.as_deref(), range);
            if json {
                println!("{}", serde_json::to_string_pretty(&a)?);
            } else {
                print_analysis(&a);
            }
        }
        Cmd::Voice { file, key, notes, json } => {
            use claudius::voice::intent::Scale;
            let scale = match key {
                Some(k) => Scale::key(&Key::parse(&k).with_context(|| format!("cannot read the key '{k}'"))?),
                None => Scale::free(),
            };
            let a = claudius::voice::assess(&claudius::audio::load(&file)?, &scale);
            if json {
                println!("{}", serde_json::to_string_pretty(&a)?);
            } else {
                println!("{}", a.describe());
                if notes {
                    for n in &a.notes {
                        let name = claudius::theory::scale::note_name(n.note);
                        println!(
                            "{:>8.2} s  {name:<4} {:+4.0} cents  {:.2} s  {:.0}% sure",
                            n.at,
                            n.cents(),
                            n.secs,
                            n.sure * 100.0
                        );
                    }
                }
            }
        }
        Cmd::Tune { file, out, key, notes, strength, speed, humanize, vibrato } => {
            use claudius::voice::tune::{self, TuneScale, Tuning};
            let harmony = match (key, notes) {
                (_, Some(n)) => n.parse::<TuneScale>().map_err(anyhow::Error::msg)?.alone(),
                (Some(k), None) => {
                    TuneScale::Key.harmony(&Key::parse(&k).with_context(|| format!("cannot read the key '{k}'"))?, &[])
                }
                (None, None) => TuneScale::Chromatic.alone(),
            };
            let mut x = claudius::audio::load(&file)?;
            let t = Tuning {
                strength: strength.clamp(0.0, 1.0).into(),
                speed_ms: speed.max(0.0),
                humanize: humanize.max(0.0),
                vibrato: vibrato.clamp(0.0, 1.0),
                voice: None,
            };
            let tuned = tune::tune(&mut x, &harmony, &t, 120.0);
            let stem = file.file_stem().map_or("voice".into(), |s| s.to_string_lossy().into_owned());
            let out = out.unwrap_or_else(|| file.with_file_name(format!("{stem}-tuned.wav")));
            claudius::audio::save_wav(&out, &x, false)?;
            let moved: Vec<f32> = tuned.iter().map(|t| ((t.now - t.sung) * 100.0).abs()).collect();
            let mean = moved.iter().sum::<f32>() / moved.len().max(1) as f32;
            let most = moved.iter().copied().fold(0f32, f32::max);
            println!(
                "{} notes tuned, moved {mean:.0} cents on average and {most:.0} at most; wrote {}",
                tuned.len(),
                out.display()
            );
        }
        Cmd::Remake { file, genre, seed, bpm, skeleton, flip, rebuild, ears, out } => {
            let g = genres::get(&genre)?;
            let seed = seed.unwrap_or_else(seed_now);
            let listening = listen(&ears);
            let x = claudius::audio::load(&file)?;
            // its vocals, drums, bass and the rest apart, with the ears
            let stems = claudius::stems::of(&x, &mut |_| {});
            if stems.is_some() {
                eprintln!("separated its vocals, drums, bass and the rest");
            }
            let a = claudius::analysis::song::analyze_with(&x, stems.as_deref(), None);
            print_analysis(&a);
            let lib = open_library()?;
            let lib_ref = lib.as_ref().map(|l| l as &dyn compose::Library);
            let opts = Options { bpm, ..Options::default() };
            let name = file.file_name().map_or_else(|| file.to_string_lossy(), |n| n.to_string_lossy()).into_owned();
            let remixed = (!skeleton).then(|| {
                let src = claudius::remix::Source { x: &x, name: &name, a: &a, stems: stems.as_deref() };
                // the recording, or its pieces, go with the songs written under --out
                let takes = out.join("takes");
                match (flip, rebuild) {
                    (_, true) => claudius::rebuild::rebuild(&src, &g, seed, &opts, lib_ref, &takes),
                    (true, _) => {
                        claudius::remix::remix(&src, &g, seed, &opts, lib_ref, &takes, listening.ears.as_ref())
                    }
                    _ => claudius::remix::rework(&src, &g, seed, &opts, lib_ref, &takes),
                }
            });
            let skeletal =
                || claudius::analysis::song::to_blueprint(&a, &g, seed, &opts, lib_ref, &file.to_string_lossy());
            // a skeleton, asked for or fallen back to, plays at the tempo it took, which it says when it moved
            let (bp, on_skeleton) = match remixed {
                Some(Ok(bp)) => (bp, false),
                Some(Err(e)) => {
                    eprintln!("a song on its skeleton, not a remix of it: {e}");
                    (skeletal(), true)
                }
                None => (skeletal(), true),
            };
            if on_skeleton && bpm.is_none() && bp.bpm != a.bpm.round() {
                eprintln!(
                    "remaking at {:.0} BPM: the recording's {:.0} is outside {}'s {:.0}-{:.0} (--bpm sets another)",
                    bp.bpm, a.bpm, g.name, g.bpm.0, g.bpm.1
                );
            }
            let dir = out.join(format!("remake-{}-{}-{seed}", g.name, song::slug(&bp.title)));
            let t = std::time::Instant::now();
            let f = |_: &Project, r: &Rendered| listening.report(r, Some(&g), true);
            let (_, r, w, v) = song::render_and_write(&bp, &dir, false, Some(&f))?;
            print_summary(&bp, &r, &w, &v, t.elapsed().as_secs_f64());
        }
        Cmd::Chop { file, bars, genre, find, top, out } => {
            let range = genre.map(|g| genres::get(&g)).transpose()?.map(|g| g.bpm);
            let c = claudius::library::chop::chop(&file, bars, &out, range)?;
            print_analysis(&c.analysis);
            println!("chopped {} loops and {} one-shots (added to the user library):", c.loops.len(), c.oneshots.len());
            for l in &c.loops {
                println!(
                    "  {} ({:.0} BPM, {} beats{})",
                    l.path,
                    l.tempo,
                    l.beats,
                    l.key.map(|k| format!(", key {}", claudius::theory::scale::pc_name(k, false))).unwrap_or_default()
                );
            }
            for (lane, p) in &c.oneshots {
                println!("  {lane}: {}", p.display());
            }
            #[cfg(feature = "ears")]
            if !find.is_empty() {
                let listening = listen(&EarsArgs::default());
                let Some(e) = &listening.ears else { anyhow::bail!("--find needs earshot's models") };
                for q in &find {
                    let found = claudius::library::chop::find(e, &file, q, top, &out)?;
                    println!("'{q}':");
                    for (p, t) in &found {
                        println!("  {} ({:.2}-{:.2} s, z {:+.1} {})", p.display(), t.start, t.end, t.z, t.verdict);
                    }
                }
            }
            #[cfg(not(feature = "ears"))]
            if !find.is_empty() {
                let _ = top;
                anyhow::bail!("--find listens for what you describe, and this build of claudius has no ears");
            }
        }
        Cmd::Render { blueprint, stems, ears, out } => {
            let bp = song::read_blueprint(&blueprint)?;
            let g = genres::get(&bp.genre).ok();
            let listening = listen(&ears);
            let dir = out.unwrap_or_else(|| blueprint.parent().map(|p| p.to_path_buf()).unwrap_or_default());
            let t = std::time::Instant::now();
            let f = |_: &Project, r: &Rendered| listening.report(r, g.as_ref(), true);
            let (_, r, w, v) = song::render_and_write(&bp, &dir, stems, Some(&f))?;
            print_summary(&bp, &r, &w, &v, t.elapsed().as_secs_f64());
        }
        Cmd::Export { song, formats, out, title, artist, album, list } => {
            export::run(export::Request { song, formats, out, title, artist, album, list })?;
        }
        Cmd::Publish { song, artwork, details, check, out, json } => {
            publish::run(publish::Request { song, artwork, details: *details, check, out, json })?;
        }
        Cmd::Thumbnail { project, out, size } => thumbnail::run(&project, &out, size)?,
        Cmd::Judge { file, genre, ears, json } => {
            let listening = listen(&ears);
            let project_genre = file
                .parent()
                .map(|d| d.join("project.json"))
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|s| serde_json::from_str::<Project>(&s).ok())
                .map(|p| p.genre);
            let g = genre.or(project_genre).filter(|s| !s.is_empty()).map(|s| genres::get(&s)).transpose()?;
            let f = |_: &Project, r: &Rendered| listening.report(r, g.as_ref(), true);
            let v = song::judge_file(&file, Some(&f))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                println!("{}: {}", file.display(), v.summary);
                if let Some(e) = &v.ears {
                    print_ears(e);
                }
                for (k, m) in &v.measures {
                    println!("  {k}: {}", (m * 100.0).round() / 100.0);
                }
                for i in &v.issues {
                    println!("  - [{:.2}] {} ({})", i.severity, i.what, i.target);
                }
            }
        }
        Cmd::Examples { name } => match name {
            Some(asked) => {
                let e = claudius_api::examples::get(&asked)
                    .ok_or_else(|| anyhow::anyhow!("no example '{asked}' (claudius examples lists them)"))?;
                print!("{}", e.script);
            }
            None => {
                for era in claudius_api::examples::ERAS {
                    println!("{era}");
                    for e in claudius_api::examples::ALL.iter().filter(|e| e.era == era) {
                        println!("  {:24} \"{}\", {} ({})", e.name, e.title, e.style, e.like_words());
                    }
                }
                println!(
                    "\n`claudius examples NAME > song.rhai` writes one's script; `claudius script song.rhai` renders it"
                );
            }
        },
        Cmd::Genres { query } => {
            let all: Vec<claudius_api::GenreInfo> = genres::all()?
                .into_iter()
                .map(|g| claudius_api::GenreInfo {
                    name: g.name,
                    family: g.family,
                    aliases: g.aliases,
                    description: g.description,
                    bpm: g.bpm,
                    ..Default::default()
                })
                .collect();
            let line = |g: &claudius_api::GenreInfo| {
                format!("{:16} {:>3.0}-{:<3.0} BPM  {}", g.name, g.bpm.0, g.bpm.1, g.description)
            };
            let query = query.join(" ");
            if query.trim().is_empty() {
                let mut families: Vec<&str> = all.iter().map(|g| g.family.as_str()).collect();
                families.sort_by_key(|f| (f.is_empty(), *f));
                families.dedup();
                for family in families {
                    println!("{}", if family.is_empty() { "your own" } else { family });
                    for g in all.iter().filter(|g| g.family == family) {
                        println!("  {}", line(g));
                    }
                }
            } else {
                let found = claudius_api::search_genres(&all, &query);
                anyhow::ensure!(!found.is_empty(), "no genre answers '{query}' (claudius genres lists them all)");
                for g in found {
                    println!("{}", line(g));
                }
            }
        }
        Cmd::Sounds { out } => {
            let t = std::time::Instant::now();
            let files = claudius::audition::render_all(&out)?;
            println!("rendered {} sounds into {} in {:.1} s", files.len(), out.display(), t.elapsed().as_secs_f64());
        }
        Cmd::Script { file, on, print, ears, out } => {
            let code = if file.as_os_str() == "-" {
                let mut s = String::new();
                std::io::Read::read_to_string(&mut std::io::stdin(), &mut s)?;
                s
            } else {
                std::fs::read_to_string(&file).with_context(|| format!("cannot read {}", file.display()))?
            };
            let base: Option<Blueprint> = match &on {
                Some(p) => Some(song::read_blueprint(&if p.is_dir() { p.join("blueprint.json") } else { p.clone() })?),
                None => None,
            };
            let lib = open_library()?.map(std::sync::Arc::new);
            let result = claudius::script::run(&code, base, lib).map_err(|e| anyhow::anyhow!("{e}"))?;
            for line in &result.log {
                eprintln!("{line}");
            }
            let Some(bp) = result.bp else {
                anyhow::bail!("the script made no song (start it with song(\"house\") or blank(\"house\"))")
            };
            if print {
                print!("{}", claudius::script::to_script(&bp));
            } else {
                let g = genres::get(&bp.genre)?;
                let listening = listen(&ears);
                let t = std::time::Instant::now();
                let dir = out.join(format!("{}-{}-{}", bp.genre, song::slug(&bp.title), bp.seed));
                let f = |_: &Project, r: &Rendered| listening.report(r, Some(&g), true);
                let (_, r, w, v) = song::render_and_write(&bp, &dir, false, Some(&f))?;
                print_summary(&bp, &r, &w, &v, t.elapsed().as_secs_f64());
            }
        }
        // its whole voice through the song, the song's sections following the recording's
        Cmd::Sample { file, on, how, ears, out, .. } if how == "vocals" => {
            let mut bp = song::read_blueprint(&if on.is_dir() { on.join("blueprint.json") } else { on.clone() })?;
            let x = claudius::audio::load(&file)?;
            let listening = listen(&ears);
            let g = genres::get(&bp.genre)?;
            let dir = out.join(format!("{}-{}-{}", bp.genre, song::slug(&bp.title), bp.seed));
            let name =
                file.file_name().map_or_else(|| file.display().to_string(), |n| n.to_string_lossy().into_owned());
            let stems = claudius::stems::of(&x, &mut |_| {});
            let a = claudius::analysis::song::analyze_with(&x, stems.as_deref(), None);
            let src = claudius::remix::Source { x: &x, name: &name, a: &a, stems: stems.as_deref() };
            let said = claudius::remix::vocals_into(&mut bp, &src, &g, &claudius::take::dir(Some(&dir)))
                .map_err(anyhow::Error::msg)?;
            eprintln!("{said}");
            let t = std::time::Instant::now();
            let f = |_: &Project, r: &Rendered| listening.report(r, Some(&g), true);
            let (_, r, w, v) = song::render_and_write(&bp, &dir, false, Some(&f))?;
            print_summary(&bp, &r, &w, &v, t.elapsed().as_secs_f64());
        }
        Cmd::Sample { file, on, how, count, bars, find, sections, every, kinds, ears, out } => {
            let how = claudius::sampler::How::parse(&how).map_err(anyhow::Error::msg)?;
            let kinds = kinds
                .iter()
                .filter(|k| !k.trim().is_empty())
                .map(|k| claudius::kinds::Kind::parse(k))
                .collect::<Result<Vec<_>, _>>()
                .map_err(anyhow::Error::msg)?;
            let every =
                every.as_deref().map(claudius::sampler::Every::parse).transpose().map_err(anyhow::Error::msg)?;
            let mut bp = song::read_blueprint(&if on.is_dir() { on.join("blueprint.json") } else { on.clone() })?;
            let x = claudius::audio::load(&file)?;
            let listening = listen(&ears);
            let dir = out.join(format!("{}-{}-{}", bp.genre, song::slug(&bp.title), bp.seed));
            let name =
                file.file_name().map_or_else(|| file.display().to_string(), |n| n.to_string_lossy().into_owned());
            let opt =
                claudius::sampler::Options { count, bars, find, sections, how, every, kinds, ..Default::default() };
            let takes = claudius::take::dir(Some(&dir));
            let done = claudius::sampler::sample(&mut bp, &x, &name, listening.ears.as_ref(), &opt, &takes)
                .map_err(anyhow::Error::msg)?;
            for line in &done.lines {
                eprintln!("{line}");
            }
            let g = genres::get(&bp.genre)?;
            let t = std::time::Instant::now();
            let f = |_: &Project, r: &Rendered| listening.report(r, Some(&g), true);
            let (_, r, w, v) = song::render_and_write(&bp, &dir, false, Some(&f))?;
            print_summary(&bp, &r, &w, &v, t.elapsed().as_secs_f64());
        }
        Cmd::Reference => print!("{}", claudius::script::REFERENCE),
        Cmd::Setup { yes, no_packs, no_models, tags } => setup::run(yes, !no_packs, !no_models, tags)?,
        Cmd::Doctor { port } => doctor::run(port, web_dir(std::env::var_os("CLAUDIUS_WEB").map(PathBuf::from))),
        Cmd::Connect { client, http, remove, no_skills, port } => connect::run(client, http, remove, port, !no_skills)?,
        Cmd::Update { check, yes, auto } => update::command(check, yes, auto.map(|a| a == OnOff::On))?,
        Cmd::Samples { cmd } => samples(cmd)?,
        Cmd::Telemetry { answer } => {
            if let Some(a) = answer {
                telemetry::set(a == OnOff::On)?;
            }
            println!("{}", telemetry::describe());
        }
        Cmd::Skills { out } => {
            skills::install(&out)?;
            skills::zips(&out)?;
            println!(
                "wrote the claudius skills ({}) to {}: a folder each, for assistants that read SKILL.md folders, and a \
                 zip each, to upload in Claude's settings under Capabilities",
                skills::names().join(", "),
                out.display()
            );
        }
        Cmd::Studio { app, file } => {
            use claudius_server::mcp::{Probe, older_than_this};
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], app.port));
            let mut own = None;
            // an older claudius on the port, which the studio steps round and says so: its port and its version
            let mut older = None;
            let url = match claudius_server::mcp::probe(&format!("http://{addr}"), &None) {
                Probe::Claudius(v) if older_than_this(&v) => {
                    eprintln!(
                        "the claudius on port {} is {}, older than this one (an assistant set up before this version \
                         may have started it): the studio runs beside it",
                        app.port,
                        said_version(&v)
                    );
                    older = Some((app.port, v));
                    match beside(app.port, &app)? {
                        Beside::Found(base) => {
                            eprintln!("a claudius is already running at {base}: opening the studio on it");
                            base
                        }
                        Beside::Serving(session, local) => {
                            own = Some(session);
                            eprintln!("claudius engine at http://{local} (web UI, API, MCP at /mcp)");
                            format!("http://{local}")
                        }
                    }
                }
                Probe::Claudius(_) => {
                    eprintln!("a claudius is already running on port {}: opening the studio on it", app.port);
                    format!("http://{addr}")
                }
                Probe::NeedsToken => anyhow::bail!(
                    "the claudius on port {} asks for a token, which the studio window cannot send: open \
                     http://{addr}/?token=<token> in a browser, or start another studio with --port",
                    app.port
                ),
                Probe::Nothing => {
                    let session = app.app();
                    own = Some(session.clone());
                    let local = claudius_server::spawn(
                        session,
                        addr,
                        claudius_server::Options { web: app.web(), ..Default::default() },
                    )?;
                    eprintln!("claudius engine at http://{local} (web UI, API, MCP at /mcp)");
                    format!("http://{local}")
                }
            };
            #[cfg(feature = "studio")]
            {
                update::start();
                // the songs the system asks the app to open: on a Mac by an event, as the app opens and while it runs;
                // elsewhere as the program's argument
                #[cfg(target_os = "macos")]
                claudius_macos::on_open_files(|files| files.iter().for_each(|f| claudius_ui::open_file(f)));
                if let Some(file) = &file {
                    claudius_ui::open_file(file);
                }
                let served = claudius_server::Options { web: app.web(), ..Default::default() };
                let native = std::sync::Arc::new(connect::FromTheStudio {
                    older: std::sync::Mutex::new(older),
                    own: own.clone().map(|session| (session, served)),
                    saved: std::sync::Mutex::new(None),
                });
                let shown = claudius_ui::run_native(Some(url), Some(native));
                if let Some(session) = &own {
                    session.wait_for_ears(std::time::Duration::from_secs(60));
                }
                shown.map_err(|e| anyhow::anyhow!("the studio window failed: {e}"))?;
            }
            #[cfg(not(feature = "studio"))]
            {
                eprintln!(
                    "this claudius was built without the studio window; open {url} in a browser (ctrl-c to stop)"
                );
                if let Some(file) = &file {
                    eprintln!("and {} there with Open", file.display());
                }
                let (_session, _older) = (own, older);
                loop {
                    std::thread::park();
                }
            }
        }
        Cmd::Serve { app, host, public, token, files } => {
            let ip: std::net::IpAddr = host.parse().with_context(|| format!("not an IP address: {host}"))?;
            // a claudius others can reach always asks for a token (one is made when none is given): the Host check
            // stops web pages, not a program on the network that sends `Host: localhost`. It also keeps to the
            // shared folders, so that a token on the network is not a key to every file.
            let shared = public || !ip.is_loopback();
            let token = given_token(token);
            let made = (shared && token.is_none()).then(new_token).transpose()?;
            let token = token.or_else(|| made.clone());
            let web = app.web();
            let roots = (shared || !files.is_empty())
                .then(|| claudius::config::shared_roots().into_iter().chain(files).collect());
            let session = app.app_with(roots);
            let addr = std::net::SocketAddr::new(ip, app.port);
            let what = format!(
                "{}API at /api, MCP at /mcp{}",
                if web.is_some() {
                    "web UI at /, "
                } else {
                    "(web UI not built: trunk build --release in crates/claudius-ui), "
                },
                if token.is_some() { " (token required)" } else { "" }
            );
            let listening = move |mut addr: std::net::SocketAddr| {
                // listening on every address: this computer reaches it on loopback (browsers refuse 0.0.0.0)
                if addr.ip().is_unspecified() {
                    addr.set_ip(std::net::Ipv4Addr::LOCALHOST.into());
                }
                eprintln!("claudius at http://{addr}: {what}");
                if let Some(t) = &made {
                    eprintln!(
                        "shared with a new token: open http://{addr}/?token={t} (through your tunnel, its address \
                         with ?token={t}), or send Authorization: Bearer {t}. --token sets your own."
                    );
                }
            };
            tokio::runtime::Runtime::new()?.block_on(claudius_server::serve(
                session,
                addr,
                claudius_server::Options { web, public, token },
                listening,
            ))?;
        }
        Cmd::Mcp { app, url, token } => {
            let token = given_token(token);
            // stdout carries the protocol from here on: everything else goes to stderr
            let rt = tokio::runtime::Runtime::new()?;
            let base = url.clone().unwrap_or_else(|| format!("http://127.0.0.1:{}", app.port));
            use claudius_server::mcp::{Backend, Probe, older_than_this};
            let found = claudius_server::mcp::probe(&base, &token);
            // a session of its own, served at `served` or, when it could not be, without its web studio
            let own_session = |session: std::sync::Arc<claudius_server::App>, served: Result<std::net::SocketAddr>| {
                let base = match served {
                    Ok(local) => {
                        eprintln!("claudius mcp: a session of its own; open http://{local} to hear and see it");
                        format!("http://{local}")
                    }
                    Err(e) => {
                        eprintln!("claudius mcp: a session of its own (no web UI: {e})");
                        String::new()
                    }
                };
                Backend::Local { app: session, base }
            };
            let backend = match found {
                // this one's tools drive an older claudius wrong: the studio, beside it, may be past the port
                Probe::Claudius(v) if url.is_none() && older_than_this(&v) => {
                    eprintln!(
                        "claudius mcp: the claudius at {base} is {}, older than this one (an assistant set up before \
                         this version may have started it): running beside it",
                        said_version(&v)
                    );
                    match beside(app.port, &app) {
                        Ok(Beside::Found(base)) => {
                            eprintln!("claudius mcp: driving the claudius app at {base}");
                            Backend::Remote { base, token }
                        }
                        Ok(Beside::Serving(session, local)) => own_session(session, Ok(local)),
                        Err(e) => own_session(app.app(), Err(e)),
                    }
                }
                Probe::Claudius(v) => {
                    if older_than_this(&v) {
                        eprintln!("claudius mcp: the claudius at {base} is {}, older than this one", said_version(&v));
                    }
                    eprintln!("claudius mcp: driving the claudius app at {base}");
                    Backend::Remote { base, token }
                }
                Probe::NeedsToken => anyhow::bail!(
                    "the claudius at {base} asks for a token: pass --token or set CLAUDIUS_TOKEN (a wrong one is refused \
                     too)"
                ),
                Probe::Nothing if url.is_some() => anyhow::bail!("no claudius answers at {base}"),
                Probe::Nothing => {
                    let session = app.app();
                    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], app.port));
                    let options = claudius_server::Options { web: app.web(), ..Default::default() };
                    own_session(session.clone(), claudius_server::spawn(session, addr, options))
                }
            };
            let own = match &backend {
                claudius_server::mcp::Backend::Local { app, .. } => Some(app.clone()),
                _ => None,
            };
            let served = rt.block_on(claudius_server::mcp::serve_stdio(backend));
            // an assistant that only probes disconnects within a second, while the models are still loading
            if let Some(session) = own {
                session.wait_for_ears(std::time::Duration::from_secs(60));
            }
            served?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_studio_opens_the_song_it_is_given_as_a_double_clicked_project_gives_it() {
        use clap::Parser as _;
        let file = |args: &[&str]| match crate::args::Cli::parse_from(args).cmd {
            crate::args::Cmd::Studio { file, .. } => file,
            _ => panic!("{args:?} is not the studio"),
        };
        // as Windows and Linux start it for a project double-clicked
        let opened = file(&["claudius", "studio", "C:\\Users\\someone\\Music\\Glass Garden.claudius"]);
        assert_eq!(opened, Some("C:\\Users\\someone\\Music\\Glass Garden.claudius".into()));
        assert_eq!(file(&["claudius", "studio", "--port", "7979", "song.rhai"]), Some("song.rhai".into()));
        assert_eq!(file(&["claudius", "studio"]), None);
    }

    #[test]
    fn a_studio_and_an_assistants_claudius_stepping_round_an_older_one_together_find_each_other() {
        use clap::Parser as _;
        #[derive(clap::Parser)]
        struct Args {
            #[command(flatten)]
            app: crate::args::AppArgs,
        }
        let app = Args::parse_from(["claudius", "--no-ears", "--no-auto-render", "--no-library", "--offline"]).app;
        // twenty-one ports in a row that nothing listens on, the first of them the older claudius's
        let port = loop {
            let p = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
            if p < 60_000 && (p..=p + 20).all(|q| std::net::TcpListener::bind(("127.0.0.1", q)).is_ok()) {
                break p;
            }
        };
        let started: Vec<_> = (0..2)
            .map(|_| {
                let app = app.clone();
                std::thread::spawn(move || super::beside(port, &app).unwrap())
            })
            .collect();
        let found: Vec<super::Beside> = started.into_iter().map(|t| t.join().unwrap()).collect();
        let at = |b: &super::Beside| match b {
            super::Beside::Found(base) => base.clone(),
            super::Beside::Serving(_, local) => format!("http://{local}"),
        };
        assert_eq!(at(&found[0]), at(&found[1]), "one serves, and the other finds it there");
        assert_eq!(found.iter().filter(|b| matches!(b, super::Beside::Serving(..))).count(), 1);
    }

    #[test]
    fn opened_as_a_mac_app_it_starts_the_studio() {
        let app = std::path::Path::new("/Applications/Claudius.app/Contents/MacOS/Claudius");
        let args = |a: &[&str]| a.iter().map(std::ffi::OsString::from).collect::<Vec<_>>();
        // elsewhere there is no Finder, and the arguments stay as they are
        let opened = |a: &[&str]| if cfg!(target_os = "macos") { args(&["claudius", "studio"]) } else { args(a) };
        assert_eq!(super::app_args(args(&["claudius"]), Some(app)), opened(&["claudius"]));
        assert_eq!(
            super::app_args(args(&["claudius", "-psn_0_12345"]), Some(app)),
            opened(&["claudius", "-psn_0_12345"])
        );
        // in a terminal, or with arguments, nothing changes
        assert_eq!(super::app_args(args(&["claudius", "make"]), Some(app)), args(&["claudius", "make"]));
        let installed = std::path::Path::new("/Users/me/.local/bin/claudius");
        assert_eq!(super::app_args(args(&["claudius"]), Some(installed)), args(&["claudius"]));
    }

    #[test]
    fn a_blank_token_is_no_token() {
        assert_eq!(super::given_token(Some(String::new())), None);
        assert_eq!(super::given_token(Some(" \t".into())), None);
        assert_eq!(super::given_token(Some(" s3cret\n".into())).as_deref(), Some("s3cret"));
        assert_eq!(super::given_token(None), None);
    }
}
