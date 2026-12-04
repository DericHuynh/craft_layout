//! A design editor, after Figma: shapes on a canvas, frames that hold
//! shapes, a layers tree and an inspector. Each shape is an entry of one
//! keyed collection whose fields are handles of their own
//! (`cx.entry(shapes, id)`), and every piece of the editor that shows a
//! shape is a child scope: a shape on the canvas, its row in the layers
//! tree, the inspector for the selection. A frame's children are scopes
//! inside its scope, so deleting a frame drops all of theirs; the
//! inspector's scope owns its draft numbers and the effects that keep
//! them in step with the shape, and goes when the selection moves.
//!
//! Beside it the page counts rule runs per panel and the scopes alive.
//! Dragging a shape runs its own canvas rule and the inspector's X and Y,
//! nothing in the layers tree; selecting restyles two shapes, not all.
//! Switched to whole-entry reads, every rule on a shape runs for every
//! write to it.

use crate::ui::t;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use craft_ui::components::{IconName, Size};
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::model;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
pub enum Ds {
    Canvas,
    Shape(usize),
    Handle(usize),
    Layer(usize),
    Eye(usize),
    Add(usize),
    Undo,
    Redo,
    Duplicate,
    Delete,
    Snap,
    Outlines,
    Name,
    Text,
    X,
    Y,
    W,
    H,
    Radius,
    Opacity,
    Fill(usize),
    Whole,
    Runs(usize),
    Live(usize),
}

impl craft_ui::name::IdKey for Ds {}

craft_ui::messages! {
/// What the Design page says.
pub enum DesignMsg in design_msg_views {
    Title => "Design",
    Subtitle => "A canvas editor: shapes as entries with fields of their own, and every view of a shape a child scope that goes with it.",
    AppTitle => "Untitled design",
    Rectangle => "Rectangle",
    Ellipse => "Ellipse",
    TextShape => "Text",
    Frame => "Frame",
    Undo => "Undo",
    Redo => "Redo",
    Duplicate => "Duplicate",
    Delete => "Delete",
    Snap => "Snap to 8",
    Outlines => "Outlines",
    Layers => "Layers",
    Inspector => "Inspector",
    NothingSelected => "Select a shape on the canvas or in the layers.",
    Name => "Name",
    Content => "Text",
    X => "X",
    Y => "Y",
    W => "W",
    H => "H",
    Radius => "Corner radius",
    Opacity => "Opacity",
    Fill => "Fill",
    Visible => "Visible",
    Named(DesignShape, u32) => "{0} {1}",
    Hint => "Drag to move, the corner to resize. Arrows nudge (Shift ×10), Delete removes, Escape deselects.",
    Runs => "Rule runs",
    RunsNote => "How often each panel's rules have run. Read by field, a drag runs the dragged shape and the inspector's X and Y; the layers stay put. Read whole, every rule on a shape runs for every write to it.",
    ReadWhole => "Read whole shapes",
    CanvasPanel => "Canvas",
    LayersPanel => "Layers",
    InspectorPanel => "Inspector",
    Scopes => "Scopes alive",
    ScopesNote => "Each shape, layer row and inspector is a child scope: its cells, rules and cleanups go with it. Delete a frame and its children's scopes go too.",
    ShapeScopes => "Shapes",
    RowScopes => "Layer rows",
    InspectorScopes => "Inspectors",
    Count(u32) => "{0}",
    Reset => "Reset counts",
    // Starter content.
    Hero => "Hero",
    Headline => "Ship it on Friday",
    Button => "Button",
    Badge => "Badge",
    Card => "Card",
    Avatar => "Avatar",
}
}

craft_ui::messages! {
/// A shape's kind, as its default name says it.
pub enum DesignShape in design_shape_views {
    Rectangle => "Rectangle",
    Ellipse => "Ellipse",
    Text => "Text",
    Frame => "Frame",
}
}

use DesignMsg as M;

/// What a shape is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Rectangle,
    Ellipse,
    Text,
    Frame,
}

impl Kind {
    const ALL: [Kind; 4] = [Kind::Rectangle, Kind::Ellipse, Kind::Text, Kind::Frame];
    fn word(self) -> DesignShape {
        match self { Kind::Rectangle => DesignShape::Rectangle, Kind::Ellipse => DesignShape::Ellipse, Kind::Text => DesignShape::Text, Kind::Frame => DesignShape::Frame }
    }
    fn icon(self) -> IconName {
        match self { Kind::Rectangle => IconName::Square, Kind::Ellipse => IconName::Circle, Kind::Text => IconName::Pencil, Kind::Frame => IconName::Maximize }
    }
}

