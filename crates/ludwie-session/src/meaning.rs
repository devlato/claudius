//! The embedding model the command palette finds actions by meaning with (`ludwie_intent`), held once for the process
//! with the actions and the example requests embedded. It is read from ludwie's cache, and when it is not there yet,
//! downloaded there once in the background (its pinned revision on Hugging Face, each file checked against its hash)
//! and kept as ludwie's own smaller file. Until it is there, actions are found by name, and requests read by their
//! words.

use std::sync::{Arc, LazyLock, RwLock};

use ludwie_intent::model::POTION;
use ludwie_intent::{Asker, Finder, Model, catalogue::ENTRIES};

/// what ludwie's own file of the model is named after (`<name>.clde`)
pub const NAME: &str = POTION.name;

/// The model once it is there, the palette's actions, found by meaning once it is, and requests, read by meaning too
/// once it is.
#[derive(Clone)]
pub struct Held {
    pub model: Option<Arc<Model>>,
    pub finder: Arc<Finder>,
    pub asker: Arc<Asker>,
}

/// the model, and the palette's actions and example requests embedded with it once, as it came
static HELD: RwLock<Option<Held>> = RwLock::new(None);

/// the actions and the requests as they are found and read without the model
static BY_WORDS: LazyLock<Held> = LazyLock::new(|| Held {
    model: None,
    finder: Arc::new(Finder::new(ENTRIES, None)),
    asker: Arc::new(Asker::new(None)),
});

/// what finds actions and reads requests: by meaning once the model is there, by their words until it is
pub fn held() -> Held {
    HELD.read().ok().and_then(|h| h.clone()).unwrap_or_else(|| BY_WORDS.clone())
}

/// whether the model is there
pub fn ready() -> bool {
    HELD.read().is_ok_and(|h| h.is_some())
}

fn hold(model: Model) {
    let (finder, asker) = (Finder::new(ENTRIES, Some(&model)), Asker::new(Some(&model)));
    if let Ok(mut h) = HELD.write() {
        *h = Some(Held { model: Some(Arc::new(model)), finder: Arc::new(finder), asker: Arc::new(asker) });
    }
}

/// The model from ludwie's own file of it (`Model::to_bytes`), as a page that fetched it hands it over.
pub fn provide(bytes: &[u8]) -> Result<(), String> {
    hold(Model::from_bytes(bytes)?);
    Ok(())
}

/// Reads the model from ludwie's cache, or downloads it there, in the background; once a process. The palette asks
/// for it, which lets the request model download too, once the readings first read nothing of a request.
#[cfg(not(target_arch = "wasm32"))]
pub fn fetch_in_background() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    model::ALLOWED.store(true, std::sync::atomic::Ordering::Relaxed);
    STARTED.call_once(|| {
        std::thread::spawn(|| {
            if let Err(why) = load_or_fetch() {
                eprintln!("ludwie: the palette finds actions by name only for now: {why}");
            }
        });
    });
}

/// the model from the cache, or downloaded and kept there
#[cfg(not(target_arch = "wasm32"))]
fn load_or_fetch() -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let dir = ludwie::config::cache_dir("models");
    let own = dir.join(format!("{NAME}.clde"));
    if let Ok(bytes) = std::fs::read(&own)
        && provide(&bytes).is_ok()
    {
        return Ok(());
    }
    let downloads = dir.join(NAME);
    std::fs::create_dir_all(&downloads).map_err(|e| format!("cannot make {}: {e}", downloads.display()))?;
    for &(file, size, sha) in POTION.files {
        let dest = downloads.join(file);
        ludwie_packs::download_file(&POTION.url(file), &dest, size, false).map_err(|e| format!("{file}: {e:#}"))?;
        let bytes = std::fs::read(&dest).map_err(|e| format!("{file}: {e}"))?;
        let got: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if got != sha {
            let _ = std::fs::remove_file(&dest);
            return Err(format!("{file} is not the file ludwie was checked with (SHA-256 {got})"));
        }
    }
    let read = |file: &str| std::fs::read(downloads.join(file)).map_err(|e| format!("{file}: {e}"));
    let vocab = String::from_utf8(read("vocab.txt")?).map_err(|_| "vocab.txt is not text".to_string())?;
    let model = Model::from_model2vec(&read("model.safetensors")?, &vocab)?;
    std::fs::write(&own, model.to_bytes()).map_err(|e| format!("cannot write {}: {e}", own.display()))?;
    let _ = std::fs::remove_dir_all(&downloads);
    hold(model);
    Ok(())
}

