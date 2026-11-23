//! A song saved as a project (`song::pack_project`, what the demo downloads) opens in claudius
//! (`song::unpack_project`) as a song folder of its own, which plays the samples it holds; a zip that is no project, or
//! that would write outside its folder, is not opened.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Once;

use claudius::audio::Stereo;
use claudius::compose::{self, Options};
use claudius::model::{Blueprint, Sound};
use claudius::{export, genres, publish, render, song};

fn without_installed_packs() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let empty = std::env::temp_dir().join(format!("claudius-no-packs-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        // SAFETY: set once, before any thread of this test binary reads the environment
        unsafe { std::env::set_var("CLAUDIUS_PACKS", &empty) };
        claudius_packs::refresh();
    });
}

fn scratch(what: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("claudius-project-{what}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// a tenth of a second of a tone, as FLAC
fn tone() -> Vec<u8> {
    let n = claudius::config::SR as usize / 10;
    let x: Vec<f32> = (0..n).map(|i| (i as f32 * 0.06).sin() * 0.5).collect();
    export::encode(&Stereo::from_mono(&x), &"flac:24".parse().unwrap(), &export::tags("tone")).unwrap()
}

/// a house song whose first drum plays a sample the project holds
fn sampled() -> Blueprint {
    without_installed_packs();
    let mut bp = compose::generate(&genres::get("house").unwrap(), 3, &Options::default(), None);
    bp.drums[0].sound =
        Sound::Sample { path: "samples/drums/kick.flac".into(), root: 60, start: 0.0, end: None, label: "kick".into() };
    bp
}

/// a zip of `entries`, deflated as Finder and Explorer zip a folder
fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in entries {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn a_project_opens_as_a_song_folder_that_plays_the_samples_it_holds() {
    let bp = sampled();
    let about = br#"{"page": "https://freesound.org/s/1/", "licence": "CC0"}"#;
    let files = [
        ("samples/drums/kick.flac".to_string(), tone()),
        ("samples/drums/kick.flac.json".to_string(), about.to_vec()),
        ("credits.txt".to_string(), b"kick by someone (CC0)\n".to_vec()),
    ];
    let zip = song::pack_project(&bp, &files).unwrap();
    let songs = scratch("open");

    let dir = song::unpack_project(&zip, "My Song.zip", &songs).unwrap();
    assert_eq!(dir, songs.join("my-song"));
    // a project file is named after the song as the zip is, and both are projects
    assert!(["My Song.claudius", "My Song.CLAUDIUS", "My Song.zip"].iter().all(|n| song::is_project(n)));
    assert!(!song::is_project("blueprint.json") && !song::is_project("song.rhai") && !song::is_project("claudius"));
    for file in ["blueprint.json", "song.rhai", "credits.txt", "samples/drums/kick.flac.json"] {
        assert!(dir.join(file).is_file(), "{file} is in the folder");
    }
    let opened = song::read_blueprint(&dir.join("blueprint.json")).unwrap();
    let kick = dir.join("samples/drums/kick.flac").display().to_string();
    assert!(matches!(&opened.drums[0].sound, Sound::Sample { path, .. } if *path == kick), "the sample is found");
    let p = compose::arrange(&opened);
    let r = render::render(&p.slice(0, 2), &render::Options { stems: false, tail_secs: 0.0 }).unwrap();
    let lane = r.tracks.iter().find(|t| t.name == opened.drums[0].name).expect("the drum's track");
    assert!(lane.level_lufs.is_some(), "the drum plays the project's sample");

    let again = song::unpack_project(&zip, "My Song.zip", &songs).unwrap();
    assert_eq!(again, songs.join("my-song-2"), "a project opened twice is two folders");

    // unpacked and zipped again by hand, as Finder zips a folder: deflated, under a folder of its name, with what
    // Finder keeps of the files' attributes beside it
    let read = |f: &str| std::fs::read(dir.join(f)).unwrap();
    let (blueprint, sample) = (read("blueprint.json"), read("samples/drums/kick.flac"));
    let rezipped = zip_of(&[
        ("my-song/blueprint.json", &blueprint),
        ("my-song/samples/drums/kick.flac", &sample),
        ("__MACOSX/my-song/._blueprint.json", b"\x00\x05\x16\x07"),
    ]);
    let third = song::unpack_project(&rezipped, "my-song.zip", &songs).unwrap();
    assert!(!third.join("my-song").exists() && !third.join("__MACOSX").exists(), "the project, not its folder");
    let reopened = song::read_blueprint(&third.join("blueprint.json")).unwrap();
    let kick = third.join("samples/drums/kick.flac").display().to_string();
    assert!(matches!(&reopened.drums[0].sound, Sound::Sample { path, .. } if *path == kick), "a folder zipped opens");
}

#[test]
fn a_zip_that_is_no_project_or_writes_outside_its_folder_is_not_opened() {
    let songs = scratch("refuse");
    let bp = br#"{}"#;

    let outside = zip_of(&[("blueprint.json", bp), ("../outside.txt", b"x")]);
    let e = song::unpack_project(&outside, "evil.zip", &songs).unwrap_err().to_string();
    assert!(e.contains("outside itself"), "{e}");
    assert!(!songs.join("../outside.txt").exists() && !songs.join("evil").exists(), "nothing is written");

    let script = zip_of(&[("song.rhai", b"song()")]);
    let e = song::unpack_project(&script, "script.zip", &songs).unwrap_err().to_string();
    assert!(e.contains("no blueprint.json"), "{e}");

    let e = song::unpack_project(b"not a zip", "song.zip", &songs).unwrap_err().to_string();
    assert!(e.contains("is not a zip"), "{e}");

    let names: Vec<String> = (0..10_000).map(|i| format!("samples/{i}.flac")).collect();
    let many: Vec<(&str, &[u8])> =
        std::iter::once(("blueprint.json", &bp[..])).chain(names.iter().map(|n| (n.as_str(), &b"x"[..]))).collect();
    let e = song::unpack_project(&zip_of(&many), "many.zip", &songs).unwrap_err().to_string();
    assert!(e.contains("10001 files, more than a project does"), "{e}");
    assert!(!songs.join("many").exists(), "nothing is written");
}

#[test]
fn a_project_brings_its_release_and_keeps_artwork_only_from_inside_itself() {
    let bp = sampled();
    let r = publish::Release { artist: "Mira".into(), title: "Glass Garden".into(), ..Default::default() };
    let cover = b"\xFF\xD8\xFF the cover".to_vec();
    let mut files = vec![("samples/drums/kick.flac".to_string(), tone())];
    files.extend(publish::project_files(&r, Some(&cover)).unwrap());
    let zip = song::pack_project(&bp, &files).unwrap();
    let songs = scratch("release");

    let dir = song::unpack_project(&zip, "Glass Garden.claudius", &songs).unwrap();
    let kept = publish::load(&dir, &bp);
    assert_eq!((kept.artist.as_str(), kept.artwork.clone()), ("Mira", Some(PathBuf::from("artwork.jpg"))));
    assert_eq!(std::fs::read(publish::artwork_file(&dir, &kept).unwrap()).unwrap(), cover, "the song's artwork");
    // read in memory, as the demo opens one: the details, and the artwork as the file itself
    let (_, held) = song::read_project(&zip, "Glass Garden.claudius").unwrap();
    let (read, artwork) = publish::from_project(&held).unwrap();
    assert_eq!((read.artist.as_str(), read.artwork, artwork), ("Mira", None, Some(cover.clone())));

    // a release.json that names a file outside the project keeps its details, not that file
    for outside in ["/etc/hosts", "../../outside.jpg", "missing.jpg"] {
        let named = publish::Release { artwork: Some(PathBuf::from(outside)), ..r.clone() };
        let json = serde_json::to_vec(&named).unwrap();
        let zip = song::pack_project(&bp, &[("samples/drums/kick.flac".into(), tone()), ("release.json".into(), json)])
            .unwrap();
        let dir = song::unpack_project(&zip, "named.claudius", &songs).unwrap();
        let kept = publish::load(&dir, &bp);
        assert_eq!((kept.artist.as_str(), kept.artwork), ("Mira", None), "{outside}");
        let (_, held) = song::read_project(&zip, "named.claudius").unwrap();
        assert_eq!(publish::from_project(&held).map(|(_, a)| a), Some(None), "{outside}");
    }
}

/// what a free library said of a recording, as a sample's `.json` beside it keeps it
fn found(title: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({"id": "1", "source": "openverse", "provider": "freesound", "title": title,
        "creator": "someone", "licence": "by", "licence_name": "CC BY 4.0", "page": "https://freesound.org/s/1/",
        "licence_url": "https://creativecommons.org/licenses/by/4.0/", "audio": "", "filetype": "flac", "seconds": 0.1}))
    .unwrap()
}

#[test]
fn a_song_packs_the_files_it_plays_and_leaves_a_packs_where_it_is() {
    let mut bp = sampled();
    let dir = scratch("pack");
    let write = |rel: &str, bytes: &[u8]| {
        let f = dir.join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, bytes).unwrap();
        f
    };
    // the kick as the song names it, beside its folder; a take with what it was cut from; another file of the kick's
    // name; a pack's file; and one this computer no longer has
    write("samples/drums/kick.flac", &tone());
    write("samples/drums/kick.flac.json", &found("Amen break"));
    let take = write("takes/vox.flac", &tone());
    write("takes/vox.flac.sources.json", b"{}");
    let other = write("elsewhere/kick.flac", &tone());
    let pack = claudius_packs::packs_dir().join("somepack/hit.wav");
    std::fs::create_dir_all(pack.parent().unwrap()).unwrap();
    std::fs::write(&pack, tone()).unwrap();
    let gone = dir.join("gone/away.wav");
    let sample = |p: &std::path::Path| Sound::Sample {
        path: p.display().to_string(),
        root: 60,
        start: 0.0,
        end: None,
        label: "x".into(),
    };
    (bp.drums[1].sound, bp.drums[2].sound, bp.drums[3].sound) = (sample(&take), sample(&pack), sample(&gone));
    bp.parts[0].sound = sample(&other);
    let r = publish::Release { artist: "Mira".into(), ..Default::default() };

    let packed = song::pack_song(&bp, Some(&dir), Some((&r, Some(b"\x89PNG\r\n\x1a\n cover")))).unwrap();
    assert_eq!((packed.theirs.clone(), packed.missing.clone()), (vec![pack.clone()], vec![gone.clone()]));
    let note = packed.note().unwrap();
    assert!(note.contains("1 pack sound stays out of the file, as its licence asks"), "{note}");
    assert!(note.contains("1 file it plays is not on this computer"), "{note}");
    let (opened, held) = song::read_project(&packed.bytes, "song.claudius").unwrap();
    let path = |s: &Sound| match s {
        Sound::Sample { path, .. } => path.clone(),
        _ => panic!("a sample"),
    };
    assert_eq!(path(&opened.drums[0].sound), "samples/kick.flac", "the kick, by its name");
    assert_eq!(path(&opened.parts[0].sound), "samples/kick-2.flac", "another file of its name, beside it");
    assert_eq!(path(&opened.drums[1].sound), "takes/vox.flac", "a take among the takes");
    assert_eq!(path(&opened.drums[2].sound), pack.display().to_string(), "a pack's file where it is");
    assert_eq!(path(&opened.drums[3].sound), gone.display().to_string(), "one gone, named as it was");
    for f in ["samples/kick.flac", "samples/kick.flac.json", "samples/kick-2.flac", "takes/vox.flac"] {
        assert!(held.contains_key(f), "{f} in {:?}", held.keys());
    }
    assert!(held.contains_key("takes/vox.flac.sources.json"), "what the take was cut from, beside it");
    let credits = String::from_utf8(held["credits.txt"].clone()).unwrap();
    assert!(credits.contains("Amen break"), "{credits}");
    assert_eq!(publish::from_project(&held).map(|(r, a)| (r.artist, a.is_some())), Some(("Mira".into(), true)));
    // and it opens as a song folder that plays what it holds
    let songs = scratch("pack-open");
    let opened_dir = song::unpack_project(&packed.bytes, "Packed.claudius", &songs).unwrap();
    assert!(opened_dir.join("takes/vox.flac").is_file() && opened_dir.join("samples/kick-2.flac").is_file());
    std::fs::remove_file(&pack).ok();
}

#[test]
fn a_projects_cover_is_read_without_the_rest_of_it() {
    let bp = sampled();
    let r = publish::Release { artist: "Mira".into(), ..Default::default() };
    let cover = b"\xFF\xD8\xFF the cover".to_vec();
    let mut files = vec![("samples/drums/kick.flac".to_string(), tone())];
    files.extend(publish::project_files(&r, Some(&cover)).unwrap());
    let zip = song::pack_project(&bp, &files).unwrap();
    assert_eq!(publish::project_cover(std::io::Cursor::new(&zip)), Some(cover.clone()));
    // zipped again by hand in a folder of its name, as Finder zips one
    // the kick, then release.json and the cover as `project_files` gives them
    let (json, kick) = (&files[1].1, &files[0].1);
    assert_eq!((files[1].0.as_str(), files[2].0.as_str()), ("release.json", "artwork.jpg"));
    let rezipped = zip_of(&[
        ("my-song/blueprint.json", bp.to_json().as_bytes()),
        ("my-song/samples/drums/kick.flac", kick),
        ("my-song/release.json", json),
        ("my-song/artwork.jpg", &cover),
    ]);
    assert_eq!(publish::project_cover(std::io::Cursor::new(&rezipped)), Some(cover));
    // none without a cover, with one named outside the project, or for what is no zip
    let plain = song::pack_project(&bp, &files[..1]).unwrap();
    assert_eq!(publish::project_cover(std::io::Cursor::new(&plain)), None);
    let outside = serde_json::to_vec(&publish::Release { artwork: Some("../x.jpg".into()), ..r }).unwrap();
    let named =
        song::pack_project(&bp, &[("release.json".into(), outside), ("x.jpg".into(), b"\xFF\xD8\xFF".to_vec())]);
    assert_eq!(publish::project_cover(std::io::Cursor::new(&named.unwrap())), None);
    assert_eq!(publish::project_cover(std::io::Cursor::new(b"not a zip")), None);
}
