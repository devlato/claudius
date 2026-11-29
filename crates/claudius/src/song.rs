//! One song end to end: blueprint -> project -> render, and the files a run leaves behind.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::audio;
use crate::compose;
use crate::judge::{self, EarsReport, Verdict};
use crate::model::{Blueprint, Project};
use crate::render::{self, Rendered, TrackReport};

#[derive(Serialize)]
pub struct Report<'a> {
    pub title: &'a str,
    pub genre: &'a str,
    pub bpm: f64,
    pub key: String,
    pub swing: f32,
    pub bars: u32,
    pub seconds: f64,
    pub progressions: Vec<(String, String)>,
    pub sections: Vec<String>,
    pub lufs: f64,
    pub true_peak_db: f32,
    pub premaster_lufs: f64,
    pub tracks: &'a [TrackReport],
    pub lineage: &'a [String],
}

pub fn report<'a>(bp: &'a Blueprint, p: &Project, r: &'a Rendered) -> Report<'a> {
    Report {
        title: &bp.title,
        genre: &bp.genre,
        bpm: bp.bpm,
        key: bp.key.name(),
        swing: bp.swing,
        bars: p.bars,
        seconds: (p.secs() * 10.0).round() / 10.0,
        progressions: bp.harmony.progressions.iter().map(|(k, v)| (k.clone(), v.join(" "))).collect(),
        sections: p.sections.iter().map(|s| format!("{} ({} bars, energy {:.2})", s.name, s.bars, s.energy)).collect(),
        lufs: (r.lufs * 10.0).round() / 10.0,
        true_peak_db: (r.true_peak_db * 10.0).round() / 10.0,
        premaster_lufs: (r.premaster_lufs * 10.0).round() / 10.0,
        tracks: &r.tracks,
        lineage: &bp.lineage,
    }
}

/// what the recorded sounds `p` plays come from, each file's as `credited` says (`take::credited`): the recordings,
/// and the sample packs' instruments, of the tracks that play in it (a track with no notes and no clips is not heard)
pub fn sources(p: &Project, credited: impl Fn(&Path) -> crate::take::Sources) -> crate::take::Sources {
    use crate::model::Sound;
    let mut s = crate::take::Sources::default();
    for t in p.tracks.iter().filter(|t| !t.notes.is_empty() || !t.clips.is_empty()) {
        // a rack's every layer
        for sound in t.sound.each() {
            match sound {
                Sound::Instrument { name, .. } => {
                    s.add(crate::take::Sources { instruments: vec![name.clone()], ..Default::default() })
                }
                Sound::Sample { path, .. } | Sound::Loop { path, .. } => s.add(credited(Path::new(path.as_str()))),
                _ => {}
            }
        }
    }
    s
}

/// credits for the recorded sounds a project plays: the sample packs whose licences ask for attribution, and the
/// samples downloaded from online libraries, those its takes were cut from too
pub fn credits(p: &Project) -> String {
    credits_of(&sources(p, crate::take::credited))
}

/// the credits for `s`, as a song's credits.txt lists them: the sample packs, then the recordings
pub fn credits_of(s: &crate::take::Sources) -> String {
    let mut names: Vec<&str> = s.instruments.iter().map(String::as_str).collect();
    names.sort();
    names.dedup();
    let mut out = if names.is_empty() { String::new() } else { claudius_packs::credits_for(&names) };
    let samples = claudius_packs::online::credits_of(&s.recordings);
    if !samples.is_empty() {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&samples);
    }
    out
}

/// `s` as a file's or a folder's name: lowercase letters and digits, a letter with an accent as the letter ("Quédate
/// Aquí", "quedate-aqui"), an apostrophe left out ("Let 'Em Talk", "let-em-talk"), and one dash for whatever else
/// parts the words
pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars().filter(|c| !matches!(c, '\'' | '\u{2019}')) {
        let c = plain(c);
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// a Latin letter with an accent as the letter, any other character as it is
fn plain(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        other => other,
    }
}

pub struct Written {
    pub dir: PathBuf,
    pub wav: PathBuf,
    pub mp3: PathBuf,
}

