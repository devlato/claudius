//! The command line: every command, its flags and their help text.

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use ludwie::library::Library;

use crate::connect;

#[derive(Parser)]
#[command(
    name = "ludwie",
    version,
    about = "An automatic music producer that composes, arranges, mixes and masters songs as a producer does in a DAW"
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) cmd: Cmd,
}

#[derive(clap::Args, Clone, Default)]
pub(crate) struct EarsArgs {
    /// judge without earshot's models (meters and theory only)
    #[arg(long)]
    pub(crate) no_ears: bool,
    /// reference tracks (files or folders) the songs should resemble
    #[arg(long)]
    pub(crate) refs: Vec<PathBuf>,
    /// also run the AudioSet tagger for held-out tags in the report (slower)
    #[arg(long)]
    pub(crate) tags: bool,
}

#[derive(Subcommand)]
pub(crate) enum Cmd {
    /// Compose, arrange, mix and master a new song
    Make {
        #[arg(short, long, default_value = "house")]
        genre: String,
        #[arg(short, long)]
        seed: Option<u64>,
        #[arg(long)]
        bpm: Option<f64>,
        /// key, e.g. "Am", "F# minor", "Eb", "D dorian"
        #[arg(long)]
        key: Option<String>,
        /// halve every section (a quick sketch)
        #[arg(long)]
        short: bool,
        /// write every track as its own WAV too
        #[arg(long)]
        stems: bool,
        /// chance (0..1) that a drum lane uses a recorded one-shot from the library instead of synthesis
        #[arg(long, default_value_t = 0.75)]
        samples: f64,
        #[command(flatten)]
        sound: SoundArgs,
        /// flip a recording into the song (a chop from `ludwie chop`, or any audio file); repeatable
        #[arg(long)]
        sample: Vec<PathBuf>,
        /// build the song around an Apple Loops family (its chords, bass and beat loops), GarageBand style
        #[arg(long)]
        loops: bool,
        /// build it on samples from free libraries (CC0, public domain, CC BY) as the genre's producers sample: a
        /// phrase it takes its key, tempo and chords from, played up or down as a sampler plays it, a break, a texture
        /// (hip hop, trip-hop, boom bap, lo-fi, jungle, big beat and filter house are, unless --unsampled)
        #[arg(long, conflicts_with = "unsampled")]
        sampled: bool,
        /// make it of the genre's own sounds, without samples from free libraries
        #[arg(long)]
        unsampled: bool,
        /// what to search the libraries for its phrase with, a kind of record ("70s soul", "bossa nova guitar");
        /// implies --sampled
        #[arg(long, value_name = "WORDS", conflicts_with = "unsampled")]
        sample_search: Option<String>,
        /// how layered it is, from 0 (the genre's core, sparse) through 0.5 (the genre as written) to 1 (instruments
        /// doubled on instruments, a counter-melody, more percussion, samples on samples); default: the genre's own
        #[arg(long, value_name = "0..1", value_parser = complexity)]
        complexity: Option<f64>,
        #[command(flatten)]
        ears: EarsArgs,
        #[arg(short, long, default_value = "out")]
        out: PathBuf,
    },
    /// Evolve songs: mutate blueprints, audition the build + first drop of each, keep what the critic likes
    Evolve {
        #[arg(short, long, default_value = "house")]
        genre: String,
        /// start from this blueprint instead of freshly generated songs
        #[arg(long)]
        from: Option<PathBuf>,
        #[arg(short, long)]
        seed: Option<u64>,
        /// how many fresh songs to start from
        #[arg(long, default_value_t = 4)]
        start: usize,
        #[arg(long, default_value_t = 5)]
        generations: usize,
        /// parents kept per generation
        #[arg(long, default_value_t = 4)]
        population: usize,
        /// children per generation
        #[arg(long, default_value_t = 8)]
        children: usize,
        /// bars auditioned per candidate (build-up + first drop)
        #[arg(long, default_value_t = 32)]
        preview_bars: u32,
        /// best songs rendered in full at the end
        #[arg(long, default_value_t = 3)]
        keep: usize,
        #[arg(long, default_value_t = 0.75)]
        samples: f64,
        #[command(flatten)]
        sound: SoundArgs,
        /// start from songs built around Apple Loops families
        #[arg(long)]
        loops: bool,
        #[command(flatten)]
        ears: EarsArgs,
        #[arg(short, long, default_value = "out")]
        out: PathBuf,
    },
    /// Write mutated variants of a blueprint (each rendered, with what changed)
    Mutate {
        blueprint: PathBuf,
        #[arg(short, long, default_value_t = 4)]
        n: usize,
        #[arg(short, long)]
        seed: Option<u64>,
        #[command(flatten)]
        ears: EarsArgs,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Analyse a song: tempo, key, swing, sections, chords, drum habits, bass style
    Analyze {
        file: PathBuf,
        /// the song's own genre: the tempo is heard inside its range, which settles half or double; a song played
        /// outside it comes out at the tempo in the range its beats fit best, so name the genre it is in
        #[arg(short, long)]
        genre: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Hear how a recording is sung: the notes it means, how near each came, and the singer (where they sing sharp or
    /// flat, how widely their notes scatter, how fast they settle, their vibrato)
    Voice {
        file: PathBuf,
        /// the key it is sung in, which settles doubtful notes (default: no key, any note as likely as another)
        #[arg(short, long)]
        key: Option<String>,
        /// every note too, with where it was sung
        #[arg(long)]
        notes: bool,
        #[arg(long)]
        json: bool,
    },
    /// Tune a recording of one voice to the notes it means, as far as its singer needs, and write the tuned recording
    Tune {
        file: PathBuf,
        /// where to write it (default: beside it, its name with -tuned, as WAV)
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// the key it is sung in, which settles doubtful notes (default: any note)
        #[arg(short, long)]
        key: Option<String>,
        /// only these notes, in any octave ("C D E G A")
        #[arg(long)]
        notes: Option<String>,
        /// how much of the way to the notes, 0 to 1
        #[arg(long, default_value_t = 1.0)]
        strength: f32,
        /// how fast a note is brought onto its pitch after it starts, ms (0: at once, the hard-tuned sound)
        #[arg(long, default_value_t = 40.0)]
        speed: f32,
        /// the cents of the singer's own wandering around a note that stay
        #[arg(long, default_value_t = 10.0)]
        humanize: f32,
        /// how much of the vibrato stays, 0 to 1
        #[arg(long, default_value_t = 1.0)]
        vibrato: f32,
    },
    /// Rework a recording in a genre: all of it plays through, its voice and chords as they are without its drums
    /// and low end, in its own sections and on its chords, with the genre's drums and bass under it (--flip: a
    /// new song on its hook and pieces of it; --rebuild: the song itself, every part played on ludwie's sounds;
    /// --skeleton: a new song on its skeleton only, its tempo, key, form and chords)
    Remake {
        file: PathBuf,
        #[arg(short, long, default_value = "house")]
        genre: String,
        #[arg(short, long)]
        seed: Option<u64>,
        /// the tempo (default: the recording's, or double or half it when that is nearer the genre's range, half only
        /// where it holds its chords two bars; another stretches it)
        #[arg(long)]
        bpm: Option<f64>,
        /// write a new song on the recording's skeleton only (its tempo, key, form, chords, drum habits), none of its
        /// sound
        #[arg(long, conflicts_with = "flip")]
        skeleton: bool,
        /// flip it: a new song of the genre on its hook and passage after passage of it without its drums, its voice
        /// singing in them, its drums as the break and a flip of it in pieces from all over it
        #[arg(long)]
        flip: bool,
        /// rebuild it: the song itself, every part played on ludwie's sounds, so that each note can be changed: its
        /// drums struck as it strikes them, its bass and the rest as the notes the ears hear them play, in its own
        /// sections and on its chords, its voice kept on a track of its own and its melody written out
        #[arg(long, conflicts_with_all = ["flip", "skeleton"])]
        rebuild: bool,
        #[command(flatten)]
        ears: EarsArgs,
        #[arg(short, long, default_value = "out")]
        out: PathBuf,
    },
    /// Write a song in another genre, keeping the song: its form, chords and key, the recordings it plays, the notes
    /// written out on its parts, its lead's melody and its pattern tracks; the genre's drums, bass, parts, sounds,
    /// swing and mix play it (its tempo stays when recordings play in it, else moves to the nearest the genre plays)
    ChangeGenre {
        blueprint: PathBuf,
        /// the genre, or any number fused: trip_hop+idm, trip_hop+neo_soul+idm
        #[arg(short, long)]
        genre: String,
        #[arg(short, long)]
        seed: Option<u64>,
        #[command(flatten)]
        ears: EarsArgs,
        /// the folder to write it into (default: beside the song's, named after it and the genre)
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Chop a recording into bar loops and drum one-shots (added to the user library); --find pulls out moments
    /// matching a description ("a vocal chop", "a snare hit")
    Chop {
        file: PathBuf,
        #[arg(long, default_value_t = 2)]
        bars: usize,
        /// the recording's own genre: the tempo is heard inside its range, as `analyze --genre`
        #[arg(short, long)]
        genre: Option<String>,
        /// a description of sounds to find and cut out (repeatable)
        #[arg(long)]
        find: Vec<String>,
        /// how many trims per --find query
        #[arg(long, default_value_t = 3)]
        top: usize,
        #[arg(short, long, default_value = "out/chops")]
        out: PathBuf,
    },
    /// Sample a recording into a song: by default its best sung phrases, each sung whole on its beat grid and cleaned of
    /// its drums, fitted to the song's tempo and key, placed where they agree with its chords, and mixed as vocals; or,
    /// with --how, a passage of it as a verse or chorus, its voice chopped into an instrument, or a stab struck as a
    /// drum; or, with --kinds, the best piece of each kind, kept as its kind plays
    Sample {
        /// the recording to take the phrases from
        file: PathBuf,
        /// the song to sample them into (a blueprint.json or a folder written by make / save)
        #[arg(long)]
        on: PathBuf,
        /// how it goes in: phrases, vocals (its whole voice through the song, the song's sections following the
        /// recording's), passage (4 to 16 bars as a verse or chorus, the chords following it), chops (its voice cut in
        /// eighths and played in a new rhythm) or stabs (a syllable struck on a drum lane)
        #[arg(long, default_value = "phrases")]
        how: String,
        /// how many phrases (1 to 4)
        #[arg(long, default_value_t = 2)]
        count: usize,
        /// how long each phrase is, in bars: 1, 2, 4 or 8 (default: the fewest that hold it sung whole); a passage 4,
        /// 8 or 16 (default 8 where a section has room), a phrase to chop 1, 2 or 4 (default 2)
        #[arg(long)]
        bars: Option<u32>,
        /// what the ears listen for (default: "a person singing")
        #[arg(long)]
        find: Option<String>,
        /// a section to put the phrases in, by name or kind (repeatable; default: the sections that suit them)
        #[arg(long = "in")]
        sections: Vec<String>,
        /// how often each phrase comes round in its sections: once (from the start of each), 2, 4, 8 or 16 (once
        /// every so many bars) or through (all through each); default: as the song's genre and its sections suit
        #[arg(long)]
        every: Option<String>,
        /// the kinds of piece to sample, comma-separated: phrase, hook, passage, break, bass, stab (--count phrases and
        /// the best piece of each other kind; with --how chops, chopped onto pads); default: its phrases
        #[arg(long, value_delimiter = ',')]
        kinds: Vec<String>,
        /// the span of the recording to sample, chosen by hand: from --start to --end seconds into it, cut there and
        /// nowhere else on its own bar lines (a phrase silent outside it, a passage or a loop in the whole bars nearest
        /// it, a stab the sharpest hit in it); default: ludwie chooses
        #[arg(long, requires = "end")]
        start: Option<f64>,
        #[arg(long, requires = "start")]
        end: Option<f64>,
        #[command(flatten)]
        ears: EarsArgs,
        #[arg(short, long, default_value = "out")]
        out: PathBuf,
    },
    /// Re-render a blueprint (e.g. one you edited by hand)
    Render {
        blueprint: PathBuf,
        #[arg(long)]
        stems: bool,
        #[command(flatten)]
        ears: EarsArgs,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Export a song as WAV, AIFF, FLAC, Apple Lossless, MP3, AAC, Opus or Ogg Vorbis (`--list` shows them all), or a
    /// song folder as a .ludwie project file (`--format project`)
    Export {
        /// a song folder (its song.wav is the master) or any audio file
        song: Option<PathBuf>,
        /// format[:quality][@rate], repeated or comma-separated: mp3, mp3:192, mp3:v0, wav:16, flac, aac, opus:96; or
        /// project, the song itself as a project file to open in ludwie anywhere
        #[arg(short, long = "format", value_delimiter = ',')]
        formats: Vec<String>,
        /// the file to write with one format, or the folder for several (default: the song's own folder)
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// the title the files carry and are named after (default: the song's)
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        artist: Option<String>,
        #[arg(long)]
        album: Option<String>,
        /// list the formats, and say which this machine cannot write
        #[arg(long)]
        list: bool,
    },
    /// Check a song for release, and write a release kit: the WAVs and the cover a distributor takes, and the answers
    /// its form asks for. What you give is kept in the song's release.json for next time
    Publish {
        /// a rendered song's folder
        song: PathBuf,
        /// the cover: a square JPEG or PNG, 3000 × 3000
        #[arg(long)]
        artwork: Option<PathBuf>,
        #[command(flatten)]
        details: Box<ReleaseArgs>,
        /// check it, and write no kit
        #[arg(long)]
        check: bool,
        /// the kit's folder (default: release/ in the song's folder)
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// print the checks as JSON
        #[arg(long)]
        json: bool,
    },
    /// Write a project file's cover (.ludwie) as a PNG at most SIZE pixels on a side, for a file manager to show the
    /// file by; the thumbnailer ludwie installs on Linux runs it. A project without a cover writes nothing and fails
    Thumbnail {
        /// the project file (a path, or a file:// address)
        project: String,
        /// the PNG to write
        out: PathBuf,
        /// its largest side, in pixels
        #[arg(default_value_t = 256)]
        size: u32,
    },
    /// Judge an audio file (with the arrangement and theory checks when its project.json sits next to it)
    Judge {
        file: PathBuf,
        /// the genre it should be (default: the project's, or whatever it reads as)
        #[arg(short, long)]
        genre: Option<String>,
        #[command(flatten)]
        ears: EarsArgs,
        #[arg(long)]
        json: bool,
    },
    /// List the genre profiles by family, or those that answer a search, best first
    Genres {
        /// what to search them by: a name or another name, an era, a scene, an artist or a sound ("90s", "west
        /// coast", "r&b", "dusty")
        query: Vec<String>,
    },
    /// List the example songs, original songs in the style of the hits of each scene of the 1990s to the 2020s and
    /// classics in the public domain remade, or print one's script: `ludwie examples flashbulb > flashbulb.rhai`,
    /// then `ludwie script flashbulb.rhai`
    Examples {
        /// an example's name or title
        name: Option<String>,
    },
    /// Render every built-in drum voice, synth preset and transition effect to WAVs for auditioning
    Sounds {
        #[arg(short, long, default_value = "out/sounds")]
        out: PathBuf,
    },
    /// Run a ludwie script (Rhai + Strudel-style patterns; `ludwie reference` prints the language) and render
    /// the song it makes, or the song it edits with --on
    Script {
        /// the script file, or - for stdin
        file: PathBuf,
        /// edit this song (a blueprint.json or a folder written by make / save) instead of starting empty
        #[arg(long)]
        on: Option<PathBuf>,
        /// print the resulting song as a script instead of rendering it
        #[arg(long)]
        print: bool,
        #[command(flatten)]
        ears: EarsArgs,
        #[arg(short, long, default_value = "out")]
        out: PathBuf,
    },
    /// Print the script language reference
    Reference,
    /// Download the default sample packs (about 3.2 GB) and earshot's listening and stem models (about 1 GB)
    Setup {
        /// do not ask before downloading
        #[arg(short, long)]
        yes: bool,
        /// skip the sample packs
        #[arg(long)]
        no_packs: bool,
        /// skip earshot's models
        #[arg(long)]
        no_models: bool,
        /// also get the AudioSet tagger (for `judge --tags`, about 0.35 GB more)
        #[arg(long)]
        tags: bool,
    },
    /// Check this installation: web studio, sample packs, models, Apple Loops, ffmpeg, the port, assistants
    Doctor {
        #[arg(long, default_value_t = ludwie_server::DEFAULT_PORT, env = "LUDWIE_PORT")]
        port: u16,
    },
    /// Add ludwie to an assistant (Claude Desktop, Claude Code, Cursor, Codex): its MCP configuration and the
    /// skills that teach it ludwie; or print them for another
    Connect {
        #[arg(value_enum)]
        client: connect::Client,
        /// connect over HTTP to a running studio instead of letting the client start ludwie
        #[arg(long)]
        http: bool,
        /// remove ludwie (and its skills) from that client instead
        #[arg(long)]
        remove: bool,
        /// connect the MCP server only, without the skills
        #[arg(long)]
        no_skills: bool,
        #[arg(long, default_value_t = ludwie_server::DEFAULT_PORT, env = "LUDWIE_PORT")]
        port: u16,
    },
    /// Update ludwie to the latest release, the way it was installed (the Mac app, an AppImage, the install script,
    /// the Windows installer); packages and builds say how they update instead
    Update {
        /// only say whether there is a newer release
        #[arg(long)]
        check: bool,
        /// do not ask before installing it
        #[arg(short, long)]
        yes: bool,
        /// whether the studio looks for updates once a day and downloads them in the background (on by default)
        #[arg(long, value_enum)]
        auto: Option<OnOff>,
    },
    /// Samples from free online libraries (Freesound and Wikimedia Commons through Openverse, Commons, ccMixter),
    /// kept only when their licence lets you publish music made with them, credited in every song that plays them
    Samples {
        #[command(subcommand)]
        cmd: SamplesCmd,
    },
    /// Anonymous usage statistics: off until you turn them on; with no answer, shows them and exactly what is sent
    Telemetry {
        #[arg(value_enum)]
        answer: Option<OnOff>,
    },
    /// Write the skills that teach AI assistants ludwie (a folder with a SKILL.md each, and zips of them for the
    /// Claude apps); `ludwie connect` installs them for Claude Code, Cursor and Codex
    Skills {
        /// the folder to write them into
        #[arg(short, long, default_value = "ludwie-skills")]
        out: PathBuf,
    },
    /// Open the studio: the native app with the engine inside (also serves the web UI and MCP on --port)
    Studio {
        #[command(flatten)]
        app: AppArgs,
        /// a song to open in it: a project file (.ludwie), or a song's blueprint (.json) or script (.rhai), as a
        /// project double-clicked on Windows and Linux opens
        file: Option<PathBuf>,
    },
    /// Run the engine as a server: the web UI at http://127.0.0.1:PORT, the HTTP API, and MCP at /mcp
    Serve {
        #[command(flatten)]
        app: AppArgs,
        /// address to listen on (0.0.0.0 for the LAN, with --public). Any address but loopback requires a token
        /// (without --token, ludwie makes one and prints it) and limits file access, as --public does
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        /// answer requests for any host name (behind a tunnel or on a LAN). Without --token, ludwie makes a random
        /// token and prints it
        #[arg(long)]
        public: bool,
        /// require this token on every request (Authorization: Bearer, or ?token= once in the browser); a blank one
        /// counts as none
        #[arg(long, env = "LUDWIE_TOKEN")]
        token: Option<String>,
        /// a folder commands and scripts may read and write, besides ~/Music/ludwie, ludwie's caches and the sound
        /// libraries (repeatable). With --public or --host beyond loopback, or once one is given, file access is
        /// limited to these folders
        #[arg(long = "files", value_name = "DIR")]
        files: Vec<PathBuf>,
    },
    /// MCP over stdin/stdout for assistants (Claude Desktop, Claude Code, Cursor, ...): drives the ludwie app
    /// running on --port, or runs a session of its own (with the web UI on --port) when none is running
    Mcp {
        #[command(flatten)]
        app: AppArgs,
        /// a ludwie app elsewhere (default: the one on --port, if running)
        #[arg(long)]
        url: Option<String>,
        #[arg(long, env = "LUDWIE_TOKEN")]
        token: Option<String>,
    },
}

#[derive(clap::Args, Clone)]
pub(crate) struct AppArgs {
    #[arg(long, default_value_t = ludwie_server::DEFAULT_PORT, env = "LUDWIE_PORT")]
    pub(crate) port: u16,
    /// judge without earshot's models (meters and theory only)
    #[arg(long)]
    pub(crate) no_ears: bool,
    #[command(flatten)]
    pub(crate) sound: SoundArgs,
    /// render only when asked (by default every change is rendered and judged)
    #[arg(long)]
    pub(crate) no_auto_render: bool,
    /// the built web studio (default: the one installed with ludwie, or crates/ludwie-ui/dist in a source checkout)
    #[arg(long, env = "LUDWIE_WEB")]
    pub(crate) web: Option<PathBuf>,
}

/// a song's complexity, from 0 to 1
fn complexity(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(c) if (0.0..=1.0).contains(&c) => Ok(c),
        _ => Err(format!("a complexity is from 0 (sparse) to 1 (layered), not {s}")),
    }
}

impl AppArgs {
    pub(crate) fn app(&self) -> std::sync::Arc<ludwie_server::App> {
        self.app_with(None)
    }

    pub(crate) fn app_with(&self, file_roots: Option<Vec<PathBuf>>) -> std::sync::Arc<ludwie_server::App> {
        if self.sound.synth_only {
            ludwie_packs::set_disabled(true);
        }
        let app = ludwie_server::App::new(ludwie_server::Settings {
            library: self.sound.library_on(),
            ears: !self.no_ears,
            auto_render: !self.no_auto_render,
            file_roots,
            voice: Some(ludwie::config::settings_dir().join("voice.json")),
            samples: !self.sound.synth_only,
            gather: self.sound.gathers(),
            songs: None,
            render: Default::default(),
        });
        // a copy of the song against a crash, and one a crash left offered (design 0026)
        app.start_recovery();
        app
    }

    pub(crate) fn web(&self) -> Option<PathBuf> {
        web_dir(self.web.clone())
    }
}

/// the built web UI: --web, an install's share/ludwie/web (share/claudius/web in a folder installed before the
/// rename, design 0031), the Mac app's Resources/web, or this checkout's crates/ludwie-ui/dist
pub(crate) fn web_dir(explicit: Option<PathBuf>) -> Option<PathBuf> {
    explicit.or_else(|| {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|e| e.canonicalize().ok())
            .and_then(|e| e.parent().map(PathBuf::from));
        let installed = exe_dir.as_ref().map(|d| d.join("../share/ludwie/web"));
        let before = exe_dir.as_ref().map(|d| d.join("../share/claudius/web"));
        let app = exe_dir.as_ref().map(|d| d.join("../Resources/web"));
        let beside = exe_dir.as_ref().map(|d| d.join("web"));
        let checkout = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ludwie-ui/dist"));
        [installed, before, app, beside, checkout]
            .into_iter()
            .flatten()
            .find(|d| d.join("index.html").exists())
            .map(|d| d.canonicalize().unwrap_or(d))
    })
}

/// where sounds may come from
#[derive(clap::Args, Clone, Default)]
pub(crate) struct SoundArgs {
    /// synthesize every sound: no sample packs, Apple Loops or user library
    #[arg(long)]
    pub(crate) synth_only: bool,
    /// leave out Apple Loops and your own library; the sample packs still play
    #[arg(long)]
    pub(crate) no_library: bool,
    /// download no samples: a genre built on samples plays what was gathered before, or plays without them
    #[arg(long)]
    pub(crate) offline: bool,
}

impl SoundArgs {
    pub(crate) fn library_on(&self) -> bool {
        !self.synth_only && !self.no_library
    }

    /// the Apple Loops and user library unless it is left out (and the packs too, with --synth-only)
    pub(crate) fn library(&self) -> Result<Option<Library>> {
        if self.synth_only {
            ludwie_packs::set_disabled(true);
        }
        if !self.library_on() {
            return Ok(None);
        }
        open_library()
    }

    /// what a song is made with: the library, and for a song built on samples without it (--no-library, or no Apple
    /// Loops or folders), the samples gathered for it, which are neither; none of it with --synth-only
    pub(crate) fn library_for(&self, sampled: bool) -> Result<Option<Library>> {
        let lib = self.library()?;
        Ok(match lib {
            None if sampled && !self.synth_only => Some(Library::prepared_only()),
            lib => lib,
        })
    }

    /// whether a genre built on samples gathers them before a song is made
    pub(crate) fn gathers(&self) -> bool {
        !self.synth_only && !self.offline
    }
}

/// what stores ask about a release; each replaces what the song's release.json says
#[derive(clap::Args, Clone, Default)]
pub(crate) struct ReleaseArgs {
    /// the artist the song comes out under
    #[arg(long)]
    pub(crate) artist: Option<String>,
    /// the title (default: the song's)
    #[arg(long)]
    pub(crate) title: Option<String>,
    /// a version of the song, such as "Extended Mix" or "Radio Edit"
    #[arg(long)]
    pub(crate) version: Option<String>,
    /// a featured artist (repeatable)
    #[arg(long)]
    pub(crate) featuring: Vec<String>,
    /// the album or EP it is on (without one, it is a single)
    #[arg(long)]
    pub(crate) album: Option<String>,
    /// the store genre (default: the song's, as stores list it)
    #[arg(long)]
    pub(crate) genre: Option<String>,
    #[arg(long)]
    pub(crate) subgenre: Option<String>,
    /// the release date, YYYY-MM-DD
    #[arg(long)]
    pub(crate) date: Option<String>,
    /// the record label (default: the artist)
    #[arg(long)]
    pub(crate) label: Option<String>,
    /// a songwriter's full legal name (repeatable)
    #[arg(long = "writer")]
    pub(crate) writers: Vec<String>,
    /// a producer (repeatable)
    #[arg(long = "producer")]
    pub(crate) producers: Vec<String>,
    /// who owns the recording and the composition, for the ℗ and © lines (default: the artist)
    #[arg(long)]
    pub(crate) owner: Option<String>,
    /// the ISRC, if you have one (the distributor assigns one otherwise)
    #[arg(long)]
    pub(crate) isrc: Option<String>,
    /// the UPC, if you have one (the distributor assigns one otherwise)
    #[arg(long)]
    pub(crate) upc: Option<String>,
    /// the lyrics are explicit (--explicit false takes it back)
    #[arg(long, num_args = 0..=1, default_missing_value = "true")]
    pub(crate) explicit: Option<bool>,
    /// how the song was made, which distributors ask: written (by you), assisted (an assistant or ludwie's
    /// generator wrote some of it) or generated (they wrote it)
    #[arg(long)]
    pub(crate) made: Option<String>,
}

/// the Apple Loops and user library, when there is one
pub(crate) fn open_library() -> Result<Option<Library>> {
    Ok(Some(Library::open()?).filter(|l| !l.is_empty()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum OnOff {
    On,
    Off,
}

#[derive(Subcommand)]
pub(crate) enum SamplesCmd {
    /// Search the libraries: a description such as "drum break", "vinyl crackle" or "cinematic strings"
    Search {
        query: String,
        /// a library to ask: openverse, commons or ccmixter (repeatable; default: all of them)
        #[arg(long = "source")]
        sources: Vec<String>,
        /// how many sounds at most
        #[arg(long, default_value_t = 12)]
        limit: usize,
        #[command(flatten)]
        licences: LicenceArgs,
        /// print the results as JSON
        #[arg(long)]
        json: bool,
    },
    /// Download a sound a search found, by its id (`freesound:629052`), into the samples folder with its credit
    Get {
        id: String,
        #[command(flatten)]
        licences: LicenceArgs,
    },
    /// List the downloaded sounds, with their licences
    List,
    /// Gather what a genre's songs built on samples play (its breaks, phrases and textures): search, download, cut on
    /// the beat grid, and with the ears keep the ones that sound like the genre, until it has as many as it keeps
    Gather {
        genre: String,
        /// search for the phrases with these words of your own ("70s soul"), for songs that ask for them
        #[arg(long, value_name = "WORDS")]
        search: Option<String>,
        #[command(flatten)]
        licences: LicenceArgs,
        #[command(flatten)]
        ears: EarsArgs,
    },
}

/// licences a search or download keeps beyond CC0, an author's public domain mark and CC BY
#[derive(clap::Args, Clone, Default)]
pub(crate) struct LicenceArgs {
    /// also old recordings in the public domain by age: free in the United States, but a tune on them may still be
    /// protected where copyright lasts 70 years after the composer's death
    #[arg(long)]
    pub(crate) us_public_domain: bool,
    /// also share-alike sounds (CC BY-SA): the music made with them must carry the same licence
    #[arg(long)]
    pub(crate) share_alike: bool,
}

impl LicenceArgs {
    pub(crate) fn policy(&self) -> ludwie_packs::online::Policy {
        ludwie_packs::online::Policy { us_public_domain: self.us_public_domain, share_alike: self.share_alike }
    }
}
