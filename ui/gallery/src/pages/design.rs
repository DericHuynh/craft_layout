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

use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use craft_ui::components::{IconName, Size};
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::Model;
use crate::round;

/// The editor's commands, bound to keys in the keymap: the platform's
/// undo and redo (Ctrl+Z / Ctrl+Shift+Z or Ctrl+Y; Command on Apple).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum EditorAction {
    Undo,
    Redo,
}

impl craft_ui::keymap::Action for EditorAction {}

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

impl Names<kind::Id> for Ds {}

/// What the Design page says.
#[messages]
#[derive(Copy)]
pub enum DesignMsg {
    #[text("Design")] Title,
    #[text("A canvas editor: shapes as entries with fields of their own, and every view of a shape a child scope that goes with it.")] Subtitle,
    #[text("Untitled design")] AppTitle,
    #[text("Rectangle")] Rectangle,
    #[text("Ellipse")] Ellipse,
    #[text("Text")] TextShape,
    #[text("Frame")] Frame,
    #[text("Undo")] Undo,
    #[text("Redo")] Redo,
    #[text("Duplicate")] Duplicate,
    #[text("Delete")] Delete,
    #[text("Snap to 8")] Snap,
    #[text("Outlines")] Outlines,
    #[text("Layers")] Layers,
    #[text("Inspector")] Inspector,
    #[text("Select a shape on the canvas or in the layers.")] NothingSelected,
    #[text("Name")] Name,
    #[text("Text")] Content,
    #[text("X")] X,
    #[text("Y")] Y,
    #[text("W")] W,
    #[text("H")] H,
    #[text("Corner radius")] Radius,
    #[text("Opacity")] Opacity,
    #[text("Fill")] Fill,
    #[text("Visible")] Visible,
    #[text("Hide")] Hide,
    #[text("Show")] Show,
    #[text("{0} {1}")] Named(DesignShape, u32),
    #[text("Drag to move, the corner to resize. Arrows nudge (Shift ×10), Delete removes, Escape deselects.")] Hint,
    #[text("Rule runs")] Runs,
    #[text("How often each panel's rules have run. Read by field, a drag runs the dragged shape and the inspector's X and Y; the layers stay put. Read whole, every rule on a shape runs for every write to it.")] RunsNote,
    #[text("Read whole shapes")] ReadWhole,
    #[text("Canvas")] CanvasPanel,
    #[text("Layers")] LayersPanel,
    #[text("Inspector")] InspectorPanel,
    #[text("Scopes alive")] Scopes,
    #[text("Each shape, layer row and inspector is a child scope: its cells, rules and cleanups go with it. Delete a frame and its children's scopes go too.")] ScopesNote,
    #[text("Shapes")] ShapeScopes,
    #[text("Layer rows")] RowScopes,
    #[text("Inspectors")] InspectorScopes,
    #[text("{0}")] Count(u32),
    #[text("Reset counts")] Reset,
    // Starter content.
    #[text("Hero")] Hero,
    #[text("Ship it on Friday")] Headline,
    #[text("Button")] Button,
    #[text("Badge")] Badge,
    #[text("Card")] Card,
    #[text("Avatar")] Avatar,
}

