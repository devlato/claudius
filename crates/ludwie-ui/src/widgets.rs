//! Studio widgets drawn with the painter: icon buttons, rotary knobs, a channel fader, level meters, chips, badges.
//!
//! The parts every window is built of, as the agreed mockups draw them, are here too, so that each window looks and
//! works alike: the button for what a window is for (`primary`), its foot of buttons (`foot`), a choice of one of a few
//! (`segmented`), a card to choose a way by (`option_card`), and chips (`chip`). `docs/src/engineering/ui.md` says when
//! to use which.

use std::f32::consts::PI;
use std::ops::RangeInclusive;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Key, Modifiers, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind,
    Ui, Vec2, WidgetInfo, pos2, vec2,
};

use crate::theme::{self, ACCENT, LINE, RAISED, RAISED_HI, TEXT, TEXT_DIM, TEXT_FAINT, WELL};

/// A control drawn with the painter as a screen reader reads it (`info`: what it is, its name and state), and, while it
/// has the keyboard, the ring that shows where the keyboard is, as round as the control.
fn accessible(ui: &Ui, response: &Response, radius: impl Into<CornerRadius>, info: impl Fn() -> WidgetInfo) {
    response.widget_info(info);
    if response.has_focus() {
        ui.painter().rect_stroke(response.rect.expand(2.0), radius, Stroke::new(2.0, ACCENT), StrokeKind::Outside);
        ui.ctx().data_mut(|d| d.insert_temp(ringed(), response.id));
    }
}

/// where `accessible` notes the control that drew its own ring this frame, which `focus_ring` then leaves alone
fn ringed() -> egui::Id {
    egui::Id::unique("ludwie: the control that drew its own focus ring")
}

/// The pointer says what a press does wherever the widget under it has not said so itself (a field shows the text bar, a
/// value its arrows, a clip the grab): the hand over the small things that can be pressed which egui's widgets and the
/// studio's leave plain (a box to tick, a choice, a header that opens, a card), as buttons have it
/// (`Visuals::interact_cursor`); over a button that is off, the sign that it cannot be pressed now. A whole canvas that
/// takes presses keeps the arrow: what each part of it does, it says itself. Run once a frame, after everything is drawn.
pub fn pointer(ctx: &egui::Context) {
    let Some(at) = ctx.pointer_hover_pos() else { return };
    // the widget on top under the pointer as it was made, with what it senses (the hit test counts a widget that is off
    // as sensing nothing), and what a click would press
    let (top, click) = ctx.viewport(|vp| {
        let top = vp
            .hits
            .contains_pointer
            .last()
            .and_then(|w| vp.this_pass.widgets.get(w.id).or_else(|| vp.prev_pass.widgets.get(w.id)).copied());
        (top, vp.hits.click)
    });
    let over = |w: &egui::WidgetRect| w.interact_rect.contains(at);
    if let Some(w) = top
        && !w.enabled
        && (w.sense.senses_click() || w.sense.senses_drag())
        && over(&w)
    {
        ctx.set_cursor_icon(egui::CursorIcon::NotAllowed);
        return;
    }
    if ctx.output(|o| o.cursor_icon) != egui::CursorIcon::Default || ctx.dragged_id().is_some() {
        return;
    }
    if let Some(w) = click
        && w.enabled
        && w.sense.senses_click()
        && over(&w)
        && w.interact_rect.width() <= SMALL.x
        && w.interact_rect.height() <= SMALL.y
    {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

/// A control of the studio's own that is off senses only the pointer over it, so `pointer` cannot tell it from a label:
/// it shows the sign that it cannot be pressed now itself, as egui's controls that are off have it from `pointer`.
fn off_sign(response: Response, enabled: bool) -> Response {
    if enabled { response } else { response.on_hover_cursor(egui::CursorIcon::NotAllowed) }
}

/// the largest a thing pressed may be for `pointer` to give it the hand: anything larger is a canvas, whose parts say
/// what they do themselves
const SMALL: Vec2 = Vec2::new(640.0, 64.0);

/// The ring around whatever has the keyboard, drawn once a frame after everything else: egui's own controls (buttons,
/// menus, fields, checkboxes, links) and every area that takes a click get it as the painted controls do, over the
/// control on its own layer, cut to what of it shows.
pub fn focus_ring(ctx: &egui::Context) {
    let drawn = ctx.data(|d| d.get_temp::<egui::Id>(ringed()));
    ctx.data_mut(|d| d.remove::<egui::Id>(ringed()));
    let Some(id) = ctx.memory(|m| m.focused()).filter(|id| drawn != Some(*id)) else { return };
    let Some(r) = ctx.read_response(id).filter(|r| r.interact_rect.is_positive()) else { return };
    let painter = ctx.layer_painter(r.layer_id).with_clip_rect(r.interact_rect.expand(6.0));
    painter.rect_stroke(r.rect.expand(2.0), 4.0, Stroke::new(2.0, ACCENT), StrokeKind::Outside);
}

/// How far the arrow keys move a value that has the keyboard: `step` a press up or right, down or left the other way,
/// a fifth of it with Shift held; none when nothing was pressed or it does not have the keyboard.
fn arrowed(ui: &Ui, response: &Response, step: f32) -> f32 {
    if !response.has_focus() {
        return 0.0;
    }
    ui.input_mut(|i| {
        let fine = if i.modifiers.shift { 0.2 } else { 1.0 };
        let mut by = 0.0;
        for (key, sign) in [(Key::ArrowUp, 1.0), (Key::ArrowRight, 1.0), (Key::ArrowDown, -1.0), (Key::ArrowLeft, -1.0)]
        {
            while i.consume_key(Modifiers::NONE, key) {
                by += sign * step * fine;
            }
        }
        by
    })
}

/// a slider-like edit by the user is done: released after a drag, or changed by a click or the keyboard. egui also
/// marks a widget changed when it clamps or rounds a value it was handed; that is not an edit and must not be sent
pub fn commit(r: &Response) -> bool {
    r.drag_stopped()
        || (r.changed() && !r.dragged() && (r.has_focus() || r.lost_focus() || r.clicked() || r.double_clicked()))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Play,
    Pause,
    Stop,
    ToStart,
    Loop,
    Undo,
    Redo,
    Plus,
    Dice,
    Left,
    Right,
    Trash,
    Copy,
    Render,
    Mutate,
    Cancel,
    New,
    Save,
    Open,
    Record,
    Phone,
    Swap,
    /// the arrow on a button that opens a menu
    Menu,
    Improve,
    Export,
    Done,
    Drum,
    Keys,
    Bass,
    Voice,
    Pad,
    Melody,
    Sample,
    Effect,
    Muted,
    Solo,
    /// Infinite Radio: a dot sending waves both ways, painted (`paint_icon`), as the icon font has no radio
    Radio,
    /// the next track, a player's skip: a play mark against a bar, painted, as the icon font has no skip-forward
    Next,
    /// a speaker sounding, painted, beside `Muted`'s silent one
    Speaker,
}

fn arc(center: Pos2, r: f32, from: f32, to: f32) -> Vec<Pos2> {
    let n = ((to - from).abs() * r / 3.0).clamp(6.0, 64.0) as usize;
    (0..=n).map(|i| from + (to - from) * i as f32 / n as f32).map(|a| center + r * vec2(a.sin(), -a.cos())).collect()
}

impl Icon {
    #[cfg(test)]
    pub const ALL: [Icon; 39] = [
        Icon::Play,
        Icon::Pause,
        Icon::Stop,
        Icon::ToStart,
        Icon::Loop,
        Icon::Undo,
        Icon::Redo,
        Icon::Plus,
        Icon::Dice,
        Icon::Left,
        Icon::Right,
        Icon::Trash,
        Icon::Copy,
        Icon::Render,
        Icon::Mutate,
        Icon::Cancel,
        Icon::New,
        Icon::Save,
        Icon::Open,
        Icon::Record,
        Icon::Phone,
        Icon::Swap,
        Icon::Menu,
        Icon::Improve,
        Icon::Export,
        Icon::Done,
        Icon::Drum,
        Icon::Keys,
        Icon::Bass,
        Icon::Voice,
        Icon::Pad,
        Icon::Melody,
        Icon::Sample,
        Icon::Effect,
        Icon::Muted,
        Icon::Solo,
        Icon::Radio,
        Icon::Next,
        Icon::Speaker,
    ];

    /// what a track is, as an icon: a drum, keys, a bass, a voice, a pad, a line, a sample or an effect
    pub fn of_track(kind: &str, role: &str) -> Icon {
        let r = role.to_ascii_lowercase();
        let has = |k: &str| r.contains(k);
        match kind {
            "drum" | "pattern" => Icon::Drum,
            "take" if has("vocal") || has("vox") || r.is_empty() => Icon::Voice,
            "fx" => Icon::Effect,
            _ if has("vocal") || has("vox") || has("voice") => Icon::Voice,
            _ if has("bass") || has("sub") || has("808") => Icon::Bass,
            _ if has("chord") || has("keys") || has("piano") || has("organ") || has("stab") => Icon::Keys,
            _ if has("pad") || has("string") || has("atmo") || has("drone") || has("choir") => Icon::Pad,
            _ if has("lead") || has("arp") || has("melod") || has("pluck") || has("bell") || has("hook") => {
                Icon::Melody
            }
            _ if has("fx") || has("riser") || has("impact") || has("sweep") => Icon::Effect,
            _ if has("kick") || has("snare") || has("clap") || has("hat") || has("perc") || has("top") => Icon::Drum,
            "loop" | "take" => Icon::Sample,
            _ => Icon::Melody,
        }
    }

    /// its glyph in Lucide's icons (`theme::ICONS`), by the name Lucide gives it
    pub fn glyph(self) -> char {
        match self {
            Icon::Play => '\u{e13c}',    // play
            Icon::Pause => '\u{e12e}',   // pause
            Icon::Stop => '\u{e167}',    // square
            Icon::ToStart => '\u{e15f}', // skip-back
            Icon::Loop => '\u{e146}',    // repeat
            Icon::Undo => '\u{e2a1}',    // undo-2
            Icon::Redo => '\u{e2a0}',    // redo-2
            Icon::Plus => '\u{e13d}',    // plus
            Icon::Dice => '\u{e2c5}',    // dices
            Icon::Left => '\u{e06e}',    // chevron-left
            Icon::Right => '\u{e06f}',   // chevron-right
            Icon::Trash => '\u{e18e}',   // trash-2
            Icon::Copy => '\u{e09e}',    // copy
            Icon::Render => '\u{e55b}',  // audio-waveform
            Icon::Mutate => '\u{e15e}',  // shuffle
            Icon::Cancel => '\u{e1b2}',  // x
            Icon::New => '\u{e0c9}',     // file-plus
            Icon::Save => '\u{e0b2}',    // download
            Icon::Open => '\u{e247}',    // folder-open
            Icon::Record => '\u{e076}',  // circle
            Icon::Phone => '\u{e163}',   // smartphone
            Icon::Swap => '\u{e417}',    // arrow-right-left
            Icon::Menu => '\u{e06d}',    // chevron-down
            Icon::Improve => '\u{e412}', // sparkles
            Icon::Export => '\u{e55e}',  // file-music
            Icon::Done => '\u{e226}',    // circle-check
            Icon::Drum => '\u{e55d}',    // drum
            Icon::Keys => '\u{e561}',    // piano
            Icon::Bass => '\u{e55f}',    // guitar
            Icon::Voice => '\u{e349}',   // mic-vocal
            Icon::Pad => '\u{e283}',     // waves
            Icon::Melody => '\u{e122}',  // music
            Icon::Sample => '\u{e55a}',  // audio-lines
            Icon::Effect => '\u{e1b4}',  // zap
            Icon::Muted => '\u{e1ac}',   // volume-x
            Icon::Solo => '\u{e0f1}',    // headphones
            // painted (`paint_icon`); where only a glyph can go, the dot at its centre
            Icon::Radio => '\u{e076}',
            // painted; where only a glyph can go, the play mark and waves
            Icon::Next => '\u{e13c}',
            Icon::Speaker => '\u{e283}',
        }
    }
}

/// `icon` drawn to fill `rect`: its glyph, or for Record a red dot, as a recorder's button is, unless it cannot be
/// pressed, and for Radio a dot sending waves both ways, in the icon font's stroke (a twelfth of its size)
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: impl Into<Color32>) {
    let color: Color32 = color.into();
    let size = rect.width().min(rect.height());
    if icon == Icon::Record {
        let off = color == Color32::from(TEXT_FAINT);
        painter.circle_filled(rect.center(), 0.36 * size, if off { color } else { theme::BAD.into() });
        return;
    }
    if icon == Icon::Radio {
        let (c, stroke) = (rect.center(), Stroke::new(size / 12.0, color));
        painter.circle_filled(c, 0.09 * size, color);
        for r in [0.22 * size, 0.38 * size] {
            // to the right and to the left of it, a quarter turn each (angles from up, clockwise)
            for (from, to) in [(0.25 * PI, 0.75 * PI), (1.25 * PI, 1.75 * PI)] {
                painter.add(Shape::line(arc(c, r, from, to), stroke));
            }
        }
        return;
    }
    if icon == Icon::Next {
        let c = rect.center();
        let mark = vec![c + vec2(-0.34, -0.3) * size, c + vec2(0.14, 0.0) * size, c + vec2(-0.34, 0.3) * size];
        painter.add(Shape::convex_polygon(mark, color, Stroke::NONE));
        let bar = Rect::from_min_max(c + vec2(0.2, -0.3) * size, c + vec2(0.32, 0.3) * size);
        painter.rect_filled(bar, 0.03 * size, color);
        return;
    }
    if icon == Icon::Speaker {
        // its box and its cone, then two waves to its right, in the icon font's stroke
        let c = rect.center() + vec2(-0.08 * size, 0.0);
        let at = |x: f32, y: f32| c + vec2(x, y) * size;
        painter.rect_filled(Rect::from_min_max(at(-0.36, -0.12), at(-0.16, 0.12)), 0.02 * size, color);
        let cone = vec![at(-0.17, -0.12), at(0.04, -0.32), at(0.04, 0.32), at(-0.17, 0.12)];
        painter.add(Shape::convex_polygon(cone, color, Stroke::NONE));
        let stroke = Stroke::new(size / 12.0, color);
        for r in [0.2 * size, 0.36 * size] {
            painter.add(Shape::line(arc(at(0.04, 0.0), r, 0.3 * PI, 0.7 * PI), stroke));
        }
        return;
    }
    let font = egui::FontId::new(size, egui::FontFamily::Name(theme::ICONS.into()));
    painter.text(rect.center(), Align2::CENTER_CENTER, icon.glyph(), font, color);
}

/// a square button with a painted icon; `active` lights it in the accent colour
pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, active: bool, enabled: bool, tooltip: &str) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::splat(size), if enabled { Sense::click() } else { Sense::hover() });
    let response = off_sign(response, enabled);
    let hovered = enabled && response.hovered();
    let fill = if active {
        theme::alpha(ACCENT, if hovered { 0.32 } else { 0.22 })
    } else if response.is_pointer_button_down_on() && enabled {
        theme::lit(RAISED_HI, 0.08)
    } else if hovered {
        RAISED_HI.into()
    } else {
        RAISED.into()
    };
    let stroke = if active {
        Stroke::new(1.0, theme::alpha(ACCENT, 0.8))
    } else if hovered {
        Stroke::new(1.0, LINE)
    } else {
        Stroke::NONE
    };
    ui.painter().rect(rect, 7.0, fill, stroke, StrokeKind::Inside);
    let color = if !enabled {
        TEXT_FAINT
    } else if active {
        ACCENT
    } else if hovered {
        theme::STRONG
    } else {
        TEXT
    };
    paint_icon(ui.painter(), rect.shrink(size * 0.24), icon, color);
    accessible(ui, &response, 9, || match active {
        true => WidgetInfo::selected(Role::Button, enabled, true, tooltip),
        false => WidgetInfo::labeled(Role::Button, enabled, tooltip),
    });
    if tooltip.is_empty() { response } else { response.on_hover_text(tooltip) }
}

