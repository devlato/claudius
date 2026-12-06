//! The Radio window (design 0024): in the app, a station of songs a ludwie of its own writes as it plays them, a
//! genre at a time, each mixed into the next as a DJ mixes records (`crate::radio`), beside the person's song, which
//! stays as it is. In a browser the radio is the site's own page, which the window links to.

use eframe::egui::{self, RichText, Ui, vec2};

use super::Cx;
use crate::theme::TEXT;

/// the site's radio, where a browser plays it
#[cfg(target_arch = "wasm32")]
const SITE: &str = "https://ludwie.com/radio/";

#[derive(Default)]
pub struct RadioView {
    pub open: bool,
    /// the station, from the first time the window opens, playing on while it is closed
    #[cfg(not(target_arch = "wasm32"))]
    pub radio: Option<crate::radio::Radio>,
    /// whether the studio's own player played when last looked: the song started there pauses the radio
    #[cfg(not(target_arch = "wasm32"))]
    studio_played: bool,
    /// the original of a recording the song on air samples, heard over the station from the window's list
    #[cfg(not(target_arch = "wasm32"))]
    original: Original,
}

/// how much of its volume the station plays while an original plays over it, as the site's radio has it
#[cfg(not(target_arch = "wasm32"))]
const DUCK: f32 = 0.15;

/// The originals of the recordings the song on air samples, heard one at a time, each from its row: the file the free
/// library gave, played over the station, which plays quieter meanwhile and comes back up when it ends.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Original {
    player: Option<crate::audio::Player>,
    /// the recording that plays, or is on its way to (`freesound:629052`)
    playing: Option<String>,
    /// the song whose list shows (its title, genre and length) and its recordings, by their ids: another song's list
    /// stops the original
    list: Vec<String>,
    /// why the last one could not play
    error: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Original {
    /// plays the original of `s` over the station `r`, or stops it when it plays already
    fn toggle(&mut self, ctx: &egui::Context, r: &crate::radio::Radio, s: &crate::radio::Sampled) {
        let again = self.playing.as_deref() == Some(s.found.id.as_str());
        self.stop(r);
        self.error = None;
        if again {
            return;
        }
        let Some(file) = &s.file else { return };
        let bytes = match std::fs::read(file) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.error = Some(format!("The original of \u{201c}{}\u{201d} could not be read: {e}", s.found.title));
                return;
            }
        };
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let picked = crate::pick::Picked { name, bytes, folder: None };
        let player = self.player.get_or_insert_with(|| crate::audio::Player::new(ctx));
        player.load(crate::audio::Source::File(std::sync::Arc::new(picked)), false);
        player.play();
        r.set_duck(DUCK);
        self.playing = Some(s.found.id.clone());
    }

    /// stops the original that plays, and the station plays at its volume again
    fn stop(&mut self, r: &crate::radio::Radio) {
        if let Some(p) = self.player.as_mut() {
            p.stop();
        }
        if self.playing.take().is_some() {
            r.set_duck(1.0);
        }
    }

    /// once a frame: the original's audio taken up once decoded, and the station back up when it has played to its
    /// end or could not play; whether one still plays
    fn tick(&mut self, r: &crate::radio::Radio) -> bool {
        let Some(p) = self.player.as_mut() else { return false };
        p.tick();
        if self.playing.is_some() {
            if let Some(e) = p.error() {
                self.error = Some(format!("The original could not play: {e}"));
                self.stop(r);
            } else if !p.is_loading() && !p.is_playing() {
                self.stop(r);
            }
        }
        self.playing.is_some()
    }
}

impl RadioView {
    pub fn toggle(&mut self) {
        self.open = !self.open;
    }
}