/// A shape's kind, as its default name says it.
#[messages]
#[derive(Copy)]
pub enum DesignShape {
    #[text("Rectangle")] Rectangle,
    #[text("Ellipse")] Ellipse,
    #[text("Text")] Text,
    #[text("Frame")] Frame,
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

/// A shape: an entry of the shapes collection. Its place is relative to
/// its parent frame (0: the canvas); a frame lists its children.
#[derive(Clone, PartialEq, Debug, Model)]
pub struct Shape {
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

/// How the canvas behaves and shows.
#[derive(Clone, PartialEq, Model)]
pub struct Prefs { pub snap: bool, pub outlines: bool }

/// The document beside its shapes: the shapes on the canvas itself,
/// the selection, the shape the layers point at, and the canvas's
/// preferences.
#[derive(Clone, PartialEq, Model)]
pub struct Doc {
    pub roots: Vec<u32>,
    pub selected: u32,
    pub hovered: u32,
    pub next: u32,
    #[model] pub prefs: Prefs,
}

/// The shapes, by id (ids from 1; 0 is "none" and "the canvas").
type Shapes<'b> = rx::Keyed<'b, u32, Shape>;

/// Document swatches are independent of the editor theme. The last is
/// the ink for text on the starter frame.
const FILLS: [u32; 7] = [0x176d67, 0xe77d66, 0x66c5ad, 0xf4bf68, 0x8294ce, 0xe8eeec, 0x172c32];
const INK: u32 = 6;

/// A drag in progress: moving or resizing, the shape's place and size when
/// it started, and whether it has moved (its undo step is kept then).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Drag { resize: bool, at: [f32; 4], moved: bool }

/// The document as an undo step keeps it.
#[derive(Clone)]
struct Snapshot { roots: Vec<u32>, next: u32, shapes: Vec<(u32, Shape)> }

/// The panels the page counts, and the kinds of scope it counts.
const PANELS: [M; 3] = [M::CanvasPanel, M::LayersPanel, M::InspectorPanel];
const SCOPES: [M; 3] = [M::ShapeScopes, M::RowScopes, M::InspectorScopes];

/// What every part of the editor shares.
struct Env<'b> {
    doc: DocCells<Doc, rx::Brand<'b>>,
    shapes: Shapes<'b>,
    /// Read whole entries instead of fields: the counter's switch.
    whole: rx::Input<'b, bool>,
    /// The selection, read per shape: a new selection runs the old and
    /// the new shape's rules alone.
    selected: rx::Which<'b, u32>,
    undo: &'b RefCell<Vec<Snapshot>>,
    redo: &'b RefCell<Vec<Snapshot>>,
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
    Shape { name: craft_ui::strings::text(&name), kind, text: String::new(), x, y, w, h, radius: if kind == Kind::Frame { 12.0 } else { 6.0 }, fill, opacity: 1.0, visible: true, parent, children: Vec::new() }
}

fn starter<'b>(cx: &mut rx::Ctx<'b>, shapes: Shapes<'b>) -> Doc {
    let mut hero = shape(Kind::Frame, M::Hero, 24.0, 24.0, 320.0, 200.0, 5, 0);
    hero.children = alloc::vec![2, 3, 4];
    let mut headline = shape(Kind::Text, M::Headline, 20.0, 20.0, 240.0, 40.0, INK, 1);
    headline.text = craft_ui::strings::text(&M::Headline);
    cx.insert(shapes, 1, hero);
    cx.insert(shapes, 2, headline);
    cx.insert(shapes, 3, shape(Kind::Rectangle, M::Button, 20.0, 130.0, 112.0, 40.0, 0, 1));
    cx.insert(shapes, 4, shape(Kind::Ellipse, M::Badge, 256.0, 16.0, 48.0, 48.0, 3, 1));
    cx.insert(shapes, 5, shape(Kind::Rectangle, M::Card, 380.0, 60.0, 180.0, 220.0, 4, 0));
    cx.insert(shapes, 6, shape(Kind::Ellipse, M::Avatar, 400.0, 300.0, 72.0, 72.0, 1, 0));
    Doc { roots: alloc::vec![1, 5, 6], selected: 0, hovered: 0, next: 7, prefs: Prefs { snap: true, outlines: false } }
}