/// a toolbar button: icon + label
pub fn tool_button(ui: &mut Ui, icon: Icon, label: &str, enabled: bool, accent: bool) -> Response {
    labelled(ui, icon, label, enabled, accent, false)
}

/// a toolbar button that opens a menu: icon, label and the menu's arrow
pub fn menu_button(ui: &mut Ui, icon: Icon, label: &str, enabled: bool) -> Response {
    labelled(ui, icon, label, enabled, false, true)
}

fn labelled(ui: &mut Ui, icon: Icon, label: &str, enabled: bool, accent: bool, menu: bool) -> Response {
    let font = theme::medium(13.0);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, TEXT.into());
    let size = vec2(galley.size().x + if menu { 54.0 } else { 40.0 }, 28.0);
    let (rect, response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let response = off_sign(response, enabled);
    let hovered = enabled && response.hovered();
    let accent = accent && enabled;
    let base = if accent { theme::mix(RAISED, ACCENT, 0.22) } else { RAISED.into() };
    let fill = if response.is_pointer_button_down_on() && enabled {
        theme::lit(base, 0.12)
    } else if hovered {
        theme::lit(base, 0.06)
    } else {
        base
    };
    let stroke = if accent {
        Stroke::new(1.0, theme::alpha(ACCENT, 0.7))
    } else if hovered {
        Stroke::new(1.0, LINE)
    } else {
        Stroke::NONE
    };
    ui.painter().rect(rect, 7.0, fill, stroke, StrokeKind::Inside);
    let color = if !enabled {
        TEXT_FAINT.into()
    } else if accent {
        theme::lit(ACCENT, 0.25)
    } else {
        TEXT.into()
    };
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 17.0, rect.center().y), Vec2::splat(15.0));
    paint_icon(ui.painter(), icon_rect, icon, color);
    ui.painter().galley(pos2(rect.left() + 30.0, rect.center().y - galley.size().y / 2.0), galley, color);
    if menu {
        let arrow = Rect::from_center_size(pos2(rect.right() - 15.0, rect.center().y + 0.5), Vec2::splat(12.0));
        paint_icon(ui.painter(), arrow, Icon::Menu, if enabled { TEXT_DIM } else { TEXT_FAINT });
    }
    let kind = if menu { Role::ComboBox } else { Role::Button };
    accessible(ui, &response, 9, || WidgetInfo::labeled(kind, enabled, label));
    response
}