/// The file of a model of one file, from ludwie's cache, or downloaded there from its pinned revision: checked
/// against its size and SHA-256 either way, and a download that is not the file ludwie was checked with deleted.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn cached(source: &ludwie_intent::model::Source) -> Result<Vec<u8>, String> {
    cached_file(source, *source.files.first().ok_or("no file")?)
}

/// One file of a model (`entry`: its name, size and SHA-256), as `cached` reads the one file of a model of one, kept
/// in a folder of the model's own (`<name>/`) when it has more than one.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn cached_file(
    source: &ludwie_intent::model::Source,
    (file, size, sha): (&str, u64, &str),
) -> Result<Vec<u8>, String> {
    use sha2::{Digest, Sha256};
    let dir = ludwie::config::cache_dir("models");
    let dest = if source.files.len() > 1 { dir.join(source.name).join(file) } else { dir.join(file) };
    let good = |bytes: &[u8]| {
        bytes.len() as u64 == size
            && Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect::<String>() == sha
    };
    if let Ok(b) = std::fs::read(&dest)
        && good(&b)
    {
        return Ok(b);
    }
    if let Some(d) = dest.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("cannot make {}: {e}", d.display()))?;
    }
    ludwie_packs::download_file(&source.url(file), &dest, size, false).map_err(|e| format!("{file}: {e:#}"))?;
    let b = std::fs::read(&dest).map_err(|e| format!("{file}: {e}"))?;
    if !good(&b) {
        let _ = std::fs::remove_file(&dest);
        return Err(format!("{file} is not the file ludwie was checked with"));
    }
    Ok(b)
}

/// What the small model on the device read of a request: what it calls, or that it calls nothing it can read; that it
/// said outright that the words ask for no change (`teach::says_none`); that it is reading it still; or that there is
/// no model to read it (it has not downloaded, or this build has none).
#[derive(Clone, Debug, PartialEq)]
pub enum Read {
    Done(Option<ludwie_intent::teach::Call>),
    SaidNone,
    Reading,
    NoModel,
}

