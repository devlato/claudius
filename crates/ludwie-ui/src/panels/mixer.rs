//! The mixer: a channel strip per track (pan, reverb and delay sends, sidechain duck, drive, level fader, mute, solo) with
//! its loudness from the latest render, and the master strip. While anything is soloed only soloed tracks play, so
//! the others are dimmed. While playing, the meters follow the render's envelope for the tracks that play in the
//! section under the playhead.

use eframe::egui::{self, Align2, Color32, Rect, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use ludwie_api::{Command, RenderView, SongView, TrackView, words};

use super::{Cx, empty, layer_color, page_frame};
use crate::cmds::MixEdit;
use crate::theme::{self, LINE, LINE_SOFT, RAISED, TEXT, TEXT_DIM, TEXT_FAINT, WELL};
use crate::widgets::{self, Icon, commit};

/// wide enough for three knobs in a row
const STRIP_W: f32 = 96.0;
/// the master strip's width, its frame's margins with it
const MASTER_W: f32 = 122.0;

/// the height a strip needs for its name, a row of knobs, a short fader and the row of its buttons and level: under the
/// dock's own, so that a strip stands whole in it and its fader takes what is left
const STRIP_MIN_H: f32 = 186.0;

/// the dock a strip stands whole in: a strip's height, and what the dock draws above and below it: its tabs
/// (`app::DOCK_TAB_ROW`), the space under them, the page's margins and the dock's border
pub const DOCK_HEIGHT: f32 = STRIP_MIN_H + crate::app::DOCK_TAB_ROW + SPACING + PAGE_MARGINS + BORDER;
/// what `DOCK_HEIGHT` counts on, each as the studio draws it: the space between one thing and the next (the theme's),
/// `page_frame`'s margins above and below, and the dock's border, a point above and below
const SPACING: f32 = 6.0;
const PAGE_MARGINS: f32 = 16.0;
const BORDER: f32 = 2.0;

/// the render's peak envelope at `t` in dB, and its average
pub(crate) fn envelope_db(render: &RenderView, t: f64) -> Option<(f32, f32)> {
    let n = render.waveform.len();
    if n == 0 || render.seconds <= 0.0 {
        return None;
    }
    let i = ((t / render.seconds) * n as f64) as usize;
    let at = render.waveform.get(i.min(n - 1)).copied().unwrap_or(0.0).max(1e-4);
    let avg = render.waveform.iter().map(|v| 20.0 * v.max(1e-4).log10()).sum::<f32>() / n as f32;
    Some((20.0 * at.log10(), avg))
}

/// track `name`'s level `t` seconds in as the render heard it (`RenderView::levels`), as an amplitude (1: full
/// scale); none when the render has no levels (an earlier ludwie's, or none yet)
pub(crate) fn level_at(render: &RenderView, name: &str, t: f64) -> Option<f32> {
    let (_, v) = render.levels.iter().find(|(n, _)| n == name)?;
    if v.is_empty() || render.seconds <= 0.0 {
        return None;
    }
    let i = ((t / render.seconds) * v.len() as f64).max(0.0) as usize;
    v.get(i.min(v.len() - 1)).copied()
}

/// the layers of the section under bar `head`, if one is
pub(crate) fn layers_at(song: &SongView, head: f64) -> Option<Vec<String>> {
    song.sections
        .iter()
        .find(|s| head >= s.start_bar as f64 && head < (s.start_bar + s.bars) as f64)
        .map(|s| s.layers.clone())
}

/// whether track `t` sounds where the playhead is: in the section there (`section`: its layers; a track the
/// arrangement does not lay out, `laid` false, plays throughout), not muted, and not silenced by another track's solo
pub(crate) fn sounds(t: &TrackView, laid: bool, section: Option<&[String]>, solo: bool) -> bool {
    let plays = match (section, laid) {
        (Some(l), true) => l.contains(&t.name),
        _ => true,
    };
    plays && !t.muted && (t.solo || !solo)
}

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    let playing = cx.player.is_playing();
    let position = cx.player.position();
    let head = cx.playhead_bar();
    let Some(song) = cx.state.song.as_mut() else {
        empty(ui, "No song yet.");
        return;
    };
    if song.tracks.is_empty() {
        empty(ui, "No tracks.");
        return;
    }
    let render = cx.state.render.as_ref();
    let env = render.filter(|_| playing).and_then(|r| envelope_db(r, position));
    let section_layers = layers_at(song, head);
    let colors: Vec<Color32> = song.tracks.iter().map(|t| layer_color(song, &t.name)).collect();
    let layers = song.layers.clone();
    let solo = super::any_solo(song);
    let mut out = Vec::new();
    page_frame().show(ui, |ui| {
        // a strip is as tall as the dock, and no shorter than it can be drawn (`STRIP_MIN_H`): a dock shorter than that
        // scrolls up and down, the tracks' strips and the master's together, rather than cut off their faders, mutes and
        // solos, or push the dock up over the arrangement
        let h = ui.available_height().max(STRIP_MIN_H);
        egui::ScrollArea::vertical().id_salt("mixer-height").auto_shrink([false, false]).show(ui, |ui| {
            // the master strip at the right, where it stays as the tracks' strips scroll beside it
            ui.horizontal_top(|ui| {
                let tracks_w = (ui.available_width() - MASTER_W - 8.0).max(STRIP_W);
                ui.allocate_ui(vec2(tracks_w, h), |ui| {
                    egui::ScrollArea::horizontal().id_salt("mixer").auto_shrink([false, false]).show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for (i, t) in song.tracks.iter_mut().enumerate() {
                                let on = sounds(t, layers.contains(&t.name), section_layers.as_deref(), solo);
                                // while playing: the track's own level there as the render heard it, silent where it
                                // does not play; from a render without levels, its loudness riding the song's envelope
                                let own = render
                                    .filter(|_| playing)
                                    .and_then(|r| level_at(r, &t.name, position))
                                    .map(|a| Some(20.0 * a.max(1e-4).log10()).filter(|_| on));
                                let live = own.or_else(|| {
                                    env.map(|(at, avg)| t.loudness.filter(|_| on).map(|l| l as f32 + (at - avg)))
                                });
                                strip(ui, t, colors[i], h, live, solo, &mut out);
                            }
                        });
                    });
                });
                ui.add_space(8.0);
                master(ui, render, h, env.map(|(at, _)| at));
            });
        });
    });
    cx.out.extend(out);
}