#[view]
pub fn page<'b>(cx: &mut rx::Ui<'b>) {
    use crate::ui::rx::{caption, card, card_title, heading};
    let shapes: Shapes<'b> = cx.keyed();
    let doc = starter(cx, shapes);
    let env: &'b Env<'b> = {
        let doc = cx.model(doc);
        let whole = cx.input(false);
        let selected = cx.which(move |cx| cx[doc.selected]);
        let (undo, redo) = (cx.alloc_owned(RefCell::default()), cx.alloc_owned(RefCell::default()));
        cx.alloc(Env { doc, shapes, whole, selected, undo, redo, runs: Default::default(), live: Default::default() })
    };
    craft_ui::keymap::rebind(EditorAction::Undo, [craft_ui::shortcut!("mod-z")]);
    craft_ui::keymap::rebind(EditorAction::Redo, [craft_ui::shortcut!("mod-shift-z"), craft_ui::shortcut!("mod-y")]);
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Subtitle))
        .child(card().p_0().gap_0()
            .child(rx::div().px_4().py_3().child(card_title(M::AppTitle, rx::div())))
            // Undo and redo while focus is in the editor (a text field
            // in it undoes its own text first).
            .child(rx::div().border_y_1().border_color(Sides::ALL, colors().border).overflow_hidden()
                .on(EditorAction::Undo, move |cx, _| undo(cx, env))
                .on(EditorAction::Redo, move |cx, _| redo(cx, env))
                .child(rx::div().px_3().py_2().border_b_1().border_color(Sides::ALL, colors().border).child(toolbar(env)))
                .child(rx::row().flex_wrap().items_stretch()
                    .child(layers(env).flex_basis(px(180.0)).grow(1.0))
                    .child(canvas(env).flex_basis(px(440.0)).grow(16.0))
                    .child(inspector(env).flex_basis(px(220.0)).grow(1.0))))
            .child(rx::row().items_center().gap_2().px_4().py_3()
                .child(rx::icon(IconName::Keyboard).size_4().flex_shrink_0().text_color(colors().muted_foreground))
                .child(caption(rx::label(M::Hint)).min_w_0().flex_1())))
        .child(card()
            .child(card_title(M::Runs, rx::components::Switch::new(env.whole).label(M::ReadWhole).id(Ds::Whole)))
            .child(counters(cx, env))
            .child(caption(rx::label(M::RunsNote)))
            .child(caption(rx::label(M::ScopesNote))))
}

// ---------------------------------------------------------------- edits

fn snapshot<'c, 'b: 'c>(cx: &rx::Ctx<'c>, env: &Env<'b>) -> Snapshot {
    Snapshot { roots: cx[env.doc.roots].clone(), next: cx[env.doc.next], shapes: cx.iter(env.shapes).map(|(k, v)| (*k, v.clone())).collect() }
}

/// Keeps the document as it is now as an undo step (before an edit).
fn checkpoint<'c, 'b: 'c>(cx: &rx::Ctx<'c>, env: &Env<'b>) {
    env.undo.borrow_mut().push(snapshot(cx, env));
    env.redo.borrow_mut().clear();
}

/// Puts the document back to `snap`: only entries that differ are written,
/// so only their scopes hear it.
fn restore<'c, 'b: 'c>(cx: &mut rx::Ctx<'c>, env: &Env<'b>, snap: Snapshot) {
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

fn undo<'c, 'b: 'c>(cx: &mut rx::Ctx<'c>, env: &Env<'b>) {
    let Some(snap) = env.undo.borrow_mut().pop() else { return };
    env.redo.borrow_mut().push(snapshot(cx, env));
    restore(cx, env, snap);
}

fn redo<'c, 'b: 'c>(cx: &mut rx::Ctx<'c>, env: &Env<'b>) {
    let Some(snap) = env.redo.borrow_mut().pop() else { return };
    env.undo.borrow_mut().push(snapshot(cx, env));
    restore(cx, env, snap);
}

/// Writes `parent`'s list of children (the canvas's for 0).
fn set_children<'c, 'b: 'c>(cx: &mut rx::Ctx<'c>, env: &Env<'b>, parent: u32, f: impl FnOnce(&mut Vec<u32>)) {
    if parent == 0 {
        f(&mut cx[env.doc.roots]);
    } else if cx.get(env.shapes, &parent).is_some() {
        // The parent's children alone: its other fields' rules do not run.
        let p = cx.cells_of(env.shapes, &parent);
        f(&mut cx[p.children]);
    }
}

/// Adds a shape of `kind`: into the selected frame (or the selection's
/// frame), else onto the canvas.
fn add<'c, 'b: 'c>(cx: &mut rx::Ctx<'c>, env: &Env<'b>, kind: Kind) {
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
    s.name = craft_ui::strings::text(&M::Named(kind.word(), id));
    if kind == Kind::Text { s.text = craft_ui::strings::text(&M::Headline); }
    cx.insert(env.shapes, id, s);
    set_children(cx, env, parent, |c| c.push(id));
    cx[env.doc.selected] = id;
}