/// A song as a project to open in claudius (`unpack_project`): a zip of its `blueprint.json` and `song.rhai`, and of
/// `files`, each at its path in it (`samples/...`, which the blueprint names them by), stored as they are. Its release,
/// when it has one, goes in as `publish::project_files` makes it: release.json and the artwork beside it.
pub fn pack_project(bp: &Blueprint, files: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    // a fixed date: a browser has no clock zip may ask
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .last_modified_time(zip::DateTime::default());
    let documents =
        [("blueprint.json", bp.to_json().into_bytes()), ("song.rhai", crate::script::to_script(bp).into_bytes())];
    for (name, bytes) in documents.iter().map(|(n, b)| (*n, b)).chain(files.iter().map(|(n, b)| (n.as_str(), b))) {
        zip.start_file(name, opts)?;
        zip.write_all(bytes)?;
    }
    Ok(zip.finish()?.into_inner())
}

/// A song packed as a project file (`pack_song`), and what it plays that stayed where it is.
#[derive(Debug)]
pub struct Packed {
    /// the project file
    pub bytes: Vec<u8>,
    /// the files it plays that are another's to give, which the project names where they are: a pack's (claudius
    /// finds them in the packs installed where it is opened) and Apple's loops (Apple's licence lets a song use them,
    /// not hand them on as files); a computer that has them plays them
    pub theirs: Vec<PathBuf>,
    /// the files it plays that this computer does not have (moved or deleted since), named as they were
    pub missing: Vec<PathBuf>,
}

impl Packed {
    /// What stayed out of the file, in a sentence for the person; None when everything went in.
    pub fn note(&self) -> Option<String> {
        let count = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let apple =
            self.theirs.iter().filter(|p| crate::config::APPLE_LOOP_DIRS.iter().any(|d| p.starts_with(d))).count();
        let packs = self.theirs.len() - apple;
        let theirs: Vec<String> = [(apple, "Apple loop", "Apple loops"), (packs, "pack sound", "pack sounds")]
            .into_iter()
            .filter(|(n, ..)| *n > 0)
            .map(|(n, one, many)| count(n, one, many))
            .collect();
        let mut said = Vec::new();
        if !theirs.is_empty() {
            let (verb, licence, them) = match self.theirs.len() {
                1 => ("stays", "its licence asks", "it"),
                _ => ("stay", "their licences ask", "them"),
            };
            said.push(format!(
                "{} {verb} out of the file, as {licence}: a computer that has {them} plays {them}",
                theirs.join(" and ")
            ));
        }
        if !self.missing.is_empty() {
            let n = self.missing.len();
            said.push(format!(
                "{} it plays {} not on this computer, so the song opens without {}",
                count(n, "file", "files"),
                if n == 1 { "is" } else { "are" },
                if n == 1 { "it" } else { "them" }
            ));
        }
        (!said.is_empty()).then(|| said.join("; "))
    }
}

