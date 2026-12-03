//! The signal flow: the song as its sound flows, drawn as its lanes (`lanes`, design 0025): each track through its
//! effects into its bus, the buses and the reverb and delay returns into the master, the master into the finished song
//! (`SongView::graph`). A lane, a block or a bus chosen opens in the inspector beside the lanes, where everything about
//! it changes: a
//! track's level, pan, sends, duck, drive, bus, mute, solo and the sections it plays in, its sound if it is a part; an
//! effect's settings, its place in its chain, or the effect itself, as the song keeps it; a chain's new effects; the
//! master's loudness. Every change is a command, so it undoes, and the graph follows the song.

use eframe::egui::{self, Rect, RichText, Ui, pos2};
use ludwie_api::{Chain, Command, EFFECT_TEMPLATES, Graph, Node, NodeKind, SongView, words};
use serde_json::Value;

use super::{Cx, empty, small};
use crate::cmds::MixEdit;
use crate::theme::{self, TEXT, TEXT_FAINT};
use crate::widgets::{self, commit};

/// the signal flow's own state: the node chosen, the lanes' view (nowhere yet, `Rect::ZERO`: all of it, fitted), its
/// zoom and pan, and the effect being edited as JSON
pub struct GraphView {
    pub selected: Option<String>,
    pub scene: Rect,
    /// how near the lanes are (1: as they are drawn), and how far they are moved, in their own units
    pub zoom: f32,
    pub pan: egui::Vec2,
    /// the node whose JSON is being edited, and the text so far, and why it was not taken
    pub(super) json: Option<(String, String, Option<String>)>,
    /// a block or a lane's name was clicked this frame: the lanes take the keys, even for the choice they had
    pub(super) take_keys: bool,
}

impl Default for GraphView {
    fn default() -> Self {
        GraphView { selected: None, scene: Rect::ZERO, zoom: 0.0, pan: egui::Vec2::ZERO, json: None, take_keys: false }
    }
}

/// The signal flow, one of the song's three views (`Main`), in the main area: the views' switcher where its heading
/// stands, what it shows, and the graph beside its inspector.
pub fn show(ui: &mut Ui, cx: &mut Cx) {
    super::view_bar_top(ui, &mut cx.view.main, &mut cx.view.graph.scene, |ui| {
        ui.label(small("each track through its effects, its bus and the master, to the finished song"));
    });
    flow(ui, cx);
}

/// The signal flow opened in the main area, or the arrangement back in its place; opened, it starts with all of it in
/// view.
pub fn open(cx: &mut Cx, open: bool) {
    cx.view.main = if open { super::Main::Flow } else { super::Main::Arrangement };
    cx.view.graph.scene = Rect::ZERO;
}

fn flow(ui: &mut Ui, cx: &mut Cx) {
    let Some(song) = cx.state.song.clone() else {
        empty(ui, "No song yet.");
        return;
    };
    let graph = song.graph();
    let side = egui::Frame::new().fill(theme::PANEL.into()).inner_margin(egui::Margin {
        left: 12,
        right: 6,
        top: 4,
        bottom: 4,
    });
    // the inspector beside the diagram while something in it is chosen; else the diagram has all the width
    let right = if cx.view.graph.selected.is_some() {
        let panel = egui::Panel::right("graph-inspector")
            .frame(side)
            .resizable(true)
            .default_size(320.0)
            .size_range(220.0..=480.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| inspector(ui, cx, &song, &graph));
            });
        panel.response.rect.left()
    } else {
        ui.max_rect().right()
    };
    // the graph has what the panel leaves of the width: a panel inside a Ui moves its cursor's end only
    let rest = Rect::from_min_max(ui.cursor().min, pos2(right, ui.max_rect().bottom()));
    ui.scope_builder(egui::UiBuilder::new().max_rect(rest), |ui| super::lanes::show(ui, cx, &song, &graph));
}