model! {
    /// A shape: an entry of the shapes collection. Its place is relative to
    /// its parent frame (0: the canvas); a frame lists its children.
    #[derive(Clone, PartialEq, Debug)]
    pub struct Shape: ShapeCells {
        pub name: String,
        pub kind: Kind,
        pub text: String,
        pub x: f32,
        pub y: f32,
        pub w: f32,
        pub h: f32,
        pub radius: f32,
        pub fill: u32,
        pub opacity: f32,
        pub visible: bool,
        pub parent: u32,
        pub children: Vec<u32>,
    }
}

model! {
    /// How the canvas behaves and shows.
    #[derive(Clone, PartialEq)]
    pub struct Prefs: PrefsCells { pub snap: bool, pub outlines: bool }
}

model! {
    /// The document beside its shapes: the shapes on the canvas itself,
    /// the selection, the shape the layers point at, and the canvas's
    /// preferences.
    #[derive(Clone, PartialEq)]
    pub struct Doc: DocCells {
        pub roots: Vec<u32>,
        pub selected: u32,
        pub hovered: u32,
        pub next: u32,
        #[model] pub prefs: Prefs,
    }
}

/// The shapes, by id (ids from 1; 0 is "none" and "the canvas").
type Shapes = rx::Keyed<'static, u32, Shape>;

/// The fills a shape may take.
/// The last is ink, which text takes.
const FILLS: [u32; 7] = [0x6366f1, 0xf43f5e, 0x10b981, 0xf59e0b, 0x0ea5e9, 0xe2e8f0, 0x0f172a];
const INK: u32 = 6;

/// A drag in progress: which shape, moving or resizing, where the pointer
/// went down, and the shape's place and size then.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Drag { id: u32, resize: bool, from: (f32, f32), at: [f32; 4], moved: bool }

/// The document as an undo step keeps it.
#[derive(Clone)]
struct Snapshot { roots: Vec<u32>, next: u32, shapes: Vec<(u32, Shape)> }

/// The panels the page counts, and the kinds of scope it counts.
const PANELS: [M; 3] = [M::CanvasPanel, M::LayersPanel, M::InspectorPanel];
const SCOPES: [M; 3] = [M::ShapeScopes, M::RowScopes, M::InspectorScopes];

/// What every part of the editor shares.
struct Env<'b> {
    doc: &'b DocCells<'b, rx::Input<'static, Doc>>,
    shapes: &'b Shapes,
    /// Read whole entries instead of fields: the counter's switch.
    whole: &'b rx::Input<'static, bool>,
    drag: &'b rx::Input<'static, Option<Drag>>,
    undo: RefCell<Vec<Snapshot>>,
    redo: RefCell<Vec<Snapshot>>,
    /// Rule runs per panel, and scopes alive per kind (plain counters:
    /// counting must not itself be a change the rules hear).
    runs: [Cell<u32>; 3],
    live: [Cell<u32>; 3],
}

impl Env<'_> {
    fn bump(&self, panel: usize) { self.runs[panel].set(self.runs[panel].get() + 1); }
}

/// Reads field `f` of entry `s`: through its own handle, or (`whole`)
/// through the whole entry.
macro_rules! read {
    ($cx:ident, $env:ident, $s:ident . $f:ident) => {
        if $cx[$env.whole] { $cx[$s].$f.clone() } else { $cx[$s.$f].clone() }
    };
}

fn shape(kind: Kind, name: M, x: f32, y: f32, w: f32, h: f32, fill: u32, parent: u32) -> Shape {
    Shape { name: t(name), kind, text: String::new(), x, y, w, h, radius: if kind == Kind::Frame { 12.0 } else { 6.0 }, fill, opacity: 1.0, visible: true, parent, children: Vec::new() }
}