/// Removes `id` and everything inside it.
fn delete<'c, 'b: 'c>(cx: &mut rx::Ctx<'c>, env: &Env<'b>, id: u32) {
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
fn duplicate<'c, 'b: 'c>(cx: &mut rx::Ctx<'c>, env: &Env<'b>, id: u32) {
    let Some(s) = cx.get(env.shapes, &id).cloned() else { return };
    checkpoint(cx, env);
    fn copy<'c, 'b: 'c>(cx: &mut rx::Ctx<'c>, env: &Env<'b>, id: u32, parent: u32, shift: f32) -> u32 {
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

#[view]
fn toolbar<'b>(env: &'b Env<'b>) {
    use rx::components::{Button, Separator, Toggle, Toolbar};
    let mut bar = Toolbar::new().label(M::AppTitle);
    for (i, kind) in Kind::ALL.into_iter().enumerate() {
        bar = bar.child(Button::new(kind.word()).icon(kind.icon()).ghost().with_size(Size::Small).id(Ds::Add(i)).on_click(move |cx| add(cx, env, kind)));
    }
    let selected = move |cx: &rx::Ctx<'b>| cx[env.doc.selected] == 0;
    bar.child(Separator::vertical())
        .child(Button::icon_only(IconName::Undo, M::Undo).ghost().with_size(Size::Small).id(Ds::Undo).on_click(move |cx| undo(cx, env)))
        .child(Button::icon_only(IconName::Redo, M::Redo).ghost().with_size(Size::Small).id(Ds::Redo).on_click(move |cx| redo(cx, env)))
        .child(Separator::vertical())
        .child(Button::new(M::Duplicate).icon(IconName::Copy).ghost().with_size(Size::Small).id(Ds::Duplicate).disabled(selected)
            .on_click(move |cx| { let id = cx[env.doc.selected]; duplicate(cx, env, id) }))
        .child(Button::new(M::Delete).icon(IconName::Trash).ghost().with_size(Size::Small).id(Ds::Delete).disabled(selected)
            .on_click(move |cx| { let id = cx[env.doc.selected]; delete(cx, env, id) }))
        .child(Separator::vertical())
        .child(Toggle::new(env.doc.prefs.snap).label(M::Snap).id(Ds::Snap))
        .child(Toggle::new(env.doc.prefs.outlines).label(M::Outlines).id(Ds::Outlines))
}

// ---------------------------------------------------------------- canvas

fn canvas<'b>(env: &'b Env<'b>) -> rx::Element<'b> {
    rx::div().id(Ds::Canvas).h(px(420.0)).min_w_0().overflow_scroll().bg(colors().muted)
        // A press on the canvas itself (not on a shape) clears the selection.
        .on(MouseDown(craft_ui::events::MouseButton::Left), move |cx, _| cx[env.doc.selected] = 0)
        .child(shapes(env, move |cx| cx[env.doc.roots].clone()))
}

/// The shapes `list` names, each in a scope of its own.
#[view('c)]
fn shapes<'c, 'b: 'c>(env: &'b Env<'b>, list: impl Fn(&rx::Ctx<'c>) -> Vec<u32> + 'c) {
    for_each(move |cx| list(cx).into_iter().map(|id| (id, id))).pairs().row(move |row| {
        let id = row.cx[row.item];
        shape_view(row.cx, env, id)
    })
}

/// Whether shape `id` is selected: through the which, which wakes the
/// old and the new selection alone, or (`whole`) through the whole
/// document, which wakes every shape.
fn is_selected<'c, 'b: 'c>(cx: &rx::Ctx<'c>, env: &Env<'b>, id: u32) -> bool {
    if cx[env.whole] { cx[env.doc].selected == id } else { env.selected.is(cx, &id) }
}