/// a rotary knob: drag up / down (shift: fine), double-click resets to 0. While hovered its face shows its value as
/// `fmt` writes it, short, and its tooltip as `said` says it, in words. A range either side of 0 lights the arc from
/// the middle.
pub fn knob(
    ui: &mut Ui,
    value: &mut f32,
    range: RangeInclusive<f32>,
    label: &str,
    color: Color32,
    fmt: impl Fn(f32) -> String,
    said: impl Fn(f32) -> String,
) -> Response {
    // small enough for a mixer strip to hold three in a row
    let d = 24.0;
    let (rect, response) = ui.allocate_exact_size(vec2(d + 4.0, d + 13.0), Sense::click_and_drag());
    // turned by dragging up and down
    let mut response = response.on_hover_and_drag_cursor(egui::CursorIcon::ResizeVertical);
    let (lo, hi) = (*range.start(), *range.end());
    let bipolar = lo < 0.0 && hi > 0.0;
    if response.dragged() {
        let fine = if ui.input(|i| i.modifiers.shift) { 0.2 } else { 1.0 };
        let delta = -response.drag_delta().y * (hi - lo) / 140.0 * fine;
        if delta != 0.0 {
            *value = (*value + delta).clamp(lo, hi);
            response.mark_changed();
        }
    }
    if response.double_clicked() {
        *value = 0f32.clamp(lo, hi);
        response.mark_changed();
    }
    let by = arrowed(ui, &response, (hi - lo) / 100.0);
    if by != 0.0 {
        *value = (*value + by).clamp(lo, hi);
        response.mark_changed();
    }
    let center = pos2(rect.center().x, rect.top() + d / 2.0 + 1.0);
    let painter = ui.painter();
    let (a0, a1) = (-0.75 * PI, 0.75 * PI);
    let t = ((*value - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0);
    let a = a0 + (a1 - a0) * t;
    painter.add(Shape::line(arc(center, d / 2.0 - 1.5, a0, a1), Stroke::new(3.0, WELL)));
    let from = if bipolar { 0.0 } else { a0 };
    if (a - from).abs() > 0.01 {
        let (x, y) = if a < from { (a, from) } else { (from, a) };
        painter.add(Shape::line(arc(center, d / 2.0 - 1.5, x, y), Stroke::new(3.0, color)));
    }
    let hovered = response.hovered() || response.dragged();
    let face = if hovered { RAISED_HI.into() } else { theme::mix(RAISED, RAISED_HI, 0.5) };
    painter.circle_filled(center, d / 2.0 - 5.0, face);
    painter.circle_stroke(center, d / 2.0 - 5.0, Stroke::new(1.0, LINE));
    let tip = center + (d / 2.0 - 7.0) * vec2(a.sin(), -a.cos());
    painter.line_segment(
        [center + (d / 2.0 - 14.0).max(0.0) * vec2(a.sin(), -a.cos()), tip],
        Stroke::new(2.0, if hovered { theme::STRONG } else { TEXT }),
    );
    let text = if hovered { fmt(*value) } else { label.to_string() };
    painter.text(
        pos2(rect.center().x, rect.bottom() - 6.0),
        Align2::CENTER_CENTER,
        text,
        theme::prop(9.0),
        if hovered { TEXT } else { TEXT_DIM }.into(),
    );
    accessible(ui, &response, 15, || WidgetInfo::slider(true, *value as f64, format!("{label}: {}", said(*value))));
    let keys = "drag up or down or use the arrow keys, shift for fine; double-click resets";
    response.on_hover_text(format!("{}\n({keys})", said(*value)))
}

/// the fader's dB to 0..1 travel (finer around 0 dB, like a console)
fn fader_pos(db: f32, lo: f32, hi: f32) -> f32 {
    let t = ((db - lo) / (hi - lo)).clamp(0.0, 1.0);
    t.powf(0.75)
}

fn fader_db(pos: f32, lo: f32, hi: f32) -> f32 {
    lo + (hi - lo) * pos.clamp(0.0, 1.0).powf(1.0 / 0.75)
}

/// a vertical channel fader in dB; double-click resets to 0 dB
pub fn fader(
    ui: &mut Ui,
    db: &mut f32,
    range: RangeInclusive<f32>,
    height: f32,
    color: Color32,
    enabled: bool,
) -> Response {
    let (lo, hi) = (*range.start(), *range.end());
    let (rect, response) =
        ui.allocate_exact_size(vec2(44.0, height), if enabled { Sense::click_and_drag() } else { Sense::hover() });
    let response = off_sign(response, enabled);
    // moved by dragging up and down
    let mut response =
        if enabled { response.on_hover_and_drag_cursor(egui::CursorIcon::ResizeVertical) } else { response };
    let track = Rect::from_min_max(
        pos2(rect.center().x + 6.0 - 2.0, rect.top() + 8.0),
        pos2(rect.center().x + 6.0 + 2.0, rect.bottom() - 8.0),
    );
    let y_of = |db: f32| track.bottom() - fader_pos(db, lo, hi) * track.height();
    if response.dragged() {
        let fine = if ui.input(|i| i.modifiers.shift) { 0.25 } else { 1.0 };
        let p = fader_pos(*db, lo, hi) - response.drag_delta().y / track.height() * fine;
        *db = ((fader_db(p, lo, hi) * 10.0).round() / 10.0).clamp(lo, hi);
        response.mark_changed();
    }
    if response.double_clicked() {
        *db = 0.0;
        response.mark_changed();
    }
    let by = arrowed(ui, &response, 0.5);
    if by != 0.0 {
        *db = ((*db + by) * 10.0).round() / 10.0;
        *db = db.clamp(lo, hi);
        response.mark_changed();
    }
    accessible(ui, &response, 6, || WidgetInfo::slider(enabled, *db as f64, format!("level {:+.1} dB", *db)));
    let painter = ui.painter();
    // every mark's tick, and the numbers of those a fader this tall has room for, 0 dB first: each 11 points from
    // the next, so that on a short fader no number runs into another
    let mut named: Vec<f32> = Vec::new();
    for mark in [0.0, 12.0, -24.0, -12.0, 6.0, -6.0, -48.0] {
        if mark < lo || mark > hi {
            continue;
        }
        let y = y_of(mark);
        let zero = mark == 0.0;
        painter.line_segment(
            [pos2(rect.left() + 14.0, y), pos2(track.left() - 3.0, y)],
            Stroke::new(1.0, if zero { TEXT_DIM } else { LINE }),
        );
        if named.iter().all(|n| (n - y).abs() >= 11.0) {
            named.push(y);
            painter.text(
                pos2(rect.left() + 12.0, y),
                Align2::RIGHT_CENTER,
                format!("{}", mark.abs() as i32),
                theme::prop(8.5),
                if zero { TEXT_DIM } else { TEXT_FAINT }.into(),
            );
        }
    }
    painter.rect_filled(track, 2.0, WELL);
    let y = y_of(*db);
    let fill = Rect::from_min_max(pos2(track.left(), y), track.max);
    painter.rect_filled(fill, 2.0, theme::alpha(color, if enabled { 0.55 } else { 0.25 }));
    let cap = Rect::from_center_size(pos2(track.center().x, y), vec2(24.0, 13.0));
    let hovered = response.hovered() || response.dragged();
    painter.rect(
        cap,
        3.0,
        if hovered { theme::lit(RAISED_HI, 0.15) } else { RAISED_HI.into() },
        Stroke::new(1.0, theme::lit(LINE, 0.2)),
        StrokeKind::Inside,
    );
    painter.line_segment(
        [pos2(cap.left() + 4.0, cap.center().y), pos2(cap.right() - 4.0, cap.center().y)],
        Stroke::new(1.5, if enabled { color } else { TEXT_FAINT.into() }),
    );
    response.on_hover_text(format!(
        "level {:+.1} dB relative to the role's target (drag, shift for fine, double-click: 0 dB)",
        *db
    ))
}

/// a vertical meter: `level` in dB on a `floor..0` scale, `peak` an optional marker
pub fn meter(ui: &mut Ui, size: Vec2, level: Option<f32>, floor: f32, peak: Option<f32>) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 2.0, WELL);
    let to_y = |db: f32| rect.bottom() - ((db - floor) / -floor).clamp(0.0, 1.0) * rect.height();
    if let Some(l) = level {
        let top = to_y(l);
        let segments: [(f32, f32, Color32); 4] = [
            (floor, -18.0, theme::GOOD.into()),
            (-18.0, -9.0, theme::mix(theme::GOOD, theme::WARN, 0.6)),
            (-9.0, -3.0, theme::WARN.into()),
            (-3.0, 0.0, theme::BAD.into()),
        ];
        for (a, b, c) in segments {
            let (ya, yb) = (to_y(a), to_y(b.min(l)));
            if l > a && yb < ya {
                painter.rect_filled(
                    Rect::from_min_max(pos2(rect.left() + 1.0, yb.max(top)), pos2(rect.right() - 1.0, ya)),
                    1.0,
                    theme::alpha(c, 0.85),
                );
            }
        }
    }
    if let Some(p) = peak {
        let y = to_y(p);
        painter.line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], Stroke::new(1.5, TEXT));
    }
    response
}

/// a toggle chip; returns the response (clicked = toggle)
pub fn chip(ui: &mut Ui, on: bool, text: &str, color: impl Into<Color32>) -> Response {
    let color: Color32 = color.into();
    let galley = ui.painter().layout_no_wrap(text.to_string(), theme::prop(12.0), TEXT.into());
    let size = vec2(galley.size().x + 18.0, 22.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hovered = response.hovered();
    let fill = if on {
        theme::alpha(color, if hovered { 0.42 } else { 0.3 })
    } else if hovered {
        RAISED_HI.into()
    } else {
        RAISED.into()
    };
    let stroke = Stroke::new(1.0, if on { theme::alpha(color, 0.9) } else { LINE.into() });
    ui.painter().rect(rect, CornerRadius::same(11), fill, stroke, StrokeKind::Inside);
    let tc = if on { theme::lit(color, 0.55) } else { TEXT_DIM.into() };
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, tc);
    accessible(ui, &response, 13, || WidgetInfo::selected(Role::CheckBox, true, on, text));
    response
}

/// The button for what a window is for (Create song, Open it, Play it as ...): filled with the accent, its label in the
/// ink that reads on it, roomier than a plain button. One a window, at the right of its foot (`foot`).
pub fn primary(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    let text = egui::RichText::new(label).strong().color(theme::ink_on(ACCENT));
    let button = egui::Button::new(text).fill(ACCENT).corner_radius(CornerRadius::same(8)).min_size(vec2(0.0, 30.0));
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = vec2(14.0, 5.0);
        ui.add_enabled(enabled, button)
    })
    .inner
}

/// A dialog shown as a modal, framed as a window is (its margins, corners, fill and shadow) rather than as egui frames a
/// modal, a popup's, so that a dialog and a window look alike; its first line is its `head`. It is never taller than the
/// window it opens in, nor than `DIALOG_MOST` (`Dialog::show`).
pub fn dialog(ctx: &egui::Context, id: &str) -> Dialog {
    Dialog(egui::Modal::new(egui::Id::unique(id)).frame(egui::Frame::window(&ctx.global_style())))
}

/// The room a dialog leaves above and below it, in points, within the window it opens in
pub const FIT_MARGIN: f32 = 16.0;

/// The tallest a dialog grows, in points, however tall the window it opens in: what it holds beyond that scrolls in
/// its body (`dialog_body`)
pub const DIALOG_MOST: f32 = 660.0;

/// A dialog (`dialog`), shown with `show`.
pub struct Dialog(egui::Modal);

