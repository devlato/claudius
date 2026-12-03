//! The signal flow drawn as a diagram of the song's mix (design 0025): its tracks in a column, each a lane the sound
//! runs through from left to right, from its source through each effect of its chain, drawn as a block that shows
//! what it does, to its fader, pan, meter and sends; each group of tracks flowing into its bus, in a column of the
//! buses and the reverb and delay returns beside them; the buses and the returns flowing into the master, a rack of its
//! effects; and the master into the finished song. Each band between them is as thick as the level it carries, in the
//! colour of what it carries, and light runs along it with the beat while the song plays. While it plays, each band is
//! as thick as its track plays there and each lane glows by its share of the sound then, from the render's levels of
//! each track over the song (`RenderView::levels`).
//!
//! It is zoomed and panned as a map is (a pinch or the scroll wheel with Ctrl or Cmd zooms around the pointer, the
//! wheel or a drag of the background pans, Fit shows it all), and everything is edited where it is: a block opens its
//! settings with a click, moves along its chain or into another with a drag, switches off and on with its power button
//! and goes with ×; a + between two blocks adds one there; a lane's first block chooses the lane, and a track's mutes
//! and solos it. With the diagram focused, the arrows choose a block, Enter opens it, Delete takes it out, B switches
//! it off or on, F fits and + and − zoom.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Key, Modifiers, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2,
    vec2,
};
use ludwie_api::{Chain, Command, EFFECT_TEMPLATES, Graph, NodeKind, SongView, effect_summary, words};
use serde_json::{Value, json};

use super::graph::{chain_of, node_menu, set_chain, set_chains, set_loudness};
use super::{Cx, layer_color};
use crate::cmds::MixEdit;
use crate::theme::{self, ACCENT, LINE, RAISED, TEXT, TEXT_DIM, TEXT_FAINT, WELL};
use crate::widgets::commit;

/// a lane's height, the room between two lanes of a column and between two groups of tracks, in the world's units
/// (points at zoom 1)
const LANE_H: f32 = 84.0;
const LANE_GAP: f32 = 8.0;
const GROUP_GAP: f32 = 22.0;
/// a track's first block (what plays, its name, its mute and solo), and a bus's, a return's or the master's (its name
/// and what feeds it)
const SOURCE_W: f32 = 168.0;
const INPUT_W: f32 = 136.0;
/// an effect's block, and the room between two blocks, where + adds one
const BLOCK_W: f32 = 120.0;
const SLOT_W: f32 = 18.0;
/// a track's fader and pan, its sends, and the room at its end where its band leaves
const STRIP_W: f32 = 104.0;
const SENDS_W: f32 = 92.0;
const PORT_W: f32 = 12.0;
const COLUMN_GAP: f32 = 8.0;
/// the master's rack: its head (its name and what feeds it) over its effects, and its loudness under them
const RACK_HEAD: f32 = 52.0;
const RACK_FOOT: f32 = 72.0;
/// the room between two columns, where the bands run
const BAND_W: f32 = 120.0;
/// the finished song's card, at the end of it all
const OUT_W: f32 = 176.0;
const OUT_H: f32 = 116.0;
/// the margin around everything, and the room over the columns for their names
const PAD: f32 = 16.0;
const TITLE_H: f32 = 26.0;
pub(super) const MIN_ZOOM: f32 = 0.3;
pub(super) const MAX_ZOOM: f32 = 2.4;
/// under this zoom a block is its name and main value; over it, its picture and its knobs too
const DETAIL_ZOOM: f32 = 0.6;
/// the least zoom the diagram opens at, the rest of it a pan away: any smaller and its words cannot be read
const OPEN_ZOOM: f32 = 0.72;

/// What a lane is.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum LaneKind {
    /// a track, by its place in the song's tracks
    Track(usize),
    Bus(String),
    /// the reverb or the delay return
    Return(String),
    Master,
}

/// One lane: what it is, its node in the song's graph (what a click on its first block chooses, for the inspector),
/// what it is called and a line about it, its chain, its colour, where its sound goes, and where it is in the world:
/// its column (the tracks', the buses' and returns', the master's), its left edge, its top, its width and its height.
pub(super) struct Lane {
    pub kind: LaneKind,
    pub node: String,
    pub title: String,
    pub about: String,
    pub chain: Chain,
    pub fx: Vec<Value>,
    pub color: Color32,
    pub out: String,
    pub col: usize,
    pub x: f32,
    pub top: f32,
    pub w: f32,
    pub h: f32,
}

impl Lane {
    /// whether its chain runs down a rack, as the master's does, rather than along a row
    fn vertical(&self) -> bool {
        matches!(self.kind, LaneKind::Master)
    }

    /// its card
    pub(super) fn rect(&self) -> Rect {
        Rect::from_min_size(pos2(self.x, self.top), vec2(self.w, self.h))
    }

    /// its first block: a track's source, or the name of a bus, a return or the master and what feeds it
    fn first(&self) -> Rect {
        if self.vertical() {
            Rect::from_min_size(pos2(self.x + 8.0, self.top + 8.0), vec2(self.w - 16.0, RACK_HEAD - 12.0))
        } else {
            let w = if matches!(self.kind, LaneKind::Track(_)) { SOURCE_W } else { INPUT_W };
            Rect::from_min_size(pos2(self.x + 6.0, self.top + 6.0), vec2(w - 10.0, self.h - 12.0))
        }
    }

    /// where its chain starts: after its first block, so that the blocks of a column's lanes line up
    fn chain_start(&self) -> f32 {
        match self.kind {
            LaneKind::Master => self.top + RACK_HEAD,
            LaneKind::Track(_) => self.x + SOURCE_W,
            _ => self.x + INPUT_W,
        }
    }

    /// what choosing effect `i`'s block chooses: the effect, as the graph names it, or a return itself, whose one effect
    /// the inspector opens with it (a send's chain is not a node of its own)
    fn block_id(&self, i: usize) -> String {
        match self.kind {
            LaneKind::Return(_) => self.node.clone(),
            _ => format!("{}#{i}", self.chain.target()),
        }
    }

    /// effect `i`'s block: along its row, or down the master's rack
    fn block(&self, i: usize) -> Rect {
        if self.vertical() {
            let y = self.chain_start() + SLOT_W + i as f32 * (LANE_H + SLOT_W);
            Rect::from_min_size(pos2(self.x + (self.w - BLOCK_W) / 2.0, y), vec2(BLOCK_W, LANE_H))
        } else {
            let x = self.chain_start() + SLOT_W + i as f32 * (BLOCK_W + SLOT_W);
            Rect::from_min_size(pos2(x, self.top), vec2(BLOCK_W, LANE_H))
        }
    }

    /// the slot before effect `j` (after the last at `j == len`), where + adds one and a block dragged lands
    fn slot(&self, j: usize) -> Rect {
        if self.vertical() {
            let y = self.chain_start() + j as f32 * (LANE_H + SLOT_W);
            Rect::from_min_size(pos2(self.x + (self.w - BLOCK_W) / 2.0, y), vec2(BLOCK_W, SLOT_W))
        } else {
            let x = self.chain_start() + j as f32 * (BLOCK_W + SLOT_W);
            Rect::from_min_size(pos2(x, self.top), vec2(SLOT_W, LANE_H))
        }
    }

    /// where its chain ends, its last slot with it: across its row, or down its rack
    fn chain_end(&self) -> f32 {
        let s = self.slot(self.fx.len());
        if self.vertical() { s.bottom() } else { s.right() }
    }

    /// the slot a point of the world over it falls in: before the block it is nearest the start of
    fn slot_at(&self, p: Pos2) -> usize {
        let (along, step, half) = if self.vertical() {
            (p.y - self.chain_start(), LANE_H + SLOT_W, LANE_H / 2.0)
        } else {
            (p.x - self.chain_start(), BLOCK_W + SLOT_W, BLOCK_W / 2.0)
        };
        let j = ((along + half) / step).floor();
        (j.max(0.0) as usize).min(self.fx.len())
    }

    /// whether its chain is one a block may be added to, moved within, or taken out of (a return's is its one setting)
    fn editable(&self) -> bool {
        !matches!(self.kind, LaneKind::Return(_))
    }

    /// where its sound leaves it, at its right edge
    fn port(&self) -> Pos2 {
        pos2(self.x + self.w, self.top + self.h / 2.0)
    }

    /// where the `k`th of the `n` bands that feed it comes in, along its left edge, in the order of what they come from
    fn inlet(&self, k: usize, n: usize) -> Pos2 {
        let margin = if self.vertical() { RACK_HEAD / 2.0 } else { 16.0 };
        let (a, b) = (self.top + margin, self.top + self.h - margin);
        let y = if n <= 1 { (a + b) / 2.0 } else { a + (b - a) * k as f32 / (n - 1) as f32 };
        pos2(self.x, y)
    }

    /// its fader and pan (a track's), or its loudness (the master's, under its rack)
    fn strip_rect(&self, cols: &Columns) -> Rect {
        if self.vertical() {
            Rect::from_min_size(pos2(self.x + 8.0, self.chain_end() + 4.0), vec2(self.w - 16.0, RACK_FOOT - 12.0))
        } else {
            Rect::from_min_size(pos2(self.x + cols.strip, self.top + 8.0), vec2(STRIP_W, self.h - 16.0))
        }
    }

    /// a track's sends to the returns
    fn sends_rect(&self, cols: &Columns) -> Rect {
        Rect::from_min_size(pos2(self.x + cols.sends, self.top + 8.0), vec2(SENDS_W, self.h - 16.0))
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// The song's lanes and where they are: its tracks in the arrangement's order, a group of them for each bus, in the
/// order the groups first come; the buses its graph has, each beside its group, and the reverb and delay returns under
/// them; and the master's rack.
pub(super) fn lanes(song: &SongView, graph: &Graph) -> (Vec<Lane>, Layout) {
    let lane = |kind, node: String, title: String, about: String, chain, fx, color, out: &str, col| Lane {
        kind,
        node,
        title,
        about,
        chain,
        fx,
        color,
        out: out.to_string(),
        col,
        x: 0.0,
        top: 0.0,
        w: 0.0,
        h: LANE_H,
    };
    // the buses in the order their tracks first come, then any the graph has that no track runs into
    let mut graph_buses: Vec<&ludwie_api::Node> =
        graph.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Bus(_))).collect();
    graph_buses.sort_by(|a, b| a.row.total_cmp(&b.row));
    let mut buses: Vec<String> = Vec::new();
    for name in song.tracks.iter().map(|t| &t.bus).chain(graph_buses.iter().filter_map(|n| match &n.kind {
        NodeKind::Bus(name) => Some(name),
        _ => None,
    })) {
        if !buses.contains(name) {
            buses.push(name.clone());
        }
    }
    let mut out = Vec::new();
    for b in &buses {
        for (i, t) in song.tracks.iter().enumerate().filter(|(_, t)| t.bus == *b) {
            let sound = words::name_in_words(&t.sound);
            out.push(lane(
                LaneKind::Track(i),
                format!("track:{}", t.name),
                t.name.clone(),
                if t.duck > 0.01 { format!("{sound} · ducks {:.0}%", t.duck * 100.0) } else { sound },
                Chain::Track(t.name.clone()),
                t.fx.clone(),
                layer_color(song, &t.name),
                &format!("{b} bus"),
                0,
            ));
        }
    }
    for b in &buses {
        let Some(n) = graph_buses.iter().find(|n| n.kind == NodeKind::Bus(b.clone())) else { continue };
        let fed = song.tracks.iter().filter(|t| t.bus == *b).count();
        out.push(lane(
            LaneKind::Bus(b.clone()),
            n.id.clone(),
            format!("{b} bus"),
            format!("from {fed} track{}", plural(fed)),
            Chain::Bus(b.clone()),
            chain_of(song, &Chain::Bus(b.clone())),
            ACCENT.into(),
            "master",
            1,
        ));
    }
    for (name, color) in [("reverb", Color32::from(theme::INFO)), ("delay", Color32::from(ACCENT))] {
        let senders = song.tracks.iter().filter(|t| if name == "reverb" { t.reverb } else { t.delay } > 0.005).count();
        out.push(lane(
            LaneKind::Return(name.into()),
            format!("return:{name}"),
            format!("{name} return"),
            format!("sent from {senders} track{}", plural(senders)),
            Chain::Send(name.into()),
            chain_of(song, &Chain::Send(name.into())),
            color,
            "master",
            1,
        ));
    }
    out.push(lane(
        LaneKind::Master,
        "master".into(),
        "master".into(),
        format!("{:.1} LUFS, ceiling {:.1} dBTP", song.mix.lufs, song.mix.ceiling_db),
        Chain::Master,
        chain_of(song, &Chain::Master),
        ACCENT.into(),
        "the finished song",
        2,
    ));
    let layout = layout(&mut out);
    (out, layout)
}

/// A column's offsets from its left edge, the same for all its lanes, as a mixer's strips line up: a track's strip
/// (fader, pan, meter) after the longest chain, its sends after that, and the column's width, where its bands leave.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Columns {
    pub strip: f32,
    pub sends: f32,
    pub w: f32,
}

/// Where the diagram's parts are: each column's offsets, the finished song's card, and the world's size.
pub(super) struct Layout {
    pub cols: [Columns; 3],
    pub out: Rect,
    pub world: Vec2,
}