/// The request model on the device, on a thread of its own, with a pool of threads of its own, so that it never takes
/// the audio's: Needle 3 (`ludwie_intent::needle`, 35 MB). Taught in full (`needle::TAUGHT`, its own container with
/// adapters of nothing beside it, once it clears the bar of design 0014; or from a folder of a person's own,
/// `LUDWIE_REQUEST_MODEL`: `needle.cact` and `adapters.safetensors`), it reads every request first; otherwise, the
/// container Cactus ships with ludwie's adapters reads what the readings read nothing of. It downloads once into
/// ludwie's cache, each file checked against its size and hash, and reads the latest request it is asked about, one
/// at a time, keeping what it read. A model taught with other tools than this ludwie's is refused.
#[cfg(not(target_arch = "wasm32"))]
mod model {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Condvar, Mutex};

    use ludwie_intent::needle::{ADAPTERS, Adapters, NEEDLE3, Needle, TAUGHT, fingerprint};
    use ludwie_intent::teach::{TOOLS, read, says_none};

    use super::Read;

    #[derive(Default)]
    struct Shared {
        /// the model could not be had (it did not download, or would not load), and is not tried again
        gone: bool,
        /// the latest request asked about, which it reads next, once it is there the first time
        wanted: Option<String>,
        /// what it read, request by request
        read: HashMap<String, Read>,
    }

    static SHARED: Mutex<Option<Shared>> = Mutex::new(None);
    static WAKE: Condvar = Condvar::new();

    /// whether the palette has been asked (`fetch_in_background`), without which the model is never downloaded
    pub static ALLOWED: AtomicBool = AtomicBool::new(false);

    /// the folder Needle taught in full is read from when ludwie's own is not downloaded: one a person points to
    fn own_folder() -> Option<PathBuf> {
        std::env::var_os("LUDWIE_REQUEST_MODEL").map(PathBuf::from).filter(|d| d.join("needle.cact").is_file())
    }

    /// Whether the model reads first: Needle taught in full, which clears the bar of design 0014, when it is there or
    /// can be had.
    pub fn first() -> bool {
        own_folder().is_some() || TAUGHT.is_some()
    }

    /// What the model read of `query`, asking it to when it has not; it downloads the first time it is asked.
    pub fn read_of(query: &str) -> Read {
        if !ALLOWED.load(Ordering::Relaxed) {
            return Read::NoModel;
        }
        let mut guard = SHARED.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = Some(Shared::default());
            std::thread::spawn(run);
        }
        let shared = guard.as_mut().expect("just made");
        if let Some(got) = shared.read.get(query) {
            return got.clone();
        }
        if shared.gone {
            return Read::NoModel;
        }
        shared.wanted = Some(query.to_string());
        WAKE.notify_one();
        Read::Reading
    }

    fn run() {
        // a few threads of its own: on a laptop's cores beside the audio, a request is read in a fraction of a second
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4);
        let pool = match rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(|i| format!("ludwie-request-model-{i}"))
            .build()
        {
            Ok(p) => p,
            Err(e) => return gone(&format!("no threads for it: {e}")),
        };
        pool.install(|| {
            let mut needle = match load() {
                Ok(r) => r,
                Err(why) => return gone(&why),
            };
            // the tools are read once, before the first request is
            needle.complete("hello", TOOLS, 1);
            loop {
                let query = {
                    let mut guard = SHARED.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        // the palette asks again about the request being read until it has been: one read is enough
                        if let Some(s) = guard.as_mut()
                            && let Some(q) = s.wanted.take()
                            && !s.read.contains_key(&q)
                        {
                            break q;
                        }
                        guard = WAKE.wait(guard).unwrap_or_else(|e| e.into_inner());
                    }
                };
                let text = needle.complete(&query, TOOLS, 120);
                let got = if says_none(&text) { Read::SaidNone } else { Read::Done(read(&query, &text)) };
                if let Some(s) = SHARED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                    if s.read.len() > 512 {
                        s.read.clear();
                    }
                    s.read.insert(query, got);
                }
            }
        });
    }

    fn gone(why: &str) {
        eprintln!("ludwie: requests the readings cannot read stay unread for now: {why}");
        if let Some(s) = SHARED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            s.gone = true;
        }
    }

    /// Needle taught in full from a person's own folder or ludwie's cache (downloaded and kept there), or else the
    /// container Cactus ships with ludwie's adapters; each at the depth its adapters were taught at.
    fn load() -> Result<Box<Needle>, String> {
        let (model, adapters) = if let Some(dir) = own_folder() {
            let read = |f: &str| std::fs::read(dir.join(f)).map_err(|e| format!("{}: {e}", dir.join(f).display()));
            (read("needle.cact")?, read("adapters.safetensors")?)
        } else if let Some(source) = &TAUGHT {
            let file = |f: &str| {
                let entry = source.files.iter().find(|e| e.0 == f).ok_or(format!("no {f} in {}", source.repo))?;
                super::cached_file(source, *entry)
            };
            (file("needle.cact")?, file("adapters.safetensors")?)
        } else {
            (super::cached(&NEEDLE3)?, ADAPTERS.to_vec())
        };
        let adapters = Adapters::from_safetensors(adapters)?;
        if adapters.tools != fingerprint(TOOLS) {
            return Err("the request model was taught with other tools than this ludwie's".into());
        }
        let mut needle = Needle::from_bytes(model, adapters.depth)?;
        needle.adapt(adapters)?;
        Ok(Box::new(needle))
    }
}