/// Follows a drag of shape `s`: moving it, or (`resize`) its size, by how
/// far the pointer has gone, snapped; an undo step on the first move.
fn dragged<'c, 'b: 'c>(
    cx: &mut rx::Ui<'c>, env: &'b Env<'b>, s: ShapeCells<Shape, rx::Brand<'c>>,
    drag: rx::Input<'c, Option<Drag>>, resize: bool, d: &craft_ui::events::DragEvent,
) {
    use craft_ui::events::DragPhase;
    match d.phase {
        DragPhase::Start => cx[drag] = Some(Drag { resize, at: [cx[s.x], cx[s.y], cx[s.w], cx[s.h]], moved: false }),
        DragPhase::End => cx[drag] = None,
        DragPhase::Move => {
            let Some(mut g) = cx[drag] else { return };
            if !g.moved {
                if d.delta == (0.0, 0.0) { return; }
                checkpoint(cx, env);
                g.moved = true;
                cx[drag] = Some(g);
            }
            let snap = |v: f32| if cx[env.doc.prefs.snap] { round(v / 8.0) * 8.0 } else { round(v) };
            let (dx, dy) = d.delta;
            if g.resize {
                let (w, h) = (snap(g.at[2] + dx).max(8.0), snap(g.at[3] + dy).max(8.0));
                if cx[s.w] != w { cx[s.w] = w; }
                if cx[s.h] != h { cx[s.h] = h; }
            } else {
                let (x, y) = (snap(g.at[0] + dx), snap(g.at[1] + dy));
                if cx[s.x] != x { cx[s.x] = x; }
                if cx[s.y] != y { cx[s.y] = y; }
            }
        }
    }
}

/// A shape on the canvas, placed in its parent: its scope holds its
/// entry's cells and (for a frame) its children's scopes. Each part of its
/// style is a rule of its own: a drag runs its place, a new fill its paint,
/// a new selection its ring.
#[view]
fn shape_view<'c, 'b: 'c>(cx: &mut rx::Ui<'c>, env: &'b Env<'b>, id: u32) {
    let s = cx.cells_of(env.shapes, &id);
    // Move and resize share this shape's capture. Its live, snapped bounds
    // are the preview, so the lift needs no second hit target or focus stop.
    let drag = cx.input(None::<Drag>);
    // Read once, outside any rule: a shape's kind never changes.
    let kind = cx[s.kind];
    env.live[0].set(env.live[0].get() + 1);
    cx.on_cleanup(move |_| env.live[0].set(env.live[0].get() - 1));
    // A shape is chosen as a button is pressed, and is called by its name
    // in the layers list.
    let mut el = rx::div().id(Ds::Shape(id as usize)).cursor_pointer().focusable()
        .role(craft_ui::a11y::Role::Button).aria_label_with(move |cx| rx::Text::data(cx[s.name].clone()))
        .place(At::overlay_with(move |cx, at| { env.bump(0); at.left(px(read!(cx, env, s.x))).top(px(read!(cx, env, s.y))) }))
        .style_with(move |cx, st| { env.bump(0); st.w(px(read!(cx, env, s.w))).h(px(read!(cx, env, s.h))) })
        .style_with(move |cx, st| {
            env.bump(0);
            let (fill, radius, opacity) = (read!(cx, env, s.fill), read!(cx, env, s.radius), read!(cx, env, s.opacity));
            let mut st = st.opacity(opacity);
            st = match kind { Kind::Ellipse => st.rounded_full(), Kind::Text => st, _ => st.rounded(px(radius)) };
            st = if cx[env.doc.prefs.outlines] { st.border_1().border_color(Sides::ALL, colors().foreground) }
                else if kind == Kind::Text { st.text_color(rgb(FILLS[fill as usize])) }
                else { st.bg(rgb(FILLS[fill as usize])) };
            if kind == Kind::Frame { st.overflow_hidden().shadow_sm() } else { st }
        })
        .style_with(move |cx, st| {
            env.bump(0);
            if is_selected(cx, env, id) { st.outline(2.0, colors().primary) } else if cx[env.doc.hovered] == id { st.outline(1.0, colors().ring) } else { st }
        })
        .style_with(move |cx, st| { env.bump(0); if read!(cx, env, s.visible) { st } else { st.hidden() } })
        .state(State::Dragging, move |cx| cx[drag].is_some_and(|g| g.moved))
        .when(State::Dragging, |st| st.shadow_lg().outline(2.0, colors().ring).outline_offset(2.0))
        .on(Drag, move |cx, d| {
            if d.phase == craft_ui::events::DragPhase::Start && cx[env.doc.selected] != id { cx[env.doc.selected] = id; }
            dragged(cx, env, s, drag, false, d);
        })
        .on(rx::DragCancel, move |cx, _| cx[drag] = None)
        .on(KeyDown, move |cx, e| {
            use craft_ui::events::Key;
            let by = if e.modifiers.shift { 10.0 } else { 1.0 };
            let (dx, dy) = match e.key {
                Key::Left => (-by, 0.0),
                Key::Right => (by, 0.0),
                Key::Up => (0.0, -by),
                Key::Down => (0.0, by),
                Key::Delete | Key::Backspace => { delete(cx, env, id); e.stop_propagation(); return; }
                Key::Escape => { cx[env.doc.selected] = 0; e.stop_propagation(); return; }
                _ => return,
            };
            checkpoint(cx, env);
            cx[s.x] += dx;
            cx[s.y] += dy;
            e.stop_propagation();
        });
    if kind == Kind::Text {
        el = el.child(rx::div().text_lg().font_semibold().child(rx::text(move |cx| Text::data(read!(cx, env, s.text)))));
    }
    if kind == Kind::Frame {
        el = el.child(shapes(env, move |cx| read!(cx, env, s.children)));
    }
    // The resize handle, on the selection's corner.
    let handle = rx::div().id(Ds::Handle(id as usize)).size_3p5().rounded_sm()
        .bg(colors().background).border_2().border_color(Sides::ALL, colors().primary)
        .style_with(move |cx, st| if is_selected(cx, env, id) { st } else { st.hidden() })
        .on(Drag, move |cx, d| dragged(cx, env, s, drag, true, d))
        .on(rx::DragCancel, move |cx, _| cx[drag] = None);
    el.child(handle.place(At::overlay(|at| at.right(px(0.0)).bottom(px(0.0)))))
}