/// what a node's menu offers: effects to add, an effect to move or take out, a track to mute or solo
pub(super) fn node_menu(ui: &mut Ui, cx: &mut Cx, song: &SongView, kind: &NodeKind) {
    let chain = match kind {
        NodeKind::Track(name) => Some((Chain::Track(name.clone()), None)),
        NodeKind::Effect(c, i) if !matches!(c, Chain::Send(_)) => Some((c.clone(), Some(*i))),
        NodeKind::Bus(name) => Some((Chain::Bus(name.clone()), None)),
        NodeKind::Master => Some((Chain::Master, None)),
        _ => None,
    };
    if let Some((c, at)) = chain {
        let fx = chain_of(song, &c);
        ui.menu_button("Add an effect", |ui| add_menu(ui, cx, song, &c, at));
        if let Some(i) = at {
            if ui.add_enabled(i > 0, egui::Button::new("Move earlier")).clicked() {
                let mut fx = fx.clone();
                fx.swap(i, i - 1);
                set_chain(cx, &c, fx);
                ui.close();
            }
            if ui.add_enabled(i + 1 < fx.len(), egui::Button::new("Move later")).clicked() {
                let mut fx = fx.clone();
                fx.swap(i, i + 1);
                set_chain(cx, &c, fx);
                ui.close();
            }
            if ui.button("Take it out").clicked() {
                let mut fx = fx.clone();
                fx.remove(i);
                set_chain(cx, &c, fx);
                ui.close();
            }
        }
    }
    if let NodeKind::Track(name) = kind
        && let Some(t) = song.tracks.iter().find(|t| t.name == *name)
    {
        ui.separator();
        if ui.button(if t.muted { "Unmute" } else { "Mute" }).clicked() {
            cx.out.push(MixEdit { muted: Some(!t.muted), ..Default::default() }.on(name));
            ui.close();
        }
        if ui.button(if t.solo { "Unsolo" } else { "Solo" }).clicked() {
            cx.out.push(MixEdit { solo: Some(!t.solo), ..Default::default() }.on(name));
            ui.close();
        }
    }
}

/// The effects there are to add to chain `c`: one chosen goes after the effect at `at`, or at the chain's end.
pub(super) fn add_menu(ui: &mut Ui, cx: &mut Cx, song: &SongView, c: &Chain, at: Option<usize>) {
    for (name, template) in EFFECT_TEMPLATES {
        let (shown, about) = words::effect_in_words(name);
        if ui.button(shown).on_hover_text(super::named(Some(about), name)).clicked() {
            if let Ok(e) = serde_json::from_str::<Value>(template) {
                let mut fx = chain_of(song, c);
                fx.insert(at.map_or(fx.len(), |i| i + 1), e);
                set_chain(cx, c, fx);
            }
            ui.close();
        }
    }
}

/// The master's loudness target set to `lufs` (its ceiling as it is), as the master's own settings set it.
pub(super) fn set_loudness(cx: &mut Cx, lufs: f32) {
    let Some(s) = cx.state.song.as_mut() else { return };
    s.mix.lufs = lufs;
    let ceiling = s.mix.ceiling_db;
    cx.out.push(Command::RunScript { code: format!("master(#{{ lufs: {lufs}, ceiling: {ceiling} }});") });
}

/// a chain of effects as the song has it now
pub(super) fn chain_of(song: &SongView, c: &Chain) -> Vec<Value> {
    match c {
        Chain::Track(n) => song.tracks.iter().find(|t| t.name == *n).map(|t| t.fx.clone()).unwrap_or_default(),
        Chain::Bus(n) => song.mix.buses.iter().find(|(b, _)| b == n).map(|(_, fx)| fx.clone()).unwrap_or_default(),
        Chain::Master => song.mix.master.clone(),
        Chain::Send(w) => vec![if w == "reverb" { song.mix.reverb.clone() } else { song.mix.delay.clone() }],
    }
}

/// the chain changed in the song shown at once, and sent to ludwie
pub(super) fn set_chain(cx: &mut Cx, c: &Chain, fx: Vec<Value>) {
    if let Some(song) = cx.state.song.as_mut() {
        put_chain(song, c, fx.clone());
    }
    cx.out.push(Command::SetFx { target: c.target(), fx });
}

/// chains changed as one change, which the history records as one and undo takes back together (`said`, what undo
/// calls it): an effect dragged from one lane into another leaves the first and joins the second at once
pub(super) fn set_chains(cx: &mut Cx, said: String, chains: Vec<(Chain, Vec<Value>)>) {
    if let Some(song) = cx.state.song.as_mut() {
        for (c, fx) in &chains {
            put_chain(song, c, fx.clone());
        }
    }
    let commands = chains.into_iter().map(|(c, fx)| Command::SetFx { target: c.target(), fx }).collect();
    cx.out.push(Command::Together { said, commands });
}