/// A song as a project file to carry on with in claudius anywhere (`pack_project`), from the files it plays on this
/// computer. Each file it plays (a take, a recording gathered online, a sample of the person's own; a path relative to
/// `folder` read there) goes in under `takes/` (a take's) or `samples/`, by its name, with what it was cut from beside it
/// (its `.json` and `.sources.json`), and the song plays it from there. Files another's to give stay where they are
/// (`Packed::theirs`). The credits for what it plays go in as `credits.txt`, and `release`, its details and the
/// artwork as the file itself, as `publish::project_files` puts them.
pub fn pack_song(
    bp: &Blueprint,
    folder: Option<&Path>,
    release: Option<(&crate::publish::Release, Option<&[u8]>)>,
) -> Result<Packed> {
    // the song with each path it names from its folder read there: what it plays, and what credits it
    let mut song = bp.clone();
    if let Some(f) = folder {
        for path in song.files_mut() {
            if Path::new(path.as_str()).is_relative() {
                *path = f.join(path.as_str()).display().to_string();
            }
        }
    }
    let credits = credits(&compose::arrange(&song));
    let theirs_in: Vec<PathBuf> = std::iter::once(claudius_packs::packs_dir())
        .chain(crate::config::APPLE_LOOP_DIRS.iter().map(PathBuf::from))
        .collect();
    let (mut files, mut moved) = (Vec::new(), BTreeMap::<String, String>::new());
    let (mut theirs, mut missing) = (Vec::new(), Vec::new());
    for path in song.files_mut() {
        if let Some(to) = moved.get(path.as_str()) {
            *path = to.clone();
            continue;
        }
        let file = PathBuf::from(path.as_str());
        if theirs_in.iter().any(|d| file.starts_with(d)) {
            if !theirs.contains(&file) {
                theirs.push(file);
            }
            continue;
        }
        if !file.is_file() {
            if !missing.contains(&file) {
                missing.push(file);
            }
            continue;
        }
        let name = file.file_name().map_or_else(|| "sound".into(), |n| n.to_string_lossy().into_owned());
        let take = file.parent().and_then(Path::file_name).is_some_and(|d| d == "takes");
        let to = free_name(if take { "takes" } else { "samples" }, &name, &files);
        let bytes = std::fs::read(&file).with_context(|| format!("cannot read {}", file.display()))?;
        files.push((to.clone(), bytes));
        // what it was cut from, beside it as beside the file: an online recording's record, a take's sources
        let besides = [
            (PathBuf::from(format!("{}.json", file.display())), format!("{to}.json")),
            (
                crate::take::sources_path(&file),
                crate::take::sources_path(Path::new(&to)).to_string_lossy().into_owned(),
            ),
        ];
        for (beside, there) in besides {
            if beside.is_file() {
                let bytes = std::fs::read(&beside).with_context(|| format!("cannot read {}", beside.display()))?;
                files.push((there, bytes));
            }
        }
        moved.insert(std::mem::replace(path, to.clone()), to);
    }
    if !credits.is_empty() {
        files.push(("credits.txt".into(), credits.into_bytes()));
    }
    if let Some((r, artwork)) = release {
        files.extend(crate::publish::project_files(r, artwork)?);
    }
    Ok(Packed { bytes: pack_project(&song, &files)?, theirs, missing })
}

/// `name` under `dir` in a project, as `dir/name`, or with `-2`, `-3`... before its extension when `files` holds that
fn free_name(dir: &str, name: &str, files: &[(String, Vec<u8>)]) -> String {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    (1..)
        .map(|n| if n == 1 { format!("{dir}/{name}") } else { format!("{dir}/{stem}-{n}{ext}") })
        .find(|candidate| files.iter().all(|(f, _)| f != candidate))
        .expect("a name no file has")
}

/// the most a project unpacks to, and the most files it holds: a zip that says more is not opened
const MOST_UNPACKED: u64 = 2 << 30;
const MOST_FILES: usize = 10_000;

/// A project's file extension: a project is a zip (`pack_project`) by a name of its own, so that a browser keeps it
/// whole rather than unpacking it as Safari does a `.zip`, and a system can open it with claudius. A `.zip` of the same
/// (what earlier demos saved, or a song folder zipped by hand) opens as well. The studio's `claudius_api` has the same.
pub const PROJECT_EXTENSION: &str = "claudius";

/// whether `name` names a project file: a `.claudius`, or a `.zip` as earlier demos saved them
pub fn is_project(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(PROJECT_EXTENSION) || e.eq_ignore_ascii_case("zip"))
}

