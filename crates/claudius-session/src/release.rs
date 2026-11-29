//! A song's release as the API shows it (`ReleaseDetails`) and as claudius keeps it (`publish::Release`, a song folder's
//! release.json), each read as the other: the server's Publish and the demo's project file share them.

use std::path::PathBuf;

use claudius::publish::{Made, Release};
use claudius_api::ReleaseDetails;

/// the release as the API shows it
pub fn to_api(r: &Release) -> ReleaseDetails {
    ReleaseDetails {
        title: r.title.clone(),
        version: r.version.clone(),
        artist: r.artist.clone(),
        featuring: r.featuring.clone(),
        album: r.album.clone(),
        genre: r.genre.clone(),
        subgenre: r.subgenre.clone(),
        date: r.date.clone(),
        label: r.label.clone(),
        writers: r.writers.clone(),
        producers: r.producers.clone(),
        owner: r.owner.clone(),
        isrc: r.isrc.clone(),
        upc: r.upc.clone(),
        explicit: r.explicit,
        made: r.made.map(|m| m.name().to_string()),
    }
}

/// the details as claudius keeps them, each trimmed and the lists without empty names, with `artwork`; an error when
/// how it was made is none of written, assisted and generated
pub fn from_api(d: ReleaseDetails, artwork: Option<PathBuf>) -> Result<Release, String> {
    let made = d.made.as_deref().filter(|m| !m.trim().is_empty()).map(str::parse::<Made>).transpose();
    let names = |v: Vec<String>| -> Vec<String> {
        v.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
    };
    Ok(Release {
        title: d.title.trim().into(),
        version: d.version.trim().into(),
        artist: d.artist.trim().into(),
        featuring: names(d.featuring),
        album: d.album.trim().into(),
        genre: d.genre.trim().into(),
        subgenre: d.subgenre.trim().into(),
        date: d.date.trim().into(),
        label: d.label.trim().into(),
        writers: names(d.writers),
        producers: names(d.producers),
        owner: d.owner.trim().into(),
        isrc: d.isrc.trim().into(),
        upc: d.upc.trim().into(),
        explicit: d.explicit,
        made: made.map_err(|e| format!("{e:#}"))?,
        artwork,
    })
}

/// What a picture given as the artwork is ("3000 × 3000 JPEG") and a preview of it to show (`publish::PREVIEW` pixels
/// on a side at most, as PNG); or why it is no picture claudius takes as artwork.
pub fn artwork(bytes: &[u8]) -> Result<(String, Vec<u8>), String> {
    let a = claudius::publish::inspect(bytes).map_err(|why| format!("the file {why}: choose a JPEG or a PNG"))?;
    let png = claudius::publish::preview(bytes, claudius::publish::PREVIEW)
        .ok_or_else(|| format!("the {} does not read as a picture", a.format))?;
    Ok((claudius::publish::describe(&a), png))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_read_as_kept_and_back_as_they_were() {
        let d = ReleaseDetails {
            title: " Glass Garden ".into(),
            artist: "Mira".into(),
            featuring: vec!["Ode".into(), " ".into()],
            album: "Night Shifts".into(),
            genre: "Dance".into(),
            subgenre: "House".into(),
            date: "2026-11-23".into(),
            explicit: true,
            made: Some("assisted".into()),
            ..Default::default()
        };
        let kept = from_api(d.clone(), Some(PathBuf::from("artwork.jpg"))).unwrap();
        assert_eq!((kept.title.as_str(), kept.made), ("Glass Garden", Some(Made::Assisted)), "trimmed, and read");
        assert_eq!(kept.featuring, vec!["Ode".to_string()], "no empty names");
        assert_eq!(kept.artwork, Some(PathBuf::from("artwork.jpg")));
        let back = to_api(&kept);
        assert_eq!(back, ReleaseDetails { title: "Glass Garden".into(), featuring: vec!["Ode".into()], ..d });
        let e = from_api(ReleaseDetails { made: Some("sung".into()), ..Default::default() }, None).unwrap_err();
        assert!(e.contains("sung"), "{e}");
    }

    #[test]
    fn artwork_is_said_and_shown_or_why_not() {
        // the smallest PNG there is: one pixel
        let png: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00,
            0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00,
            0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D,
            0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let (label, preview) = artwork(png).unwrap();
        assert!(label.starts_with("1 × 1 PNG"), "{label}");
        assert!(preview.starts_with(b"\x89PNG"), "a PNG to show");
        let why = artwork(b"GIF89a, a moving picture").unwrap_err();
        assert!(why.contains("GIF") && why.contains("choose a JPEG or a PNG"), "{why}");
    }
}
