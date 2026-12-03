//! The projects worked on most recently (design 0026): the folders songs were saved to or opened from, newest first, kept
//! in the songs folder as `.recent.json` (a file any later ludwie reads, design 0016: a line that does not read is
//! skipped, and a file that does not read is no list), and described for the studio's first screen from each folder's
//! song. A folder that holds no song any more drops off what is described.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ludwie_api::RecentProject;
use serde_json::{Value, json};

/// how many folders the list keeps, and how many projects the state describes
const KEPT: usize = 20;
const SHOWN: usize = 10;

/// the list's file in the songs folder `songs`
fn file(songs: &Path) -> PathBuf {
    songs.join(".recent.json")
}

/// the folders of the songs folder `songs`'s list, newest first, each with when it was worked on (seconds since 1970)
fn read(songs: &Path) -> Vec<(PathBuf, u64)> {
    let text = std::fs::read_to_string(file(songs)).unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let projects = v["projects"].as_array().cloned().unwrap_or_default();
    projects
        .iter()
        .filter_map(|p| Some((PathBuf::from(p["folder"].as_str()?), p["at"].as_u64().unwrap_or(0))))
        .collect()
}

/// `folder` worked on now: first in the list of the songs folder `songs`, once, the list at most `KEPT` long
pub(super) fn touch(songs: &Path, folder: &Path) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut list: Vec<(PathBuf, u64)> = read(songs).into_iter().filter(|(f, _)| f != folder).collect();
    list.insert(0, (folder.to_path_buf(), now));
    list.truncate(KEPT);
    let projects: Vec<Value> =
        list.iter().map(|(f, at)| json!({"folder": f.display().to_string(), "at": at})).collect();
    let text = json!({"ludwie_recent": 1, "projects": projects}).to_string() + "\n";
    let _ = ludwie::config::write_whole(&file(songs), |p| Ok(std::fs::write(p, text)?));
}

/// the projects of the songs folder `songs`'s list whose folders hold a song still, each by its song's title, genre and
/// length: newest first, at most `SHOWN`
pub(super) fn described(songs: &Path) -> Vec<RecentProject> {
    read(songs)
        .into_iter()
        .filter_map(|(folder, at)| {
            let text = std::fs::read_to_string(folder.join("blueprint.json")).ok()?;
            let bp = ludwie::model::Blueprint::from_json(&text).ok()?;
            Some(RecentProject {
                folder: folder.display().to_string(),
                title: bp.title.clone(),
                genre: bp.genre.clone(),
                seconds: bp.secs(),
                at,
            })
        })
        .take(SHOWN)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(dir: &Path, title: &str) {
        let mut bp = ludwie::compose::generate(
            &ludwie::genres::get("house").unwrap(),
            1,
            &ludwie::compose::Options::default(),
            None,
        );
        bp.title = title.into();
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("blueprint.json"), bp.to_json()).unwrap();
    }

    #[test]
    fn the_list_puts_the_latest_first_once_and_describes_only_folders_that_hold_a_song() {
        let songs = std::env::temp_dir().join(format!("ludwie-recent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&songs);
        let (a, b, gone) = (songs.join("a"), songs.join("b"), songs.join("gone"));
        song(&a, "First Light");
        song(&b, "Night Drive");
        assert!(described(&songs).is_empty(), "no list yet");
        touch(&songs, &a);
        touch(&songs, &gone);
        touch(&songs, &b);
        touch(&songs, &a);
        let titles: Vec<String> = described(&songs).into_iter().map(|p| p.title).collect();
        assert_eq!(titles, ["First Light", "Night Drive"], "the latest first, once each, and no folder without a song");
        assert_eq!(read(&songs).len(), 3, "a folder gone stays listed until the list is longer than it keeps");
        for k in 0..KEPT + 5 {
            touch(&songs, &songs.join(format!("other-{k}")));
        }
        assert_eq!(read(&songs).len(), KEPT);
        // a list that does not read is no list, and does not stop a project from being added to it
        std::fs::write(file(&songs), "not json").unwrap();
        assert!(described(&songs).is_empty());
        touch(&songs, &b);
        assert_eq!(described(&songs)[0].title, "Night Drive");
        let _ = std::fs::remove_dir_all(&songs);
    }
}