/// Places the lanes: the columns side by side with room for the bands between them; the tracks top to bottom, a
/// group's together and the groups apart; each bus at its group's middle and none over another, the returns under the
/// buses; the master's rack, as tall as its chain, at the middle of what feeds it; and the finished song after it.
fn layout(lanes: &mut [Lane]) -> Layout {
    let longest = |lanes: &[Lane], c: usize| {
        lanes.iter().filter(|l| l.col == c).map(|l| l.chain_end() - l.x).fold(0.0f32, f32::max)
    };
    let mut cols = [Columns::default(); 3];
    let x0 = PAD;
    for l in lanes.iter_mut().filter(|l| l.col == 0) {
        l.x = x0;
    }
    let c0 = longest(lanes, 0).max(SOURCE_W + SLOT_W);
    cols[0] = Columns {
        strip: c0 + COLUMN_GAP,
        sends: c0 + 2.0 * COLUMN_GAP + STRIP_W,
        w: c0 + 3.0 * COLUMN_GAP + STRIP_W + SENDS_W + PORT_W,
    };
    let x1 = x0 + cols[0].w + BAND_W;
    for l in lanes.iter_mut().filter(|l| l.col == 1) {
        l.x = x1;
    }
    let c1 = longest(lanes, 1).max(INPUT_W + SLOT_W);
    cols[1] = Columns { strip: c1 + COLUMN_GAP, sends: c1 + COLUMN_GAP, w: c1 + COLUMN_GAP + PORT_W };
    let x2 = x1 + cols[1].w + BAND_W;
    cols[2] = Columns { strip: 8.0, sends: 8.0, w: BLOCK_W + 28.0 };
    for l in lanes.iter_mut() {
        if l.col == 2 {
            l.x = x2;
        }
        l.w = cols[l.col].w;
    }
    // the tracks, a group of them for each bus
    let mut y = PAD + TITLE_H;
    let mut group: Option<String> = None;
    for l in lanes.iter_mut().filter(|l| l.col == 0) {
        if group.as_ref().is_some_and(|g| *g != l.out) {
            y += GROUP_GAP - LANE_GAP;
        }
        (l.top, l.h) = (y, LANE_H);
        y += LANE_H + LANE_GAP;
        group = Some(l.out.clone());
    }
    let spans: Vec<(String, f32, f32)> = {
        let mut s: Vec<(String, f32, f32)> = Vec::new();
        for l in lanes.iter().filter(|l| l.col == 0) {
            match s.iter_mut().find(|g| g.0 == l.out) {
                Some(g) => g.2 = l.top + l.h,
                None => s.push((l.out.clone(), l.top, l.top + l.h)),
            }
        }
        s
    };
    // the buses beside their groups, the returns under them
    let mut below = PAD + TITLE_H - LANE_GAP;
    let mut returns = false;
    for l in lanes.iter_mut().filter(|l| l.col == 1) {
        let want = match l.kind {
            LaneKind::Bus(_) => spans.iter().find(|g| g.0 == l.title).map_or(0.0, |g| (g.1 + g.2 - LANE_H) / 2.0),
            _ => 0.0,
        };
        let gap = if matches!(l.kind, LaneKind::Return(_)) && !returns {
            returns = true;
            GROUP_GAP
        } else {
            LANE_GAP
        };
        (l.top, l.h) = (want.max(below + gap), LANE_H);
        below = l.top + l.h;
    }
    let fed = lanes
        .iter()
        .filter(|l| l.col == 1)
        .fold((f32::MAX, f32::MIN), |(lo, hi), l| (lo.min(l.top), hi.max(l.top + l.h)));
    for l in lanes.iter_mut().filter(|l| l.col == 2) {
        l.h = RACK_HEAD + SLOT_W + l.fx.len() as f32 * (LANE_H + SLOT_W) + RACK_FOOT;
        let middle = if fed.0 <= fed.1 { (fed.0 + fed.1) / 2.0 } else { PAD + TITLE_H + l.h / 2.0 };
        l.top = (middle - l.h / 2.0).max(PAD + TITLE_H);
    }
    let out = match lanes.iter().find(|l| l.col == 2) {
        Some(m) => {
            Rect::from_min_size(pos2(m.x + m.w + BAND_W * 0.6, m.top + m.h / 2.0 - OUT_H / 2.0), vec2(OUT_W, OUT_H))
        }
        None => Rect::from_min_size(pos2(x2, PAD + TITLE_H), vec2(OUT_W, OUT_H)),
    };
    let bottom = lanes.iter().map(|l| l.top + l.h).fold(out.bottom(), f32::max) + PAD;
    Layout { cols, out, world: vec2(out.right() + PAD, bottom) }
}

/// The view's zoom and pan after zooming by `factor` around the point `at` (on the screen), the world's point under it
/// staying under it: `origin` is where the world's (0, 0) is drawn at no pan.
pub(super) fn zoomed(zoom: f32, pan: Vec2, origin: Pos2, at: Pos2, factor: f32) -> (f32, Vec2) {
    let z = (zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
    let under = (at - origin) / zoom + pan;
    (z, under - (at - origin) / z)
}

/// The zoom and pan that show all of a world `world` big in a view `view` big: never larger than as it is.
pub(super) fn fitted(world: Vec2, view: Vec2) -> (f32, Vec2) {
    let z = (view.x / world.x.max(1.0)).min(view.y / world.y.max(1.0)).clamp(MIN_ZOOM, 1.0);
    (z, Vec2::ZERO)
}

/// The zoom and pan the diagram opens at: all of it, where it can be read so (`OPEN_ZOOM`); else as small as can be
/// read, from the top left, the rest a pan away.
pub(super) fn opened(world: Vec2, view: Vec2) -> (f32, Vec2) {
    let (z, pan) = fitted(world, view);
    (z.max(OPEN_ZOOM.min(1.0)), pan)
}

/// a pan kept to the world: never further than its edge from any side, a little room to spare
pub(super) fn clamped(pan: Vec2, zoom: f32, world: Vec2, view: Vec2) -> Vec2 {
    let max = (world - view / zoom).max(Vec2::ZERO) + Vec2::splat(PAD);
    pan.clamp(-Vec2::splat(PAD), max)
}

/// whether an effect is switched off (`{"fx": "off", "effect": ...}`, design 0025)
pub(super) fn is_off(e: &Value) -> bool {
    e.get("fx").and_then(Value::as_str) == Some("off")
}

/// the effect itself, switched off or not
pub(super) fn inner(e: &Value) -> &Value {
    if is_off(e) { e.get("effect").unwrap_or(e) } else { e }
}

/// the effect switched off, or on again, with all its settings as they were
pub(super) fn switched(e: &Value) -> Value {
    if is_off(e) { inner(e).clone() } else { json!({"fx": "off", "effect": e}) }
}

/// Effect `from` of one chain (`fx`) moved to slot `to` of another (`into`, the same chain when `None`), as a block
/// dragged lands: the chains as they are then, the first and the second.
pub(super) fn moved(fx: &[Value], from: usize, into: Option<&[Value]>, to: usize) -> (Vec<Value>, Option<Vec<Value>>) {
    let mut a = fx.to_vec();
    if from >= a.len() {
        return (a, into.map(<[Value]>::to_vec));
    }
    let e = a.remove(from);
    match into {
        None => {
            // a slot after the block's old place is one nearer now it is out
            let to = if to > from { to - 1 } else { to };
            a.insert(to.min(a.len()), e);
            (a, None)
        }
        Some(other) => {
            let mut b = other.to_vec();
            b.insert(to.min(b.len()), e);
            (a, Some(b))
        }
    }
}

/// The first number in a setting: a number as it is, the first of a moving value's, a value by section's own.
fn first_number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Array(a) => a.iter().find_map(first_number),
        Value::Object(o) => o.get("default").and_then(first_number).or_else(|| o.values().find_map(first_number)),
        _ => None,
    }
}

fn setting(e: &Value, k: &str, or: f64) -> f64 {
    e.get(k).and_then(first_number).unwrap_or(or)
}

/// The response in dB of one band of an equalizer or filter at `f` Hz, by the biquads of Robert Bristow-Johnson's
/// cookbook at 48 kHz: `kind` as the song names it, its frequency, gain and Q.
pub(super) fn band_db(kind: &str, f0: f64, gain_db: f64, q: f64, f: f64) -> f64 {
    let sr = 48_000.0;
    let w0 = std::f64::consts::TAU * f0.clamp(10.0, sr * 0.49) / sr;
    let (cw, sw) = (w0.cos(), w0.sin());
    let q = q.max(0.05);
    let alpha = sw / (2.0 * q);
    let a = 10f64.powf(gain_db / 40.0);
    let (b0, b1, b2, a0, a1, a2) = match kind {
        "lowpass" | "lp" | "ladder" => {
            ((1.0 - cw) / 2.0, 1.0 - cw, (1.0 - cw) / 2.0, 1.0 + alpha, -2.0 * cw, 1.0 - alpha)
        }
        "highpass" | "hp" => ((1.0 + cw) / 2.0, -(1.0 + cw), (1.0 + cw) / 2.0, 1.0 + alpha, -2.0 * cw, 1.0 - alpha),
        "bandpass" | "bp" => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cw, 1.0 - alpha),
        "notch" => (1.0, -2.0 * cw, 1.0, 1.0 + alpha, -2.0 * cw, 1.0 - alpha),
        "peak" => (1.0 + alpha * a, -2.0 * cw, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cw, 1.0 - alpha / a),
        "lowshelf" => {
            let s = 2.0 * a.sqrt() * alpha;
            (
                a * ((a + 1.0) - (a - 1.0) * cw + s),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cw),
                a * ((a + 1.0) - (a - 1.0) * cw - s),
                (a + 1.0) + (a - 1.0) * cw + s,
                -2.0 * ((a - 1.0) + (a + 1.0) * cw),
                (a + 1.0) + (a - 1.0) * cw - s,
            )
        }
        "highshelf" => {
            let s = 2.0 * a.sqrt() * alpha;
            (
                a * ((a + 1.0) + (a - 1.0) * cw + s),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cw),
                a * ((a + 1.0) + (a - 1.0) * cw - s),
                (a + 1.0) - (a - 1.0) * cw + s,
                2.0 * ((a - 1.0) - (a + 1.0) * cw),
                (a + 1.0) - (a - 1.0) * cw - s,
            )
        }
        _ => return 0.0,
    };
    // |H(e^jw)| at f
    let w = std::f64::consts::TAU * f / sr;
    let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
    let num = ((b0 + b1 * c1 + b2 * c2).powi(2) + (b1 * s1 + b2 * s2).powi(2)).sqrt();
    let den = ((a0 + a1 * c1 + a2 * c2).powi(2) + (a1 * s1 + a2 * s2).powi(2)).sqrt();
    20.0 * (num / den.max(1e-12)).max(1e-9).log10()
}

/// An effect's frequency response in dB at `f` Hz, where it has one (an equalizer, a filter); `None` otherwise.
pub(super) fn response_db(e: &Value, f: f64) -> Option<f64> {
    match e.get("fx").and_then(Value::as_str)? {
        "eq" => Some(
            e.get("bands")?
                .as_array()?
                .iter()
                .map(|b| {
                    band_db(
                        b.get("kind").and_then(Value::as_str).unwrap_or("peak"),
                        setting(b, "freq", 1000.0),
                        setting(b, "gain_db", 0.0),
                        setting(b, "q", 0.707),
                        f,
                    )
                })
                .sum(),
        ),
        "filter" => {
            let mode = e.get("mode").and_then(Value::as_str).unwrap_or("lp");
            let q = 0.707 + 9.0 * setting(e, "res", 0.0).clamp(0.0, 1.0);
            let one = band_db(mode, setting(e, "cutoff", 1000.0), 0.0, q, f);
            // the ladder falls at 24 dB an octave: two poles' worth more
            Some(if mode == "ladder" { 2.0 * one } else { one })
        }
        _ => None,
    }
}

/// A compressor's or limiter's level out (dB) for a level in, with its knee; `None` for an effect of no such curve.
pub(super) fn transfer_db(e: &Value, input: f64) -> Option<f64> {
    let (threshold, ratio, knee, makeup) = match e.get("fx").and_then(Value::as_str)? {
        "compressor" => (
            setting(e, "threshold_db", -18.0),
            setting(e, "ratio", 4.0).max(1.0),
            setting(e, "knee_db", 0.0).max(0.0),
            setting(e, "makeup_db", 0.0),
        ),
        "limiter" => (setting(e, "ceiling_db", -1.0), 1000.0, 0.0, 0.0),
        _ => return None,
    };
    let over = input - threshold;
    let out = if knee > 0.0 && over.abs() <= knee / 2.0 {
        input + (1.0 / ratio - 1.0) * (over + knee / 2.0).powi(2) / (2.0 * knee)
    } else if over > 0.0 {
        threshold + over / ratio
    } else {
        input
    };
    Some(out + makeup)
}

/// A saturator's shape: what `x` (−1 to 1) comes out as, through `kind` at `drive_db`.
pub(super) fn shaped(kind: &str, drive_db: f64, x: f64) -> f64 {
    let d = 10f64.powf(drive_db / 20.0);
    let v = x * d;
    let y = match kind {
        "hard" => v.clamp(-1.0, 1.0),
        "fold" => (v * std::f64::consts::FRAC_PI_2).sin(),
        "tube" => (v + 0.2).tanh() - 0.2f64.tanh(),
        "tape" => v / (1.0 + v.abs()),
        _ => v.tanh(),
    };
    // drawn at the level it comes out, the curve's own tops at the frame's
    let top = match kind {
        "hard" | "fold" => 1.0,
        "tube" => ((d + 0.2).tanh() - 0.2f64.tanh()).abs().max(((-d + 0.2).tanh() - 0.2f64.tanh()).abs()),
        "tape" => d / (1.0 + d),
        _ => d.tanh(),
    };
    y / top.max(1e-9)
}

// ----- drawing and working with it -----

/// where the world's points are drawn: `origin` the world's (0, 0) at no pan, at `zoom`, moved by `pan` (world units)
#[derive(Clone, Copy)]
struct Map {
    origin: Pos2,
    zoom: f32,
    pan: Vec2,
}

impl Map {
    fn pos(&self, p: Pos2) -> Pos2 {
        self.origin + (p.to_vec2() - self.pan) * self.zoom
    }

    fn rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.pos(r.min), self.pos(r.max))
    }

    fn world(&self, p: Pos2) -> Pos2 {
        Pos2::ZERO + (p - self.origin) / self.zoom + self.pan
    }
}