/// A project (`pack_project`) unpacked into a song folder of its own under `songs`, named after `name` (the zip's
/// file name): the folder, which opens as any song's. A project's folder zipped again, as Finder and Explorer zip one
/// (its files under a folder of its name, with Finder's `__MACOSX/` beside it), unpacks as the project in it. A file it
/// holds outside itself (`../`) is refused, and so is a zip with no blueprint.json, or one that unpacks to more than
/// 2 GB or 10,000 files. Its release (release.json) keeps its artwork only when that is a file of the project.
pub fn unpack_project(bytes: &[u8], name: &str, songs: &Path) -> Result<PathBuf> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).with_context(|| format!("{name} is not a zip"))?;
    let files = project_entries(&mut zip, name)?;
    let stem = slug(Path::new(name).file_stem().map_or(name.into(), |s| s.to_string_lossy()).as_ref());
    let stem = if stem.is_empty() { "project".to_string() } else { stem };
    let dir = (1..)
        .map(|n| songs.join(if n == 1 { stem.clone() } else { format!("{stem}-{n}") }))
        .find(|d| !d.exists())
        .expect("a name no folder has");
    let unpacked = files.into_iter().try_for_each(|(i, rel, is_dir, size)| -> Result<()> {
        let to = dir.join(rel);
        let folder = if is_dir { Some(to.as_path()) } else { to.parent() };
        if let Some(folder) = folder {
            std::fs::create_dir_all(folder).with_context(|| format!("cannot write {}", folder.display()))?;
        }
        if !is_dir {
            use std::io::Read;
            let mut out = std::fs::File::create(&to).with_context(|| format!("cannot write {}", to.display()))?;
            // no more than the zip says the file holds, whatever its compressed bytes would make
            let mut entry = zip.by_index(i)?.take(size);
            std::io::copy(&mut entry, &mut out).with_context(|| format!("cannot write {}", to.display()))?;
        }
        Ok(())
    });
    // a release.json that names artwork outside the folder keeps its details, not that file
    if let Err(e) = unpacked.and_then(|()| crate::publish::confine(&dir)) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(dir)
}

/// A project (`pack_project`) read as `unpack_project` reads one, into memory, for a page that keeps no files: its
/// song, and each file it holds by its path in it ("takes/vox.flac"), the blueprint's and the script's among them.
pub fn read_project(bytes: &[u8], name: &str) -> Result<(Blueprint, BTreeMap<String, Vec<u8>>)> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).with_context(|| format!("{name} is not a zip"))?;
    let mut files = BTreeMap::new();
    for (i, rel, is_dir, size) in project_entries(&mut zip, name)? {
        if is_dir {
            continue;
        }
        let mut held = Vec::with_capacity(size.min(MOST_UNPACKED) as usize);
        zip.by_index(i)?.take(size).read_to_end(&mut held)?;
        let path: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        files.insert(path.join("/"), held);
    }
    let text = files.get("blueprint.json").context("a project holds its blueprint.json")?;
    let text = std::str::from_utf8(text).with_context(|| format!("{name}'s blueprint.json is no text"))?;
    let bp = Blueprint::from_json(text).map_err(|e| anyhow::anyhow!("cannot open {name}: {e}"))?;
    bp.check_size().map_err(anyhow::Error::msg)?;
    crate::script::check_patterns(&bp).map_err(anyhow::Error::msg)?;
    Ok((bp, files))
}

/// The files of a project zip as `unpack_project` and `read_project` take them, checked as `unpack_project` says: each
/// one's place in the zip, its path in the project (without the folder a project zipped as a folder is in), whether it
/// is a folder, and how big it says it is.
fn project_entries(
    zip: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>,
    name: &str,
) -> Result<Vec<(usize, PathBuf, bool, u64)>> {
    if zip.len() > MOST_FILES {
        anyhow::bail!("{name} holds {} files, more than a project does ({MOST_FILES}): it is not opened", zip.len());
    }
    // what Finder keeps of a file's attributes, which no project holds
    let finders =
        |p: &Path| p.starts_with("__MACOSX") || p.file_name().is_some_and(|f| f.to_string_lossy().starts_with("._"));
    let mut entries = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let entry = zip.by_index(i)?;
        match entry.enclosed_name() {
            Some(rel) if finders(&rel) => {}
            Some(rel) => entries.push((i, rel, entry.is_dir(), entry.size())),
            None => {
                let file = entry.name().map(|n| n.to_string()).unwrap_or_default();
                anyhow::bail!("{name} holds a file outside itself ({file}): it is not opened");
            }
        }
    }
    let blueprint = |rel: &Path, dir: bool, depth: usize| {
        !dir && rel.components().count() == depth && rel.ends_with("blueprint.json")
    };
    let root = match entries.iter().find(|(_, rel, dir, _)| blueprint(rel, *dir, 1)) {
        Some(_) => PathBuf::new(),
        None => entries
            .iter()
            .find(|(_, rel, dir, _)| blueprint(rel, *dir, 2))
            .and_then(|(_, rel, _, _)| rel.parent().map(Path::to_path_buf))
            .with_context(|| format!("{name} is not a claudius project: it holds no blueprint.json"))?,
    };
    let (mut files, mut total) = (Vec::with_capacity(entries.len()), 0u64);
    for (i, rel, is_dir, size) in entries {
        let Ok(rel) = rel.strip_prefix(&root) else { continue };
        if rel.as_os_str().is_empty() {
            continue;
        }
        total = total.saturating_add(size);
        files.push((i, rel.to_path_buf(), is_dir, size));
    }
    if total > MOST_UNPACKED {
        anyhow::bail!("{name} unpacks to {} MB, more than a project does: it is not opened", total >> 20);
    }
    Ok(files)
}