fn put_chain(song: &mut SongView, c: &Chain, fx: Vec<Value>) {
    match c {
        Chain::Track(n) => {
            if let Some(t) = song.tracks.iter_mut().find(|t| t.name == *n) {
                t.fx = fx;
            }
        }
        Chain::Bus(n) => match song.mix.buses.iter_mut().find(|(b, _)| b == n) {
            Some((_, chain)) => *chain = fx,
            None => song.mix.buses.push((n.clone(), fx)),
        },
        Chain::Master => song.mix.master = fx,
        Chain::Send(w) => {
            if let Some(e) = fx.into_iter().next() {
                if w == "reverb" {
                    song.mix.reverb = e;
                } else {
                    song.mix.delay = e;
                }
            }
        }
    }
}

/// the node chosen in the lanes (`chosen`: its id), as the graph has it; a return no track sends to is not in the
/// graph, but the lanes show it, and its effect is set all the same
fn chosen_node(graph: &Graph, chosen: Option<&str>) -> Option<Node> {
    let id = chosen?;
    graph.nodes.iter().find(|n| n.id == id).cloned().or_else(|| {
        let which = id.strip_prefix("return:")?;
        ["reverb", "delay"].contains(&which).then(|| Node {
            id: id.to_string(),
            kind: NodeKind::Return(which.to_string()),
            title: format!("{which} return"),
            detail: vec![format!("No track sends to it yet: a track's {which} send brings it in.")],
            column: 0,
            row: 0.0,
        })
    })
}

/// what the node chosen is, and everything about it to change
fn inspector(ui: &mut Ui, cx: &mut Cx, song: &SongView, graph: &Graph) {
    let node = chosen_node(graph, cx.view.graph.selected.as_deref());
    let Some(node) = node else {
        ui.add_space(8.0);
        ui.label(RichText::new("The song as its signal flows").strong().color(TEXT));
        ui.label(small(
            "Each track's lane runs through its effects into its bus, the buses and the reverb and delay returns \
             into the master, and the master out. Change a level, a pan or an effect where it is in the lanes, drag \
             an effect along its chain or into another lane, switch one off with its power button, click a lane's \
             name to change everything about it here, and right-click anything to add, move or take out effects.",
        ));
        return;
    };
    ui.add_space(6.0);
    ui.label(RichText::new(&node.title).strong().size(14.0).color(TEXT));
    for line in &node.detail {
        ui.label(small(line));
    }
    ui.add_space(6.0);
    match &node.kind {
        NodeKind::Track(name) => track(ui, cx, song, name),
        NodeKind::Effect(c, i) => effect(ui, cx, song, &node.id, c, *i),
        NodeKind::Bus(name) => chain_list(ui, cx, song, &Chain::Bus(name.clone())),
        NodeKind::Return(which) => effect(ui, cx, song, &node.id, &Chain::Send(which.clone()), 0),
        NodeKind::Master => master(ui, cx, song),
        NodeKind::Out => {
            ui.label(small("The finished song, after the master's chain and its loudness stage."));
        }
    }
}