fn starter(cx: &mut rx::Ctx, shapes: &Shapes) -> Doc {
    let mut hero = shape(Kind::Frame, M::Hero, 24.0, 24.0, 320.0, 200.0, 5, 0);
    hero.children = alloc::vec![2, 3, 4];
    let mut headline = shape(Kind::Text, M::Headline, 20.0, 20.0, 240.0, 40.0, INK, 1);
    headline.text = t(M::Headline);
    cx.insert(shapes, 1, hero);
    cx.insert(shapes, 2, headline);
    cx.insert(shapes, 3, shape(Kind::Rectangle, M::Button, 20.0, 130.0, 112.0, 40.0, 0, 1));
    cx.insert(shapes, 4, shape(Kind::Ellipse, M::Badge, 256.0, 16.0, 48.0, 48.0, 3, 1));
    cx.insert(shapes, 5, shape(Kind::Rectangle, M::Card, 380.0, 60.0, 180.0, 220.0, 4, 0));
    cx.insert(shapes, 6, shape(Kind::Ellipse, M::Avatar, 400.0, 300.0, 72.0, 72.0, 1, 0));
    Doc { roots: alloc::vec![1, 5, 6], selected: 0, hovered: 0, next: 7, prefs: Prefs { snap: true, outlines: false } }
}

pub fn page<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    use crate::ui::rx::{caption, card, card_title, heading};
    let shapes: &'b Shapes = cx.keyed();
    let doc = starter(cx.ctx(), shapes);
    let env: &'b Env<'b> = {
        let doc = cx.model(doc);
        let whole = cx.input(false);
        let drag = cx.input(None);
        cx.alloc(Env { doc, shapes, whole, drag, undo: RefCell::new(Vec::new()), redo: RefCell::new(Vec::new()), runs: Default::default(), live: Default::default() })
    };
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Subtitle))
        .child(card()
            .child(card_title(M::AppTitle, rx::div()))
            .child(rx::div().rounded_md().border_1().border_color(colors().border).overflow_hidden()
                .child(rx::div().p_1().border_b_1().border_color(colors().border).child(toolbar(env)))
                .child(rx::row().flex_wrap().items_stretch()
                    .item(layers(env), |it| it.flex_basis(px(180.0)).grow(1.0))
                    .item(canvas(env), |it| it.flex_basis(px(440.0)).grow(4.0))
                    .item(inspector(env), |it| it.flex_basis(px(220.0)).grow(1.0))))
            .child(caption(rx::msg(M::Hint))))
        .child(card()
            .child(card_title(M::Runs, rx::components::Switch::new(env.whole).message(M::ReadWhole).id(Ds::Whole)))
            .child(counters(cx, env))
            .child(caption(rx::msg(M::RunsNote)))
            .child(caption(rx::msg(M::ScopesNote))))
        .into()
}

// ---------------------------------------------------------------- edits

fn snapshot(cx: &rx::Ctx, env: &Env) -> Snapshot {
    Snapshot { roots: cx[env.doc.roots].clone(), next: cx[env.doc.next], shapes: cx.iter(env.shapes).map(|(k, v)| (*k, v.clone())).collect() }
}

/// Keeps the document as it is now as an undo step (before an edit).
fn checkpoint(cx: &rx::Ctx, env: &Env) {
    env.undo.borrow_mut().push(snapshot(cx, env));
    env.redo.borrow_mut().clear();
}

/// Puts the document back to `snap`: only entries that differ are written,
/// so only their scopes hear it.
fn restore(cx: &mut rx::Ctx, env: &Env, snap: Snapshot) {
    let gone: Vec<u32> = cx.keys(env.shapes).copied().filter(|k| !snap.shapes.iter().any(|(id, _)| id == k)).collect();
    if cx[env.doc.roots] != snap.roots { cx[env.doc.roots] = snap.roots; }
    cx[env.doc.next] = snap.next;
    for k in gone { cx.remove(env.shapes, &k); }
    for (k, v) in snap.shapes {
        if cx.get(env.shapes, &k) != Some(&v) { cx.insert(env.shapes, k, v); }
    }
    let selected = cx[env.doc.selected];
    if selected != 0 && cx.get(env.shapes, &selected).is_none() { cx[env.doc.selected] = 0; }
}

fn undo(cx: &mut rx::Ctx, env: &Env) {
    let Some(snap) = env.undo.borrow_mut().pop() else { return };
    env.redo.borrow_mut().push(snapshot(cx, env));
    restore(cx, env, snap);
}

fn redo(cx: &mut rx::Ctx, env: &Env) {
    let Some(snap) = env.redo.borrow_mut().pop() else { return };
    env.undo.borrow_mut().push(snapshot(cx, env));
    restore(cx, env, snap);
}