/// a song from its blueprint.json, checked: its size, and that its pattern tracks still read; takes that moved with the
/// song folder are found in it
pub fn read_blueprint(path: &Path) -> Result<Blueprint> {
    let text = std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let mut bp = Blueprint::from_json(&text).map_err(|e| anyhow::anyhow!("cannot open {}: {e}", path.display()))?;
    if let Some(folder) = path.parent() {
        crate::take::find_moved(&mut bp, folder);
    }
    bp.check_size().map_err(anyhow::Error::msg)?;
    crate::script::check_patterns(&bp).map_err(anyhow::Error::msg)?;
    Ok(bp)
}

/// render a blueprint and write song.wav, song.mp3, blueprint.json, song.rhai, project.json, report.json,
/// verdict.json, credits.txt when sampled instruments ask for credit (and stems/)
pub fn render_and_write(
    bp: &Blueprint,
    dir: &Path,
    stems: bool,
    ears: Option<&dyn Fn(&Project, &Rendered) -> Option<EarsReport>>,
) -> Result<(Project, Rendered, Written, Verdict)> {
    let project = compose::arrange(bp);
    let r = render::render(&project, &render::Options { stems, ..Default::default() })?;
    room_for_audio(dir, &r, stems)?;
    // the MP3 is encoded while the critic listens: both take seconds, and neither needs the other
    let (audio, e) = std::thread::scope(|s| {
        let audio = s.spawn(|| write_audio(dir, bp, &r));
        let e = ears.and_then(|f| f(&project, &r));
        (audio.join(), e)
    });
    let (wav, mp3) = audio.unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
    let verdict = judge::judge(&project, &r, e);
    write_documents(dir, bp, &project, &r, &verdict, stems)?;
    Ok((project, r, Written { dir: dir.to_path_buf(), wav, mp3 }, verdict))
}

/// write a rendered song's folder: song.wav, song.mp3, blueprint.json, song.rhai, project.json, report.json,
/// verdict.json, credits.txt when sampled instruments ask for credit, and with `stems` each track's stem in stems/
/// (rendered with them, as 32-bit float, since a track can peak above full scale before the master's limiter); the
/// stems an earlier save wrote of tracks it saves none of go. A folder the disk has no room for is refused before
/// anything is written (`room_for_audio`).
pub fn write_folder(
    dir: &Path,
    bp: &Blueprint,
    project: &Project,
    r: &Rendered,
    verdict: &Verdict,
    stems: bool,
) -> Result<Written> {
    room_for_audio(dir, r, stems)?;
    let (wav, mp3) = write_audio(dir, bp, r)?;
    write_documents(dir, bp, project, r, verdict, stems)?;
    Ok(Written { dir: dir.to_path_buf(), wav, mp3 })
}

/// Whether the disk has room for the audio of a folder of `r`'s, with each track's stem when `stems`: a stem is as big
/// as the song's WAV and a third again, so a song of twenty tracks with its stems takes a disk's gigabyte or two.
fn room_for_audio(dir: &Path, r: &Rendered, stems: bool) -> Result<()> {
    // song.wav, and song.mp3 at 256 kbps
    let song = audio::wav_size(&r.master, false) + (r.master.secs() * 32_000.0) as u64;
    let tracks: u64 = if stems { r.stems.iter().map(|(_, s)| audio::wav_size(s, true)).sum() } else { 0 };
    crate::config::room_for(dir, song + tracks).map_err(|e| match tracks {
        0 => e,
        _ => anyhow::anyhow!("{e} (the stems are {} of it)", crate::config::size(tracks)),
    })
}