impl Dialog {
    /// The dialog, with what `add` puts in it: its head and what stays under it, its body (`dialog_body`), the one part
    /// that scrolls, and its foot (`foot`). It is never taller than the window less `FIT_MARGIN` above and below, nor
    /// than `DIALOG_MOST`; the body takes what the rest leaves, so that the head and the buttons stay where they are.
    /// What a dialog with no body holds scrolls as a whole when the window is too small for it.
    pub fn show<R>(self, ctx: &egui::Context, add: impl FnOnce(&mut Ui) -> R) -> egui::ModalResponse<R> {
        self.0.show(ctx, |ui| {
            let m = ui.spacing().window_margin;
            let tall =
                (ctx.content_rect().height() - 2.0 * FIT_MARGIN - m.topf() - m.bottomf()).clamp(120.0, DIALOG_MOST);
            // a scroll bar of its own beside what it scrolls, not floating over its right edge, where the head's close
            // button is
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            // a dialog with a body is `tall`, its body taking what the rest leaves, and nothing else of it scrolls: a
            // scroll area around it would be offered no more height than the dialog took in its first frame
            let layer = ui.layer_id();
            let body = ui.data(|d| d.get_temp::<bool>(dialog_has_body(layer))).unwrap_or(false);
            ui.data_mut(|d| d.insert_temp(dialog_outer(layer), !body));
            if body {
                let bottom = ui.cursor().min.y + tall;
                ui.data_mut(|d| d.insert_temp(dialog_bottom(layer), bottom));
                return add(ui);
            }
            egui::ScrollArea::vertical()
                .id_salt("dialog")
                .max_height(tall)
                .auto_shrink([true, true])
                .show(ui, |ui| {
                    let bottom = ui.cursor().min.y + tall;
                    ui.data_mut(|d| d.insert_temp(dialog_bottom(layer), bottom));
                    add(ui)
                })
                .inner
        })
    }
}

/// where the dialog on `layer` ends, in points: as low as its body may reach with its foot under it
fn dialog_bottom(layer: egui::LayerId) -> egui::Id {
    egui::Id::unique(("dialog_bottom", layer))
}

/// how tall the foot of the dialog on `layer` was the frame before
fn dialog_foot(layer: egui::LayerId) -> egui::Id {
    egui::Id::unique(("dialog_foot", layer))
}

/// whether the dialog on `layer` had a body (`dialog_body`) the frame before
fn dialog_has_body(layer: egui::LayerId) -> egui::Id {
    egui::Id::unique(("dialog_has_body", layer))
}

/// whether the dialog on `layer` scrolls as a whole this frame (`Dialog::show`)
fn dialog_outer(layer: egui::LayerId) -> egui::Id {
    egui::Id::unique(("dialog_outer", layer))
}

/// the least room a dialog's body scrolls in, in points: a few lines
const BODY_LEAST: f32 = 96.0;

/// A dialog's body (`Dialog::show`): what `add` puts in it, scrolling in the room between what is above it and the
/// dialog's foot, so that the head, the choices above the body and the buttons stay in place and a dialog shows one
/// scroll bar. `steady` keeps the body that height whatever it holds, so that the dialog does not grow and shrink as a
/// search's results do; else it is as tall as what it holds, up to that room.
pub fn dialog_body<R>(ui: &mut Ui, id_salt: &str, steady: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    let layer = ui.layer_id();
    let bottom = ui.data(|d| d.get_temp::<f32>(dialog_bottom(layer))).unwrap_or(f32::INFINITY);
    // before a foot has been laid out once, about a foot's height: a rule and a row of buttons
    let foot = ui.data(|d| d.get_temp::<f32>(dialog_foot(layer))).unwrap_or(56.0);
    let room = (bottom - ui.cursor().min.y - foot - ui.spacing().item_spacing.y - 2.0).min(DIALOG_MOST);
    // in a window too short for the head, the foot and a body of a few lines, the whole dialog scrolls (`Dialog::show`)
    // and the body does not scroll in it
    let fits = room >= BODY_LEAST;
    ui.data_mut(|d| d.insert_temp(dialog_has_body(layer), fits));
    if !fits {
        if ui.data(|d| d.get_temp::<bool>(dialog_outer(layer))).unwrap_or(true) {
            return add(ui);
        }
        // the window has just become too short, and nothing scrolls the dialog as a whole until the next frame: the
        // body scrolls in what room there is meanwhile, so that the dialog never runs past the window
        ui.ctx().request_repaint();
        let area = egui::ScrollArea::vertical().id_salt(id_salt).max_height(room.max(0.0)).auto_shrink([false, true]);
        return area.show(ui, add).inner;
    }
    let area = egui::ScrollArea::vertical().id_salt(id_salt).max_height(room);
    let area = if steady {
        area.min_scrolled_height(room).auto_shrink([false, false])
    } else {
        area.auto_shrink([false, true])
    };
    let shown = area.show(ui, add);
    // a modal grows toward what it holds a frame at a time, and a page draws a frame only when something happens: until
    // the body has its room, another frame
    if steady && shown.inner_rect.height() + 0.5 < room {
        ui.ctx().request_repaint();
    }
    shown.inner
}

/// the room a window's title bar takes above what it holds, in points: its title, its close button and the line under
/// them
const TITLE_BAR: f32 = 40.0;

/// What a window of the studio (an `egui::Window` that sizes itself to what it holds) holds: what `add` puts in it, in
/// a scroll area of its own as tall as the studio's window leaves room for (`fit_height`). What does not fit scrolls
/// within it, its scroll bar beside it rather than over its right edge, so that in a small window its title, its close
/// button and its buttons stay in reach, as a dialog's do (`Dialog::show`). egui keeps a window within the studio's, so
/// a tall one moves up to fit. Called first in the window's `show`, the window made with `Fits::fits`: egui offers a
/// window's contents no more height than the window has, so its height follows what it holds.
pub fn fit<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let tall = fit_height(ui);
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    let out = egui::ScrollArea::vertical().id_salt("fit").max_height(tall).auto_shrink([true, true]).show(ui, add);
    // what it held and how much of it showed, for the window's height the next frame (`Fits`)
    let held = (out.content_size.y, out.inner_rect.height());
    ui.ctx().data_mut(|d| d.insert_temp(ui.layer_id().id.with("fit"), held));
    out.inner
}

/// A window of the studio that sizes itself to what it holds (`fit`).
pub trait Fits {
    /// The window under `id`, as tall as what it held the frame before and the title bar and margins round it, at most
    /// what the studio's window leaves room for (`FIT_MARGIN` above and below). egui keeps a window's height from when
    /// it was shown before (across sessions too, and from an earlier ludwie) and lets it only grow from what its
    /// contents took in it, so a window kept small would stay small and scroll what it holds inside that: its height is
    /// set each frame instead. The first frame, before anything is measured, egui offers it all the studio's height.
    fn fits(self, ctx: &egui::Context, id: egui::Id) -> Self;
}

impl Fits for egui::Window<'_> {
    fn fits(self, ctx: &egui::Context, id: egui::Id) -> Self {
        let window = self.id(id);
        match fitted_height(ctx, id) {
            Some(h) => window.min_height(h).max_height(h),
            None => window.default_height(f32::INFINITY),
        }
    }
}

/// How tall window `id` should be, whole: its contents' height the frame before (`fit`) and what the window round
/// them took then (its outer height less what showed of them), at most the studio's window less `FIT_MARGIN` above and
/// below; none before the window has been shown.
fn fitted_height(ctx: &egui::Context, id: egui::Id) -> Option<f32> {
    let (content, shown): (f32, f32) = ctx.data(|d| d.get_temp(id.with("fit")))?;
    let outer = ctx.memory(|m| m.area_rect(id))?.height();
    let room = (ctx.content_rect().height() - 2.0 * FIT_MARGIN).max(120.0);
    Some((content + (outer - shown)).min(room).round())
}

/// how tall what a window holds may be (`fit`), in points: the studio's window less `FIT_MARGIN` above and below, the
/// window's title bar and its margins
pub fn fit_height(ui: &Ui) -> f32 {
    let m = ui.spacing().window_margin;
    (ui.ctx().content_rect().height() - 2.0 * FIT_MARGIN - TITLE_BAR - m.topf() - m.bottomf()).max(120.0)
}

/// A dialog's head, as egui draws a window's title bar and the Add a recording mockups draw it: a band across the top of
/// the dialog in the fill of a window's title, its title in the middle and a close button at its right. For the dialogs
/// shown as a modal (`dialog`), which egui gives no title bar, so that every window opens alike. Returns whether the close
/// button was pressed.
pub fn head(ui: &mut Ui, title: &str) -> bool {
    let m = ui.spacing().window_margin;
    let width = ui.available_width();
    let row = 26.0;
    // the band, from the dialog's top edge, across it and its margins, its top corners the window's
    let band = Rect::from_min_size(
        ui.cursor().min - vec2(m.leftf(), m.topf()),
        vec2(width + m.leftf() + m.rightf(), m.topf() + row + m.bottomf() * 0.7),
    );
    let r = ui.visuals().window_corner_radius;
    let corners = CornerRadius { nw: r.nw, ne: r.ne, sw: 0, se: 0 };
    let fill = ui.visuals().widgets.open.weak_bg_fill;
    // drawn only where the dialog shows it: a dialog taller than its window scrolls, and its head with it
    let shows = ui.clip_rect().expand2(vec2(m.leftf().max(m.rightf()), m.topf()));
    ui.ctx().layer_painter(ui.layer_id()).with_clip_rect(shows).rect_filled(band, corners, fill);
    let (rect, _) = ui.allocate_exact_size(vec2(width, row), Sense::hover());
    let p = ui.painter().clone();
    p.text(rect.center(), Align2::CENTER_CENTER, title, theme::medium(16.0), TEXT_DIM.into());
    let close = Rect::from_center_size(pos2(rect.right() - 8.0, rect.center().y), Vec2::splat(16.0));
    let r = ui.interact(close, ui.scope_id().with(("head", title)), Sense::click()).on_hover_text("Close (Esc)");
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Close"));
    let x = close.shrink(2.0);
    let stroke = ui.style().interact(&r).fg_stroke;
    p.line_segment([x.left_top(), x.right_bottom()], stroke);
    p.line_segment([x.right_top(), x.left_bottom()], stroke);
    ui.advance_cursor_after_rect(Rect::from_min_max(rect.left_top(), pos2(rect.right(), band.bottom())));
    ui.add_space(m.topf());
    r.clicked()
}