/// Keeps the station going while the window is closed, and shows the window while it is open.
pub fn dialog(ctx: &egui::Context, cx: &mut Cx) {
    #[cfg(not(target_arch = "wasm32"))]
    follow(ctx, cx);
    if !cx.view.radio.open {
        return;
    }
    let mut open = true;
    egui::Window::new("Infinite Radio")
        .id(egui::Id::unique("radio"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(460.0)
        .pivot(egui::Align2::CENTER_TOP)
        .default_pos(ctx.content_rect().center_top() + vec2(0.0, 90.0))
        .default_height(f32::INFINITY)
        .show(ctx, |ui| crate::widgets::fit(ui, |ui| body(ui, cx)));
    if !open {
        cx.view.radio.open = false;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(r) = cx.view.radio.radio.as_ref() {
            cx.view.radio.original.stop(r);
        }
    }
}

/// what the station's engine said and where its stream is; and the studio's song and the radio taking turns: one
/// started pauses the other
#[cfg(not(target_arch = "wasm32"))]
fn follow(ctx: &egui::Context, cx: &mut Cx) {
    let v = &mut cx.view.radio;
    let Some(r) = v.radio.as_mut() else { return };
    r.tick();
    let studio = cx.player.is_playing();
    if studio && !v.studio_played {
        if r.playing() {
            r.toggle();
        }
        v.original.stop(r);
    }
    v.studio_played = studio;
    // an original belongs to the song on air: the next song's list stops it, even where it samples the same recordings
    let list: Vec<String> = r
        .on_air()
        .map(|(i, ..)| {
            let song = format!("{} {} {:.3}", i.title, i.genre, i.seconds);
            std::iter::once(song).chain(i.sampled.iter().map(|s| s.found.id.clone())).collect()
        })
        .unwrap_or_default();
    if list != v.original.list {
        v.original.stop(r);
        v.original.list = list;
    }
    let original = v.original.tick(r);
    if original || r.tuned() && (r.playing() || r.downloading() || r.coming().is_some()) {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

#[cfg(target_arch = "wasm32")]
fn body(ui: &mut Ui, _cx: &mut Cx) {
    use crate::widgets::{self, Icon};
    ui.set_width(440.0);
    widgets::item_card(
        ui,
        Icon::Play,
        "Infinite Radio",
        "songs ludwie writes as it plays them, one genre after another, each mixed into the next as a DJ mixes records",
        |_| {},
    );
    ui.add_space(8.0);
    ui.label(RichText::new("In a browser it is a page of its own.").color(TEXT));
    ui.add_space(4.0);
    ui.hyperlink_to("Open Infinite Radio", SITE);
}

#[cfg(not(target_arch = "wasm32"))]
fn body(ui: &mut Ui, cx: &mut Cx) {
    use crate::radio::{Radio, said};
    use crate::theme::{self, TEXT_DIM};
    use crate::widgets::{self, Icon};
    let ctx = ui.ctx().clone();
    let r = cx.view.radio.radio.get_or_insert_with(|| Radio::new(Some(ctx.clone())));
    let original = &mut cx.view.radio.original;
    if let Some(e) = r.error() {
        ui.label(RichText::new(e).color(crate::theme::BAD));
    }
    // the player, as the site's page has it: a round play button beside the song on air, its progress, and what comes
    // next under it
    let label = if !r.tuned() {
        "Tune in"
    } else if r.playing() {
        "Pause"
    } else {
        "Play"
    };
    let mut toggled = false;
    let mut hear = None;
    egui::Frame::new().fill(theme::RAISED.into()).corner_radius(10.0).inner_margin(14.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            toggled = widgets::round_play(ui, r.playing(), label, 56.0).clicked();
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    // the dot of a station on air: red while it plays
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), egui::Sense::hover());
                    let lit = if r.playing() { theme::BAD } else { theme::LINE };
                    ui.painter().circle_filled(dot.center(), 4.0, lit);
                    widgets::heading(ui, "On air");
                });
                match r.on_air() {
                    Some((info, at, secs)) => {
                        let title = RichText::new(&info.title).size(17.0).strong().color(TEXT);
                        ui.add(egui::Label::new(title).truncate());
                        let about = format!("{} · {:.0} BPM · {}", said(&info.genre), info.bpm, info.key);
                        ui.label(RichText::new(about).color(TEXT_DIM));
                        ui.add_space(4.0);
                        progress(ui, (at / secs.max(1.0)) as f32);
                        let time = format!("{} / {}", crate::mock::fmt_time(at), crate::mock::fmt_time(secs));
                        ui.label(RichText::new(time).size(11.0).monospace().color(TEXT_DIM));
                    }
                    None => {
                        let words = if r.tuned() { "The first song is being written…" } else { "Not tuned in yet" };
                        ui.label(RichText::new(words).size(15.0).color(TEXT_DIM));
                    }
                }
            });
        });
        if let Some((info, ..)) = r.on_air().filter(|(i, ..)| !i.sampled.is_empty()) {
            ui.add_space(8.0);
            ui.separator();
            hear = samples(ui, &info.sampled, original);
        }
        if let Some(next) = r.coming() {
            ui.add_space(8.0);
            ui.separator();
            ui.horizontal(|ui| {
                widgets::heading(ui, "Up next");
                ui.add(egui::Label::new(RichText::new(next).color(TEXT_DIM)).truncate());
            });
        }
    });
    if let Some(s) = hear {
        original.toggle(&ctx, r, &s);
    }
    if toggled {
        // the radio playing gives the studio's song a rest
        if !r.playing() {
            cx.player.pause();
        }
        r.toggle();
    }
    ui.add_space(10.0);
    // a player's controls: Skip with its next-track mark, then the speaker that mutes beside the volume
    ui.horizontal(|ui| {
        let on = r.on_air().is_some();
        let skip = widgets::tool_button(ui, Icon::Next, "Skip", on, false);
        if skip.on_hover_text("the next song, mixed in on the beat").clicked() {
            r.skip();
        }
        ui.add_space(10.0);
        let muted = r.muted();
        let (icon, tip) = if muted { (Icon::Muted, "Unmute") } else { (Icon::Speaker, "Mute") };
        if widgets::icon_button(ui, icon, 28.0, muted, true, tip).clicked() {
            r.toggle_mute();
        }
        // muted, the volume shows where it will come back to, dimmed; moving it brings the sound back
        let mut v = r.volume_kept();
        let slider = ui.scope(|ui| {
            if muted {
                ui.set_opacity(0.45);
            }
            ui.add(egui::Slider::new(&mut v, 0.0..=1.0).show_value(false)).on_hover_text("Volume")
        });
        if slider.inner.changed() {
            r.set_volume(v);
        }
    });
    ui.horizontal(|ui| {
        let on = r.on_air().is_some();
        let save = ui.add_enabled(on && !r.downloading(), egui::Button::new("Save this song")).on_hover_text(
            "an MP3 of the song on air, in the songs folder's radio, with the credits of what it samples",
        );
        if save.clicked() {
            r.download();
        }
        let open = ui.add_enabled(on, egui::Button::new("Open it in the studio")).on_hover_text(
            "the song on air, samples and all, every part of it to change; undo brings back the song you had",
        );
        if open.clicked()
            && let Some(c) = r.studio()
        {
            cx.out.push(c);
        }
    });
    if !r.said.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new(&r.said).color(TEXT_DIM));
    }
    ui.add_space(6.0);
    genres(ui, r);
    if !r.played.is_empty() {
        ui.add_space(6.0);
        widgets::heading(ui, "Played");
        for i in &r.played {
            let line = format!("{}: {}, {:.0} BPM, {}", i.title, said(&i.genre), i.bpm, i.key);
            ui.label(RichText::new(line).size(11.5).color(TEXT_DIM));
        }
    }
}