/// Writes `parent`'s list of children (the canvas's for 0).
fn set_children(cx: &mut rx::Ctx, env: &Env, parent: u32, f: impl FnOnce(&mut Vec<u32>)) {
    if parent == 0 {
        f(&mut cx[env.doc.roots]);
    } else if let Some(mut p) = cx.get(env.shapes, &parent).cloned() {
        // No handle to the parent's cells here: the whole entry is written.
        f(&mut p.children);
        cx.insert(env.shapes, parent, p);
    }
}

/// Adds a shape of `kind`: into the selected frame (or the selection's
/// frame), else onto the canvas.
fn add(cx: &mut rx::Ctx, env: &Env, kind: Kind) {
    checkpoint(cx, env);
    let selected = cx[env.doc.selected];
    let parent = match cx.get(env.shapes, &selected) {
        Some(s) if s.kind == Kind::Frame => selected,
        Some(s) => s.parent,
        None => 0,
    };
    let id = cx[env.doc.next];
    cx[env.doc.next] += 1;
    let siblings = if parent == 0 { cx[env.doc.roots].len() } else { cx.get(env.shapes, &parent).map_or(0, |p| p.children.len()) };
    let offset = 16.0 + 16.0 * (siblings % 6) as f32;
    let (w, h) = match kind { Kind::Text => (160.0, 32.0), Kind::Frame => (200.0, 140.0), _ => (96.0, 72.0) };
    let fill = if kind == Kind::Text { INK } else { id % INK };
    let mut s = shape(kind, M::Rectangle, offset, offset, w, h, fill, parent);
    s.name = t(M::Named(kind.word(), id));
    if kind == Kind::Text { s.text = t(M::Headline); }
    cx.insert(env.shapes, id, s);
    set_children(cx, env, parent, |c| c.push(id));
    cx[env.doc.selected] = id;
}

/// Removes `id` and everything inside it.
fn delete(cx: &mut rx::Ctx, env: &Env, id: u32) {
    let Some(s) = cx.get(env.shapes, &id).cloned() else { return };
    checkpoint(cx, env);
    set_children(cx, env, s.parent, |c| c.retain(|&k| k != id));
    let mut stack = alloc::vec![id];
    while let Some(k) = stack.pop() {
        if let Some(gone) = cx.remove(env.shapes, &k) { stack.extend(gone.children); }
    }
    cx[env.doc.selected] = 0;
}

/// Copies `id` (and what is inside it) beside it.
fn duplicate(cx: &mut rx::Ctx, env: &Env, id: u32) {
    let Some(s) = cx.get(env.shapes, &id).cloned() else { return };
    checkpoint(cx, env);
    fn copy(cx: &mut rx::Ctx, env: &Env, id: u32, parent: u32, shift: f32) -> u32 {
        let mut s = cx.get(env.shapes, &id).cloned().unwrap();
        let new = cx[env.doc.next];
        cx[env.doc.next] += 1;
        s.parent = parent;
        s.x += shift;
        s.y += shift;
        s.children = s.children.iter().map(|&c| copy(cx, env, c, new, 0.0)).collect();
        cx.insert(env.shapes, new, s);
        new
    }
    let new = copy(cx, env, id, s.parent, 16.0);
    set_children(cx, env, s.parent, |c| c.push(new));
    cx[env.doc.selected] = new;
}

// ---------------------------------------------------------------- toolbar

fn toolbar<'b>(env: &'b Env<'b>) -> rx::View<'b> {
    use rx::components::{Button, Separator, Toggle, Toolbar};
    let mut bar = Toolbar::new().label(&t(M::AppTitle));
    for (i, kind) in Kind::ALL.into_iter().enumerate() {
        bar = bar.child(Button::message(kind.word()).icon(kind.icon()).ghost().with_size(Size::Small).id(Ds::Add(i)).on_click(move |cx| add(cx.ctx(), env, kind)));
    }
    let selected = move |cx: &rx::Ctx| cx[env.doc.selected] == 0;
    bar.child(Separator::vertical())
        .child(Button::new("").icon(IconName::Undo).ghost().with_size(Size::Small).tooltip(&t(M::Undo)).id(Ds::Undo).on_click(move |cx| undo(cx.ctx(), env)))
        .child(Button::new("").icon(IconName::Redo).ghost().with_size(Size::Small).tooltip(&t(M::Redo)).id(Ds::Redo).on_click(move |cx| redo(cx.ctx(), env)))
        .child(Separator::vertical())
        .child(Button::message(M::Duplicate).icon(IconName::Copy).ghost().with_size(Size::Small).id(Ds::Duplicate).disabled(selected)
            .on_click(move |cx| { let id = cx[env.doc.selected]; duplicate(cx.ctx(), env, id) }))
        .child(Button::message(M::Delete).icon(IconName::Trash).ghost().with_size(Size::Small).id(Ds::Delete).disabled(selected)
            .on_click(move |cx| { let id = cx[env.doc.selected]; delete(cx.ctx(), env, id) }))
        .child(Separator::vertical())
        .child(Toggle::new(env.doc.prefs.snap).message(M::Snap).id(Ds::Snap))
        .child(Toggle::new(env.doc.prefs.outlines).message(M::Outlines).id(Ds::Outlines))
        .into()
}