/// A window's foot: a rule under what it holds, then its buttons from the right, the primary first (`primary`, then
/// Cancel), and whatever `add` puts after them on the left.
pub fn foot<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let top = ui.cursor().min.y;
    ui.add_space(10.0);
    let rule = ui.available_rect_before_wrap();
    ui.painter().hline(rule.x_range(), rule.top(), Stroke::new(1.0, theme::LINE_SOFT));
    ui.add_space(10.0);
    let row = ui.horizontal(|ui| ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add).inner);
    // its height, for a dialog's body to leave room for it (`dialog_body`)
    let tall = row.response.rect.bottom() - top;
    ui.data_mut(|d| d.insert_temp(dialog_foot(ui.layer_id()), tall));
    row.inner
}

/// A choice of one of a few (New song's From a genre, From a recording, From an example), as a segmented control: a
/// sunk track, the one chosen raised in it. Each of `choices` is a value, its label and what it does, as its tip; each
/// takes the keyboard as a button does. Returns whether the choice changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, chosen: &mut T, choices: &[(T, &str, &str)]) -> bool {
    segments(ui, chosen, choices, false)
}

/// `segmented` the height of a control, for a choice of one of a few in a row of the inspector or a tab's bar (a
/// section's length, its drum pattern, the drums' variant), where a window's segmented control would stand too tall
pub fn segmented_small<T: PartialEq + Copy>(ui: &mut Ui, chosen: &mut T, choices: &[(T, &str, &str)]) -> bool {
    segments(ui, chosen, choices, true)
}

fn segments<T: PartialEq + Copy>(ui: &mut Ui, chosen: &mut T, choices: &[(T, &str, &str)], small: bool) -> bool {
    let font = theme::medium(if small { 12.5 } else { 13.0 });
    let (pad, gap, inset, height) = if small { (10.0, 2.0, 2.0, 22.0) } else { (14.0, 2.0, 3.0, 28.0) };
    let (outer, inner) = if small { (7, 5) } else { (9, 7) };
    let galleys: Vec<_> = choices
        .iter()
        .map(|(_, label, _)| ui.painter().layout_no_wrap(label.to_string(), font.clone(), Color32::PLACEHOLDER))
        .collect();
    let widths: Vec<f32> = galleys.iter().map(|g| g.size().x + 2.0 * pad).collect();
    let total = widths.iter().sum::<f32>() + gap * choices.len().saturating_sub(1) as f32 + 2.0 * inset;
    let (track, _) = ui.allocate_exact_size(vec2(total, height + 2.0 * inset), Sense::hover());
    // the track, sunk under whatever it stands on and edged, so that it reads as one control on a panel and on the
    // ground alike, and its choices as the parts of it
    let p = theme::palette();
    ui.painter().rect(track, CornerRadius::same(outer), WELL, Stroke::new(1.0, LINE), StrokeKind::Inside);
    let mut changed = false;
    let mut x = track.left() + inset;
    for (((value, label, tip), galley), w) in choices.iter().zip(galleys).zip(widths) {
        let rect = Rect::from_min_size(pos2(x, track.top() + inset), vec2(w, height));
        x += w + gap;
        let r = ui.interact(rect, ui.scope_id().with(("segment", label)), Sense::click()).on_hover_text(*tip);
        let on = *chosen == *value;
        let radius = CornerRadius::same(inner);
        if on {
            // the choice made stands raised out of the track: a lighter face with an edge and a soft shadow under it
            let face = if theme::light() { p.raised } else { p.control_hi };
            let shade = egui::Shadow { offset: [0, 1], blur: 3, spread: 0, color: Color32::from_black_alpha(90) };
            ui.painter().add(shade.as_shape(rect, radius));
            ui.painter().rect(rect, radius, face, Stroke::new(1.0, p.hover_line), StrokeKind::Inside);
        } else if r.is_pointer_button_down_on() {
            ui.painter().rect_filled(rect, radius, p.pressed);
        } else if r.hovered() {
            ui.painter().rect_filled(rect, radius, theme::alpha(theme::STRONG, 0.08));
        }
        let ink = if on {
            theme::STRONG.into()
        } else if r.hovered() {
            TEXT.into()
        } else {
            Color32::from(TEXT_DIM)
        };
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
        accessible(ui, &r, inner, || WidgetInfo::selected(Role::RadioButton, true, on, *label));
        if r.clicked() && !on {
            *chosen = *value;
            changed = true;
        }
    }
    changed
}

/// A card to choose one way of several by (Add a recording's ways to add one): its icon in the accent, its title, and
/// what it does under it; the one chosen tinted with the accent and ringed with it. Returns its response (clicked =
/// chosen).
pub fn option_card(ui: &mut Ui, size: Vec2, on: bool, icon: Icon, title: &str, about: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let base = if on { theme::mix(RAISED, ACCENT, 0.2) } else { RAISED.into() };
    let fill = if r.hovered() && !on { RAISED_HI.into() } else { base };
    let stroke = if on { Stroke::new(1.5, ACCENT) } else { Stroke::new(1.0, LINE) };
    let p = ui.painter();
    p.rect(rect, CornerRadius::same(8), fill, stroke, StrokeKind::Inside);
    let inner = rect.shrink(12.0);
    paint_icon(p, Rect::from_min_size(inner.left_top(), vec2(16.0, 16.0)), icon, ACCENT);
    // the title wrapped in the card, as a long one would run past its edge, and what it does under it
    let heading = p.layout(title.to_string(), theme::medium(13.5), TEXT.into(), inner.width());
    let below = 24.0 + heading.size().y + 3.0;
    p.galley(inner.left_top() + vec2(0.0, 24.0), heading, TEXT.into());
    let words = p.layout(about.to_string(), theme::prop(11.5), TEXT_DIM.into(), inner.width());
    p.galley(inner.left_top() + vec2(0.0, below), words, TEXT_DIM.into());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    accessible(ui, &r, 8, || WidgetInfo::selected(Role::RadioButton, true, on, title));
    r
}

/// A window's first card: what the window is about (a recording, the song, a phone), as Add a recording shows the file it
/// adds: its icon on a tile, its name strong, a line about it under it, and what `right` puts at the card's right (a
/// button, a pill). Returns what `right` returns.
pub fn item_card<R>(ui: &mut Ui, icon: Icon, title: &str, about: &str, right: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(RAISED.into())
        .corner_radius(8.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let full = ui.available_width();
            // what goes at the right first, in a row as tall as the icon at the card's top right, in a child that takes
            // no room of the card's: its width is what the words beside the icon leave free
            let row = Rect::from_min_size(ui.cursor().min, vec2(full, 36.0));
            let layout = egui::Layout::right_to_left(egui::Align::Center);
            let mut side = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(layout));
            let r = right(&mut side);
            let taken = side.min_rect().width();
            // then the icon, and its words wrapped short of what is at the right
            ui.horizontal_top(|ui| {
                let (tile, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                ui.painter().rect_filled(tile, 6.0, WELL);
                paint_icon(ui.painter(), tile.shrink(10.0), icon, ACCENT);
                ui.vertical(|ui| {
                    ui.set_max_width((full - 36.0 - 8.0 - taken - 12.0).max(80.0));
                    ui.label(egui::RichText::new(title).strong().size(14.0).color(TEXT));
                    if !about.is_empty() {
                        ui.add(egui::Label::new(egui::RichText::new(about).size(12.0).color(TEXT_DIM)).wrap());
                    }
                });
            });
            r
        })
        .inner
}

/// A part of a window under its own heading ("How should it go in?", "Where and how often"), as Add a recording heads
/// them: the words a little larger than the window's, with room above them
pub fn part_head(ui: &mut Ui, text: &str) {
    ui.add_space(12.0);
    ui.label(egui::RichText::new(text).font(theme::medium(14.0)).color(TEXT));
    ui.add_space(4.0);
}

/// One of a window's numbered steps ("1 Point your phone's camera at the code"): its number in a small ring of the
/// accent, its words beside it, wrapped
pub fn numbered(ui: &mut Ui, n: usize, words: &str) {
    ui.horizontal_top(|ui| {
        let (ring, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
        ui.painter().circle(ring.center(), 9.0, theme::alpha(ACCENT, 0.14), Stroke::new(1.0, ACCENT));
        ui.painter().text(ring.center(), Align2::CENTER_CENTER, n.to_string(), theme::medium(11.0), ACCENT.into());
        ui.add(egui::Label::new(egui::RichText::new(words).color(TEXT)).wrap());
    });
    ui.add_space(4.0);
}

/// A row of a list to pick from (the command palette's): its words (`job`, laid out by the caller), and on the right the
/// keys that do it too as key caps; no fill but on the row picked (the accent's tint, with a bar of it at its left edge)
/// or under the pointer, so that a long list reads as a list rather than as a stack of buttons. `name` is what a screen
/// reader says. Returns its response (clicked = picked).
pub fn list_row(
    ui: &mut Ui,
    job: egui::text::LayoutJob,
    keys: &str,
    picked: bool,
    height: f32,
    name: &str,
) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let galley = ui.painter().layout_job(job);
    let p = ui.painter();
    if picked {
        p.rect_filled(rect, 6.0, theme::alpha(ACCENT, 0.16));
        let bar = Rect::from_min_size(rect.min + vec2(0.0, 6.0), vec2(3.0, (rect.height() - 12.0).max(4.0)));
        p.rect_filled(bar, 1.5, ACCENT);
    } else if r.hovered() {
        p.rect_filled(rect, 6.0, theme::alpha(theme::STRONG, 0.05));
    }
    let left = rect.left() + 12.0;
    let right = key_caps(p, pos2(rect.right() - 10.0, rect.center().y), keys);
    // the words cut short before the caps rather than under them
    let clip = Rect::from_min_max(pos2(left, rect.top()), pos2((right - 8.0).max(left), rect.bottom()));
    p.with_clip_rect(clip).galley(pos2(left, rect.center().y - galley.size().y / 2.0), galley, TEXT.into());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    accessible(ui, &r, 6, || WidgetInfo::selected(Role::Button, true, picked, name));
    r
}