// ---------------------------------------------------------------- layers

fn layers<'b>(env: &'b Env<'b>) -> rx::Element<'b> {
    rx::div().p_2().gap_1().border_r_1().border_color(Sides::ALL, colors().border).min_w_0()
        .max_h(px(420.0)).overflow_y_scroll()
        .child(rx::div().px_2().py_2().text_sm().font_semibold().child(rx::label(M::Layers)))
        .child(layer_rows(env, 0, move |cx| cx[env.doc.roots].clone()))
}

/// A row per shape `list` names, children indented under their frame,
/// each row a scope of its own.
#[view('c)]
fn layer_rows<'c, 'b: 'c>(env: &'b Env<'b>, depth: u32, list: impl Fn(&rx::Ctx<'c>) -> Vec<u32> + 'c) {
    for_each(move |cx| list(cx).into_iter().rev().map(|id| (id, id))).pairs().row(move |row| {
        let id = row.cx[row.item];
        layer_row(row.cx, env, depth, id)
    })
}

#[view]
fn layer_row<'c, 'b: 'c>(cx: &mut rx::Ui<'c>, env: &'b Env<'b>, depth: u32, id: u32) {
    use rx::components::Button;
    let s = cx.cells_of(env.shapes, &id);
    let kind = cx[s.kind];
    env.live[1].set(env.live[1].get() + 1);
    cx.on_cleanup(move |_| env.live[1].set(env.live[1].get() - 1));
    let visible = cx.derive(move |cx| { env.bump(1); read!(cx, env, s.visible) });
    // Its own click: it shows or hides the shape and leaves the
    // selection as it is (the row's click selects).
    // One id for the pair (the branch going and the one coming are both
    // live a moment as they swap).
    let eye = rx::view(move |_| rx::div().id(Ds::Eye(id as usize)).on(Click, |_, e| e.stop_propagation())
        .child(rx::show(move |cx| cx[visible]).then(move |_| Button::icon_only(IconName::Eye, M::Hide).ghost().with_size(Size::Small)
            .on_click(move |cx| { checkpoint(cx, env); cx[s.visible] = false; }).into()))
        .child(rx::show(move |cx| !cx[visible]).then(move |_| Button::icon_only(IconName::EyeOff, M::Show).ghost().with_size(Size::Small)
            .on_click(move |cx| { checkpoint(cx, env); cx[s.visible] = true; }).into()))
        );
    let line = rx::row().id(Ds::Layer(id as usize)).items_center().gap_2().h_9().pr_1().rounded_md().cursor_pointer().text_sm()
        .pl(px(8.0 + 14.0 * depth as f32))
        .when(State::Hover, |st| st.bg(colors().list_hover))
        .style_with(move |cx, st| {
            env.bump(1);
            if is_selected(cx, env, id) { st.bg(colors().list_active).font_semibold() }
            else if !cx[visible] { st.text_color(colors().muted_foreground) }
            else { st }
        })
        .on(Click, move |cx, _| cx[env.doc.selected] = id)
        .on(Hover, move |cx, &on| {
            if on { cx[env.doc.hovered] = id } else if cx[env.doc.hovered] == id { cx[env.doc.hovered] = 0 }
        })
        .child(rx::icon(kind.icon()).size_4().flex_shrink_0().style_with(move |cx, st| {
            st.text_color(if is_selected(cx, env, id) { colors().primary } else { colors().muted_foreground })
        }))
        .child(rx::text(move |cx| Text::data({ env.bump(1); read!(cx, env, s.name) })).text_ellipsis().min_w_0().flex_1())
        .child(eye);
    let mut el = rx::div().child(line);
    if kind == Kind::Frame {
        el = el.child(layer_rows(env, depth + 1, move |cx| read!(cx, env, s.children)));
    }
    el
}