/// a small toggle button on the strip (mute, solo)
fn toggle(ui: &mut Ui, on: bool, label: &str, color: impl Into<Color32>, width: f32, tip: &str) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(width, 20.0), Sense::click());
    let fill = if on {
        color.into()
    } else if r.hovered() {
        theme::RAISED_HI.into()
    } else {
        WELL.into()
    };
    ui.painter().rect(rect, 4.0, fill, Stroke::new(1.0, LINE), StrokeKind::Inside);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        theme::prop(10.5),
        if on { theme::ink_on(fill) } else { TEXT_DIM.into() },
    );
    r.on_hover_text(tip)
}

fn strip(
    ui: &mut Ui,
    t: &mut TrackView,
    color: Color32,
    height: f32,
    live: Option<Option<f32>>,
    solo: bool,
    out: &mut Vec<Command>,
) {
    let stroke = if t.solo { Stroke::new(1.5, theme::SOLO) } else { Stroke::new(1.0, LINE_SOFT) };
    let frame = egui::Frame::new()
        .fill(RAISED.into())
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(4, 6))
        .stroke(stroke);
    let silenced = solo && !t.solo;
    let resp = frame.show(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_width(STRIP_W - 8.0);
            ui.set_height(height - 24.0);
            ui.spacing_mut().item_spacing.y = 3.0;
            if silenced || t.muted {
                ui.multiply_opacity(0.45);
            }
            let dim = t.muted || silenced;
            // the strip's head: what the track is, as the arrangement's rows show it, and its name; what it plays and how
            // it is mixed on hover
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let (tile, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                let ink: Color32 = if dim { TEXT_FAINT.into() } else { color };
                widgets::paint_icon(ui.painter(), tile, Icon::of_track(&t.kind, &t.role), ink);
                let name = RichText::new(&t.name).strong().size(12.5).color(if dim { TEXT_FAINT } else { TEXT });
                ui.add(egui::Label::new(name).truncate()).on_hover_text(format!(
                    "plays {}\na {} track, mixed as a {}",
                    words::sound_in_words(&t.sound),
                    t.kind,
                    t.role
                ));
            });
            let pct = |v: f32| format!("{:.0}%", v * 100.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let short_pan = |v: f32| {
                    if v.abs() < 0.01 {
                        "C".into()
                    } else if v < 0.0 {
                        format!("L{:.0}", -v * 100.0)
                    } else {
                        format!("R{:.0}", v * 100.0)
                    }
                };
                let r = widgets::knob(ui, &mut t.pan, -1.0..=1.0, "pan", color, short_pan, |v| {
                    format!("pan: {}, where it sits between the speakers", words::pan_in_words(v))
                });
                if commit(&r) {
                    out.push(MixEdit { pan: Some(t.pan), ..Default::default() }.on(&t.name));
                }
                let r = widgets::knob(ui, &mut t.reverb, 0.0..=1.0, "reverb", color, pct, |v| {
                    format!("reverb: {} of it sent to the reverb, a room around it", pct(v))
                });
                if commit(&r) {
                    out.push(MixEdit { reverb: Some(t.reverb), ..Default::default() }.on(&t.name));
                }
                let r = widgets::knob(ui, &mut t.delay, 0.0..=1.0, "delay", color, pct, |v| {
                    format!("delay: {} of it sent to the delay, echoes in time with the song", pct(v))
                });
                if commit(&r) {
                    out.push(MixEdit { delay: Some(t.delay), ..Default::default() }.on(&t.name));
                }
            });
            // the fader takes what the strip has left over its level and its buttons, as tall as the duck and the drive
            // beside it at least
            let fader_h = (ui.available_height() - 28.0).clamp(78.0, 320.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let r = widgets::fader(ui, &mut t.level_db, -36.0..=12.0, fader_h, color, !t.muted);
                if commit(&r) {
                    out.push(MixEdit { level_db: Some(t.level_db), ..Default::default() }.on(&t.name));
                }
                let shown = live.unwrap_or(t.loudness.map(|l| l as f32)).map(|l| l.min(0.0));
                let tip = match t.loudness {
                    Some(l) => format!("{} plays at {l:.1} LUFS in the latest render", t.name),
                    None => "render to measure".into(),
                };
                widgets::meter(ui, vec2(9.0, fader_h), shown, -48.0, t.loudness.map(|l| l as f32)).on_hover_text(tip);
                // the duck and the drive beside the fader, where the strip has room to spare
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let r = widgets::knob(ui, &mut t.duck, 0.0..=1.0, "duck", color, pct, |v| {
                        format!(
                            "duck: {}, how far it dips each time the kick hits, so that the kick comes through",
                            pct(v)
                        )
                    });
                    if commit(&r) {
                        out.push(MixEdit { duck: Some(t.duck), ..Default::default() }.on(&t.name));
                    }
                    let drive = |v: f32| if v < 0.5 { "off".to_string() } else { format!("{v:.0} dB") };
                    let r = widgets::knob(ui, &mut t.drive_db, 0.0..=36.0, "drive", color, drive, |v| {
                        format!(
                            "drive: {}, saturation after its effects: it thickens and roughens the track at the same \
                             loudness",
                            drive(v)
                        )
                    });
                    if commit(&r) {
                        out.push(MixEdit { drive_db: Some(t.drive_db), ..Default::default() }.on(&t.name));
                    }
                });
            });
            // its foot: mute and solo, and its level, in one row under the fader; while another track's solo silences it,
            // the word for that in place of its level, so that every strip keeps one height and its fader lines up
            // (Bugbot, on #453)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if toggle(ui, t.muted, "M", theme::alpha(theme::BAD, 0.85), 22.0, "mute").clicked() {
                    t.muted = !t.muted;
                    out.push(MixEdit { muted: Some(t.muted), ..Default::default() }.on(&t.name));
                }
                if toggle(
                    ui,
                    t.solo,
                    "S",
                    theme::SOLO,
                    22.0,
                    "solo: while any track is soloed, only soloed tracks are arranged, rendered and judged",
                )
                .clicked()
                {
                    t.solo = !t.solo;
                    out.push(MixEdit { solo: Some(t.solo), ..Default::default() }.on(&t.name));
                }
                // the number alone, as a fader's reading is, so that it fits beside the buttons in the strip's width
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if silenced {
                        ui.label(RichText::new("silent").size(11.0).color(theme::SOLO))
                            .on_hover_text("another track is soloed: this one plays again once no track is soloed");
                    } else {
                        let ink = if dim { TEXT_FAINT } else { TEXT };
                        ui.label(RichText::new(format!("{:+.1}", t.level_db)).monospace().size(11.0).color(ink))
                            .on_hover_text(
                                "its level, in dB: how much louder or quieter it is than tracks of its role are mixed \
                                 at",
                            );
                    }
                });
            });
        })
    });
    let rect = resp.response.rect;
    let top = if t.solo {
        theme::SOLO.into()
    } else if t.muted || silenced {
        TEXT_FAINT.into()
    } else {
        color
    };
    ui.painter().rect_filled(Rect::from_min_size(rect.min + vec2(6.0, 1.0), vec2(rect.width() - 12.0, 3.0)), 1.5, top);
}