// ---------------------------------------------------------------- canvas

fn canvas<'b>(env: &'b Env<'b>) -> rx::Element<'b> {
    rx::div().id(Ds::Canvas).h(px(420.0)).min_w_0().overflow_scroll().bg(colors().muted)
        // A press on the canvas itself (not on a shape) clears the selection.
        .on_mouse_down(craft_ui::events::MouseButton::Left, move |cx, _| cx[env.doc.selected] = 0)
        .child(shapes(env, move |cx| cx[env.doc.roots].clone()))
}

/// The shapes `list` names, each in a scope of its own.
fn shapes<'c, 'b: 'c>(env: &'b Env<'b>, list: impl Fn(&rx::Ctx) -> Vec<u32> + 'c) -> rx::View<'c> {
    rx::keyed(move |cx| list(cx).into_iter().map(|id| (id, id)), move |row| {
        let id = row.cx.ctx()[row.item];
        shape_view(row.cx, env, id)
    })
}

/// A shape on the canvas, placed in its parent: its scope holds its
/// entry's cells, its selection test, and (for a frame) its children's
/// scopes.
fn shape_view<'c, 'b: 'c>(cx: &mut rx::Ui<'c>, env: &'b Env<'b>, id: u32) -> rx::View<'c> {
    use craft_ui::events::MouseButton;
    let s = cx.entry(env.shapes, id);
    let kind = cx.ctx().get(env.shapes, &id).map_or(Kind::Rectangle, |s| s.kind);
    // Its own selection test: when the selection moves, these all compute,
    // and the styles of the two shapes whose answer changed run.
    let selected = cx.derive(move |cx| if cx[env.whole] { cx[env.doc].selected == id } else { cx[env.doc.selected] == id });
    let pointed = cx.derive(move |cx| cx[env.doc.hovered] == id);
    env.live[0].set(env.live[0].get() + 1);
    cx.on_cleanup(move |_| env.live[0].set(env.live[0].get() - 1));
    let mut el = rx::div().id(Ds::Shape(id as usize)).cursor_pointer().focusable()
        .placed_with(move |cx, at| { use craft_ui::style::Insets; at.left(px(read!(cx, env, s.x))).top(px(read!(cx, env, s.y))) })
        .style_with(move |cx, st| {
            env.bump(0);
            let (w, h) = (read!(cx, env, s.w), read!(cx, env, s.h));
            let (fill, radius, opacity, visible) = (read!(cx, env, s.fill), read!(cx, env, s.radius), read!(cx, env, s.opacity), read!(cx, env, s.visible));
            let mut st = st.w(px(w)).h(px(h)).opacity(opacity);
            st = match kind { Kind::Ellipse => st.rounded_full(), Kind::Text => st, _ => st.rounded(px(radius)) };
            st = if cx[env.doc.prefs.outlines] { st.border_1().border_color(colors().foreground) }
                else if kind == Kind::Text { st.text_color(rgb(FILLS[fill as usize])) }
                else { st.bg(rgb(FILLS[fill as usize])) };
            if kind == Kind::Frame { st = st.overflow_hidden().shadow_sm(); }
            st = if cx[selected] { st.outline(2.0, rgb(0x2563eb)) } else if cx[pointed] { st.outline(1.0, rgb(0x2563eb)) } else { st };
            if visible { st } else { st.hidden() }
        })
        .on_mouse_down(MouseButton::Left, move |cx, e| {
            let at = [cx[s.x], cx[s.y], cx[s.w], cx[s.h]];
            cx[env.drag] = Some(Drag { id, resize: false, from: e.position, at, moved: false });
            if cx[env.doc.selected] != id { cx[env.doc.selected] = id; }
            e.stop_propagation();
        })
        // Moves while pressed come here (and to the frames around it): the
        // shape the drag is of follows the pointer.
        .on_mouse_move(move |cx, e| {
            let Some(mut d) = cx[env.drag] else { return };
            if d.id != id || !e.pressed { return; }
            if !d.moved { checkpoint(cx.cx(), env); d.moved = true; cx[env.drag] = Some(d); }
            let snap = |v: f32| if cx[env.doc.prefs.snap] { (v / 8.0).round() * 8.0 } else { v.round() };
            let (dx, dy) = (e.position.0 - d.from.0, e.position.1 - d.from.1);
            if d.resize {
                let (w, h) = (snap(d.at[2] + dx).max(8.0), snap(d.at[3] + dy).max(8.0));
                if cx[s.w] != w { cx[s.w] = w; }
                if cx[s.h] != h { cx[s.h] = h; }
            } else {
                let (x, y) = (snap(d.at[0] + dx), snap(d.at[1] + dy));
                if cx[s.x] != x { cx[s.x] = x; }
                if cx[s.y] != y { cx[s.y] = y; }
            }
        })
        .on_mouse_up(MouseButton::Left, move |cx, _| if cx[env.drag].is_some_and(|d| d.id == id) { cx[env.drag] = None })
        .on_key_down(move |cx, e| {
            use craft_ui::events::Key;
            let by = if e.modifiers.shift { 10.0 } else { 1.0 };
            let (dx, dy) = match e.key {
                Key::Left => (-by, 0.0),
                Key::Right => (by, 0.0),
                Key::Up => (0.0, -by),
                Key::Down => (0.0, by),
                Key::Delete | Key::Backspace => { delete(cx.ctx(), env, id); e.stop_propagation(); return; }
                Key::Escape => { cx[env.doc.selected] = 0; e.stop_propagation(); return; }
                _ => return,
            };
            checkpoint(cx.cx(), env);
            cx[s.x] += dx;
            cx[s.y] += dy;
            e.stop_propagation();
        });
    if kind == Kind::Text {
        el = el.child(rx::div().text_lg().font_semibold().child(rx::text(move |cx| read!(cx, env, s.text))));
    }
    if kind == Kind::Frame {
        el = el.child(shapes(env, move |cx| read!(cx, env, s.children)));
    }
    // The resize handle, on the selection's corner.
    let handle = rx::div().id(Ds::Handle(id as usize)).w(px(10.0)).h(px(10.0)).bg(rgb(0xffffff)).border_1().border_color(rgb(0x2563eb))
        .style_with(move |cx, st| if cx[selected] { st } else { st.hidden() })
        .on_mouse_down(MouseButton::Left, move |cx, e| {
            let at = [cx[s.x], cx[s.y], cx[s.w], cx[s.h]];
            cx[env.drag] = Some(Drag { id, resize: true, from: e.position, at, moved: false });
            e.stop_propagation();
        });
    el.overlay(handle, |at| at.right(px(0.0)).bottom(px(0.0))).into()
}