/// song.wav (24-bit) and song.mp3
fn write_audio(dir: &Path, bp: &Blueprint, r: &Rendered) -> Result<(PathBuf, PathBuf)> {
    std::fs::create_dir_all(dir)?;
    let wav = dir.join("song.wav");
    audio::save_wav(&wav, &r.master, false)?;
    let mp3 = dir.join("song.mp3");
    let spec: crate::export::Spec = crate::export::FOLDER_MP3.parse()?;
    crate::export::write(&r.master, &spec, &crate::export::tags(&bp.title), &mp3)?;
    Ok((wav, mp3))
}

/// everything in the folder but the audio, and each track's stem with `stems`; the song's takes are copied into its
/// `takes/`, and what the folder says plays the copies
fn write_documents(
    dir: &Path,
    bp: &Blueprint,
    project: &Project,
    r: &Rendered,
    verdict: &Verdict,
    stems: bool,
) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut bp = bp.clone();
    let moves = crate::take::gather(&mut bp, dir)?;
    let mut project = project.clone();
    crate::take::repoint_tracks(&mut project, &moves);
    let (bp, project) = (&bp, &project);
    let text = |name: &str, body: String| crate::config::write_whole(&dir.join(name), |p| Ok(std::fs::write(p, body)?));
    text("verdict.json", serde_json::to_string_pretty(verdict)?)?;
    text("blueprint.json", bp.to_json())?;
    text("song.rhai", crate::script::to_script(bp))?;
    text("project.json", serde_json::to_string_pretty(project)?)?;
    text("report.json", serde_json::to_string_pretty(&report(bp, project, r))?)?;
    let c = credits(project);
    if !c.is_empty() {
        text("credits.txt", c)?;
    }
    // a folder holds the stems of the song it saves or none: with them, this song's tracks', and without them, none an
    // earlier save wrote, which would play another version of the song
    let folder = dir.join("stems");
    let mut written = Vec::new();
    for (name, s) in r.stems.iter().filter(|_| stems) {
        let file = folder.join(format!("{}.wav", slug(name)));
        audio::save_wav(&file, s, true)?;
        written.push(file);
    }
    if let Ok(entries) = std::fs::read_dir(&folder) {
        for e in entries.flatten() {
            let path = e.path();
            // by its name, not its extension: a track whose name keeps nothing in a slug (`キック`) is kept as `.wav`
            let wav = path.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().ends_with(".wav"));
            if wav && !written.contains(&path) {
                std::fs::remove_file(&path).with_context(|| format!("cannot take out {}", path.display()))?;
            }
        }
        // gone when nothing is left in it
        let _ = std::fs::remove_dir(&folder);
    }
    Ok(())
}

/// judge an audio file; with the project.json written next to it, the arrangement and theory checks run too
pub fn judge_file(path: &Path, ears: Option<&dyn Fn(&Project, &Rendered) -> Option<EarsReport>>) -> Result<Verdict> {
    let master = audio::load(path)?;
    let project: Option<Project> = path
        .parent()
        .map(|d| d.join("project.json"))
        .filter(|p| p.exists())
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok());
    Ok(judge_audio(master, project, ears))
}

/// judge a recording: as the song `project` describes it, or as a recording alone (its mix, loudness and what the
/// ears hear in it)
pub fn judge_audio(
    master: audio::Stereo,
    project: Option<Project>,
    ears: Option<&dyn Fn(&Project, &Rendered) -> Option<EarsReport>>,
) -> Verdict {
    let r = Rendered {
        lufs: crate::loudness::integrated(&master),
        true_peak_db: crate::fx::true_peak_db(&master),
        premaster_lufs: f64::NAN,
        stems: Vec::new(),
        tracks: Vec::new(),
        master,
        settled: None,
    };
    let p = project.unwrap_or_else(|| empty_project(&r));
    let e = ears.and_then(|f| f(&p, &r));
    judge::judge(&p, &r, e)
}