/// Keys as key caps ("Cmd+Z" as two), drawn leftwards from `right_center`: each its name in a small rounded box of the
/// line's colour. Returns the left edge of the first.
fn key_caps(p: &egui::Painter, right_center: Pos2, keys: &str) -> f32 {
    let mut x = right_center.x;
    let caps: Vec<&str> = keys.split('+').map(str::trim).filter(|k| !k.is_empty()).collect();
    for cap in caps.iter().rev() {
        let galley = p.layout_no_wrap(cap.to_string(), theme::prop(11.0), TEXT_DIM.into());
        let w = (galley.size().x + 10.0).max(18.0);
        let r = Rect::from_min_size(pos2(x - w, right_center.y - 9.0), vec2(w, 18.0));
        p.rect(r, 4.0, theme::alpha(theme::STRONG, 0.04), Stroke::new(1.0, LINE), StrokeKind::Inside);
        p.galley(r.center() - galley.size() / 2.0, galley, TEXT_DIM.into());
        x = r.left() - 3.0;
    }
    x
}

/// The round button that plays and pauses a player (Infinite Radio's), as the site's radio page has it: a circle of the
/// accent, the play or pause icon in the ink that reads on it. `label` (Tune in, Play, Pause) is its tip and what a
/// screen reader says. Returns its response (clicked = toggled).
#[cfg(not(target_arch = "wasm32"))]
pub fn round_play(ui: &mut Ui, playing: bool, label: &str, size: f32) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let fill = if r.hovered() { theme::lit(ACCENT, 0.12) } else { ACCENT.into() };
    ui.painter().circle_filled(rect.center(), size / 2.0, fill);
    let (icon, nudge) = if playing { (Icon::Pause, 0.0) } else { (Icon::Play, size * 0.04) };
    let glyph = Rect::from_center_size(rect.center() + vec2(nudge, 0.0), Vec2::splat(size * 0.42));
    paint_icon(ui.painter(), glyph, icon, theme::ink_on(ACCENT));
    let r = r.on_hover_text(label).on_hover_cursor(egui::CursorIcon::PointingHand);
    accessible(ui, &r, CornerRadius::same((size / 2.0) as u8), || WidgetInfo::labeled(Role::Button, true, label));
    r
}

/// a small rounded label
/// a small rounded label; one wider than a whole line of its `Ui` is cut short with its full text on hover, so that it
/// never widens what holds it
pub fn pill(ui: &mut Ui, text: &str, color: impl Into<Color32>) -> Response {
    let color: Color32 = color.into();
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), theme::prop(11.0), color);
    job.wrap.max_width = (ui.max_rect().width() - 12.0).max(24.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = ui.painter().layout_job(job);
    let cut = galley.elided;
    let size = vec2(galley.size().x + 12.0, 18.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let response = if cut { response.on_hover_text(text) } else { response };
    ui.painter().rect(
        rect,
        CornerRadius::same(9),
        theme::alpha(color, 0.14),
        Stroke::new(1.0, theme::alpha(color, 0.45)),
        StrokeKind::Inside,
    );
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    response
}

/// a panel heading in small caps
pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text.to_uppercase()).size(11.0).strong().color(TEXT_DIM).extra_letter_spacing(0.8));
}

/// A menu's first line: what it acts on, strong, then what that is in a few faint words ("bass", "a part, reese")
pub fn menu_title(ui: &mut Ui, name: &str, about: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(egui::RichText::new(name).size(13.5).strong().color(TEXT));
        if !about.is_empty() {
            ui.label(egui::RichText::new(about).size(11.5).color(TEXT_FAINT));
        }
    });
}

/// The name of a group of a menu's items, in small faint capitals with a little room above it, so that a long menu
/// reads as a few short ones
pub fn menu_group(ui: &mut Ui, name: &str) {
    ui.add_space(5.0);
    ui.label(egui::RichText::new(name.to_uppercase()).size(9.5).strong().color(TEXT_FAINT).extra_letter_spacing(1.0));
}

/// A menu item: its words, and on the right, faint, the key that does it too (none when `keys` is empty)
pub fn menu_item(ui: &mut Ui, label: impl Into<egui::WidgetText>, keys: &str) -> Response {
    ui.add(egui::Button::new(label).shortcut_text(egui::RichText::new(keys).size(11.0).color(TEXT_FAINT)))
}

/// ludwie's docs on the web, which the help marks link into
pub const DOCS: &str = "https://ludwie.com/docs/";

/// A small (?) beside a control that is not obvious: hovered, it says in plain words what the control does; clicked, it
/// opens the page of the docs that says more (`page` under `DOCS`, such as "language/form.html#energy").
pub fn help(ui: &mut Ui, text: &str, page: &str) -> Response {
    let size = 14.0;
    let (rect, r) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let color: Color32 = if r.hovered() { TEXT } else { TEXT_FAINT }.into();
    ui.painter().circle_stroke(rect.center(), size / 2.0 - 1.0, Stroke::new(1.0, color));
    ui.painter().text(rect.center() + vec2(0.0, 0.5), Align2::CENTER_CENTER, "?", theme::prop(9.5), color);
    let r = r
        .on_hover_ui(|ui| {
            ui.set_max_width(300.0);
            ui.label(text);
            ui.add_space(3.0);
            ui.label(egui::RichText::new("Click for more in the docs").size(11.0).color(ACCENT));
        })
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if r.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(format!("{DOCS}{page}")));
    }
    r
}

/// a form's label, small and dim, with its help mark: for the left column of a grid of settings
pub fn label_help(ui: &mut Ui, label: &str, text: &str, page: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(egui::RichText::new(label).size(11.5).color(TEXT_DIM));
        help(ui, text, page);
    });
}

/// how wide the column of a panel's field labels is
pub const LABEL_WIDTH: f32 = 104.0;

/// A field of a panel, on a line of its own: its label (`label`) in a column `LABEL_WIDTH` wide, and its controls after
/// it, wrapping within the rest of the line. The line is as tall as what it holds this frame, so a field that wraps
/// onto another line, or one that comes and goes, moves the fields under it at once: a `Grid` lays each row out in
/// the height it had the frame before, centred, which left a row over the next.
pub fn field<R>(ui: &mut Ui, label: impl FnOnce(&mut Ui), controls: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal_top(|ui| {
        let size = vec2(LABEL_WIDTH, ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_size(size);
            label(ui);
        });
        ui.horizontal_wrapped(controls).inner
    })
    .inner
}

/// `add`'s controls kept together in a line that wraps (a [`field`]'s): on the line they start on when they fit in what
/// is left of it, else all on the next, as a slider stays between its two words. The width they took the frame before
/// decides, and a frame they took another in is drawn again at once (`Context::request_discard`).
pub fn together<R>(ui: &mut Ui, id_salt: impl egui::AsIdSalt, add: impl FnOnce(&mut Ui) -> R) -> R {
    let id = ui.make_persistent_id(("together", id_salt));
    let was: Option<f32> = ui.data(|d| d.get_temp(id));
    let started = ui.cursor().left() > ui.max_rect().left() + 0.5;
    if started && was.is_some_and(|w| w > ui.available_size_before_wrap().x + 0.5) {
        ui.end_row();
    }
    let r = ui.horizontal(add);
    let width = r.response.rect.width();
    ui.data_mut(|d| d.insert_temp(id, width));
    if was.is_none_or(|w| (w - width).abs() > 0.5) {
        ui.ctx().request_discard("controls kept together changed their width");
    }
    r.inner
}

/// the verdict score as a big coloured badge
pub fn score_badge(ui: &mut Ui, total: Option<f64>, height: f32) -> Response {
    let text = total.map_or("--".to_string(), |t| format!("{t:.0}"));
    let color = total.map_or(TEXT_FAINT.into(), |t| theme::score_color(t / 100.0));
    let galley = ui.painter().layout_no_wrap(text, theme::prop(height * 0.55), color);
    let size = vec2((galley.size().x + 22.0).max(height * 1.3), height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    ui.painter().rect(
        rect,
        CornerRadius::same((height / 2.0) as u8),
        theme::alpha(color, 0.16),
        Stroke::new(1.5, theme::alpha(color, 0.75)),
        StrokeKind::Inside,
    );
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    response
}

/// Which side of a [`row`] its closure lays out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// A row of widgets at its left and others at its right end, as a flex row with its ends apart that wraps: on one line
/// when both fit, else the right ones on a line of their own under the left, still at the right. `add` lays out one
/// side at a time, the left first, each left to right. The widths the sides took the frame before place them, and a
/// frame laid out on a stale guess is drawn again at once (`Context::request_discard`), so that a narrowing window
/// never draws one side over the other. Its input goes to the first pass only, so nothing is clicked twice.
pub fn row(ui: &mut Ui, id_salt: impl egui::AsIdSalt, mut add: impl FnMut(&mut Ui, Side)) {
    let id = ui.make_persistent_id(("row", id_salt));
    let was: Option<(f32, f32)> = ui.data(|d| d.get_temp(id));
    let width = ui.available_width();
    let gap = 2.0 * ui.spacing().item_spacing.x;
    let fits = |(left, right): (f32, f32)| left + gap + right <= width + 0.5;
    let one_line = was.is_none_or(fits);
    let right_was = was.map_or(0.0, |(_, right)| right);
    let sides = if one_line {
        ui.horizontal(|ui| {
            let left = ui.scope(|ui| add(ui, Side::Left)).response.rect.width();
            (left, right_end(ui, right_was, &mut add))
        })
        .inner
    } else {
        let left = ui.horizontal(|ui| ui.scope(|ui| add(ui, Side::Left)).response.rect.width()).inner;
        (left, ui.horizontal(|ui| right_end(ui, right_was, &mut add)).inner)
    };
    ui.data_mut(|d| d.insert_temp(id, sides));
    if fits(sides) != one_line || (sides.1 - right_was).abs() > 0.5 {
        ui.ctx().request_discard("a row's sides changed their widths");
    }
}

/// A [`row`]'s right side at the right end of what is left of the line, as wide as it was the pass before. Only the
/// width that falls within the line is taken from it (all its height): a side wider than it was runs past the end for
/// the one pass the row draws again, rather than widening what holds the row, as a resizable panel would keep.
fn right_end(ui: &mut Ui, right_was: f32, add: &mut impl FnMut(&mut Ui, Side)) -> f32 {
    let rest = ui.available_rect_before_wrap();
    let at = Rect::from_min_max(pos2((rest.right() - right_was).max(rest.left()), rest.top()), rest.max);
    let mut end =
        ui.new_child(egui::UiBuilder::new().max_rect(at).layout(egui::Layout::left_to_right(egui::Align::Center)));
    add(&mut end, Side::Right);
    let used = end.min_rect();
    let kept = Rect::from_x_y_ranges(used.left().max(at.left())..=used.right().min(at.right()), used.y_range());
    ui.advance_cursor_after_rect(kept);
    used.width()
}

/// Lays out `add` at the fullest of its `levels` of detail (0 the fullest) that fits the width there is: a bar of a
/// fixed height drops its labels one after another as the window narrows, where it cannot wrap. `add` draws a level
/// and says how wide it was; the width each level took when it was last drawn decides, a level not drawn yet is
/// tried, and a frame that did not fit is drawn again at once at the next level (`Context::request_discard`).
pub fn fitting<R>(
    ui: &mut Ui,
    id_salt: impl egui::AsIdSalt,
    levels: usize,
    add: impl FnOnce(&mut Ui, usize) -> (R, f32),
) -> R {
    let id = ui.make_persistent_id(("fitting", id_salt));
    let width = ui.available_width();
    let mut needs: Vec<f32> = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    needs.resize(levels, 0.0);
    let level = (0..levels).find(|&l| needs[l] == 0.0 || needs[l] <= width + 0.5).unwrap_or(levels - 1);
    let (out, needed) = add(ui, level);
    needs[level] = needed;
    ui.data_mut(|d| d.insert_temp(id, needs));
    if needed > width + 0.5 && level + 1 < levels {
        ui.ctx().request_discard("a bar dropped a label to fit");
    }
    out
}

/// a small status dot
pub fn dot(ui: &mut Ui, color: impl Into<Color32>) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5, color);
    response
}