/// The diagram, in what the inspector leaves of the width.
pub(super) fn show(ui: &mut Ui, cx: &mut Cx, song: &SongView, graph: &Graph) {
    let (lanes, lay) = lanes(song, graph);
    let full = ui.available_rect_before_wrap();
    // a strip along the top for the zoom's buttons, then the diagram
    let bar = Rect::from_min_size(full.min, vec2(full.width(), 30.0));
    let canvas = Rect::from_min_max(pos2(full.left(), bar.bottom()), full.max);
    let view = canvas.size().max(vec2(40.0, 40.0));
    let origin = canvas.min;
    let id = ui.scope_id().with("flow-lanes");

    // opened afresh: all of it in view, where it can be read so
    let g = &mut cx.view.graph;
    if g.scene == Rect::ZERO || g.zoom <= 0.0 {
        (g.zoom, g.pan) = opened(lay.world, view);
        g.scene = canvas;
    }
    toolbar(ui, cx, bar, lay.world, view, origin);

    let resp = ui.interact(canvas, id, Sense::click_and_drag());
    let focused = ui.memory(|m| m.has_focus(id));
    if resp.clicked() || resp.drag_started() {
        ui.memory_mut(|m| m.request_focus(id));
    }
    // a click on the background dismisses what is chosen; a drag pans and keeps it, so the inspector stays and the view
    // keeps its size through the pan
    if resp.clicked() {
        cx.view.graph.selected = None;
    }
    if focused {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() },
            )
        });
    }
    // zoom around the pointer, pan with the wheel or a drag of the background
    let g = &mut cx.view.graph;
    let pointer = ui.input(|i| i.pointer.hover_pos()).filter(|p| canvas.contains(*p));
    if let Some(at) = pointer {
        let (zoom, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
        if (zoom - 1.0).abs() > 1e-4 {
            (g.zoom, g.pan) = zoomed(g.zoom, g.pan, origin, at, zoom);
        } else if scroll != Vec2::ZERO {
            g.pan -= scroll / g.zoom;
        }
    }
    if resp.dragged() {
        g.pan -= resp.drag_delta() / g.zoom;
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    g.pan = clamped(g.pan, g.zoom, lay.world, view);
    let map = Map { origin, zoom: g.zoom, pan: g.pan };

    let painter = ui.painter_at(canvas);
    painter.rect_filled(canvas, 0.0, theme::alpha(Color32::BLACK, 0.12));
    dots(&painter, &map, canvas);
    titles(&painter, &map, &lanes, &lay);
    // the lane under the pointer, else the one chosen: its bands lit, the others dimmed, so that its way is seen
    let chosen = cx.view.graph.selected.as_deref().and_then(|s| {
        lanes
            .iter()
            .position(|l| s == l.node || s.strip_prefix(l.chain.target().as_str()).is_some_and(|r| r.starts_with('#')))
    });
    let focus = pointer.and_then(|p| lanes.iter().position(|l| map.rect(l.rect()).contains(p))).or(chosen);
    let mut drag: Option<Dragging> = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(canvas), |ui| {
        ui.set_clip_rect(canvas);
        bands(ui, cx, song, &map, &lanes, &lay, focus);
        // what each lane gives the sound now, while the song plays, which its card glows by
        let share = shares(&lanes, &live(cx, song, &lanes));
        for (li, lane) in lanes.iter().enumerate() {
            let r = map.rect(lane.rect());
            if !r.intersects(canvas) {
                continue;
            }
            card(ui, &map, r, lane, focus == Some(li), share.get(li).copied().unwrap_or(0.0));
            signal(ui, &map, lane, &lay.cols[lane.col]);
            match lane.kind {
                LaneKind::Track(i) => source(ui, cx, song, &map, lane, i),
                _ => inputs(ui, cx, song, &map, lane),
            }
            if let Some(d) = chain(ui, cx, song, &map, lane, &lanes) {
                drag = Some(d);
            }
            strip(ui, cx, song, &map, lane, &lay.cols[lane.col]);
            if let LaneKind::Track(i) = lane.kind {
                sends(ui, cx, song, &map, lane, i, &lay.cols[0]);
            }
            port(ui, &map, lane);
        }
        finished(ui, cx, song, &map, lay.out);
        if let Some(d) = &drag {
            landing(ui, &map, &lanes, d);
        }
    });
    if cx.player.is_playing() {
        ui.ctx().request_repaint();
    }
    if let Some(d) = drag
        && d.stopped
    {
        land(cx, song, &lanes, &map, d);
    }
    // a block or a lane's first block clicked takes the keys too, as the background does, the one already chosen as
    // well (a setting typed in the inspector had them): else they went to the arrangement
    if std::mem::take(&mut cx.view.graph.take_keys) {
        ui.memory_mut(|m| m.request_focus(id));
    }
    if focused {
        keys(ui, cx, song, &lanes, lay.world, view, origin);
    }
}

/// A lane's card: raised from the ground with a soft shadow under it and edged, its edge in its colour while the pointer
/// is over it or it is chosen. While the song plays it glows in its colour by `glow`, its share of the sound now
/// (`shares`), as a light behind it.
fn card(ui: &Ui, map: &Map, r: Rect, lane: &Lane, lit: bool, glow: f32) {
    let z = map.zoom.min(1.0);
    let radius = CornerRadius::same((10.0 * z).round() as u8);
    let shadow = egui::Shadow {
        offset: [0, (2.0 * z).round() as i8],
        blur: (12.0 * z).round() as u8,
        spread: 0,
        color: Color32::from_black_alpha(if theme::light() { 28 } else { 90 }),
    };
    ui.painter().add(shadow.as_shape(r, radius));
    if glow > 0.02 {
        let light = egui::Shadow {
            offset: [0, 0],
            blur: (22.0 * z).round() as u8,
            spread: (6.0 * z * glow).round() as u8,
            color: theme::alpha(lane.color, 0.65 * glow),
        };
        ui.painter().add(light.as_shape(r, radius));
    }
    let edge = if lit {
        Stroke::new(1.5, theme::alpha(lane.color, 0.9))
    } else if glow > 0.02 {
        Stroke::new(1.0 + glow, theme::alpha(lane.color, 0.35 + 0.55 * glow))
    } else {
        Stroke::new(1.0, LINE)
    };
    ui.painter().rect(r, radius, RAISED, edge, StrokeKind::Inside);
}

/// the ground's dots, every 32 points of the world, as a canvas has them, so that a pan is seen as one
fn dots(p: &egui::Painter, map: &Map, canvas: Rect) {
    if map.zoom < 0.5 {
        return;
    }
    let step = 32.0;
    let (a, b) = (map.world(canvas.min), map.world(canvas.max));
    let ink = theme::alpha(TEXT_FAINT, if theme::light() { 0.35 } else { 0.22 });
    let r = map.zoom.clamp(0.7, 1.3);
    let mut x = (a.x / step).floor() * step;
    while x <= b.x {
        let mut y = (a.y / step).floor() * step;
        while y <= b.y {
            p.circle_filled(map.pos(pos2(x, y)), r, ink);
            y += step;
        }
        x += step;
    }
}

/// the columns' names over them, and the finished song's
fn titles(p: &egui::Painter, map: &Map, lanes: &[Lane], lay: &Layout) {
    let k = map.zoom.clamp(0.6, 1.3);
    let font = theme::medium(11.5 * k);
    for (c, name) in ["Tracks", "Buses and returns", "Master"].into_iter().enumerate() {
        let Some(top) = lanes.iter().filter(|l| l.col == c).map(|l| l.top).reduce(f32::min) else { continue };
        let x = lanes.iter().find(|l| l.col == c).map_or(PAD, |l| l.x);
        p.text(map.pos(pos2(x + 4.0, top - 9.0)), Align2::LEFT_BOTTOM, name, font.clone(), TEXT_DIM.into());
    }
    let out = lay.out;
    p.text(map.pos(pos2(out.left() + 4.0, out.top() - 9.0)), Align2::LEFT_BOTTOM, "Out", font, TEXT_DIM.into());
}

/// Each lane's level now, while the song plays, as an amplitude (1: full scale; 0: silent): a track's as the render
/// heard it there (`mixer::level_at`), a bus's the power of the tracks that go into it, a return's that of the sends
/// into it, the master's the song's own (its waveform). Empty while the song is stopped or the render has no levels.
fn live(cx: &Cx, song: &SongView, lanes: &[Lane]) -> Vec<f32> {
    let Some(rv) = cx.state.render.as_ref().filter(|r| cx.player.is_playing() && !r.levels.is_empty()) else {
        return Vec::new();
    };
    let at = cx.player.position();
    let solo = super::any_solo(song);
    let track = |i: usize| {
        let t = &song.tracks[i];
        if t.muted || (solo && !t.solo) { 0.0 } else { super::mixer::level_at(rv, &t.name, at).unwrap_or(0.0) }
    };
    let power = |f: &dyn Fn(usize) -> f32| (0..song.tracks.len()).map(|i| f(i).powi(2)).sum::<f32>().sqrt();
    lanes
        .iter()
        .map(|l| match &l.kind {
            LaneKind::Track(i) => track(*i),
            LaneKind::Bus(b) => power(&|i| if &song.tracks[i].bus == b { track(i) } else { 0.0 }),
            LaneKind::Return(r) => power(&|i| {
                let t = &song.tracks[i];
                track(i)
                    * if r == "reverb" {
                        t.reverb
                    } else if r == "delay" {
                        t.delay
                    } else {
                        0.0
                    }
            }),
            LaneKind::Master => {
                let n = rv.waveform.len();
                let i = ((at / rv.seconds.max(1e-6)) * n as f64).max(0.0) as usize;
                rv.waveform.get(i.min(n.saturating_sub(1))).copied().unwrap_or(0.0)
            }
        })
        .collect()
}

/// how much of the sound now a lane gives, 0 to 1, from `live`: its share of the tracks' power (a bus's and a
/// return's of what goes into them alike), its square root so that a quiet part still shows; the master all of it while
/// it sounds
fn shares(lanes: &[Lane], live: &[f32]) -> Vec<f32> {
    let total: f32 =
        lanes.iter().zip(live).filter(|(l, _)| matches!(l.kind, LaneKind::Track(_))).map(|(_, a)| a * a).sum();
    lanes
        .iter()
        .zip(live)
        .map(|(l, a)| match l.kind {
            LaneKind::Master => (*a > 1e-3) as u8 as f32,
            _ if total > 1e-9 => (a * a / total).sqrt().min(1.0),
            _ => 0.0,
        })
        .collect()
}

/// how thick a band of a track at `db` is, in the world's units: as loud as the fader leaves it, a hair when muted
fn band_width(db: f32, muted: bool) -> f32 {
    if muted { 1.5 } else { (2.5 + 9.5 * 10f32.powf(db / 20.0)).clamp(1.5, 14.0) }
}

/// a band's curve on the screen, from `a` to `b` in the world: out of its port and into its inlet level, an S between
fn curve(map: &Map, a: Pos2, b: Pos2) -> [Pos2; 4] {
    let (a, b) = (map.pos(a), map.pos(b));
    let dx = ((b.x - a.x) * 0.5).max(24.0 * map.zoom);
    [a, a + vec2(dx, 0.0), b - vec2(dx, 0.0), b]
}

/// the point `u` (0..1) of the way along a curve
fn along(c: &[Pos2; 4], u: f32) -> Pos2 {
    let v = 1.0 - u;
    let w = [v * v * v, 3.0 * v * v * u, 3.0 * v * u * u, u * u * u];
    pos2(c.iter().zip(w).map(|(p, w)| p.x * w).sum(), c.iter().zip(w).map(|(p, w)| p.y * w).sum())
}

/// What feeds what: each track into its bus and its sends into the returns, each bus and return into the master. Each
/// flow is (the lane it leaves, the lane it comes into, its width in the world, its colour, whether it is a send).
fn flows(song: &SongView, lanes: &[Lane], live: &[f32]) -> Vec<(usize, usize, f32, Color32, bool)> {
    let find = |f: &dyn Fn(&LaneKind) -> bool| lanes.iter().position(|l| f(&l.kind));
    let master = find(&|k| matches!(k, LaneKind::Master));
    let mut flows = Vec::new();
    // the power each bus and return gathers, for the width of its band into the master
    let mut gathered = vec![0.0f32; lanes.len()];
    for (li, l) in lanes.iter().enumerate() {
        let LaneKind::Track(i) = l.kind else { continue };
        let t = &song.tracks[i];
        if let Some(b) = find(&|k| matches!(k, LaneKind::Bus(n) if *n == t.bus)) {
            // while the song plays, as loud as it is there; else as loud as its fader leaves it
            let db = live.get(li).map_or(t.level_db, |a| 20.0 * a.max(1e-4).log10());
            let w = band_width(db, t.muted);
            gathered[b] += w * w;
            flows.push((li, b, w, l.color, false));
        }
        for (name, amount) in [("reverb", t.reverb), ("delay", t.delay)] {
            if amount <= 0.005 || t.muted {
                continue;
            }
            if let Some(r) = find(&|k| matches!(k, LaneKind::Return(n) if n == name)) {
                let w = 1.2 + 5.0 * amount.min(1.0);
                gathered[r] += w * w;
                flows.push((li, r, w, lanes[r].color, true));
            }
        }
    }
    if let Some(m) = master {
        for (li, l) in lanes.iter().enumerate() {
            if matches!(l.kind, LaneKind::Bus(_) | LaneKind::Return(_)) && gathered[li] > 0.0 {
                flows.push((li, m, gathered[li].sqrt().clamp(2.0, 18.0), l.color, false));
            }
        }
    }
    flows
}