// ---------------------------------------------------------------- layers

fn layers<'b>(env: &'b Env<'b>) -> rx::Element<'b> {
    rx::div().p_2().gap_1().border_r_1().border_color(colors().border).min_w_0()
        .child(rx::div().px_2().py_1().text_xs().font_semibold().text_color(colors().muted_foreground).child(rx::msg(M::Layers)))
        .child(layer_rows(env, 0, move |cx| cx[env.doc.roots].clone()))
}

/// A row per shape `list` names, children indented under their frame,
/// each row a scope of its own.
fn layer_rows<'c, 'b: 'c>(env: &'b Env<'b>, depth: u32, list: impl Fn(&rx::Ctx) -> Vec<u32> + 'c) -> rx::View<'c> {
    rx::keyed(move |cx| list(cx).into_iter().rev().map(|id| (id, id)), move |row| {
        let id = row.cx.ctx()[row.item];
        layer_row(row.cx, env, depth, id)
    })
}

fn layer_row<'c, 'b: 'c>(cx: &mut rx::Ui<'c>, env: &'b Env<'b>, depth: u32, id: u32) -> rx::View<'c> {
    let s = cx.entry(env.shapes, id);
    let kind = cx.ctx().get(env.shapes, &id).map_or(Kind::Rectangle, |s| s.kind);
    let selected = cx.derive(move |cx| cx[env.doc.selected] == id);
    env.live[1].set(env.live[1].get() + 1);
    cx.on_cleanup(move |_| env.live[1].set(env.live[1].get() - 1));
    let line = rx::row().id(Ds::Layer(id as usize)).items_center().gap_2().pr_1().py_1().rounded_md().cursor_pointer().text_sm()
        .pl(px(8.0 + 14.0 * depth as f32))
        .hover(|st| st.bg(colors().accent))
        .style_with(move |cx, st| if cx[selected] { st.bg(colors().accent).font_medium() } else { st })
        .on_click(move |cx| cx[env.doc.selected] = id)
        .on_hover(move |cx, on| {
            if on { cx[env.doc.hovered] = id } else if cx[env.doc.hovered] == id { cx[env.doc.hovered] = 0 }
        })
        .child(rx::icon(kind.icon()).text_color(colors().muted_foreground))
        .item(rx::text(move |cx| { env.bump(1); read!(cx, env, s.name) }).text_ellipsis().min_w_0(), |it| it.flex_1())
        .child(rx::div().id(Ds::Eye(id as usize)).p_1().rounded_sm().hover(|st| st.bg(colors().muted))
            .on_click(move |cx| { checkpoint(cx.cx(), env); cx[s.visible] = !cx[s.visible]; })
            .child(rx::view(move |cx| {
                let visible = cx.derive(move |cx| { env.bump(1); read!(cx, env, s.visible) });
                rx::div()
                    .child(rx::show(move |cx| cx[visible], |_| rx::icon(IconName::Eye).into()))
                    .child(rx::show(move |cx| !cx[visible], |_| rx::icon(IconName::EyeOff).text_color(colors().muted_foreground).into()))
                    .into()
            })));
    let mut el = rx::div().child(line);
    if kind == Kind::Frame {
        el = el.child(layer_rows(env, depth + 1, move |cx| read!(cx, env, s.children)));
    }
    el.into()
}