/// The recordings the song on air samples, as the site's radio lists them: a button that plays each one's original,
/// its title linked to where a person reads about it, who made it, its licence linked to its terms, and what the song
/// plays of it. Returns the recording whose button was pressed.
#[cfg(not(target_arch = "wasm32"))]
fn samples(ui: &mut Ui, sampled: &[crate::radio::Sampled], original: &Original) -> Option<crate::radio::Sampled> {
    use crate::theme::{BAD, TEXT_DIM, TEXT_FAINT};
    use crate::widgets::{self, Icon};
    let mut pressed = None;
    widgets::heading(ui, "Samples in this song");
    ui.add_space(2.0);
    for s in sampled {
        let f = &s.found;
        ui.horizontal(|ui| {
            let on = original.playing.as_deref() == Some(f.id.as_str());
            let (icon, tip) = match (on, s.file.is_some()) {
                (true, _) => (Icon::Stop, format!("Stop the original of \u{201c}{}\u{201d}", f.title)),
                (false, true) => (Icon::Play, format!("Play the original of \u{201c}{}\u{201d}", f.title)),
                (false, false) => (Icon::Play, "The original is no longer on this computer".to_string()),
            };
            if widgets::icon_button(ui, icon, 22.0, on, s.file.is_some(), &tip).clicked() {
                pressed = Some(s.clone());
            }
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.horizontal_wrapped(|ui| {
                let title = format!("\u{201c}{}\u{201d}", f.title);
                if f.page.is_empty() {
                    ui.label(RichText::new(title).color(TEXT));
                } else {
                    ui.hyperlink_to(title, &f.page);
                }
                ui.label(RichText::new(format!("by {},", f.creator)).color(TEXT_DIM));
                if f.licence_url.is_empty() {
                    ui.label(RichText::new(&f.licence_name).color(TEXT_DIM));
                } else {
                    ui.hyperlink_to(&f.licence_name, &f.licence_url);
                }
                if !s.role.is_empty() {
                    ui.label(RichText::new(&s.role).size(11.0).color(TEXT_FAINT));
                }
            });
        });
    }
    if let Some(e) = &original.error {
        ui.label(RichText::new(e).size(11.0).color(BAD));
    }
    pressed
}