/// a track's mix, its sections, its sound, and its chain
fn track(ui: &mut Ui, cx: &mut Cx, song: &SongView, name: &str) {
    let Some(i) = cx.state.song.as_ref().and_then(|s| s.tracks.iter().position(|t| t.name == name)) else { return };
    let buses: Vec<String> = song
        .graph()
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            NodeKind::Bus(b) => Some(b.clone()),
            _ => None,
        })
        .collect();
    let mut sent = Vec::new();
    if let Some(t) = cx.state.song.as_mut().map(|s| &mut s.tracks[i]) {
        egui::Grid::new("graph-track").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            type Look = fn(egui::Slider<'_>) -> egui::Slider<'_>;
            let mut field = |ui: &mut Ui,
                             label: &str,
                             v: &mut f32,
                             range: std::ops::RangeInclusive<f32>,
                             look: Look,
                             edit: fn(f32) -> MixEdit| {
                ui.label(small(label));
                let r = ui.add(look(egui::Slider::new(v, range)));
                if commit(&r) {
                    sent.push(edit(*v));
                }
                ui.end_row();
            };
            // each as the mixer shows it: dB, a pan in words, the sends and the duck in percent
            let db: Look = |s| s.suffix(" dB").fixed_decimals(1);
            let pan: Look =
                |s| s.custom_formatter(|v, _| words::pan_in_words(v as f32)).custom_parser(super::parse_pan);
            let pct: Look = |s| s.custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).custom_parser(super::percent);
            field(ui, "level", &mut t.level_db, -36.0..=12.0, db, |v| MixEdit {
                level_db: Some(v),
                ..Default::default()
            });
            field(ui, "pan", &mut t.pan, -1.0..=1.0, pan, |v| MixEdit { pan: Some(v), ..Default::default() });
            field(ui, "reverb send", &mut t.reverb, 0.0..=1.0, pct, |v| MixEdit {
                reverb: Some(v),
                ..Default::default()
            });
            field(ui, "delay send", &mut t.delay, 0.0..=1.0, pct, |v| MixEdit { delay: Some(v), ..Default::default() });
            field(ui, "duck", &mut t.duck, 0.0..=1.0, pct, |v| MixEdit { duck: Some(v), ..Default::default() });
            field(ui, "drive", &mut t.drive_db, 0.0..=36.0, db, |v| MixEdit {
                drive_db: Some(v),
                ..Default::default()
            });
            crate::widgets::label_help(
                ui,
                "bus",
                "The group the track plays into before the master: drums, bass, music or fx, or one of your own. \
                 A bus's effects (a compressor gluing the drums together) work on everything in it.",
                "language/mixing.html#buses",
            );
            let mut bus = t.bus.clone();
            egui::ComboBox::from_id_salt("graph-bus").selected_text(&bus).show_ui(ui, |ui| {
                for b in &buses {
                    ui.selectable_value(&mut bus, b.clone(), b);
                }
            });
            if bus != t.bus {
                t.bus = bus.clone();
                sent.push(MixEdit { bus: Some(bus), ..Default::default() });
            }
            ui.end_row();
            ui.label(small("mute, solo"));
            ui.horizontal(|ui| {
                if ui.checkbox(&mut t.muted, "").changed() {
                    sent.push(MixEdit { muted: Some(t.muted), ..Default::default() });
                }
                if ui.checkbox(&mut t.solo, "").changed() {
                    sent.push(MixEdit { solo: Some(t.solo), ..Default::default() });
                }
            });
            ui.end_row();
        });
    }
    cx.out.extend(sent.into_iter().map(|e| e.on(name)));
    ui.add_space(6.0);
    ui.label(small("plays in"));
    ui.horizontal_wrapped(|ui| {
        for (k, s) in song.sections.iter().enumerate() {
            let mut on = s.layers.iter().any(|l| l == name);
            if ui.checkbox(&mut on, small(&s.name)).changed() {
                cx.out.push(Command::ToggleLayer { section: k, layer: name.to_string() });
            }
        }
    });
    if let Some(p) = song.parts.iter().find(|p| p.name == name) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(small("sound"));
            let mut preset = p.preset.clone();
            let tip = |s: &str| super::named(super::sound_about(s, cx.sounds).as_deref(), s);
            egui::ComboBox::from_id_salt("graph-preset")
                .selected_text(words::name_in_words(&preset))
                .truncate()
                .show_ui(ui, |ui| {
                    for x in &p.presets {
                        ui.selectable_value(&mut preset, x.clone(), words::name_in_words(x)).on_hover_text(tip(x));
                    }
                })
                .response
                .on_hover_text(tip(&p.preset));
            if preset != p.preset {
                cx.out.push(Command::SetPart {
                    name: name.to_string(),
                    style: None,
                    preset: Some(preset),
                    register: None,
                    density: None,
                    reseed: false,
                    late_ms: None,
                });
            }
        });
    }
    ui.add_space(8.0);
    chain_list(ui, cx, song, &Chain::Track(name.to_string()));
}