// ---------------------------------------------------------------- inspector

fn inspector<'b>(env: &'b Env<'b>) -> rx::Element<'b> {
    // The selection's inspector, made again when the selection moves: a
    // scope that owns the selection's cells, its drafts and their effects.
    let panel = rx::keyed(move |cx| { let id = cx[env.doc.selected]; (id != 0).then_some((id, id)) }, move |row| {
        let id = row.cx.ctx()[row.item];
        panel(row.cx, env, id)
    });
    rx::div().p_3().gap_3().border_l_1().border_color(colors().border).min_w_0()
        .child(rx::div().text_xs().font_semibold().text_color(colors().muted_foreground).child(rx::msg(M::Inspector)))
        .child(rx::show(move |cx| cx[env.doc.selected] == 0, |_| rx::div().text_sm().text_color(colors().muted_foreground).child(rx::msg(M::NothingSelected)).into()))
        .child(panel)
}

fn panel<'c, 'b: 'c>(cx: &mut rx::Ui<'c>, env: &'b Env<'b>, id: u32) -> rx::View<'c> {
    use rx::components::{Slider, Switch};
    use rx::text_input::TextInput;
    let s = cx.entry(env.shapes, id);
    let kind = cx.ctx().get(env.shapes, &id).map_or(Kind::Rectangle, |s| s.kind);
    env.live[2].set(env.live[2].get() + 1);
    cx.on_cleanup(move |_| env.live[2].set(env.live[2].get() - 1));
    let x = number(cx, env, s.x, move |cx| read!(cx, env, s.x), M::X, Ds::X);
    let y = number(cx, env, s.y, move |cx| read!(cx, env, s.y), M::Y, Ds::Y);
    let w = number(cx, env, s.w, move |cx| read!(cx, env, s.w), M::W, Ds::W);
    let h = number(cx, env, s.h, move |cx| read!(cx, env, s.h), M::H, Ds::H);
    let label = |m: M| rx::div().text_xs().text_color(colors().muted_foreground).child(rx::msg(m));
    let mut fills = rx::row().gap_2().flex_wrap();
    for (i, fill) in FILLS.into_iter().enumerate() {
        fills = fills.child(rx::div().id(Ds::Fill(i)).w(px(22.0)).h(px(22.0)).rounded_full().bg(rgb(fill)).cursor_pointer().border_1().border_color(colors().border)
            .style_with(move |cx, st| { env.bump(2); if read!(cx, env, s.fill) == i as u32 { st.outline(2.0, colors().foreground) } else { st } })
            .on_click(move |cx| if cx[s.fill] != i as u32 { checkpoint(cx.cx(), env); cx[s.fill] = i as u32 }));
    }
    let mut out = rx::div().gap_3()
        .child(rx::div().gap_1().child(label(M::Name)).child(TextInput::new(s.name).label(&t(M::Name)).id(Ds::Name)));
    if kind == Kind::Text {
        out = out.child(rx::div().gap_1().child(label(M::Content)).child(TextInput::new(s.text).label(&t(M::Content)).id(Ds::Text)));
    }
    out.child(rx::row().gap_2().item(x.min_w_0(), |it| it.flex_1()).item(y.min_w_0(), |it| it.flex_1()))
        .child(rx::row().gap_2().item(w.min_w_0(), |it| it.flex_1()).item(h.min_w_0(), |it| it.flex_1()))
        .child(rx::div().gap_1().child(label(M::Radius)).child(Slider::new(s.radius).range(0.0, 48.0).step(1.0).id(Ds::Radius)))
        .child(rx::div().gap_1().child(label(M::Opacity)).child(Slider::new(s.opacity).range(0.0, 1.0).step(0.05).id(Ds::Opacity)))
        .child(rx::div().gap_1().child(label(M::Fill)).child(fills))
        .child(Switch::new(s.visible).message(M::Visible))
        .into()
}