fn empty_project(r: &Rendered) -> Project {
    use crate::model::{Master, MixPlan};
    use crate::theory::scale::{Key, Mode};
    let fx = crate::fx::Effect::Gain { db: crate::dsp::env::Param::Const(0.0) };
    Project {
        title: String::new(),
        genre: String::new(),
        bpm: 120.0,
        key: Key::new(0, Mode::Minor),
        swing: 0.5,
        humanize: 0.0,
        bars: (r.master.secs() / 2.0) as u32,
        seed: 0,
        sections: Vec::new(),
        chords: Vec::new(),
        tracks: Vec::new(),
        mix: MixPlan {
            reverb: fx.clone(),
            delay: fx,
            buses: Default::default(),
            duck_release: 0.3,
            levels: Default::default(),
            bands: Default::default(),
            master: Master { fx: Vec::new(), lufs: r.lufs as f32, ceiling_db: -1.0 },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_saved_again_holds_the_stems_of_the_song_it_saves_and_none_of_another() {
        let dir = std::env::temp_dir().join(format!("claudius-stems-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bp = crate::script::blank("house").unwrap();
        let project = compose::arrange(&bp);
        let quiet = audio::Stereo::zeros(4_800);
        let rendered = |stems: &[&str]| Rendered {
            lufs: crate::loudness::integrated(&quiet),
            true_peak_db: crate::fx::true_peak_db(&quiet),
            premaster_lufs: f64::NAN,
            stems: stems.iter().map(|n| (n.to_string(), quiet.clone())).collect(),
            tracks: Vec::new(),
            master: quiet.clone(),
            settled: None,
        };
        let verdict = judge::judge(&project, &rendered(&[]), None);
        let names = |dir: &Path| -> Vec<String> {
            let mut v: Vec<String> = std::fs::read_dir(dir.join("stems"))
                .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
                .unwrap_or_default();
            v.sort();
            v
        };
        write_folder(&dir, &bp, &project, &rendered(&["kick", "bass"]), &verdict, true).unwrap();
        assert_eq!(names(&dir), ["bass.wav", "kick.wav"]);
        // a file of the person's own in it stays whatever is saved
        std::fs::write(dir.join("stems").join("notes.txt"), "mine").unwrap();
        // the bass gone from the song, its stem goes too
        write_folder(&dir, &bp, &project, &rendered(&["kick"]), &verdict, true).unwrap();
        assert_eq!(names(&dir), ["kick.wav", "notes.txt"]);
        // saved without stems, none an earlier save wrote is left to play another version of the song
        write_folder(&dir, &bp, &project, &rendered(&["kick"]), &verdict, false).unwrap();
        assert_eq!(names(&dir), ["notes.txt"]);
        std::fs::remove_file(dir.join("stems").join("notes.txt")).unwrap();
        write_folder(&dir, &bp, &project, &rendered(&[]), &verdict, false).unwrap();
        assert!(!dir.join("stems").exists(), "an empty stems folder goes");
        // a track whose name keeps nothing in a slug is kept as `.wav`, and goes as the others do
        write_folder(&dir, &bp, &project, &rendered(&["キック"]), &verdict, true).unwrap();
        assert_eq!(names(&dir), [".wav"]);
        write_folder(&dir, &bp, &project, &rendered(&[]), &verdict, false).unwrap();
        assert!(!dir.join("stems").exists(), "{:?}", names(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_title_is_a_name_for_a_file_with_its_accents_and_apostrophes_as_plain_letters() {
        assert_eq!(slug("Quédate Aquí"), "quedate-aqui");
        assert_eq!(slug("Let 'Em Talk"), "let-em-talk");
        assert_eq!(slug("Sexta à Noite"), "sexta-a-noite");
        assert_eq!(slug("3:17"), "3-17");
        assert_eq!(slug("  St. Ann -- "), "st-ann");
        assert_eq!(slug("Neon Pulse"), "neon-pulse");
    }
}