/// "Cmd" on macOS, "Ctrl" elsewhere (for shortcut hints)
pub fn cmd_key(ctx: &egui::Context) -> &'static str {
    if ctx.os() == egui::os::OperatingSystem::Mac { "Cmd" } else { "Ctrl" }
}

/// a horizontal bar for a 0..1 value
pub fn bar(ui: &mut Ui, width: f32, value: f64, color: impl Into<Color32>) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 8.0), Sense::hover());
    ui.painter().rect_filled(rect, 4.0, WELL);
    let fill = Rect::from_min_size(rect.min, vec2(rect.width() * value.clamp(0.0, 1.0) as f32, rect.height()));
    ui.painter().rect_filled(fill, 4.0, color);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    /// what shows a control, and hands back its response
    type Shows<'a> = &'a dyn Fn(&mut Ui) -> Response;

    /// a frame of the control `show` shows, with the focus ring after it: the rings drawn, and the control's id
    fn frame(ctx: &egui::Context, show: Shows) -> (usize, egui::Id) {
        let ring = Stroke::new(2.0, ACCENT);
        let mut id = egui::Id::NULL;
        let mut out = ctx.run_ui(Default::default(), |ui| {
            id = show(ui).id;
            focus_ring(ui.ctx());
        });
        // the fonts' textures, which nothing draws here
        out.textures_delta.clear();
        (out.shapes.iter().filter(|s| matches!(&s.shape, Shape::Rect(r) if r.stroke == ring)).count(), id)
    }

    /// The pointer over what can be pressed shows the hand, a button egui draws and a box it draws alike; over a control
    /// that is off, the sign that it cannot be pressed now; over a canvas that takes presses, the arrow, its parts saying
    /// what they do themselves.
    #[test]
    fn the_pointer_says_what_a_press_does() {
        use egui::CursorIcon::{Default as Arrow, NotAllowed, PointingHand};
        let ctx = egui::Context::default();
        // the studio's own looks, which give a button the hand
        crate::theme::apply(&ctx, crate::theme::Look::Dark);
        let shown: [(&str, Shows, egui::CursorIcon); 7] = [
            ("a button", &|ui| ui.button("Play"), PointingHand),
            ("a box to tick", &|ui| ui.checkbox(&mut true, "Loop"), PointingHand),
            ("a button that is off", &|ui| ui.add_enabled(false, egui::Button::new("Play")), NotAllowed),
            (
                "the studio's icon button, off",
                &|ui| icon_button(ui, Icon::Play, 28.0, false, false, "Play"),
                NotAllowed,
            ),
            ("the studio's toolbar button, off", &|ui| tool_button(ui, Icon::Play, "Play", false, false), NotAllowed),
            ("a fader that is off", &|ui| fader(ui, &mut -6.0, -36.0..=12.0, 120.0, ACCENT.into(), false), NotAllowed),
            ("a canvas that takes presses", &|ui| ui.allocate_exact_size(vec2(900.0, 400.0), Sense::click()).1, Arrow),
        ];
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 900.0));
        for (what, show, want) in shown {
            // a frame with the pointer at `at`: the cursor it ends with, and where the control is
            let run = |at: Option<Pos2>| -> (egui::CursorIcon, Rect) {
                let events = at.map(|p| vec![egui::Event::PointerMoved(p)]).unwrap_or_default();
                let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
                let mut rect = Rect::NOTHING;
                let mut out = ctx.run_ui(input, |ui| {
                    rect = show(ui).rect;
                    pointer(ui.ctx());
                });
                // the fonts' textures, which nothing draws here
                out.textures_delta.clear();
                (out.platform_output.cursor_icon, rect)
            };
            let (_, rect) = run(None);
            // what the pointer is over is known a frame after it gets there
            run(Some(rect.center()));
            assert_eq!(run(Some(rect.center())).0, want, "{what}");
        }
    }

    #[test]
    fn whatever_has_the_keyboard_has_one_ring_an_egui_control_a_painted_area_and_a_painted_control_alike() {
        let ctx = egui::Context::default();
        let shown: [(&str, Shows); 3] = [
            ("a button", &|ui| ui.button("Play")),
            ("an area that takes a click", &|ui| ui.allocate_exact_size(vec2(120.0, 40.0), Sense::click()).1),
            ("a chip, which draws its own", &|ui| chip(ui, false, "verse", ACCENT)),
        ];
        for (what, show) in shown {
            // without the keyboard, no ring; given it, one
            let (none, id) = frame(&ctx, show);
            assert_eq!(none, 0, "{what}, without the keyboard");
            ctx.memory_mut(|m| m.request_focus(id));
            assert_eq!(frame(&ctx, show).0, 1, "{what}, with it");
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
    }

    #[test]
    fn a_field_is_as_tall_as_its_controls_that_frame_so_the_next_starts_under_them() {
        let ctx = egui::Context::default();
        let mut ends = Vec::new();
        // the first field's controls on one line, then on several as they come to need more room, then one again
        for count in [2, 9, 2] {
            let (mut end, mut next) = (0.0, 0.0);
            let mut out = ctx.run_ui(Default::default(), |ui| {
                ui.allocate_ui(vec2(320.0, 600.0), |ui| {
                    end = field(
                        ui,
                        |ui| _ = ui.label("Transitions"),
                        |ui| (0..count).map(|i| ui.button(format!("move {i}")).rect.bottom()).fold(0.0, f32::max),
                    );
                    next = field(ui, |ui| _ = ui.label("Playing"), |ui| ui.button("kick").rect.top());
                });
            });
            out.textures_delta.clear();
            assert!(end <= next, "{count} controls end at {end}, and the next field starts at {next}");
            ends.push(end);
        }
        assert!(ends[1] > ends[0] + 20.0 && (ends[2] - ends[0]).abs() < 0.5, "they wrapped and came back: {ends:?}");
    }

    #[test]
    fn a_window_that_fits_grows_to_what_it_holds_whatever_height_egui_kept_for_it() {
        // a studio window 1000 points tall; what the window holds 700 points tall. Shown first as an earlier ludwie
        // showed it (egui's default height, which egui then keeps), then as `fits` makes it.
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 1000.0))),
            ..Default::default()
        };
        let frames = |ctx: &egui::Context, fits: bool, n: usize| {
            let mut outer = Rect::NOTHING;
            for _ in 0..n {
                let mut out = ctx.run_ui(input(), |ui| {
                    let ctx = ui.ctx().clone();
                    let id = egui::Id::unique("fits");
                    let w = egui::Window::new("held").resizable(false).collapsible(false);
                    let w = if fits { w.fits(&ctx, id) } else { w.id(id) };
                    if let Some(r) = w.show(&ctx, |ui| {
                        fit(ui, |ui| {
                            ui.set_width(300.0);
                            ui.allocate_space(vec2(300.0, 700.0));
                        })
                    }) {
                        outer = r.response.rect;
                    }
                });
                out.textures_delta.clear();
            }
            outer
        };
        // the height an earlier ludwie left: kept, and what the window holds scrolls inside it
        let ctx = egui::Context::default();
        let kept = frames(&ctx, false, 4).height();
        assert!(kept < 600.0, "egui keeps its default height: {kept}");
        // the same window made with `fits`: as tall as what it holds, its title bar and margins round it
        let grown = frames(&ctx, true, 4).height();
        assert!(grown > 700.0 && grown <= 1000.0 - 2.0 * FIT_MARGIN, "it grows to what it holds: {grown}");
        // and what it holds is all of it in sight, nothing left to scroll
        let (content, shown): (f32, f32) =
            ctx.data(|d| d.get_temp(egui::Id::unique("fits").with("fit"))).expect("what it held, measured");
        assert!((content - shown).abs() < 1.0, "{content} held, {shown} in sight");
    }

    #[test]
    fn controls_kept_together_go_onto_the_next_line_as_one_when_they_do_not_fit_on_theirs() {
        let ctx = egui::Context::default();
        for (width, beside) in [(520.0, true), (300.0, false), (520.0, true)] {
            let (mut first, mut group) = (Rect::NOTHING, Vec::new());
            let mut out = ctx.run_ui(Default::default(), |ui| {
                ui.allocate_ui(vec2(width, 300.0), |ui| {
                    field(
                        ui,
                        |ui| _ = ui.label("Length"),
                        |ui| {
                            first = ui.add(egui::Button::new("8 bars").min_size(vec2(90.0, 0.0))).rect;
                            group = together(ui, "lengths", |ui| {
                                ["4", "8", "16", "32"].map(|b| ui.button(b).rect).to_vec()
                            });
                        },
                    );
                });
            });
            out.textures_delta.clear();
            let line = |r: &Rect| (r.center().y - group[0].center().y).abs() < 0.5;
            assert!(group.iter().all(line), "{width}: they stay on one line: {group:?}");
            assert_eq!(line(&first), beside, "{width}: beside the first control, or under it: {first:?} {group:?}");
            if !beside {
                assert!((group[0].left() - first.left()).abs() < 0.5, "{width}: from the start of the next line");
            }
        }
    }

    #[test]
    fn controls_kept_together_come_back_up_beside_the_control_before_them_once_they_fit_there_again() {
        // the width a group decides by is its own, not the line it was given: on the next line it would be the whole
        // line, which never fits beside the control before it
        let ctx = egui::Context::default();
        for (before, beside) in [(60.0, true), (240.0, false), (60.0, true)] {
            let (mut first, mut group) = (Rect::NOTHING, Vec::new());
            let mut out = ctx.run_ui(Default::default(), |ui| {
                ui.allocate_ui(vec2(420.0, 300.0), |ui| {
                    field(
                        ui,
                        |ui| _ = ui.label("Length"),
                        |ui| {
                            first = ui.add(egui::Button::new("8 bars").min_size(vec2(before, 0.0))).rect;
                            group = together(ui, "lengths", |ui| {
                                ["4", "8", "16", "32"].map(|b| ui.button(b).rect).to_vec()
                            });
                        },
                    );
                });
            });
            out.textures_delta.clear();
            let line = (first.center().y - group[0].center().y).abs() < 0.5;
            assert_eq!(line, beside, "after a control {before} wide: {first:?} {group:?}");
        }
    }

    #[test]
    fn every_icon_is_a_glyph_of_the_icon_font_and_the_text_font_draws_the_studios_punctuation() {
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::fonts());
        // the fonts are loaded with the first frame, whose textures nothing draws
        ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
        let icons = egui::FontId::new(16.0, egui::FontFamily::Name(theme::ICONS.into()));
        for icon in Icon::ALL {
            assert!(ctx.fonts_mut(|f| f.has_glyph(&icons, icon.glyph())), "no glyph {:?}", icon.glyph());
        }
        for c in "Aé·–—…→×÷±°ЖΩ".chars() {
            assert!(ctx.fonts_mut(|f| f.has_glyph(&theme::prop(13.0), c)), "no glyph {c}");
        }
    }

    #[test]
    fn every_page_a_help_mark_opens_is_in_the_docs_with_its_heading() {
        use std::path::Path;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let docs = root.join("../../docs/src");
        // an anchor as mdBook makes one of a heading
        let anchor = |heading: &str| -> String {
            heading
                .chars()
                .filter_map(|c| match c {
                    c if c.is_alphanumeric() || c == '_' || c == '-' => Some(c.to_ascii_lowercase()),
                    c if c.is_whitespace() => Some('-'),
                    _ => None,
                })
                .collect()
        };
        let mut sources = Vec::new();
        let mut dirs = vec![root.join("src")];
        while let Some(dir) = dirs.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    sources.push(std::fs::read_to_string(&p).unwrap());
                }
            }
        }
        let mut seen = 0;
        for src in &sources {
            for (i, _) in src.match_indices(".html#") {
                let start = src[..i].rfind('"').unwrap() + 1;
                let end = i + src[i..].find('"').unwrap();
                let (page, id) = src[start..end].split_once(".html#").unwrap();
                // a page of the docs is a folder and a name ("language/form"), not this test's own words
                let path_like =
                    |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || "-/".contains(c));
                if !page.contains('/') || !path_like(page) {
                    continue;
                }
                let md = std::fs::read_to_string(docs.join(format!("{page}.md")))
                    .unwrap_or_else(|_| panic!("no docs/src/{page}.md for a help mark"));
                let headings: Vec<String> = md
                    .lines()
                    .filter_map(|l| l.strip_prefix('#'))
                    .map(|h| anchor(h.trim_start_matches('#').trim()))
                    .collect();
                assert!(headings.iter().any(|h| h == id), "docs/src/{page}.md has no heading for #{id}");
                seen += 1;
            }
        }
        assert!(seen >= 10, "the studio's help marks link into the docs: {seen} links");
    }

    #[test]
    fn a_dialog_s_body_scrolls_between_its_head_and_its_foot_which_stay_in_the_window() {
        let ctx = egui::Context::default();
        for (w, h) in [(819.0, 437.0), (1440.0, 900.0), (819.0, 300.0)] {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
            let (mut frame, mut button) = (Rect::NOTHING, Rect::NOTHING);
            for _ in 0..6 {
                ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
                    let r = dialog(ui.ctx(), "test").show(ui.ctx(), |ui| {
                        ui.set_width(640.0);
                        head(ui, "New song");
                        ui.add_space(150.0);
                        dialog_body(ui, "body", true, |ui| {
                            for i in 0..80 {
                                ui.label(format!("row {i}"));
                            }
                        });
                        foot(ui, |ui| ui.button("Create song").rect)
                    });
                    frame = r.response.rect;
                    button = r.inner;
                })
                .drop_without_applying_deltas();
            }
            assert!(frame.bottom() <= h - FIT_MARGIN + 1.5 && frame.top() >= FIT_MARGIN - 1.5, "{w}x{h}: {frame:?}");
            if h > 400.0 {
                assert!(button.bottom() <= frame.bottom(), "{w}x{h}: the foot's button {button:?} is in {frame:?}");
            }
            assert!(frame.height() <= DIALOG_MOST + 40.0, "{w}x{h}: {frame:?}");
        }
    }

    #[test]
    fn a_dialog_stays_in_a_window_that_shrinks_under_it_in_the_first_frame_after() {
        let ctx = egui::Context::default();
        let mut frame = Rect::NOTHING;
        for h in [437.0, 437.0, 437.0, 437.0, 300.0] {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(819.0, h));
            ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
                let r = dialog(ui.ctx(), "shrink").show(ui.ctx(), |ui| {
                    ui.set_width(640.0);
                    head(ui, "New song");
                    ui.add_space(150.0);
                    dialog_body(ui, "body", true, |ui| {
                        for i in 0..80 {
                            ui.label(format!("row {i}"));
                        }
                    });
                    foot(ui, |ui| ui.button("Create song").rect)
                });
                frame = r.response.rect;
            })
            .drop_without_applying_deltas();
        }
        assert!(frame.bottom() <= 300.0 - FIT_MARGIN + 1.5, "the first frame at 300 points: {frame:?}");
    }

    fn window(width: f32) -> egui::RawInput {
        egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 300.0))), ..Default::default() }
    }

    /// a row of a side `left` wide and one `right` wide in a window as wide as each of `widths` in turn, two frames
    /// at each: where its sides were after each
    fn rows_at(widths: &[f32], left: f32, right: f32) -> Vec<(Rect, Rect)> {
        let ctx = egui::Context::default();
        let mut out = Vec::new();
        for &width in widths {
            let mut sides = (Rect::NOTHING, Rect::NOTHING);
            for _ in 0..2 {
                ctx.run_ui(window(width), |ui| {
                    row(ui, "row", |ui, side| {
                        let wide = if side == Side::Left { left } else { right };
                        let rect = ui.allocate_exact_size(vec2(wide, 20.0), Sense::hover()).0;
                        if side == Side::Left { sides.0 = rect } else { sides.1 = rect }
                    });
                })
                .drop_without_applying_deltas();
            }
            out.push(sides);
        }
        out
    }

    #[test]
    fn a_row_keeps_its_sides_on_one_line_when_they_fit_and_puts_the_right_one_under_the_left_when_not() {
        let seen = rows_at(&[600.0, 250.0, 600.0], 200.0, 100.0);
        for (i, (left, right)) in seen.iter().enumerate() {
            let width = [600.0, 250.0, 600.0][i];
            assert!((right.right() - width).abs() < 1.0, "{i}: the right side at the right end: {right:?}");
            if width == 600.0 {
                assert_eq!(left.top(), right.top(), "{i}: one line");
            } else {
                assert!(right.top() >= left.bottom() && right.left() > left.left(), "{i}: {left:?} {right:?}");
            }
        }
    }

    #[test]
    fn a_row_never_widens_the_resizable_panel_that_holds_it() {
        let ctx = egui::Context::default();
        let mut widths = Vec::new();
        for _ in 0..6 {
            ctx.run_ui(window(800.0), |ui| {
                let panel = egui::Panel::left("packs").resizable(true).default_size(200.0).size_range(100.0..=600.0);
                let shown = panel.show(ui, |ui| {
                    row(ui, "card", |ui, side| {
                        let wide = if side == Side::Left { 60.0 } else { 90.0 };
                        ui.allocate_exact_size(vec2(wide, 20.0), Sense::hover());
                    });
                });
                widths.push(shown.response.rect.width());
            })
            .drop_without_applying_deltas();
        }
        assert!(widths.iter().all(|w| (w - 200.0).abs() < 1.0), "the panel kept its width: {widths:?}");
    }

    #[test]
    fn a_bar_draws_the_fullest_of_its_levels_that_fits_its_width() {
        let ctx = egui::Context::default();
        let needs = [500.0, 300.0, 100.0];
        let levels: Vec<usize> = [400.0, 600.0, 50.0, 400.0]
            .iter()
            .map(|&width| {
                let mut level = usize::MAX;
                for _ in 0..2 {
                    ctx.run_ui(window(width), |ui| level = fitting(ui, "bar", 3, |_, l| (l, needs[l])))
                        .drop_without_applying_deltas();
                }
                level
            })
            .collect();
        assert_eq!(levels, [1, 0, 2, 1], "the fullest that fits; the last when none does");
    }
}