/// A number field for an `f32` field of a shape. The field binds
/// `Option<f64>`, so the inspector's scope keeps a draft of its own and
/// two effects keep the two in step (each skips equal values, so neither
/// echoes the other).
fn number<'c, 'b: 'c, P: rx::PlaceMut<'static, Value = f32> + ?Sized>(cx: &mut rx::Ui<'c>, env: &'b Env<'b>, field: &'c P, read: impl Fn(&rx::Ctx) -> f32 + 'c, name: M, id: Ds) -> rx::Element<'c> {
    let draft = cx.input(None::<f64>);
    cx.effect(move |cx| { env.bump(2); read(cx) }, move |cx, v| if cx[draft] != Some(v as f64) { cx[draft] = Some(v as f64) });
    cx.effect(move |cx| cx[draft], move |cx, d| if let Some(d) = d { if cx[field] != d as f32 { cx[field] = d as f32 } });
    rx::row().items_center().gap_2()
        .child(rx::div().w(px(14.0)).text_xs().text_color(colors().muted_foreground).child(rx::msg(name.clone())))
        .item(rx::div().min_w_0().child(rx::components::NumberInput::new(draft).fraction_digits(0).label(&t(name)).id(id)), |it| it.flex_1())
}

// ---------------------------------------------------------------- counters

/// The run counts and live scopes, refreshed twice a second (reading
/// counters is not a change the rules hear).
fn counters<'b>(cx: &mut rx::Ui<'b>, env: &'b Env<'b>) -> rx::Element<'b> {
    use craft_ui::tasks::sleep;
    use rx::components::Button;
    let tick = cx.input(0u32);
    fn refresh<'b>(cx: &mut rx::Ui<'b>, tick: &'b rx::Input<'static, u32>) {
        cx.task(sleep(500.0), move |cx, ()| { cx[tick] += 1; refresh(cx, tick); });
    }
    refresh(cx, tick);
    let tile = move |name: M, id: Ds, cell: &'b Cell<u32>| rx::div().p_3().gap_1().rounded_md().border_1().border_color(colors().border).min_w(px(110.0))
        .child(rx::div().text_xs().text_color(colors().muted_foreground).child(rx::msg(name.clone())))
        .child(rx::div().text_lg().font_semibold().id(id).child(rx::text(move |cx| { let _ = cx[tick]; t(M::Count(cell.get())) })));
    let mut runs = rx::row().flex_wrap().gap_3();
    for (i, panel) in PANELS.into_iter().enumerate() {
        runs = runs.item(tile(panel, Ds::Runs(i), &env.runs[i]), |it| it.flex_1().flex_basis(px(110.0)));
    }
    let mut live = rx::row().flex_wrap().gap_3();
    for (i, kind) in SCOPES.into_iter().enumerate() {
        live = live.item(tile(kind, Ds::Live(i), &env.live[i]), |it| it.flex_1().flex_basis(px(110.0)));
    }
    rx::div().gap_3()
        .child(runs)
        .child(rx::div().text_xs().font_semibold().text_color(colors().muted_foreground).child(rx::msg(M::Scopes)))
        .child(live)
        .child(rx::row().child(Button::message(M::Reset).outline().with_size(Size::Small).on_click(move |cx| {
            for c in &env.runs { c.set(0); }
            cx[tick] += 1;
        })))
}