/// a chain's effects in order, each to move or take out, and an effect to add at its end
fn chain_list(ui: &mut Ui, cx: &mut Cx, song: &SongView, c: &Chain) {
    let fx = chain_of(song, c);
    ui.label(RichText::new("effects").strong().color(TEXT));
    if fx.is_empty() {
        ui.label(small("none"));
    }
    let mut change: Option<Vec<Value>> = None;
    for (i, e) in fx.iter().enumerate() {
        widgets::row(ui, ("graph-fx", c.target(), i), |ui, side| {
            if side == widgets::Side::Left {
                let (_, about) = words::effect_in_words(e.get("fx").and_then(|f| f.as_str()).unwrap_or_default());
                let r = ui.selectable_label(false, ludwie_api::effect_summary(e));
                if r.on_hover_text(format!("{about}\nclick to change its settings")).clicked() {
                    cx.view.graph.selected = Some(format!("{}#{i}", c.target()));
                    cx.view.graph.json = None;
                }
                return;
            }
            if ui.add_enabled(i > 0, egui::Button::new("^").small()).on_hover_text("earlier").clicked() {
                let mut f = fx.clone();
                f.swap(i, i - 1);
                change = Some(f);
            }
            if ui.add_enabled(i + 1 < fx.len(), egui::Button::new("v").small()).on_hover_text("later").clicked() {
                let mut f = fx.clone();
                f.swap(i, i + 1);
                change = Some(f);
            }
            if ui.small_button("x").on_hover_text("take it out").clicked() {
                let mut f = fx.clone();
                f.remove(i);
                change = Some(f);
            }
        });
    }
    egui::ComboBox::from_id_salt(("graph-add", c.target())).selected_text("add an effect").show_ui(ui, |ui| {
        for (name, template) in EFFECT_TEMPLATES {
            let (shown, about) = words::effect_in_words(name);
            if ui.selectable_label(false, shown).on_hover_text(super::named(Some(about), name)).clicked()
                && let Ok(e) = serde_json::from_str::<Value>(template)
            {
                let mut f = fx.clone();
                f.push(e);
                change = Some(f);
            }
        }
    });
    if let Some(f) = change {
        set_chain(cx, c, f);
    }
}

/// the master's loudness target and ceiling, and its chain
fn master(ui: &mut Ui, cx: &mut Cx, song: &SongView) {
    let (mut lufs, mut ceiling) = (song.mix.lufs, song.mix.ceiling_db);
    let mut send = false;
    egui::Grid::new("graph-master").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        crate::widgets::label_help(
            ui,
            "loudness LUFS",
            "How loud the finished song is, as streaming services measure it: about -14 for Spotify and Apple \
             Music, -9 to -6 for loud club music. Louder squeezes the dynamics.",
            "language/mixing.html#master",
        );
        let r = ui.add(egui::Slider::new(&mut lufs, -24.0..=-5.0));
        send |= commit(&r);
        ui.end_row();
        crate::widgets::label_help(
            ui,
            "ceiling dBTP",
            "The highest the song's peaks may reach, in decibels below full scale (true peak): -1 keeps it from \
             distorting once it is turned into an MP3 or a stream.",
            "language/mixing.html#master",
        );
        let r = ui.add(egui::Slider::new(&mut ceiling, -3.0..=-0.1));
        send |= commit(&r);
        ui.end_row();
    });
    if let Some(s) = cx.state.song.as_mut() {
        (s.mix.lufs, s.mix.ceiling_db) = (lufs, ceiling);
    }
    if send {
        cx.out.push(Command::RunScript { code: format!("master(#{{ lufs: {lufs}, ceiling: {ceiling} }});") });
    }
    ui.add_space(8.0);
    chain_list(ui, cx, song, &Chain::Master);
}

/// a setting's number as a musician reads it, by its unit: decibels to a tenth, a frequency in hertz or, from a
/// thousand, in kilohertz to a tenth, milliseconds whole from ten, a ratio to a tenth; a number of no unit to the
/// thousandth it may need
fn dragged<'a>(drag: egui::DragValue<'a>, unit: &str, x: f64) -> egui::DragValue<'a> {
    match unit {
        "dB" => drag.fixed_decimals(1).suffix(" dB"),
        "Hz" => drag.custom_formatter(|v, _| hertz(v)).custom_parser(parse_hertz),
        "ms" => drag.max_decimals(if x.abs() >= 10.0 { 0 } else { 1 }).suffix(" ms"),
        ":1" => drag.max_decimals(1).suffix(":1"),
        "" => drag.max_decimals(3),
        "beats" => drag.max_decimals(3).suffix(" beats"),
        other => drag.max_decimals(2).suffix(format!(" {other}")),
    }
}

/// a frequency as a musician says it: "440 Hz", "9.6 kHz"
fn hertz(v: f64) -> String {
    if v.abs() >= 1000.0 { format!("{:.1} kHz", v / 1000.0) } else { format!("{v:.0} Hz") }
}

