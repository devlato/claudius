//! A copy of the open song while it has changes its project's folder does not have yet (design 0026): written every
//! two minutes into a folder of its own under `.recovery` in the songs folder, never over the project, and taken away once the song is
//! saved. Each session holds a lock on its copy's folder while it runs, so a copy whose lock is free was left by a
//! session that ended without saving (a crash): the next session offers it once, and keeps or throws it away as the
//! person says.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ludwie::model::Blueprint;
use ludwie_api::RecoveryView;
use serde_json::{Value, json};

/// how often a song with changes not saved is copied
pub(super) const EVERY: Duration = Duration::from_secs(120);

/// the folder of every session's copy in the songs folder `songs`
fn all(songs: &Path) -> PathBuf {
    songs.join(".recovery")
}

/// A session's copy: its folder, and the lock it holds on it while it runs (released when the session ends, however
/// it ends).
pub(super) struct Copy {
    dir: PathBuf,
    _lock: File,
    /// held while the copy is written or taken away, so that a save's clearing and the timer's copy never cross
    held: std::sync::Mutex<()>,
}

impl Copy {
    /// this session's copy in the songs folder `songs`, its folder (named for the process and the moment, so that no
    /// other session's, even one whose process had the same number, is it) made and locked
    pub(super) fn open(songs: &Path) -> Option<Copy> {
        let started = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = all(songs).join(format!("{}-{started}", std::process::id()));
        std::fs::create_dir_all(&dir).ok()?;
        let lock = File::create(dir.join("lock")).ok()?;
        lock.try_lock().ok()?;
        Some(Copy { dir, _lock: lock, held: std::sync::Mutex::new(()) })
    }

    /// the copy held while it is written or taken away (`write`, `clear`): what decides either is read while it is held
    pub(super) fn hold(&self) -> std::sync::MutexGuard<'_, ()> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// the song `bp` as it is now, with its `history` and the project's folder it belongs to, copied
    pub(super) fn write(&self, bp: &Blueprint, history: &str, folder: Option<&Path>) -> anyhow::Result<()> {
        use ludwie::config::write_whole;
        write_whole(&self.dir.join("blueprint.json"), |p| Ok(std::fs::write(p, bp.to_json())?))?;
        write_whole(&self.dir.join("history.jsonl"), |p| Ok(std::fs::write(p, history)?))?;
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let about = json!({
            "ludwie_recovery": 1,
            "title": bp.title,
            "at": at,
            "folder": folder.map(|f| f.display().to_string()),
        });
        write_whole(&self.dir.join("recovery.json"), |p| Ok(std::fs::write(p, about.to_string() + "\n")?))
    }

    /// the copy taken away: the song is saved, or its changes were let go of
    pub(super) fn clear(&self) {
        for file in ["blueprint.json", "history.jsonl", "recovery.json"] {
            let _ = std::fs::remove_file(self.dir.join(file));
        }
    }
}

/// what a copy's `recovery.json` says of it
fn about(dir: &Path) -> Option<RecoveryView> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("recovery.json")).ok()?).ok()?;
    dir.join("blueprint.json").is_file().then(|| RecoveryView {
        title: v["title"].as_str().unwrap_or_default().to_string(),
        at: v["at"].as_u64().unwrap_or(0),
        folder: v["folder"].as_str().map(str::to_string),
        copy: dir.display().to_string(),
    })
}

/// The newest copy in the songs folder `songs` that a session left without saving: one whose lock no session holds,
/// with its lock, held now by whoever offers it, so that no other session offers it too or throws it away meanwhile
/// (released when dropped). The copies of sessions that ended with nothing to keep (an empty folder) are taken away.
pub(super) fn left(songs: &Path) -> Option<(RecoveryView, File)> {
    let mut found: Vec<(RecoveryView, File)> = Vec::new();
    for entry in std::fs::read_dir(all(songs)).ok()?.flatten() {
        let dir = entry.path();
        let Ok(lock) = File::options().write(true).open(dir.join("lock")) else { continue };
        // held by a session that runs: not left
        if lock.try_lock().is_err() {
            continue;
        }
        match about(&dir) {
            Some(a) => found.push((a, lock)),
            None => {
                drop(lock);
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
    }
    found.into_iter().max_by_key(|(a, _)| a.at)
}

/// the song a copy holds, with its history
pub(super) fn song(copy: &Path) -> Option<(Blueprint, String)> {
    let bp = Blueprint::from_json(&std::fs::read_to_string(copy.join("blueprint.json")).ok()?).ok()?;
    Some((bp, std::fs::read_to_string(copy.join("history.jsonl")).unwrap_or_default()))
}

/// a copy left by another session taken away, once kept or thrown away
pub(super) fn discard(copy: &Path) {
    let _ = std::fs::remove_dir_all(copy);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_is_offered_only_once_its_session_has_ended() {
        let songs = std::env::temp_dir().join(format!("ludwie-recover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&songs);
        let mut bp = ludwie::compose::generate(
            &ludwie::genres::get("house").unwrap(),
            2,
            &ludwie::compose::Options::default(),
            None,
        );
        bp.title = "Glass Garden".into();
        let copy = Copy::open(&songs).unwrap();
        copy.write(&bp, "", Some(Path::new("/somewhere/glass-garden"))).unwrap();
        assert!(left(&songs).is_none(), "a session that runs holds its copy");
        drop(copy);
        let (offer, held) = left(&songs).expect("left by a session that ended");
        assert!(left(&songs).is_none(), "a copy on offer is held by the session that offers it");
        drop(held);
        assert_eq!((offer.title.as_str(), offer.folder.as_deref()), ("Glass Garden", Some("/somewhere/glass-garden")));
        assert_eq!(song(Path::new(&offer.copy)).unwrap().0.title, "Glass Garden");
        discard(Path::new(&offer.copy));
        assert!(left(&songs).is_none());
        // a session that saved, or had nothing to keep, leaves nothing to offer, and its folder goes
        let copy = Copy::open(&songs).unwrap();
        copy.write(&bp, "", None).unwrap();
        copy.clear();
        drop(copy);
        assert!(left(&songs).is_none());
        assert_eq!(std::fs::read_dir(all(&songs)).unwrap().count(), 0, "its folder taken away");
        let _ = std::fs::remove_dir_all(&songs);
    }
}