/// The sound's way between the lanes, under them: each flow a band as thick as the level it carries, in its colour;
/// while the song plays, light runs along each with the beat, a bar from its port to where it comes in. With a lane
/// under the pointer or chosen, its bands are lit and the others dimmed.
fn bands(ui: &Ui, cx: &Cx, song: &SongView, map: &Map, lanes: &[Lane], lay: &Layout, focus: Option<usize>) {
    let p = ui.painter();
    let playing = cx.player.is_playing();
    let bar = 4.0 * 60.0 / song.bpm.max(1.0);
    let now = ui.input(|i| i.time);
    let flows = flows(song, lanes, &live(cx, song, lanes));
    let mut feeds = vec![0usize; lanes.len()];
    for f in &flows {
        feeds[f.1] += 1;
    }
    let mut seen = vec![0usize; lanes.len()];
    let draw = |from: Pos2, to: Pos2, w: f32, color: Color32, lit: bool, send: bool, phase: f64| {
        let c = curve(map, from, to);
        let alpha = if !lit {
            0.12
        } else if send {
            0.38
        } else {
            0.6
        };
        p.add(egui::epaint::CubicBezierShape::from_points_stroke(
            c,
            false,
            Color32::TRANSPARENT,
            Stroke::new((w * map.zoom).max(1.0), theme::alpha(color, alpha)),
        ));
        if playing && lit {
            let u = ((now / bar + phase).fract()) as f32;
            let glow = theme::alpha(theme::mix(color, Color32::WHITE, 0.55), if send { 0.55 } else { 0.9 });
            p.circle_filled(along(&c, u), (w * map.zoom * 0.62).max(2.0), glow);
        }
    };
    for &(a, b, w, color, send) in &flows {
        let k = seen[b];
        seen[b] += 1;
        let from = lanes[a].port() + if send { vec2(0.0, 10.0) } else { Vec2::ZERO };
        let lit = focus.is_none_or(|f| f == a || f == b);
        draw(from, lanes[b].inlet(k, feeds[b]), w, color, lit, send, a as f64 * 0.137);
    }
    if let Some(m) = lanes.iter().position(|l| l.vertical()) {
        let lit = focus.is_none_or(|f| f == m);
        draw(lanes[m].port(), pos2(lay.out.left(), lay.out.center().y), 16.0, ACCENT.into(), lit, false, 0.5);
    }
}

/// the port a lane's sound leaves by, at its right edge
fn port(ui: &Ui, map: &Map, lane: &Lane) {
    let c = map.pos(lane.port());
    ui.painter().circle(c, (4.5 * map.zoom).max(2.5), lane.color, Stroke::new(1.5 * map.zoom.min(1.0), RAISED));
}

/// The finished song, where the master's band ends: how loud the master makes it and its ceiling, and, as it plays, how
/// loud it is now.
fn finished(ui: &Ui, cx: &Cx, song: &SongView, map: &Map, out: Rect) {
    let r = map.rect(out);
    if !r.intersects(ui.clip_rect()) {
        return;
    }
    let z = map.zoom.min(1.0);
    let radius = CornerRadius::same((12.0 * z).round() as u8);
    let shadow = egui::Shadow {
        offset: [0, (3.0 * z).round() as i8],
        blur: (16.0 * z).round() as u8,
        spread: 0,
        color: Color32::from_black_alpha(if theme::light() { 30 } else { 100 }),
    };
    let p = ui.painter();
    p.add(shadow.as_shape(r, radius));
    p.rect(r, radius, RAISED, Stroke::new(1.5, theme::alpha(ACCENT, 0.7)), StrokeKind::Inside);
    let k = map.zoom.clamp(0.5, 1.4);
    let clip = p.with_clip_rect(r.shrink(4.0).intersect(p.clip_rect()));
    let left = r.left() + 14.0 * k;
    clip.text(
        pos2(left, r.top() + 18.0 * k),
        Align2::LEFT_CENTER,
        "The finished song",
        theme::medium(12.5 * k),
        TEXT.into(),
    );
    clip.text(
        pos2(left, r.center().y + 4.0 * k),
        Align2::LEFT_CENTER,
        format!("{:.1} LUFS", song.mix.lufs),
        theme::medium(22.0 * k),
        theme::STRONG.into(),
    );
    clip.text(
        pos2(left, r.bottom() - 16.0 * k),
        Align2::LEFT_CENTER,
        format!("ceiling {:.1} dBTP", song.mix.ceiling_db),
        theme::prop(10.5 * k),
        TEXT_DIM.into(),
    );
    // its meter down the right side: as loud as the render is now while it plays, else as loud as it is made
    let live = cx
        .state
        .render
        .as_ref()
        .filter(|_| cx.player.is_playing())
        .and_then(|rv| super::mixer::envelope_db(rv, cx.player.position()))
        .map(|(at, avg)| song.mix.lufs + (at - avg));
    let level = live.unwrap_or(song.mix.lufs);
    let m = Rect::from_min_max(
        pos2(r.right() - 22.0 * k, r.top() + 14.0 * k),
        pos2(r.right() - 12.0 * k, r.bottom() - 14.0 * k),
    );
    p.rect_filled(m, 3.0, WELL);
    let lit = ((level + 36.0) / 36.0).clamp(0.0, 1.0);
    let fill = Rect::from_min_max(pos2(m.left(), m.bottom() - lit * m.height()), m.max);
    p.rect_filled(fill, 3.0, if level > -6.0 { theme::WARN } else { theme::GOOD });
}

/// the zoom's buttons and what it is at, along the top
fn toolbar(ui: &mut Ui, cx: &mut Cx, bar: Rect, world: Vec2, view: Vec2, origin: Pos2) {
    ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| {
        ui.horizontal_centered(|ui| {
            ui.add_space(10.0);
            let g = &mut cx.view.graph;
            // about the middle of the view, as the keys zoom
            let centre = origin + view / 2.0;
            if ui.small_button("−").on_hover_text("zoom out (−)").clicked() {
                (g.zoom, g.pan) = zoomed(g.zoom, g.pan, origin, centre, 0.8);
            }
            ui.label(egui::RichText::new(format!("{:.0}%", g.zoom * 100.0)).size(11.0).color(TEXT_DIM));
            if ui.small_button("+").on_hover_text("zoom in (+)").clicked() {
                (g.zoom, g.pan) = zoomed(g.zoom, g.pan, origin, centre, 1.25);
            }
            if ui.small_button("Fit").on_hover_text("show all of it (F)").clicked() {
                (g.zoom, g.pan) = fitted(world, view);
            }
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("pinch or Ctrl/Cmd + scroll to zoom, drag to pan, click a block to change it")
                    .size(11.0)
                    .color(TEXT_FAINT),
            );
        });
    });
}

/// A track's first block: what plays (a part's instrument, a kit, a recording), drawn as what it is, the track's name
/// and its sound, and its mute and solo. A click chooses the track, for the inspector; a right-click offers its menu.
fn source(ui: &mut Ui, cx: &mut Cx, song: &SongView, map: &Map, lane: &Lane, i: usize) {
    let t = &song.tracks[i];
    let r = map.rect(lane.first());
    if !r.intersects(ui.clip_rect()) {
        return;
    }
    let chosen = cx.view.graph.selected.as_deref() == Some(lane.node.as_str());
    let resp = ui.interact(r, ui.scope_id().with(("flow-source", &lane.node)), Sense::click());
    let z = map.zoom.min(1.0);
    let fill = if chosen {
        theme::mix(WELL, lane.color, 0.22)
    } else if resp.hovered() {
        theme::mix(WELL, lane.color, 0.16)
    } else {
        theme::mix(WELL, lane.color, 0.1)
    };
    let edge = if chosen { Stroke::new(1.6, ACCENT) } else { Stroke::new(1.0, theme::alpha(lane.color, 0.5)) };
    ui.painter().rect(r, CornerRadius::same((7.0 * z).round() as u8), fill, edge, StrokeKind::Inside);
    let k = map.zoom.min(1.4);
    // its sign: pads for a kit, a wave for an instrument, a waveform for a recording
    let sign = Rect::from_center_size(pos2(r.left() + 20.0 * k, r.top() + 22.0 * k), vec2(22.0 * k, 22.0 * k));
    let ink = theme::alpha(lane.color, 0.95);
    let p = ui.painter().clone();
    match t.kind.as_str() {
        "drum" => {
            for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let c = sign.min + vec2(dx * sign.width() / 2.0 + 1.0, dy * sign.height() / 2.0 + 1.0);
                p.rect_filled(Rect::from_min_size(c, sign.size() / 2.0 - vec2(2.0, 2.0)), 2.0, ink);
            }
        }
        "take" | "loop" => {
            let n = 9;
            for j in 0..n {
                let x = sign.left() + j as f32 * sign.width() / (n - 1) as f32;
                let h = sign.height() * (0.25 + 0.75 * ((j as f32 * 1.7).sin().abs()));
                p.line_segment(
                    [pos2(x, sign.center().y - h / 2.0), pos2(x, sign.center().y + h / 2.0)],
                    Stroke::new(1.5 * k, ink),
                );
            }
        }
        "pattern" => {
            for j in 0..4 {
                let x = sign.left() + j as f32 * sign.width() / 4.0;
                let h = if j % 2 == 0 { sign.height() } else { sign.height() * 0.45 };
                let bar = Rect::from_min_max(
                    pos2(x + 1.0, sign.bottom() - h),
                    pos2(x + sign.width() / 4.0 - 1.0, sign.bottom()),
                );
                p.rect_filled(bar, 1.5, ink);
            }
        }
        "fx" => {
            let pts: Vec<Pos2> = (0..=16)
                .map(|j| {
                    let u = j as f32 / 16.0;
                    pos2(sign.left() + u * sign.width(), sign.bottom() - u * u * sign.height())
                })
                .collect();
            p.add(Shape::line(pts, Stroke::new(1.8 * k, ink)));
        }
        _ => {
            let pts: Vec<Pos2> = (0..=24)
                .map(|j| {
                    let u = j as f32 / 24.0;
                    pos2(
                        sign.left() + u * sign.width(),
                        sign.center().y - (u * std::f32::consts::TAU).sin() * sign.height() * 0.4,
                    )
                })
                .collect();
            p.add(Shape::line(pts, Stroke::new(1.8 * k, ink)));
        }
    }
    if map.zoom >= 0.45 {
        let text = Rect::from_min_max(pos2(sign.right() + 8.0 * k, r.top()), r.max - vec2(6.0, 0.0));
        let clip = p.with_clip_rect(text.intersect(p.clip_rect()));
        clip.text(
            pos2(text.left(), sign.center().y - 6.0 * k),
            Align2::LEFT_CENTER,
            &t.name,
            theme::medium(12.5 * k),
            TEXT.into(),
        );
        clip.text(
            pos2(text.left(), sign.center().y + 9.0 * k),
            Align2::LEFT_CENTER,
            &lane.about,
            theme::prop(10.0 * k),
            TEXT_DIM.into(),
        );
    }
    let resp = resp.on_hover_text(format!("{}: click to change everything about it, right-click for more", t.name));
    if resp.clicked() {
        cx.view.graph.selected = Some(lane.node.clone());
        cx.view.graph.json = None;
        cx.view.graph.take_keys = true;
    }
    resp.context_menu(|ui| node_menu(ui, cx, song, &NodeKind::Track(t.name.clone())));
    // its mute and solo, along its foot, once big enough to press
    if map.zoom < 0.5 {
        return;
    }
    let name = t.name.clone();
    let (muted, solo) = (t.muted, t.solo);
    let s = vec2(22.0, 18.0) * k;
    let y = r.bottom() - s.y - 7.0 * k;
    let toggle = |ui: &mut Ui, x: f32, label: &str, on: bool, color: Color32, tip: &str| -> bool {
        let b = Rect::from_min_size(pos2(x, y), s);
        let resp = ui.interact(b, ui.scope_id().with(("flow-toggle", label, &name)), Sense::click());
        let fill = if on {
            color
        } else if resp.hovered() {
            theme::alpha(TEXT, 0.12)
        } else {
            theme::alpha(TEXT, 0.06)
        };
        ui.painter().rect(b, 4.0, fill, Stroke::new(1.0, theme::alpha(LINE, 0.9)), StrokeKind::Inside);
        ui.painter().text(
            b.center(),
            Align2::CENTER_CENTER,
            label,
            theme::medium(10.5 * k),
            if on { theme::ink_on(color) } else { TEXT_DIM.into() },
        );
        resp.on_hover_text(tip).clicked()
    };
    let left = r.left() + 10.0 * k;
    let mute = toggle(ui, left, "M", muted, theme::BAD.into(), "mute it");
    let only = toggle(ui, left + s.x + 6.0 * k, "S", solo, theme::SOLO.into(), "solo it: only the soloed tracks play");
    let mut sent: Vec<MixEdit> = Vec::new();
    if let Some(st) = cx.state.song.as_mut().and_then(|s| s.tracks.get_mut(i)) {
        if mute {
            st.muted = !st.muted;
            sent.push(MixEdit { muted: Some(st.muted), ..Default::default() });
        }
        if only {
            st.solo = !st.solo;
            sent.push(MixEdit { solo: Some(st.solo), ..Default::default() });
        }
    }
    cx.out.extend(sent.into_iter().map(|e| e.on(&name)));
}

/// What feeds a bus, a return or the master: a bus's tracks, a return's senders and how much each sends, the master's
/// buses and returns.
pub(super) fn feeds(song: &SongView, kind: &LaneKind) -> Vec<String> {
    match kind {
        LaneKind::Track(_) => Vec::new(),
        LaneKind::Bus(name) => song.tracks.iter().filter(|t| t.bus == *name).map(|t| t.name.clone()).collect(),
        LaneKind::Return(name) => song
            .tracks
            .iter()
            .map(|t| (t, if name == "reverb" { t.reverb } else { t.delay }))
            .filter(|(_, amount)| *amount > 0.005)
            .map(|(t, amount)| format!("{} {:.0}%", t.name, amount * 100.0))
            .collect(),
        LaneKind::Master => {
            let mut buses: Vec<String> = Vec::new();
            for t in &song.tracks {
                let b = format!("{} bus", t.bus);
                if !buses.contains(&b) {
                    buses.push(b);
                }
            }
            buses.extend(["reverb return".to_string(), "delay return".to_string()]);
            buses
        }
    }
}