/// a frequency typed: "9.6 kHz", "9.6k", "9600 Hz" or "9600"
fn parse_hertz(text: &str) -> Option<f64> {
    let t = text.trim().to_lowercase();
    match t.strip_suffix("khz").or_else(|| t.strip_suffix('k')) {
        Some(k) => k.trim().parse::<f64>().ok().map(|v| v * 1000.0),
        None => t.strip_suffix("hz").unwrap_or(&t).trim().parse().ok(),
    }
}

/// the settings an effect has, by kind: numbers to drag, switches, modes to choose; what else it has (bands, chains,
/// settings that move) as JSON, the way the song keeps it
pub(super) fn effect(ui: &mut Ui, cx: &mut Cx, song: &SongView, id: &str, c: &Chain, i: usize) {
    let fx = chain_of(song, c);
    let Some(mut e) = fx.get(i).cloned() else { return };
    // switched off, it keeps its settings as they were until it is switched on again (design 0025)
    if super::lanes::is_off(&e) {
        ui.label(small(
            "Switched off: it is not heard, and keeps its settings. Switch it on to hear it and change them.",
        ));
        if ui.button("Switch it on").clicked() {
            let mut all = fx.clone();
            all[i] = super::lanes::switched(&e);
            set_chain(cx, c, all);
        }
        return;
    }
    let name = e.get("fx").and_then(|f| f.as_str()).unwrap_or_default().to_string();
    let mut committed = false;
    let mut changed = false;
    if let Some(obj) = e.as_object_mut() {
        let keys: Vec<String> = obj.keys().filter(|k| *k != "fx").cloned().collect();
        egui::Grid::new(("graph-fx", id)).num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            for k in keys {
                let (setting, unit, about) = words::setting_in_words(&k);
                let tip = super::named(Some(about), &k);
                ui.label(small(setting)).on_hover_text(&tip);
                let v = obj.get_mut(&k).expect("a key of its own");
                match v {
                    Value::Number(n) => {
                        let mut x = n.as_f64().unwrap_or_default();
                        let speed = (x.abs() * 0.01).max(0.001);
                        let was = x;
                        let r =
                            ui.add(dragged(egui::DragValue::new(&mut x).speed(speed), unit, was)).on_hover_text(&tip);
                        if r.changed() {
                            *v = serde_json::json!(x);
                            changed = true;
                        }
                        committed |= commit(&r);
                    }
                    Value::Bool(b) => {
                        committed |= ui.checkbox(b, "").changed();
                    }
                    Value::String(s) => {
                        let options: &[&str] = match (name.as_str(), k.as_str()) {
                            ("filter", "mode") => &["lp", "hp", "bp", "notch", "ladder"],
                            ("saturate", "kind") => &["tanh", "tube", "tape", "hard", "fold"],
                            ("cab", "mic") => &["sm57", "c414", "ribbon"],
                            ("tune", "scale") => &["chords", "key", "chromatic"],
                            _ => &[],
                        };
                        let before = s.clone();
                        egui::ComboBox::from_id_salt(("graph-opt", id, &k))
                            .selected_text(words::option_in_words(s))
                            .show_ui(ui, |ui| {
                                for o in options {
                                    ui.selectable_value(s, o.to_string(), words::option_in_words(o))
                                        .on_hover_text(super::named(None, o));
                                }
                            });
                        committed |= *s != before;
                    }
                    other => {
                        let what = if other.get("sections").is_some() {
                            "by section: in the JSON below"
                        } else if other.is_array() && name != "eq" && name != "gate" && name != "parallel" {
                            "moving: in the JSON below"
                        } else {
                            "in the JSON below"
                        };
                        ui.label(small(what).color(TEXT_FAINT));
                    }
                }
                ui.end_row();
            }
        });
    }
    if changed || committed {
        let mut f = fx.clone();
        f[i] = e.clone();
        if let Some(s) = cx.state.song.as_mut() {
            put_chain(s, c, f.clone());
        }
        if committed {
            cx.out.push(Command::SetFx { target: c.target(), fx: f });
        }
    }
    ui.add_space(8.0);
    egui::CollapsingHeader::new(small("as the song keeps it (JSON)")).id_salt(("graph-json", id)).show(ui, |ui| {
        let g = &mut cx.view.graph;
        if g.json.as_ref().is_none_or(|(at, _, _)| at != id) {
            g.json = Some((id.to_string(), serde_json::to_string_pretty(&e).unwrap_or_default(), None));
        }
        let mut apply = None;
        if let Some((_, text, why)) = g.json.as_mut() {
            ui.add(egui::TextEdit::multiline(text).code_editor().desired_rows(8).desired_width(f32::INFINITY));
            if ui.button("Apply").clicked() {
                match serde_json::from_str::<Value>(text) {
                    Ok(v) if v.get("fx").is_some_and(|f| f.is_string()) => {
                        *why = None;
                        apply = Some(v);
                    }
                    Ok(_) => *why = Some("an effect is a map with its name in \"fx\"".into()),
                    Err(err) => *why = Some(err.to_string()),
                }
            }
            if let Some(why) = why {
                ui.label(small(why.clone()).color(theme::BAD));
            }
        }
        if let Some(v) = apply {
            let mut f = fx.clone();
            f[i] = v;
            set_chain(cx, c, f);
            cx.view.graph.json = None;
        }
    });
    if !matches!(c, Chain::Send(_)) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let mut f = fx.clone();
            let mut moved = None;
            if ui.add_enabled(i > 0, egui::Button::new("Move earlier")).clicked() {
                f.swap(i, i - 1);
                moved = Some(i - 1);
            }
            if ui.add_enabled(i + 1 < fx.len(), egui::Button::new("Move later")).clicked() {
                f.swap(i, i + 1);
                moved = Some(i + 1);
            }
            if ui.button("Take it out").clicked() {
                f.remove(i);
                cx.view.graph.selected = None;
                set_chain(cx, c, f);
            } else if let Some(to) = moved {
                cx.view.graph.selected = Some(format!("{}#{to}", c.target()));
                set_chain(cx, c, f);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_chain_changed_on_the_graph_is_the_songs_at_once() {
        let mut song = SongView {
            tracks: vec![ludwie_api::TrackView { name: "lead".into(), bus: "music".into(), ..Default::default() }],
            ..Default::default()
        };
        let reverb = json!({"fx": "reverb", "decay": 3});
        put_chain(&mut song, &Chain::Track("lead".into()), vec![reverb.clone()]);
        put_chain(&mut song, &Chain::Bus("glue".into()), vec![json!({"fx": "gain", "db": -2})]);
        put_chain(&mut song, &Chain::Send("delay".into()), vec![json!({"fx": "delay", "beats": 1.5})]);
        assert_eq!(chain_of(&song, &Chain::Track("lead".into())), vec![reverb]);
        assert_eq!(chain_of(&song, &Chain::Bus("glue".into())).len(), 1);
        assert_eq!(song.mix.delay["beats"], 1.5);
        assert!(EFFECT_TEMPLATES.iter().all(|(n, t)| serde_json::from_str::<Value>(t).unwrap()["fx"] == *n));
    }

    /// A frequency reads as a musician says it, and what is typed in either way reads back.
    #[test]
    fn a_frequency_reads_in_hertz_or_kilohertz() {
        assert_eq!(hertz(440.0), "440 Hz");
        assert_eq!(hertz(9599.6), "9.6 kHz");
        assert_eq!(parse_hertz("9.6 kHz"), Some(9600.0));
        assert_eq!(parse_hertz("9.6k"), Some(9600.0));
        assert_eq!(parse_hertz("120 Hz"), Some(120.0));
        assert_eq!(parse_hertz(" 80 "), Some(80.0));
        assert_eq!(parse_hertz("loud"), None);
    }

    /// The lanes show both returns, and a click opens a return in the inspector even when no track sends to it, so
    /// the graph leaves it out: its effect is set there all the same.
    #[test]
    fn a_return_no_track_sends_to_opens_in_the_inspector() {
        let song = SongView {
            tracks: vec![ludwie_api::TrackView { name: "lead".into(), bus: "music".into(), ..Default::default() }],
            ..Default::default()
        };
        let graph = song.graph();
        assert!(!graph.nodes.iter().any(|n| matches!(n.kind, NodeKind::Return(_))), "no track sends to a return");
        let reverb = chosen_node(&graph, Some("return:reverb")).expect("the reverb return");
        assert_eq!((reverb.kind, reverb.title.as_str()), (NodeKind::Return("reverb".into()), "reverb return"));
        assert!(chosen_node(&graph, Some("return:delay")).is_some());
        assert!(chosen_node(&graph, Some("return:chorus")).is_none(), "no such return");
        assert!(chosen_node(&graph, None).is_none());
        let first = &graph.nodes[0];
        assert_eq!(chosen_node(&graph, Some(&first.id)).map(|n| n.id), Some(first.id.clone()), "a node the graph has");
    }
}