/// What the small model read of a request the readings read nothing of and a question the rules answer nothing for:
/// a change as `answer`'s proposals, each marked as the model's, or a question (`ask`) answered from the song as
/// `ludwie_intent::tell` answers the question the call says again; that the words ask for no change, which stands
/// where the model reads first (`Answer::none`: the readings' proposals and the rules' answer go); or that it is
/// reading still, for the palette to ask again. A word alone is an action's name, not a request, and is left to the
/// actions.
pub fn ask_model(answer: &mut ludwie_intent::Answer, state: &ludwie_api::State, asker: &Asker) {
    let Some(q) = answer.for_the_model(model_first()).map(str::to_string) else { return };
    match model_read(&q) {
        Read::Done(Some(call)) => answer.take(&call, state, asker),
        // asked only of words the readings and the rules made nothing of, unless it reads first: either way its "no
        // change" leaves nothing of theirs
        Read::SaidNone => answer.none(),
        Read::Reading => answer.reading = true,
        Read::Done(None) | Read::NoModel => {}
    }
}

/// Whether the request model reads every request first (Needle taught in full, which clears the bar of design 0014),
/// or only those the readings read nothing of (Cactus's container with ludwie's adapters).
pub fn model_first() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    return model::first();
    #[cfg(target_arch = "wasm32")]
    false
}

/// What the small model on the device read of `query`, asking it to when it has not (see `Read`).
pub fn model_read(query: &str) -> Read {
    #[cfg(not(target_arch = "wasm32"))]
    return model::read_of(query);
    #[cfg(target_arch = "wasm32")]
    {
        let _ = query;
        Read::NoModel
    }
}

#[cfg(test)]
mod tests {
    use ludwie_api::{Done, State};

    use crate::host::Host;

    #[test]
    fn until_the_model_is_there_actions_are_found_by_name_and_a_broken_one_is_refused() {
        let none = State::default();
        let answer = Host::find("mixer", 3, &none);
        assert_eq!(
            (answer.query.as_str(), answer.found[0].id.as_str(), answer.by_meaning),
            ("mixer", "tab:mixer", false)
        );
        let all = ludwie_intent::catalogue::ENTRIES.len();
        assert_eq!(Host::find("", all, &none).found.len(), all, "nothing typed: all of them");
        assert!(super::provide(b"CLDE but not a model").is_err());
        assert!(!Host::find("mixer", 3, &none).by_meaning);
    }

    #[test]
    fn the_changes_the_song_can_go_back_to_before_are_found_too() {
        let done = |id: &str, label: &str, said: &str, can_go_back| Done {
            id: id.into(),
            kind: "edit".into(),
            label: label.into(),
            said: said.into(),
            at: 0,
            can_go_back,
        };
        let history = vec![
            done("3@a", "tempo 128", "bpm 124 to 128", true),
            done("2@a", "track whistle", "added the whistle track (lead), playing the synth whistle", true),
            done("1@a", "track whistles", "added the whistles track", false),
        ];
        let state = State { history, ..State::default() };
        let answer = Host::find("go back to before we added the whistles", 12, &state);
        let ids: Vec<&str> = answer.done.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, ["2@a"], "only what go_back can reach: {:?}", answer.done);
        assert_eq!(answer.done[0].name, "track whistle");
        let back: Vec<&str> = answer.proposed.iter().map(|p| p.said.as_str()).collect();
        assert_eq!(back, ["Go back to before track whistle"], "and asked to: a proposal to: {:?}", answer.proposed);
    }
}
