//! `claudius thumbnail`: a project file's cover as a PNG thumbnail, for the freedesktop thumbnailer claudius installs
//! on Linux (`packaging/linux/claudius.thumbnailer`), which file managers run to show a `.claudius` by its cover.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

/// the largest side a thumbnail is made at: a file manager's largest (1024, "xx-large") and a little more
const MOST: u32 = 2048;

/// `project`, a path or a `file://` address as the thumbnailer spec hands either over
fn path_of(project: &str) -> PathBuf {
    match project.strip_prefix("file://") {
        // the address's host is the computer's own, empty or `localhost`; its path is percent-encoded
        Some(rest) => PathBuf::from(decoded(rest.strip_prefix("localhost").unwrap_or(rest))),
        None => PathBuf::from(project),
    }
}

/// `%xx` escapes read as the bytes they stand for, as a file address encodes them
fn decoded(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        match (b[i], b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, ..) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn run(project: &str, out: &Path, size: u32) -> Result<()> {
    let path = path_of(project);
    let file = std::fs::File::open(&path).with_context(|| format!("cannot read {}", path.display()))?;
    let Some(cover) = claudius::publish::project_cover(std::io::BufReader::new(file)) else {
        bail!("{} carries no cover (Publish keeps one with the song)", path.display());
    };
    let Some(png) = claudius::publish::preview(&cover, size.clamp(16, MOST)) else {
        bail!("the cover {} carries does not read as a picture", path.display());
    };
    std::fs::write(out, png).with_context(|| format!("cannot write {}", out.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_is_named_by_its_path_or_its_file_address() {
        assert_eq!(path_of("/home/ana/Glass Garden.claudius"), Path::new("/home/ana/Glass Garden.claudius"));
        assert_eq!(path_of("file:///home/ana/Glass%20Garden.claudius"), Path::new("/home/ana/Glass Garden.claudius"));
        assert_eq!(path_of("file://localhost/tmp/a%2Bb.claudius"), Path::new("/tmp/a+b.claudius"));
        assert_eq!(decoded("100%25 %zz"), "100% %zz", "a % that escapes nothing stays");
    }
}