// ---------------------------------------------------------------- inspector

fn inspector<'b>(env: &'b Env<'b>) -> rx::Element<'b> {
    // The selection's inspector, made again when the selection moves: a
    // scope that owns the selection's cells and its fields.
    let panel = dynamic(move |cx| cx[env.doc.selected], move |cx, id| match id {
        0 => rx::View::empty(),
        id => panel(cx, env, id),
    });
    // As tall as the canvas at most, scrolling past it: selecting a shape
    // does not resize the editor (and move the page under it).
    rx::div().p_3().gap_3().border_l_1().border_color(Sides::ALL, colors().border).min_w_0().max_h(px(420.0)).overflow_y_scroll()
        .child(rx::div().pt_1().text_sm().font_semibold().child(rx::label(M::Inspector)))
        .child(rx::show(move |cx| cx[env.doc.selected] == 0).then_element(|_|
            rx::div().gap_3().pt_5().px_2().text_center().text_sm().leading_relaxed().text_color(colors().muted_foreground)
                .child(rx::row().justify_center().child(rx::icon(IconName::Settings).size_5()))
                .child(rx::label(M::NothingSelected))))
        .child(panel)
}

#[view]
fn panel<'c, 'b: 'c>(cx: &mut rx::Ui<'c>, env: &'b Env<'b>, id: u32) {
    use rx::components::{Slider, Switch};
    use rx::components::TextInput;
    let s = cx.cells_of(env.shapes, &id);
    let kind = cx[s.kind];
    env.live[2].set(env.live[2].get() + 1);
    cx.on_cleanup(move |_| env.live[2].set(env.live[2].get() - 1));
    // A number field bound straight to an `f32` field of the shape.
    macro_rules! number { ($field:expr, $name:expr, $id:expr) => {{ let (field, name, id) = ($field, $name, $id); rx::row().items_center().gap_2()
        .child(rx::div().w(px(14.0)).text_xs().text_color(colors().muted_foreground).child(rx::label(name)))
        .child(rx::div().min_w_0().child(rx::components::NumberInput::new(field).fraction_digits(0).label(name).id(id)).flex_1()) }} }
    let label = |m: M| rx::div().text_xs().text_color(colors().muted_foreground).child(rx::label(m));
    let mut fills = rx::row().gap_1().flex_wrap();
    for (i, fill) in FILLS.into_iter().enumerate() {
        let swatch = rx::div().size_5().rounded_full().bg(rgb(fill)).border_1().border_color(Sides::ALL, colors().border);
        fills = fills.child(rx::components::Button::custom(Text::data(alloc::format!("#{fill:06X}")), swatch)
            .id(Ds::Fill(i)).ghost().size_6().p_0().rounded_full()
            .pressed(move |cx| { env.bump(2); read!(cx, env, s.fill) == i as u32 })
            .when(State::Checked, |st| st.outline(2.0, colors().foreground))
            .on_click(move |cx| if cx[s.fill] != i as u32 { checkpoint(cx, env); cx[s.fill] = i as u32 }));
    }
    // What the inspector shows of the place and size, counted: the fields
    // read them through their own rules.
    cx.effect(move |cx| { env.bump(2); (read!(cx, env, s.x), read!(cx, env, s.y), read!(cx, env, s.w), read!(cx, env, s.h)) }, |_, _| {});
    let mut out = rx::div().gap_3()
        .child(rx::div().gap_1().child(label(M::Name)).child(TextInput::new(s.name).label(M::Name).id(Ds::Name)));
    if kind == Kind::Text {
        out = out.child(rx::div().gap_1().child(label(M::Content)).child(TextInput::new(s.text).label(M::Content).id(Ds::Text)));
    }
    out.child(rx::row().gap_2().child(number!(s.x, M::X, Ds::X).min_w_0().flex_1()).child(number!(s.y, M::Y, Ds::Y).min_w_0().flex_1()))
        .child(rx::row().gap_2().child(number!(s.w, M::W, Ds::W).min_w_0().flex_1()).child(number!(s.h, M::H, Ds::H).min_w_0().flex_1()))
        .child(rx::div().gap_1().child(label(M::Radius)).child(Slider::new(s.radius).range(0.0, 48.0).step(1.0).id(Ds::Radius)))
        .child(rx::div().gap_1().child(label(M::Opacity)).child(Slider::new(s.opacity).range(0.0, 1.0).step(0.05).id(Ds::Opacity)))
        .child(rx::div().gap_1().child(label(M::Fill)).child(fills))
        .child(Switch::new(s.visible).label(M::Visible))
}

