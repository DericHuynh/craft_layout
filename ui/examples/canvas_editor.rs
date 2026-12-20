//! A canvas editor: shapes placed on a board by their own coordinates,
//! dragged to move, clicked to select, recolored and deleted from a
//! toolbar or with Delete, and nudged with the arrows. `main` adds, drags,
//! nudges and deletes as a user would and checks where things are.
use craft_ui::events::{DragPhase, Key};
use craft_ui::prelude::*;
use craft_ui::rx::At;
use craft_ui::rx::components::{Button, Separator};
use craft_ui::theme::colors;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Board, AddBox, AddDot, Recolor, Delete, Status, Shape(u32) }
impl Names<kind::Id> for Ids {}

#[messages]
enum Msg {
    #[text("Box")] Box,
    #[text("Dot")] Dot,
    #[text("Recolor")] Recolor,
    #[text("Delete")] Delete,
    #[text("Shape {0}")] Shape(u32),
    #[text("Shape {0} at {1}, {2}")] Position(u32, String, String),
    #[text("{0} shapes")] ShapeCount(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind { Box, Dot }

#[derive(Clone, Debug, PartialEq)]
struct Shape { id: u32, kind: Kind, x: f32, y: f32, hue: usize }

const HUES: [fn() -> Color; 3] = [|| colors().blue, || colors().magenta, || colors().green];

/// Changes shape `id` with `f`.
fn edit<'c, 'b: 'c>(cx: &mut Ctx<'c>, shapes: Input<'b, Vec<Shape>>, id: u32, f: impl Fn(&mut Shape)) {
    if let Some(s) = cx[shapes].iter_mut().find(|s| s.id == id) { f(s) }
}

#[view]
fn editor<'b>(cx: &mut Ui<'b>) {
    let shapes = cx.input(Vec::<Shape>::new());
    let selected = cx.input(None::<u32>);
    // Where the dragged shape was when its drag began.
    let origin = cx.alloc(core::cell::Cell::new((0.0f32, 0.0f32)));
    let add = move |cx: &mut Ctx<'b>, kind: Kind| {
        let id = cx[shapes].iter().map(|s| s.id).max().unwrap_or(0) + 1;
        let at = 20.0 + 30.0 * (id % 6) as f32;
        cx[shapes].push(Shape { id, kind, x: at, y: at, hue: 0 });
        cx[selected] = Some(id);
    };
    let delete = move |cx: &mut Ctx<'b>| if let Some(id) = cx[selected].take() { cx[shapes].retain(|s| s.id != id) };
    let none = move |cx: &Ctx<'b>| cx[selected].is_none();
    column().w(px(520.)).gap_3().p_4().rounded_xl().border_1().border_color(Sides::ALL, colors().border)
        .on(KeyDown, move |cx, e| if matches!(e.key, Key::Delete | Key::Backspace) { delete(cx) })
        .child(row().gap_2().items_center()
            .child(Button::new(Msg::Box).id(Ids::AddBox).on_click(move |cx| add(cx, Kind::Box)))
            .child(Button::new(Msg::Dot).id(Ids::AddDot).on_click(move |cx| add(cx, Kind::Dot)))
            .child(Separator::vertical())
            .child(Button::new(Msg::Recolor).id(Ids::Recolor).outline().disabled(none)
                .on_click(move |cx| if let Some(id) = cx[selected] { edit(cx, shapes, id, |s| s.hue += 1) }))
            .child(Button::new(Msg::Delete).id(Ids::Delete).outline().disabled(none).on_click(move |cx| delete(cx))))
        .child(div().id(Ids::Board).w_full().h(px(300.)).rounded_md().bg(colors().muted).overflow_hidden()
            .on(Click, move |cx, _| cx[selected] = None)
            .child(for_each(move |cx| cx[shapes].clone()).key(|s: &Shape| s.id).row(move |row| {
                let (id, shape) = (row.cx[row.item].id, row.item);
                div().id(Ids::Shape(id)).size(Axes::BOTH, px(48.)).focusable()
                    .aria_label(Msg::Shape(id))
                    .style_with(move |cx, s| {
                        let s = s.bg(HUES[cx[shape].hue % HUES.len()]());
                        let s = if cx[shape].kind == Kind::Dot { s.rounded_full() } else { s.rounded_md() };
                        if cx[selected] == Some(id) { s.border_2().border_color(Sides::ALL, colors().ring) } else { s }
                    })
                    .place(At::overlay_with(move |cx, at| at.left(px(cx[shape].x)).top(px(cx[shape].y))))
                    .on(Drag, move |cx, d| match d.phase {
                        DragPhase::Start => { cx[selected] = Some(id); origin.set((cx[shape].x, cx[shape].y)); }
                        _ => { let (x, y) = origin.get(); edit(cx, shapes, id, |s| { s.x = x + d.delta.0; s.y = y + d.delta.1; }) }
                    })
                    .on(KeyDown, move |cx, e| {
                        let step = if e.modifiers.shift { 10.0 } else { 1.0 };
                        let (dx, dy) = match e.key { Key::Left => (-step, 0.0), Key::Right => (step, 0.0), Key::Up => (0.0, -step), Key::Down => (0.0, step), _ => return };
                        edit(cx, shapes, id, |s| { s.x += dx; s.y += dy; });
                    })
                    .on(Focus, move |cx, &on| if on { cx[selected] = Some(id) })
                    // Its own: a click bubbling to the board would deselect.
                    .on(Click, move |cx, e| { cx[selected] = Some(id); e.stop_propagation(); })
                    .into()
            })))
        .child(text(move |cx| match cx[selected].and_then(|id| cx[shapes].iter().find(|s| s.id == id).cloned()) {
            Some(s) => Msg::Position(s.id, s.x.to_string(), s.y.to_string()),
            None => Msg::ShapeCount(cx[shapes].len()),
        }).id(Ids::Status).text_sm().text_color(colors().muted_foreground))
}

pub fn main() {
    let mut app = Harness::rx(600.0, 460.0, |cx| column().p_4().child(editor(cx)).into());
    app.click(Ids::AddBox).click(Ids::AddDot);
    assert_eq!(app.text(Ids::Status), "Shape 2 at 80, 80", "a new shape is selected");
    let board = app.bounds(Ids::Board);
    let at = app.bounds(Ids::Shape(1));
    assert_eq!((at.x - board.x, at.y - board.y), (50.0, 50.0), "placed by its coordinates");
    app.drag_by(Ids::Shape(1), (100.0, 40.0));
    assert_eq!(app.text(Ids::Status), "Shape 1 at 150, 90", "dragging moves it and selects it");
    assert_eq!(app.bounds(Ids::Shape(1)).x - board.x, 150.0);
    app.focus(Ids::Shape(1)).press(Key::Right).press(Key::Down);
    assert_eq!(app.text(Ids::Status), "Shape 1 at 151, 91", "the arrows nudge it");
    app.click(Ids::Recolor).click(Ids::Delete);
    assert!(!app.exists(Ids::Shape(1)));
    assert_eq!(app.text(Ids::Status), "1 shapes");
    app.save_svg("target/frames/canvas_editor.svg");
    println!("canvas_editor: ok");
}