/// A bus's, a return's or the master's first block: its name, and what feeds it in a few words (the bands into it show
/// from where). A click chooses it, for the inspector; a right-click offers its menu.
fn inputs(ui: &mut Ui, cx: &mut Cx, song: &SongView, map: &Map, lane: &Lane) {
    let r = map.rect(lane.first());
    if !r.intersects(ui.clip_rect()) {
        return;
    }
    let chosen = cx.view.graph.selected.as_deref() == Some(lane.node.as_str());
    let resp = ui.interact(r, ui.scope_id().with(("flow-inputs", &lane.node)), Sense::click());
    let z = map.zoom.min(1.0);
    let fill = if chosen {
        theme::mix(WELL, lane.color, 0.2)
    } else if resp.hovered() {
        theme::mix(WELL, lane.color, 0.12)
    } else {
        theme::alpha(WELL, 0.75)
    };
    let edge = if chosen { Stroke::new(1.6, ACCENT) } else { Stroke::new(1.0, theme::alpha(lane.color, 0.45)) };
    ui.painter().rect(r, CornerRadius::same((7.0 * z).round() as u8), fill, edge, StrokeKind::Inside);
    if map.zoom >= 0.45 {
        let k = map.zoom.min(1.4);
        let p = ui.painter().with_clip_rect(r.shrink(3.0).intersect(ui.clip_rect()));
        let from = feeds(song, &lane.kind);
        let about = match &lane.kind {
            LaneKind::Master => lane.about.clone(),
            _ if from.is_empty() => "nothing yet".to_string(),
            _ => lane.about.clone(),
        };
        let (title_y, about_y) = if lane.vertical() {
            (r.center().y - 7.0 * k, r.center().y + 9.0 * k)
        } else {
            (r.top() + 20.0 * k, r.top() + 37.0 * k)
        };
        p.text(
            pos2(r.left() + 10.0 * k, title_y),
            Align2::LEFT_CENTER,
            &lane.title,
            theme::medium(12.5 * k),
            TEXT.into(),
        );
        p.text(pos2(r.left() + 10.0 * k, about_y), Align2::LEFT_CENTER, about, theme::prop(10.0 * k), TEXT_DIM.into());
    }
    let resp = resp.on_hover_text(format!("{}: click to see and change it, right-click for more", lane.title));
    if resp.clicked() {
        cx.view.graph.selected = Some(lane.node.clone());
        cx.view.graph.json = None;
        cx.view.graph.take_keys = true;
    }
    let kind = match &lane.kind {
        LaneKind::Bus(n) => Some(NodeKind::Bus(n.clone())),
        LaneKind::Return(n) => Some(NodeKind::Return(n.clone())),
        _ => None,
    };
    if let Some(kind) = kind {
        resp.context_menu(|ui| node_menu(ui, cx, song, &kind));
    }
}

/// The signal's line through a lane, under its blocks: from its first block through each effect, to its strip and on
/// to its port, along its row or down the master's rack, an arrowhead in each gap pointing the way the sound goes.
fn signal(ui: &Ui, map: &Map, lane: &Lane, cols: &Columns) {
    let stroke = Stroke::new((1.6 * map.zoom).clamp(1.0, 2.4), theme::alpha(lane.color, 0.55));
    let p = ui.painter();
    let first = lane.first();
    let (a, b) = if lane.vertical() {
        let x = lane.x + lane.w / 2.0;
        (pos2(x, first.bottom()), pos2(x, lane.strip_rect(cols).top()))
    } else {
        let y = lane.top + lane.h / 2.0;
        (pos2(first.right(), y), pos2(lane.x + lane.w, y))
    };
    p.line_segment([map.pos(a), map.pos(b)], stroke);
    if map.zoom >= 0.5 {
        let k = 4.0 * map.zoom.min(1.3);
        for j in 0..=lane.fx.len() {
            let s = lane.slot(j).center();
            let c = map.pos(if lane.vertical() { pos2(a.x, s.y) } else { pos2(s.x, a.y) });
            let tip = if lane.vertical() {
                vec![c + vec2(0.0, k), c + vec2(-k * 0.8, -k), c + vec2(k * 0.8, -k)]
            } else {
                vec![c + vec2(k, 0.0), c + vec2(-k, -k * 0.8), c + vec2(-k, k * 0.8)]
            };
            p.add(Shape::convex_polygon(tip, theme::alpha(lane.color, 0.8), Stroke::NONE));
        }
    }
}

/// a block being dragged: from which lane and effect, where it is, and whether it was let go this frame
struct Dragging {
    lane: usize,
    from: usize,
    at: Pos2,
    stopped: bool,
}

