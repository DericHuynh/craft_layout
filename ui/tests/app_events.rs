//! App events (`ui/docs/design/REDESIGN.md` 3.4): emitted where something happens, heard
//! by the elements around it; from a portal, through the element that
//! opened it.

use craft_ui::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone)]
struct Picked(u32);
impl AppEvent for Picked {}

#[derive(Clone)]
struct Saved;
impl AppEvent for Saved { const BUBBLES: bool = true; }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Pick, Save, InPortal }
impl Names<kind::Id> for Ids {}

type Log = Rc<RefCell<Vec<&'static str>>>;

fn button<'b>(id: Ids, emit: impl Fn(&mut Ui<'b>) + 'b) -> Element<'b> {
    div().id(id).size(Axes::BOTH, px(20.0)).on(Click, move |cx, _| emit(cx))
}

#[test]
fn the_nearest_listener_hears_it_unless_it_bubbles() {
    let log: Log = Rc::default();
    let (outer, inner, outer2, inner2) = (log.clone(), log.clone(), log.clone(), log.clone());
    let mut app = Harness::rx(300.0, 200.0, move |_| column()
        .on(listen::<Picked>(), move |_, _| outer.borrow_mut().push("outer picked"))
        .on(listen::<Saved>(), move |_, _| outer2.borrow_mut().push("outer saved"))
        .child(column()
            .on(listen::<Picked>(), move |_, e| { assert_eq!(e.0, 7); inner.borrow_mut().push("inner picked") })
            .on(listen::<Saved>(), move |_, _| inner2.borrow_mut().push("inner saved"))
            .child(button(Ids::Pick, |cx| cx.emit(Picked(7))))
            .child(button(Ids::Save, |cx| cx.emit(Saved))))
        .into());
    app.click(Ids::Pick);
    assert_eq!(*log.borrow(), ["inner picked"], "a plain event stops at the nearest listener");
    log.borrow_mut().clear();
    app.click(Ids::Save);
    assert_eq!(*log.borrow(), ["inner saved", "outer saved"], "a bubbling one goes on");
}

#[test]
fn from_a_portal_it_goes_to_the_element_that_opened_it() {
    let log: Log = Rc::default();
    let heard = log.clone();
    let mut app = Harness::rx(300.0, 200.0, move |_| column()
        .on(listen::<Picked>(), move |_, e| heard.borrow_mut().push(if e.0 == 3 { "picked 3" } else { "other" }))
        .child(portal(button(Ids::InPortal, |cx| cx.emit(Picked(3)))))
        .into());
    app.click(Ids::InPortal);
    assert_eq!(*log.borrow(), ["picked 3"]);
}