// ---------------------------------------------------------------- counters

/// The run counts and live scopes, refreshed twice a second (reading
/// counters is not a change the rules hear).
fn counters<'b>(cx: &mut rx::Ui<'b>, env: &'b Env<'b>) -> rx::Element<'b> {
    use craft_ui::tasks::sleep;
    use rx::components::Button;
    let tick = cx.input(0u32);
    fn refresh<'b>(cx: &mut rx::Ui<'b>, tick: rx::Input<'b, u32>) {
        cx.task(sleep(500.0), move |cx, ()| { cx[tick] += 1; refresh(cx, tick); });
    }
    refresh(cx, tick);
    let tile = move |name: M, id: Ds, cell: &'b Cell<u32>| {
        let value = rx::div().id(id).child(rx::text(move |cx| { let _ = cx[tick]; Text::from(M::Count(cell.get())) }));
        crate::ui::rx::metric(name, value).px_4().py_3().rounded_lg().bg(colors().muted).min_w_0()
    };
    let mut runs = rx::row().flex_wrap().gap_3();
    for (i, panel) in PANELS.into_iter().enumerate() {
        runs = runs.child(tile(panel, Ds::Runs(i), &env.runs[i]).flex_1().flex_basis(px(110.0)));
    }
    let mut live = rx::row().flex_wrap().gap_3();
    for (i, kind) in SCOPES.into_iter().enumerate() {
        live = live.child(tile(kind, Ds::Live(i), &env.live[i]).flex_1().flex_basis(px(110.0)));
    }
    rx::div().gap_3()
        .child(runs)
        .child(rx::div().pt_1().text_sm().font_semibold().child(rx::label(M::Scopes)))
        .child(live)
        .child(rx::row().child(Button::new(M::Reset).icon(IconName::Refresh).outline().with_size(Size::Small).on_click(move |cx| {
            for c in &env.runs { c.set(0); }
            cx[tick] += 1;
        })))
}