/// the genres the station keeps to, by family, once its engine has said what it plays: a choice holds from the next
/// song it writes
#[cfg(not(target_arch = "wasm32"))]
fn genres(ui: &mut Ui, r: &mut crate::radio::Radio) {
    use crate::radio::said;
    use crate::theme::TEXT_DIM;
    let kept = r.kept();
    let title = match kept.len() {
        0 => "Genres: every one".to_string(),
        1..=3 => format!("Genres: {}", kept.iter().map(|g| said(g)).collect::<Vec<_>>().join(", ")),
        n => format!("Genres: {n} chosen"),
    };
    egui::CollapsingHeader::new(title).id_salt("radio_genres").show(ui, |ui| {
        let all = r.genres();
        if all.is_empty() {
            ui.label(RichText::new("The engine is starting…").color(TEXT_DIM));
            return;
        }
        let mut families: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for g in &all {
            let family = if g.family.is_empty() { "other".to_string() } else { g.family.clone() };
            families.entry(family).or_default().push(g.name.clone());
        }
        let mut chosen = kept.clone();
        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
            for (family, names) in &families {
                ui.label(RichText::new(family.to_uppercase()).size(10.5).color(TEXT_DIM));
                ui.horizontal_wrapped(|ui| {
                    for n in names {
                        let mut on = chosen.contains(n);
                        if ui.checkbox(&mut on, said(n)).changed() {
                            if on {
                                chosen.insert(n.clone());
                            } else {
                                chosen.remove(n);
                            }
                        }
                    }
                });
            }
        });
        if chosen != kept {
            r.keep_to(chosen.into_iter().collect());
        }
    });
}

/// the song's progress as a thin bar of the accent in a well, as the site's player draws it
#[cfg(not(target_arch = "wasm32"))]
fn progress(ui: &mut Ui, done: f32) {
    use crate::theme;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 2.5, theme::WELL);
    let mut lit = rect;
    lit.set_width(rect.width() * done.clamp(0.0, 1.0));
    ui.painter().rect_filled(lit, 2.5, theme::ACCENT);
}