/// a lane's chain: its blocks and the + slots between them; a block dragged is said back
fn chain(ui: &mut Ui, cx: &mut Cx, song: &SongView, map: &Map, lane: &Lane, lanes: &[Lane]) -> Option<Dragging> {
    let index = lanes.iter().position(|l| l.node == lane.node).unwrap_or(0);
    let mut dragging = None;
    let mut changed: Option<Vec<Value>> = None;
    for (i, e) in lane.fx.iter().enumerate() {
        let r = map.rect(lane.block(i).shrink2(vec2(0.0, 6.0)));
        if !r.intersects(ui.clip_rect()) {
            continue;
        }
        let node = lane.block_id(i);
        let sense = if lane.editable() { Sense::click_and_drag() } else { Sense::click() };
        let resp = ui.interact(r, ui.scope_id().with(("flow-block", &node)), sense);
        let chosen = cx.view.graph.selected.as_deref() == Some(node.as_str());
        let off = is_off(e);
        block(ui, map, r, e, lane.color, Look { chosen, hovered: resp.hovered() || resp.dragged(), off });
        let resp = if resp.dragged() {
            resp.on_hover_and_drag_cursor(egui::CursorIcon::Grabbing)
        } else {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        };
        if resp.clicked() {
            cx.view.graph.selected = Some(node.clone());
            cx.view.graph.json = None;
            cx.view.graph.take_keys = true;
        }
        // its power and its ×, along its top, once it is big enough to press them
        if lane.editable() && map.zoom >= DETAIL_ZOOM {
            let s = 16.0 * map.zoom.min(1.3);
            let power = Rect::from_min_size(r.min + vec2(6.0, 6.0), vec2(s, s));
            let pr = ui
                .interact(power, ui.scope_id().with(("flow-power", &node)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let c = if off { TEXT_FAINT } else { theme::GOOD };
            ui.painter().circle_stroke(power.center(), s * 0.36, Stroke::new(1.6, c));
            ui.painter().line_segment(
                [power.center() - vec2(0.0, s * 0.45), power.center() - vec2(0.0, s * 0.12)],
                Stroke::new(1.6, c),
            );
            if pr
                .on_hover_text(if off { "switch it on (B)" } else { "switch it off, keeping its settings (B)" })
                .clicked()
            {
                let mut fx = lane.fx.clone();
                fx[i] = switched(e);
                changed = Some(fx);
            }
            let close = Rect::from_min_size(pos2(r.right() - s - 6.0, r.top() + 6.0), vec2(s, s));
            let cr = ui
                .interact(close, ui.scope_id().with(("flow-remove", &node)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let ink = if cr.hovered() { theme::BAD } else { TEXT_DIM };
            ui.painter().text(
                close.center(),
                Align2::CENTER_CENTER,
                "×",
                theme::prop(13.0 * map.zoom.min(1.3)),
                ink.into(),
            );
            if cr.on_hover_text("take it out (Delete)").clicked() {
                let mut fx = lane.fx.clone();
                fx.remove(i);
                changed = Some(fx);
            }
        }
        if lane.editable() {
            resp.context_menu(|ui| node_menu(ui, cx, song, &NodeKind::Effect(lane.chain.clone(), i)));
        }
        if (resp.dragged() || resp.drag_stopped())
            && let Some(at) = ui.ctx().pointer_interact_pos()
        {
            dragging = Some(Dragging { lane: index, from: i, at, stopped: resp.drag_stopped() });
        }
    }
    // + before each block and after the last, where a block is added
    if lane.editable() && map.zoom >= 0.5 {
        for j in 0..=lane.fx.len() {
            let s = map.rect(lane.slot(j));
            let plus = Rect::from_center_size(s.center(), vec2(18.0, 18.0) * map.zoom.min(1.2));
            if !plus.intersects(ui.clip_rect()) {
                continue;
            }
            let pr = ui
                .interact(plus, ui.scope_id().with(("flow-add", lane.chain.target(), j)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let fill = if pr.hovered() { theme::mix(WELL, ACCENT, 0.25) } else { theme::alpha(WELL, 0.8) };
            ui.painter().circle(plus.center(), plus.width() / 2.0, fill, Stroke::new(1.0, theme::alpha(TEXT_DIM, 0.5)));
            ui.painter().text(
                plus.center(),
                Align2::CENTER_CENTER,
                "+",
                theme::prop(12.0 * map.zoom.min(1.2)),
                TEXT_DIM.into(),
            );
            let pr = pr.on_hover_text("add an effect here");
            egui::Popup::menu(&pr).show(|ui| {
                for (name, template) in EFFECT_TEMPLATES {
                    let (shown, about) = words::effect_in_words(name);
                    if ui.button(shown).on_hover_text(about).clicked() {
                        if let Ok(e) = serde_json::from_str::<Value>(template) {
                            let mut fx = lane.fx.clone();
                            let at = j.min(fx.len());
                            fx.insert(at, e);
                            set_chain(cx, &lane.chain, fx);
                            // chosen, so that its settings are open in the inspector to set
                            cx.view.graph.selected = Some(format!("{}#{at}", lane.chain.target()));
                            cx.view.graph.json = None;
                        }
                        ui.close();
                    }
                }
            });
        }
    }
    if let Some(fx) = changed {
        set_chain(cx, &lane.chain, fx);
    }
    dragging
}

/// where a block dragged would land: a line in the slot under the pointer, across a row's slot or along a rack's
fn landing(ui: &Ui, map: &Map, lanes: &[Lane], d: &Dragging) {
    let w = map.world(d.at);
    let Some(target) = lanes.iter().find(|l| l.editable() && l.rect().contains(w)) else { return };
    let s = map.rect(target.slot(target.slot_at(w)));
    let line = if target.vertical() {
        [pos2(s.left() + 4.0, s.center().y), pos2(s.right() - 4.0, s.center().y)]
    } else {
        [pos2(s.center().x, s.top() + 4.0), pos2(s.center().x, s.bottom() - 4.0)]
    };
    ui.painter().line_segment(line, Stroke::new(3.0, ACCENT));
}

/// a block let go: moved along its chain, or into the chain of the lane it was let go over
fn land(cx: &mut Cx, _song: &SongView, lanes: &[Lane], map: &Map, d: Dragging) {
    let w = map.world(d.at);
    let from = &lanes[d.lane];
    let Some((ti, target)) = lanes.iter().enumerate().find(|(_, l)| l.editable() && l.rect().contains(w)) else {
        return;
    };
    let to = target.slot_at(w);
    if ti == d.lane {
        if to == d.from || to == d.from + 1 {
            return;
        }
        let (fx, _) = moved(&from.fx, d.from, None, to);
        set_chain(cx, &from.chain, fx);
    } else {
        // out of one lane and into the other as one change, so that one undo puts it back where it was
        let (a, b) = moved(&from.fx, d.from, Some(target.fx.as_slice()), to);
        let name = from.fx.get(d.from).and_then(|e| inner(e).get("fx")).and_then(Value::as_str).unwrap_or_default();
        let said = format!("Move {} from {} to {}", words::effect_in_words(name).0, from.title, target.title);
        let mut chains = vec![(from.chain.clone(), a)];
        chains.extend(b.map(|b| (target.chain.clone(), b)));
        set_chains(cx, said, chains);
    }
}

/// how a block is drawn: chosen, under the pointer, switched off
#[derive(Clone, Copy)]
struct Look {
    chosen: bool,
    hovered: bool,
    off: bool,
}

/// One effect's block: its frame, its name and main value, and, zoomed in, the picture of what it does.
fn block(ui: &Ui, map: &Map, r: Rect, e: &Value, color: Color32, look: Look) {
    let Look { chosen, hovered, off } = look;
    let p = ui.painter();
    let stroke = if chosen {
        Stroke::new(2.0, ACCENT)
    } else if hovered {
        Stroke::new(1.2, TEXT_DIM)
    } else {
        Stroke::new(1.0, LINE)
    };
    let fill = if off { theme::alpha(WELL, 0.5) } else { Color32::from(WELL) };
    p.rect(r, CornerRadius::same((7.0 * map.zoom.min(1.0)) as u8), fill, stroke, StrokeKind::Inside);
    p.rect_filled(
        Rect::from_min_size(r.min, vec2(r.width(), 3.0 * map.zoom.min(1.0))),
        2.0,
        theme::alpha(color, if off { 0.25 } else { 0.85 }),
    );
    let e = inner(e);
    let kind = e.get("fx").and_then(Value::as_str).unwrap_or("effect");
    let (shown, _) = words::effect_in_words(kind);
    let k = map.zoom.min(1.4);
    let ink = if off { Color32::from(TEXT_FAINT) } else { Color32::from(TEXT) };
    if map.zoom < DETAIL_ZOOM {
        let clip = p.with_clip_rect(r.shrink(3.0).intersect(p.clip_rect()));
        clip.text(r.center() - vec2(0.0, 6.0 * k), Align2::CENTER_CENTER, &shown, theme::prop(11.0 * k), ink);
        clip.text(
            r.center() + vec2(0.0, 8.0 * k),
            Align2::CENTER_CENTER,
            main_value(e),
            theme::prop(9.5 * k),
            TEXT_DIM.into(),
        );
        return;
    }
    let head = 26.0 * k;
    let clip = p.with_clip_rect(
        Rect::from_min_max(r.min + vec2(26.0 * k, 0.0), pos2(r.right() - 24.0 * k, r.top() + head))
            .intersect(p.clip_rect()),
    );
    clip.text(
        pos2(r.left() + 28.0 * k, r.top() + head / 2.0 + 1.0),
        Align2::LEFT_CENTER,
        &shown,
        theme::prop(11.5 * k),
        ink,
    );
    let plot = Rect::from_min_max(pos2(r.left() + 8.0, r.top() + head), pos2(r.right() - 8.0, r.bottom() - 18.0 * k));
    picture(ui, plot, e, if off { TEXT_FAINT.into() } else { color });
    let clip = p.with_clip_rect(r.shrink(4.0).intersect(p.clip_rect()));
    clip.text(
        pos2(r.center().x, r.bottom() - 9.0 * k),
        Align2::CENTER_CENTER,
        main_value(e),
        theme::prop(9.5 * k),
        TEXT_DIM.into(),
    );
}

/// what a block says it is set to, in a few words: the summary without its name
fn main_value(e: &Value) -> String {
    let summary = effect_summary(e);
    let name = e.get("fx").and_then(Value::as_str).unwrap_or_default().replace('_', " ");
    summary.strip_prefix(&name).map_or(summary.clone(), |s| s.trim().to_string())
}

/// the picture of what an effect does, in `r`
fn picture(ui: &Ui, r: Rect, e: &Value, color: Color32) {
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let faint = Stroke::new(1.0, theme::alpha(TEXT_FAINT, 0.35));
    let line = Stroke::new(1.8, color);
    let kind = e.get("fx").and_then(Value::as_str).unwrap_or_default();
    let curve = |f: &dyn Fn(f32) -> f32| -> Vec<Pos2> {
        (0..=48)
            .map(|j| j as f32 / 48.0)
            .map(|u| pos2(r.left() + u * r.width(), r.bottom() - f(u).clamp(0.0, 1.0) * r.height()))
            .collect()
    };
    match kind {
        "eq" | "filter" => {
            // 20 Hz to 20 kHz across, ±18 dB up and down
            p.line_segment([pos2(r.left(), r.center().y), pos2(r.right(), r.center().y)], faint);
            let pts = curve(&|u| {
                let f = 20.0 * 1000f64.powf(u as f64);
                let db = response_db(e, f).unwrap_or(0.0).clamp(-18.0, 18.0);
                0.5 + db as f32 / 36.0
            });
            p.add(Shape::line(pts, line));
        }
        "compressor" | "limiter" => {
            // −60 to 0 dB in, out, the diagonal under it
            p.line_segment([r.left_bottom(), r.right_top()], faint);
            let pts = curve(&|u| {
                let input = -60.0 + 60.0 * u as f64;
                ((transfer_db(e, input).unwrap_or(input) + 60.0) / 60.0) as f32
            });
            p.add(Shape::line(pts, line));
            let t = if kind == "limiter" { setting(e, "ceiling_db", -1.0) } else { setting(e, "threshold_db", -18.0) };
            let x = r.left() + ((t + 60.0) / 60.0).clamp(0.0, 1.0) as f32 * r.width();
            p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, theme::alpha(color, 0.35)));
        }
        "amp" => {
            // the stages' clip, as hard as the amp is driven: a valve's uneven curve
            p.line_segment([r.left_bottom(), r.right_top()], faint);
            let gain = setting(e, "gain_db", 30.0);
            let pts = curve(&|u| (0.5 + 0.5 * shaped("tube", gain, (2.0 * u - 1.0) as f64)) as f32);
            p.add(Shape::line(pts, line));
        }
        "cab" => {
            // a 4x12's response, 20 Hz to 20 kHz across: the cone's low resonance, its presence, the fall above 6 kHz
            // (a ribbon rounder in the lows and darker on top, a C414 smoother)
            p.line_segment([pos2(r.left(), r.center().y), pos2(r.right(), r.center().y)], faint);
            let mic = e.get("mic").and_then(Value::as_str).unwrap_or("sm57").to_string();
            let (low, top) = match mic.as_str() {
                "ribbon" => (14.0, 18.0),
                "c414" => (9.0, 11.0),
                _ => (8.0, 15.0),
            };
            let pts = curve(&|u| {
                let f = 20.0 * 1000f64.powf(u as f64);
                let bump = |f0: f64, w: f64, db: f64| db * (-(f / f0).ln().powi(2) / (2.0 * w * w)).exp();
                let roll = if f > 6000.0 { -40.0 * (f / 6000.0).log2() } else { 0.0 };
                let cut = if f < 70.0 { -24.0 * (70.0 / f).log2() } else { 0.0 };
                let db = bump(120.0, 0.6, low) + bump(3200.0, 0.45, top) - bump(500.0, 0.4, 4.0) + roll + cut;
                0.5 + (db.clamp(-18.0, 18.0) / 36.0) as f32
            });
            p.add(Shape::line(pts, line));
        }
        "saturate" => {
            p.line_segment([r.left_bottom(), r.right_top()], faint);
            let kind = e.get("kind").and_then(Value::as_str).unwrap_or("tanh").to_string();
            let drive = setting(e, "drive_db", 6.0);
            let pts = curve(&|u| (0.5 + 0.5 * shaped(&kind, drive, (2.0 * u - 1.0) as f64)) as f32);
            p.add(Shape::line(pts, line));
        }
        "gain" => {
            let db = setting(e, "db", 0.0) as f32;
            let y = r.center().y - (db / 24.0).clamp(-0.5, 0.5) * r.height();
            p.line_segment([pos2(r.left(), r.center().y), pos2(r.right(), r.center().y)], faint);
            p.rect_filled(
                Rect::from_min_max(
                    pos2(r.center().x - 10.0, y.min(r.center().y)),
                    pos2(r.center().x + 10.0, y.max(r.center().y)),
                ),
                2.0,
                color,
            );
        }
        "reverb" => {
            let decay = setting(e, "decay", 2.0).max(0.1) as f32;
            let pre = (setting(e, "predelay_ms", 0.0) as f32 / 1000.0).min(0.5);
            // four seconds across: a wash that dies away
            let pts = curve(&|u| {
                let t = u * 4.0;
                if t < pre { 0.0 } else { (-(t - pre) * 6.9 / decay).exp() * 0.9 }
            });
            p.add(Shape::line(pts, line));
        }
        "delay" => {
            let fb = setting(e, "feedback", 0.3).clamp(0.0, 0.95) as f32;
            let beats = setting(e, "beats", 0.5).max(0.05) as f32;
            let step = (beats / 4.0).min(1.0) * r.width();
            let mut x = r.left() + 4.0;
            let mut h = 0.9;
            while x < r.right() && h > 0.03 {
                p.line_segment([pos2(x, r.bottom()), pos2(x, r.bottom() - h * r.height())], Stroke::new(2.0, color));
                x += step.max(6.0);
                h *= fb.max(0.05);
            }
        }
        "bitcrush" => {
            let bits = setting(e, "bits", 8.0).clamp(1.0, 16.0) as f32;
            let levels = 2f32.powf(bits.min(6.0));
            let pts = curve(&|u| {
                let v = (u * std::f32::consts::TAU).sin();
                0.5 + 0.45 * (v * levels / 2.0).round() / (levels / 2.0)
            });
            p.add(Shape::line(pts, line));
        }
        "chorus" | "flanger" | "phaser" | "tremolo" | "auto_pan" | "tape" => {
            let rate = setting(e, "rate_hz", 1.0).clamp(0.1, 8.0) as f32;
            let pts = curve(&|u| 0.5 + 0.35 * (u * std::f32::consts::TAU * (1.0 + rate)).sin());
            p.add(Shape::line(pts, line));
        }
        "width" => {
            let w = setting(e, "width", 1.0).clamp(0.0, 2.0) as f32;
            let c = pos2(r.center().x, r.bottom());
            let spread = 0.15 + 0.6 * w / 2.0;
            for s in [-1.0, 1.0] {
                let a = std::f32::consts::FRAC_PI_2 + s * spread * std::f32::consts::FRAC_PI_2;
                p.line_segment([c, c + vec2(a.cos(), -a.sin()) * r.height() * 0.95], line);
            }
        }
        "gate" => {
            let steps: Vec<f32> = e
                .get("steps")
                .and_then(Value::as_array)
                .map(|s| s.iter().filter_map(Value::as_f64).map(|v| v as f32).collect())
                .unwrap_or_default();
            let n = steps.len().max(1);
            for (j, v) in steps.iter().enumerate() {
                let w = r.width() / n as f32;
                let x = r.left() + j as f32 * w;
                p.rect_filled(
                    Rect::from_min_max(
                        pos2(x + 1.0, r.bottom() - v.clamp(0.0, 1.0) * r.height()),
                        pos2(x + w - 1.0, r.bottom()),
                    ),
                    1.0,
                    color,
                );
            }
        }
        _ => {
            p.text(r.center(), Align2::CENTER_CENTER, "·", theme::prop(14.0), theme::alpha(color, 0.6));
        }
    }
}

/// a lane's strip: a track's level and pan with its meter, the master's loudness and ceiling
fn strip(ui: &mut Ui, cx: &mut Cx, song: &SongView, map: &Map, lane: &Lane, cols: &Columns) {
    let r = map.rect(lane.strip_rect(cols));
    if !r.intersects(ui.clip_rect()) || matches!(lane.kind, LaneKind::Bus(_) | LaneKind::Return(_)) {
        return;
    }
    ui.painter().rect(
        r,
        6.0 * map.zoom.min(1.0),
        theme::alpha(WELL, 0.7),
        Stroke::new(1.0, theme::alpha(LINE, 0.8)),
        StrokeKind::Inside,
    );
    let k = map.zoom.min(1.3);
    // the fields by the lane's own id: lanes out of view are not drawn, so ids by order would move as the view does
    ui.push_id(("flow-strip", &lane.node), |ui| match lane.kind {
        LaneKind::Track(i) => {
            let t = &song.tracks[i];
            let name = t.name.clone();
            meter(ui, cx, song, r, i);
            if map.zoom < DETAIL_ZOOM {
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    format!("{:+.1} dB", t.level_db),
                    theme::prop(10.5 * k),
                    TEXT.into(),
                );
                return;
            }
            let (mut level, mut pan) = (t.level_db, t.pan);
            let lr = ui.put(
                Rect::from_min_size(r.min + vec2(8.0, 10.0 * k), vec2(r.width() - 26.0, 20.0 * k)),
                egui::DragValue::new(&mut level).speed(0.1).range(-36.0..=12.0).fixed_decimals(1).suffix(" dB"),
            );
            let lr = lr.on_hover_text("its level: drag, or double-click to type");
            let pr = ui.put(
                Rect::from_min_size(r.min + vec2(8.0, 38.0 * k), vec2(r.width() - 26.0, 20.0 * k)),
                egui::DragValue::new(&mut pan)
                    .speed(0.01)
                    .range(-1.0..=1.0)
                    .custom_formatter(|v, _| words::pan_in_words(v as f32))
                    .custom_parser(super::parse_pan),
            );
            let pr = pr.on_hover_text("where it sits between the speakers: drag, or double-click to type");
            let mut sent: Vec<MixEdit> = Vec::new();
            if let Some(st) = cx.state.song.as_mut().and_then(|s| s.tracks.get_mut(i)) {
                if lr.changed() {
                    st.level_db = level;
                }
                if commit(&lr) {
                    sent.push(MixEdit { level_db: Some(level), ..Default::default() });
                }
                if pr.changed() {
                    st.pan = pan;
                }
                if commit(&pr) {
                    sent.push(MixEdit { pan: Some(pan), ..Default::default() });
                }
            }
            cx.out.extend(sent.into_iter().map(|e| e.on(&name)));
        }
        LaneKind::Master => {
            let (mut lufs, mut ceiling) = (song.mix.lufs, song.mix.ceiling_db);
            if map.zoom < DETAIL_ZOOM {
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    format!("{lufs:.1} LUFS"),
                    theme::prop(10.5 * k),
                    TEXT.into(),
                );
                return;
            }
            let lr = ui.put(
                Rect::from_min_size(r.min + vec2(8.0, 10.0 * k), vec2(r.width() - 16.0, 20.0 * k)),
                egui::DragValue::new(&mut lufs).speed(0.1).range(-24.0..=-5.0).fixed_decimals(1).suffix(" LUFS"),
            );
            let lr = lr.on_hover_text("how loud the finished song is made: drag, or double-click to type");
            let cr = ui.put(
                Rect::from_min_size(r.min + vec2(8.0, 38.0 * k), vec2(r.width() - 16.0, 20.0 * k)),
                egui::DragValue::new(&mut ceiling).speed(0.05).range(-6.0..=0.0).fixed_decimals(1).suffix(" dBTP"),
            );
            let cr = cr.on_hover_text("the highest its peaks may reach: drag, or double-click to type");
            if let Some(s) = cx.state.song.as_mut() {
                if lr.changed() {
                    s.mix.lufs = lufs;
                }
                if cr.changed() {
                    s.mix.ceiling_db = ceiling;
                }
            }
            if commit(&lr) {
                set_loudness(cx, lufs);
            } else if commit(&cr) {
                cx.out.push(Command::RunScript { code: format!("master(#{{ lufs: {lufs}, ceiling: {ceiling} }});") });
            }
        }
        LaneKind::Bus(_) | LaneKind::Return(_) => {}
    });
}

/// a track's meter down the strip's right side: how loud it is now as it plays, else as the last render heard it
fn meter(ui: &Ui, cx: &Cx, song: &SongView, r: Rect, i: usize) {
    let t = &song.tracks[i];
    let sounds = super::mixer::sounds(
        t,
        song.layers.contains(&t.name),
        super::mixer::layers_at(song, cx.playhead_bar()).as_deref(),
        super::any_solo(song),
    );
    let render = cx.state.render.as_ref().filter(|_| cx.player.is_playing());
    // its own level where the playhead is, as the render heard it; from a render without levels, its loudness moved
    // with the whole song's
    let own = render
        .and_then(|rv| super::mixer::level_at(rv, &t.name, cx.player.position()))
        .map(|a| Some(20.0 * a.max(1e-4).log10()).filter(|_| sounds));
    let live = own.or_else(|| {
        render
            .and_then(|rv| super::mixer::envelope_db(rv, cx.player.position()))
            .map(|(at, avg)| t.loudness.filter(|_| sounds).map(|l| l as f32 + (at - avg)))
    });
    let level = live.unwrap_or(t.loudness.map(|l| l as f32));
    let m = Rect::from_min_max(pos2(r.right() - 10.0, r.top() + 6.0), pos2(r.right() - 5.0, r.bottom() - 6.0));
    ui.painter().rect_filled(m, 2.0, WELL);
    if let Some(db) = level {
        let k = ((db + 48.0) / 48.0).clamp(0.0, 1.0);
        let lit = Rect::from_min_max(pos2(m.left(), m.bottom() - k * m.height()), m.max);
        ui.painter().rect_filled(lit, 2.0, if db > -6.0 { theme::WARN } else { theme::GOOD });
    }
}

/// a track's sends to the reverb and the delay returns
fn sends(ui: &mut Ui, cx: &mut Cx, song: &SongView, map: &Map, lane: &Lane, i: usize, cols: &Columns) {
    let r = map.rect(lane.sends_rect(cols));
    if !r.intersects(ui.clip_rect()) || map.zoom < DETAIL_ZOOM {
        return;
    }
    let t = &song.tracks[i];
    let name = t.name.clone();
    let k = map.zoom.min(1.3);
    let send = |ui: &mut Ui, y: f32, value: &mut f32, word: &'static str, tip: &'static str| {
        ui.put(
            Rect::from_min_size(pos2(r.left() + 4.0, r.top() + y * k), vec2(r.width() - 8.0, 20.0 * k)),
            egui::DragValue::new(value)
                .speed(0.005)
                .range(0.0..=1.0)
                .custom_formatter(move |v, _| format!("{word} {:.0}%", v * 100.0))
                .custom_parser(move |s| super::percent(s.trim().trim_start_matches(word))),
        )
        .on_hover_text(tip)
    };
    let (mut reverb, mut delay) = (t.reverb, t.delay);
    // by the lane's own id, as the strip's fields are
    let (rv, dv) = ui
        .push_id(("flow-sends", &lane.node), |ui| {
            let rv = send(
                ui,
                10.0,
                &mut reverb,
                "reverb",
                "how much of it goes into the reverb return: drag, or double-click to type",
            );
            let dv = send(
                ui,
                38.0,
                &mut delay,
                "delay",
                "how much of it goes into the delay return: drag, or double-click to type",
            );
            (rv, dv)
        })
        .inner;
    let mut sent: Vec<MixEdit> = Vec::new();
    if let Some(st) = cx.state.song.as_mut().and_then(|s| s.tracks.get_mut(i)) {
        if rv.changed() {
            st.reverb = reverb;
        }
        if commit(&rv) {
            sent.push(MixEdit { reverb: Some(reverb), ..Default::default() });
        }
        if dv.changed() {
            st.delay = delay;
        }
        if commit(&dv) {
            sent.push(MixEdit { delay: Some(delay), ..Default::default() });
        }
    }
    cx.out.extend(sent.into_iter().map(|e| e.on(&name)));
}

/// F alone fits the lanes to the view. egui's key match lets through a Shift its pattern does not name, and Shift+F is
/// the studio's quick fix (the catalogue's), so with Shift held F is left to it.
fn fit_pressed(i: &mut eframe::egui::InputState) -> bool {
    !i.modifiers.shift && i.consume_key(Modifiers::NONE, Key::F)
}

/// Where an arrow takes the choice `(lane, block)` (block `None`: the lane's first block, its name) in the diagram as it
/// is drawn: along a row's blocks Left and Right, Right on from its last block into the lane its sound goes to, and Left
/// back from its name into the column before; down the master's rack Up and Down, and Left out of it into the column
/// before; Up and Down from a row to the lane above or below it in its own column, at the same block where that lane has
/// one. `None`: nowhere to go that way.
fn step(lanes: &[Lane], (li, bi): (usize, Option<usize>), key: Key) -> Option<(usize, Option<usize>)> {
    let l = lanes.get(li)?;
    let n = l.fx.len();
    let on = match bi {
        None if n > 0 => Some(Some(0)),
        Some(i) if i + 1 < n => Some(Some(i + 1)),
        _ => None,
    };
    let back = match bi {
        Some(0) => Some(None),
        Some(i) => Some(Some(i - 1)),
        None => None,
    };
    // the height the choice is at, which a move into another column keeps as near as it can
    let y = match bi {
        Some(i) => l.block(i).center().y,
        None => l.first().center().y,
    };
    let nearest_in = |col: usize| {
        let gap = |m: &Lane| (m.rect().center().y - y).abs();
        lanes
            .iter()
            .enumerate()
            .filter(|(_, m)| m.col == col)
            .min_by(|a, b| gap(a.1).total_cmp(&gap(b.1)))
            .map(|(j, _)| j)
    };
    let before = || l.col.checked_sub(1).and_then(nearest_in).map(|j| (j, None));
    if l.vertical() {
        return match key {
            Key::ArrowDown => on.map(|b| (li, b)),
            Key::ArrowUp => back.map(|b| (li, b)),
            Key::ArrowLeft => before(),
            _ => None,
        };
    }
    // the lane above or below in its column, at the same block where it has one
    let beside = |down: bool| {
        let j = lanes
            .iter()
            .enumerate()
            .filter(|(_, m)| m.col == l.col && if down { m.top > l.top } else { m.top < l.top })
            .min_by(|a, b| (a.1.top - l.top).abs().total_cmp(&(b.1.top - l.top).abs()))
            .map(|(j, _)| j)?;
        let m = &lanes[j];
        Some((j, bi.map(|i| i.min(m.fx.len().saturating_sub(1))).filter(|_| !m.fx.is_empty())))
    };
    match key {
        Key::ArrowRight => on.map(|b| (li, b)).or_else(|| {
            let fed = lanes.iter().position(|m| m.col == l.col + 1 && m.title == l.out);
            fed.or_else(|| nearest_in(l.col + 1)).map(|j| (j, None))
        }),
        Key::ArrowLeft => back.map(|b| (li, b)).or_else(before),
        Key::ArrowDown => beside(true),
        Key::ArrowUp => beside(false),
        _ => None,
    }
}

/// the keyboard, with the lanes focused: the arrows choose a block (its settings in the inspector) as the diagram is
/// drawn (`step`), Delete takes it out, B switches it off or on, F fits, + and − zoom
fn keys(ui: &mut Ui, cx: &mut Cx, _song: &SongView, lanes: &[Lane], world: Vec2, view: Vec2, origin: Pos2) {
    let pressed = |ui: &mut Ui, k: Key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
    let g = &mut cx.view.graph;
    if ui.input_mut(fit_pressed) {
        (g.zoom, g.pan) = fitted(world, view);
    }
    let centre = origin + view / 2.0;
    if pressed(ui, Key::Plus) || pressed(ui, Key::Equals) {
        (g.zoom, g.pan) = zoomed(g.zoom, g.pan, origin, centre, 1.25);
    }
    if pressed(ui, Key::Minus) {
        (g.zoom, g.pan) = zoomed(g.zoom, g.pan, origin, centre, 0.8);
    }
    // where the choice is: a lane and a block in it (none: its header)
    let at = g.selected.as_deref().and_then(|s| {
        lanes.iter().enumerate().find_map(|(li, l)| {
            if s == l.node {
                return Some((li, None));
            }
            let rest = s.strip_prefix(&format!("{}#", l.chain.target()))?;
            rest.parse::<usize>().ok().filter(|i| *i < l.fx.len()).map(|i| (li, Some(i)))
        })
    });
    let id_of = |li: usize, i: Option<usize>| -> String {
        match i {
            Some(i) => lanes[li].block_id(i),
            None => lanes[li].node.clone(),
        }
    };
    let here = at.unwrap_or((0, None));
    let mut next = None;
    for key in [Key::ArrowRight, Key::ArrowLeft, Key::ArrowDown, Key::ArrowUp] {
        if pressed(ui, key) {
            next = step(lanes, here, key).or(next);
        }
    }
    if let Some((l, b)) = next {
        cx.view.graph.selected = Some(id_of(l, b));
        cx.view.graph.json = None;
        // the choice kept in view
        let r = match b {
            Some(i) => lanes[l].block(i),
            None => lanes[l].first(),
        };
        let g = &mut cx.view.graph;
        let (lo, hi) = (g.pan, g.pan + view / g.zoom);
        if r.left() < lo.x || r.right() > hi.x {
            g.pan.x = (r.center().x - view.x / g.zoom / 2.0).max(-PAD);
        }
        if r.top() < lo.y || r.bottom() > hi.y {
            g.pan.y = (r.center().y - view.y / g.zoom / 2.0).max(-PAD);
        }
    }
    if let Some((l, Some(i))) = at {
        let lane = &lanes[l];
        if lane.editable() && (pressed(ui, Key::Delete) || pressed(ui, Key::Backspace)) {
            let mut fx = lane.fx.clone();
            fx.remove(i);
            set_chain(cx, &lane.chain, fx);
            cx.view.graph.selected = Some(lane.node.clone());
        } else if lane.editable() && pressed(ui, Key::B) {
            let mut fx = lane.fx.clone();
            fx[i] = switched(&fx[i]);
            set_chain(cx, &lane.chain, fx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ludwie_api::TrackView;

    /// F alone fits the lanes; Shift+F is left for the studio's quick fix, the key still there after them
    #[test]
    fn f_fits_and_shift_f_is_left_to_the_quick_fix() {
        let ctx = eframe::egui::Context::default();
        for (modifiers, fits, left) in [(Modifiers::NONE, true, false), (Modifiers::SHIFT, false, true)] {
            let key =
                eframe::egui::Event::Key { key: Key::F, physical_key: None, pressed: true, repeat: false, modifiers };
            let mut got = (false, false);
            // the modifiers held, as egui hears them change, then the key
            let held = eframe::egui::Event::ModifiersChanged(modifiers);
            let input = eframe::egui::RawInput { events: vec![held, key], ..Default::default() };
            let mut full = ctx.run_ui(input, |ui| {
                got.0 = ui.input_mut(fit_pressed);
                got.1 = ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F));
            });
            // the fonts' textures, which nothing draws here
            full.textures_delta.clear();
            assert_eq!(got, (fits, left), "{modifiers:?}");
        }
    }

    fn song() -> SongView {
        let track = |name: &str, bus: &str, fx: Vec<Value>| TrackView {
            name: name.into(),
            bus: bus.into(),
            fx,
            reverb: if name == "lead" { 0.3 } else { 0.0 },
            ..Default::default()
        };
        SongView {
            tracks: vec![
                track("kick", "drums", vec![]),
                track("bass", "bass", vec![json!({"fx": "saturate", "kind": "tape", "drive_db": 6})]),
                track("lead", "music", vec![json!({"fx": "eq", "bands": []}), json!({"fx": "delay", "beats": 0.75})]),
            ],
            ..Default::default()
        }
    }

    /// The tracks come first, a group for each bus, then the buses, both returns and the master's rack last; the tracks
    /// run down their column, each bus stands beside its group in the column after, the returns under the buses, and the
    /// master's rack after them; every band runs from a lane to one further on; and a lane's blocks follow one another
    /// along its row, or down the rack.
    #[test]
    fn the_diagram_runs_from_the_tracks_through_their_buses_to_the_master() {
        let s = song();
        let (lanes, lay) = lanes(&s, &s.graph());
        let kinds: Vec<&LaneKind> = lanes.iter().map(|l| &l.kind).collect();
        assert_eq!(kinds[..3], [&LaneKind::Track(0), &LaneKind::Track(1), &LaneKind::Track(2)]);
        assert!(matches!(lanes.last().unwrap().kind, LaneKind::Master));
        let returns = lanes.iter().filter(|l| matches!(l.kind, LaneKind::Return(_))).count();
        assert_eq!(returns, 2, "both returns, sent to or not");
        let column = |c: usize| lanes.iter().filter(move |l| l.col == c);
        assert!(column(0).all(|l| matches!(l.kind, LaneKind::Track(_))));
        let right = |c: usize| column(c).map(|l| l.x + l.w).fold(0.0f32, f32::max);
        let left = |c: usize| column(c).map(|l| l.x).fold(f32::MAX, f32::min);
        assert!(right(0) < left(1) && right(1) < left(2), "the columns side by side, room for the bands between");
        for c in 0..2 {
            let tops: Vec<f32> = column(c).map(|l| l.top).collect();
            assert!(tops.windows(2).all(|w| w[1] >= w[0] + LANE_H), "{c}: top to bottom, none over another: {tops:?}");
        }
        // each bus beside its group: the bass bus level with the bass
        let bass = lanes.iter().find(|l| l.kind == LaneKind::Track(1)).unwrap();
        let bass_bus = lanes.iter().find(|l| l.kind == LaneKind::Bus("bass".into())).unwrap();
        assert!((bass_bus.top - bass.top).abs() < 0.01, "{} against {}", bass_bus.top, bass.top);
        let flowing = flows(&s, &lanes, &[]);
        assert!(flowing.iter().any(|f| f.4), "the lead's send to the reverb is a band");
        // while the song plays, a track's band is as thick as it plays there: the bass loud, the others silent
        let mut now = vec![0.0; lanes.len()];
        let bass_lane = lanes.iter().position(|l| l.kind == LaneKind::Track(1)).unwrap();
        now[bass_lane] = 0.9;
        let width =
            |f: &[(usize, usize, f32, Color32, bool)], li: usize| f.iter().find(|x| x.0 == li && !x.4).unwrap().2;
        let playing = flows(&s, &lanes, &now);
        let other = lanes.iter().position(|l| matches!(l.kind, LaneKind::Track(i) if i != 1)).unwrap();
        assert!(width(&playing, bass_lane) > width(&playing, other), "the loud one thicker");
        assert!(width(&playing, other) <= band_width(-60.0, false) + 1e-3, "a silent one a hair");
        // and its card glows by its share of the sound: all of it here, none for the silent ones
        let share = shares(&lanes, &now);
        assert!((share[bass_lane] - 1.0).abs() < 1e-6 && share[other] == 0.0, "{share:?}");
        for (a, b, w, _, _) in flowing {
            assert!(lanes[a].port().x < lanes[b].inlet(0, 1).x, "{} into {}", lanes[a].title, lanes[b].title);
            assert!(w > 0.0);
        }
        assert!(lay.out.left() > right(2) && lay.world.x >= lay.out.right());
        let lead = &lanes[2];
        assert!(lead.slot(0).right() <= lead.block(0).left() + 0.01);
        assert!(lead.block(0).right() <= lead.slot(1).left() + 0.01);
        assert!(lead.block(1).right() <= lead.slot(2).left() + 0.01);
        let y = lead.top + LANE_H / 2.0;
        assert_eq!(lead.slot_at(pos2(lead.block(0).center().x - 50.0, y)), 0);
        assert_eq!(lead.slot_at(pos2(lead.block(1).center().x + 50.0, y)), 2);
        let cols = lay.cols[0];
        assert!(column(0).all(|l| l.chain_end() < l.x + cols.strip), "the strips line up after every chain");
        assert!(cols.strip < cols.sends && cols.sends + SENDS_W <= cols.w);
        // the master's rack: its blocks down it, its loudness under them, in it
        let master = lanes.last().unwrap();
        if master.fx.len() >= 2 {
            assert!(master.block(0).bottom() <= master.slot(1).top() + 0.01);
            assert!(master.slot(1).bottom() <= master.block(1).top() + 0.01);
            let x = master.x + master.w / 2.0;
            assert_eq!(master.slot_at(pos2(x, master.block(1).center().y + 50.0)), 2);
        }
        assert!(master.strip_rect(&lay.cols[2]).bottom() <= master.top + master.h + 0.01, "its loudness in its rack");
    }

    /// The arrows follow the diagram (Bugbot, on #501): along a track's row and on from its last block into its bus,
    /// Up and Down within a column only, down the master's rack and Left out of it.
    #[test]
    fn the_arrows_follow_the_diagram_rows_columns_and_the_masters_rack() {
        let s = song();
        let (lanes, _) = lanes(&s, &s.graph());
        let lead = lanes.iter().position(|l| l.kind == LaneKind::Track(2)).unwrap();
        let last = lanes[lead].fx.len() - 1;
        assert_eq!(step(&lanes, (lead, None), Key::ArrowRight), Some((lead, Some(0))));
        assert_eq!(step(&lanes, (lead, Some(0)), Key::ArrowLeft), Some((lead, None)));
        let bus = step(&lanes, (lead, Some(last)), Key::ArrowRight).expect("on into its bus").0;
        assert_eq!(lanes[bus].title, lanes[lead].out, "the lane its sound goes to");
        assert_eq!(lanes[bus].col, 1);
        let back = step(&lanes, (bus, None), Key::ArrowLeft).expect("back into the tracks").0;
        assert_eq!(lanes[back].col, 0);
        // within the tracks' column, and not on into the buses' from its last lane
        let first = lanes.iter().position(|l| l.col == 0).unwrap();
        assert_eq!(lanes[step(&lanes, (first, None), Key::ArrowDown).unwrap().0].col, 0);
        let bottom = lanes.iter().rposition(|l| l.col == 0).unwrap();
        assert_eq!(step(&lanes, (bottom, None), Key::ArrowDown), None);
        // the master's rack: its blocks down it, its name above them, the column before to its left
        let master = lanes.len() - 1;
        assert!(lanes[master].vertical());
        if !lanes[master].fx.is_empty() {
            assert_eq!(step(&lanes, (master, None), Key::ArrowDown), Some((master, Some(0))));
            assert_eq!(step(&lanes, (master, Some(0)), Key::ArrowUp), Some((master, None)));
            assert_eq!(step(&lanes, (master, Some(0)), Key::ArrowRight), None);
        }
        let left = step(&lanes, (master, None), Key::ArrowLeft).expect("out of the rack").0;
        assert_eq!(lanes[left].col, 1);
    }

    /// A bus says the tracks that feed it, a return its senders and how much each sends, and the master its buses and
    /// both returns; and every lane's blocks start in the same column.
    #[test]
    fn each_lane_says_what_feeds_it_and_the_blocks_line_up() {
        let s = song();
        assert_eq!(feeds(&s, &LaneKind::Bus("music".into())), ["lead"]);
        assert_eq!(feeds(&s, &LaneKind::Return("reverb".into())), ["lead 30%"]);
        assert!(feeds(&s, &LaneKind::Return("delay".into())).is_empty());
        assert_eq!(
            feeds(&s, &LaneKind::Master),
            ["drums bus", "bass bus", "music bus", "reverb return", "delay return"]
        );
        let (lanes, _) = lanes(&s, &s.graph());
        for c in 0..2 {
            let firsts: Vec<f32> = lanes.iter().filter(|l| l.col == c).map(|l| l.block(0).left()).collect();
            assert!(firsts.windows(2).all(|w| (w[0] - w[1]).abs() < 0.01), "{c}: {firsts:?}");
        }
    }

    /// Zooming keeps the world's point under the pointer where it was, at every zoom, and stops at the zoom's ends.
    #[test]
    fn a_returns_block_chooses_the_return_which_the_inspector_opens_and_an_effects_block_the_effect() {
        let s = song();
        let graph = s.graph();
        let (lanes, _) = lanes(&s, &graph);
        let reverb = lanes.iter().find(|l| matches!(&l.kind, LaneKind::Return(n) if n == "reverb")).unwrap();
        // a send's chain is no node of the graph: its one effect is chosen as the return itself
        assert_eq!(reverb.block_id(0), "return:reverb");
        assert!(graph.nodes.iter().any(|n| n.id == "return:reverb"), "the lead sends to the reverb");
        let track = lanes.iter().find(|l| matches!(l.kind, LaneKind::Track(_)) && !l.fx.is_empty()).unwrap();
        let id = track.block_id(0);
        assert_eq!(id, format!("{}#0", track.chain.target()));
        assert!(graph.nodes.iter().any(|n| n.id == id), "{id} is a node of the graph");
    }

    #[test]
    fn a_zoom_keeps_the_point_under_the_pointer_and_stays_in_its_range() {
        let origin = pos2(100.0, 50.0);
        let (mut zoom, mut pan) = (1.0, vec2(30.0, 10.0));
        let at = pos2(400.0, 300.0);
        let under = Map { origin, zoom, pan }.world(at);
        for factor in [1.25, 1.25, 0.5, 2.0, 0.8] {
            (zoom, pan) = zoomed(zoom, pan, origin, at, factor);
            let now = Map { origin, zoom, pan }.world(at);
            assert!((now - under).length() < 1e-3, "{factor}: {now:?} against {under:?}");
        }
        assert_eq!(zoomed(MAX_ZOOM, pan, origin, at, 2.0).0, MAX_ZOOM);
        assert_eq!(zoomed(MIN_ZOOM, pan, origin, at, 0.5).0, MIN_ZOOM);
        let (z, p) = fitted(vec2(2000.0, 1000.0), vec2(1000.0, 1000.0));
        assert!((z - 0.5).abs() < 1e-6 && p == Vec2::ZERO);
        assert_eq!(fitted(vec2(100.0, 100.0), vec2(1000.0, 1000.0)).0, 1.0, "never larger than as it is");
        // opened, all of it where it can be read so, else as small as can be read, from the top left
        let (z, p) = opened(vec2(1100.0, 700.0), vec2(1100.0, 700.0));
        assert!((z - 1.0).abs() < 1e-6 && p == Vec2::ZERO);
        assert!((opened(vec2(2200.0, 1400.0), vec2(1100.0, 700.0)).0 - OPEN_ZOOM).abs() < 1e-6);
        assert!((opened(vec2(1300.0, 700.0), vec2(1100.0, 700.0)).0 - 1100.0 / 1300.0).abs() < 1e-6);
    }

    /// An effect dragged from one lane into another is one change, which one undo takes back whole: out of the first
    /// lane and into the second, said as a move.
    #[test]
    fn an_effect_dragged_into_another_lane_is_one_change() {
        use ludwie_api::{Command, State};

        use super::super::View;
        use crate::audio::Player;
        let s = song();
        let (all, _) = lanes(&s, &s.graph());
        let ctx = egui::Context::default();
        let (mut state, mut view, mut player) = (State::default(), View::default(), Player::new(&ctx));
        state.song = Some(s.clone());
        let mut out = Vec::new();
        let mut cx = Cx {
            state: &mut state,
            view: &mut view,
            player: &mut player,
            out: &mut out,
            sounds: None,
            server: None,
            now: 0.0,
        };
        let map = Map { origin: Pos2::ZERO, zoom: 1.0, pan: Vec2::ZERO };
        // the bass's saturation (its lane's first block) let go after the lead's delay
        let lead = &all[2];
        let at = map.pos(pos2(lead.slot(2).center().x, lead.top + LANE_H / 2.0));
        land(&mut cx, &s, &all, &map, Dragging { lane: 1, from: 0, at, stopped: true });
        let [Command::Together { said, commands }] = cx.out.as_slice() else { panic!("not one change: {:?}", cx.out) };
        assert!(said.starts_with("Move ") && said.ends_with("from bass to lead"), "{said}");
        let chains: Vec<(&str, usize)> = commands
            .iter()
            .filter_map(|c| match c {
                Command::SetFx { target, fx } => Some((target.as_str(), fx.len())),
                _ => None,
            })
            .collect();
        assert_eq!(chains, [("track:bass", 0), ("track:lead", 3)], "out of the bass, into the lead after its two");
        let lead_fx = &cx.state.song.as_ref().unwrap().tracks[2].fx;
        assert_eq!(lead_fx[2]["fx"], "saturate", "the studio shows it moved at once");
    }

    /// Switched off, an effect keeps everything it had; switched on again it is what it was.
    #[test]
    fn an_effect_switched_off_and_on_again_is_what_it_was() {
        let e = json!({"fx": "compressor", "threshold_db": -20, "ratio": 4, "attack_ms": 5, "release_ms": 80});
        let off = switched(&e);
        assert!(is_off(&off) && !is_off(&e));
        assert_eq!(off["effect"], e);
        assert_eq!(inner(&off), &e);
        assert_eq!(switched(&off), e);
    }

    /// A block moves along its chain to the slot it is let go in, and into another chain at the slot there.
    #[test]
    fn a_block_moves_to_the_slot_it_is_let_go_in() {
        let fx: Vec<Value> = ["a", "b", "c"].iter().map(|n| json!({"fx": n})).collect();
        let names = |v: &[Value]| v.iter().map(|e| e["fx"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(names(&moved(&fx, 0, None, 3).0), ["b", "c", "a"]);
        assert_eq!(names(&moved(&fx, 2, None, 0).0), ["c", "a", "b"]);
        assert_eq!(names(&moved(&fx, 1, None, 1).0), ["a", "b", "c"], "let go where it was");
        let other = vec![json!({"fx": "x"})];
        let (a, b) = moved(&fx, 1, Some(other.as_slice()), 1);
        assert_eq!(
            (names(&a), names(&b.unwrap())),
            (vec!["a".to_string(), "c".into()], vec!["x".to_string(), "b".into()])
        );
    }

    /// The pictures' curves say what the effects do: a low-pass passes the lows and takes the highs away, a peak lifts
    /// its band, a compressor turns down what is over its threshold by its ratio, a limiter holds its ceiling, and
    /// saturation stays within its frame however hard it is driven.
    #[test]
    fn the_curves_say_what_each_effect_does() {
        let lp = json!({"fx": "filter", "mode": "lp", "cutoff": 1000});
        assert!(response_db(&lp, 100.0).unwrap().abs() < 0.5);
        assert!(response_db(&lp, 8000.0).unwrap() < -20.0);
        let eq = json!({"fx": "eq", "bands": [{"kind": "peak", "freq": 1000, "gain_db": 6, "q": 1}]});
        assert!((response_db(&eq, 1000.0).unwrap() - 6.0).abs() < 0.1);
        assert!(response_db(&eq, 50.0).unwrap().abs() < 0.3);
        let comp = json!({"fx": "compressor", "threshold_db": -20, "ratio": 4});
        assert!((transfer_db(&comp, -30.0).unwrap() + 30.0).abs() < 1e-9);
        assert!((transfer_db(&comp, 0.0).unwrap() + 15.0).abs() < 1e-9);
        let lim = json!({"fx": "limiter", "ceiling_db": -1});
        assert!((transfer_db(&lim, 0.0).unwrap() + 1.0).abs() < 0.01);
        assert!(transfer_db(&json!({"fx": "reverb"}), 0.0).is_none());
        for kind in ["tanh", "tube", "tape", "hard", "fold"] {
            for drive in [0.0, 12.0, 30.0] {
                for x in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                    assert!(shaped(kind, drive, x).abs() <= 1.0 + 1e-9, "{kind} at {drive} dB, {x}");
                }
            }
        }
        assert_eq!(first_number(&json!({"sections": {"drop": 9000}, "default": 1200})), Some(1200.0));
        assert_eq!(first_number(&json!([1200, 9000])), Some(1200.0));
    }
}