fn master(ui: &mut Ui, render: Option<&RenderView>, height: f32, live: Option<f32>) {
    let frame = egui::Frame::new()
        .fill(theme::mix(RAISED, theme::ACCENT, 0.06))
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .stroke(Stroke::new(1.0, theme::alpha(theme::ACCENT, 0.4)));
    frame.show(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_width(104.0);
            ui.set_height(height - 24.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("MASTER").strong().size(12.5).color(theme::ACCENT));
                ui.label(RichText::new("the mastered render").size(9.5).color(TEXT_FAINT));
            });
            ui.add_space(6.0);
            let meter_h = (ui.available_height() - 70.0).clamp(60.0, 260.0);
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                let level = live.or(render.map(|r| r.lufs as f32));
                widgets::meter(ui, vec2(14.0, meter_h), level, -48.0, render.map(|r| r.true_peak_db))
                    .on_hover_text("peak envelope while playing; the line is the true peak");
                widgets::meter(ui, vec2(14.0, meter_h), level, -48.0, render.map(|r| r.true_peak_db));
            });
            ui.add_space(4.0);
            ui.vertical_centered(|ui| match render {
                Some(r) => {
                    let (_, _, loudness) = words::measure_in_words("lufs", r.lufs);
                    let (_, _, peak) = words::measure_in_words("true_peak_db", r.true_peak_db as f64);
                    ui.label(RichText::new(format!("{:.1} LUFS", r.lufs)).monospace().size(12.0).color(TEXT))
                        .on_hover_text(format!("loudness: {loudness}"));
                    ui.label(
                        RichText::new(format!("{:.1} dBTP", r.true_peak_db))
                            .monospace()
                            .size(10.5)
                            .color(if r.true_peak_db > -1.0 { theme::WARN } else { TEXT_DIM }),
                    )
                    .on_hover_text(format!("true peak: {peak}"));
                    ui.label(
                        RichText::new(format!("{:.0} BPM · {}", r.bpm, super::fmt_time(r.seconds)))
                            .size(9.5)
                            .color(TEXT_FAINT),
                    );
                }
                None => {
                    ui.label(RichText::new("not rendered").size(10.5).color(TEXT_FAINT));
                }
            });
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tracks_level_is_read_where_the_playhead_is_and_none_from_a_render_without_levels() {
        let render = RenderView {
            seconds: 10.0,
            levels: vec![("bass".into(), vec![0.0, 0.25, 0.5, 1.0])],
            ..Default::default()
        };
        assert_eq!(level_at(&render, "bass", 0.0), Some(0.0));
        assert_eq!(level_at(&render, "bass", 6.0), Some(0.5), "the third of four stretches of ten seconds");
        assert_eq!(level_at(&render, "bass", 99.0), Some(1.0), "past the end: the last");
        assert_eq!(level_at(&render, "lead", 6.0), None, "a track it has no level for");
        assert_eq!(level_at(&RenderView { seconds: 10.0, ..Default::default() }, "bass", 6.0), None);
    }

    /// `DOCK_HEIGHT` counts the space the dock draws around a strip as the studio draws it, so that a whole strip shows
    #[test]
    fn the_dock_counts_the_space_it_draws_around_a_strip() {
        let ctx = egui::Context::default();
        theme::wear(&ctx, None, theme::Look::Dark);
        for look in [egui::Theme::Dark, egui::Theme::Light] {
            assert_eq!(ctx.style_of(look).spacing.item_spacing.y, SPACING, "the space under the dock's tabs");
        }
        assert_eq!(page_frame().inner_margin.sum().y, PAGE_MARGINS, "the page's margins above and below");
        assert_eq!(DOCK_HEIGHT, STRIP_MIN_H + 58.0);
    }
}
