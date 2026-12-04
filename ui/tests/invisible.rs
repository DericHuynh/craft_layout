//! `invisible()` is inherited, as CSS's `visibility: hidden` is: an
//! invisible element's descendants are laid out but neither painted nor
//! hit, unless one says `visible()` itself.

use craft_ui::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Parent, Child, Shown }
impl Names<kind::Id> for Ids {}

/// The filled 40 by 40 squares painted at `y`.
fn quads(app: &Harness, y: f32) -> usize {
    app.paint().ops.iter().filter(|op| matches!(op, craft_ui::render::PaintOp::Quad { background: Some(_), bounds, .. } if bounds.width == 40.0 && bounds.height == 40.0 && bounds.y == y)).count()
}

#[test]
fn an_invisible_element_hides_its_descendants_unless_they_say_visible() {
    let (hidden, clicks) = (HostCell::new(true), Rc::new(Cell::new(0)));
    let (h, c) = (hidden.clone(), clicks.clone());
    let mut app = Harness::rx(300.0, 300.0, move |_| {
        column().id(Ids::Parent).style_with(move |cx, s| if h.get(cx) { s.invisible() } else { s })
            .child(div().id(Ids::Child).w(px(40.0)).h(px(40.0)).bg(rgb(0xff0000)).on(Click, move |_, _| c.set(c.get() + 1)))
            .child(div().id(Ids::Shown).w(px(40.0)).h(px(40.0)).bg(rgb(0x00ff00)).visible())
            .into()
    });
    assert_eq!(app.bounds(Ids::Child).height, 40.0, "still laid out");
    assert_eq!(quads(&app, 0.0), 0, "not painted");
    assert_eq!(quads(&app, 40.0), 1, "a descendant that says visible is");
    let at = app.bounds(Ids::Child);
    app.click(Target::Point(at.x + 20.0, at.y + 20.0));
    assert_eq!(clicks.get(), 0, "not hit");
    hidden.set(false);
    assert_eq!(quads(&app, 0.0), 1, "shown again with its parent");
    app.click(Ids::Child);
    assert_eq!(clicks.get(), 1);
}
