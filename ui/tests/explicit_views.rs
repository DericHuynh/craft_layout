//! Explicit scope lifetimes with native borrow elision and generic handles.
#![deny(mismatched_lifetime_syntaxes, elided_lifetimes_in_paths)]
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use std::{cell::Cell, rc::Rc};

#[derive(ViewState)]
struct Generic<'b, T: 'static> {
    value: Input<'b, T>,
}

impl<'b, T: 'static> Generic<'b, T> {
    fn new(cx: &mut Ui<'b>, value: T) -> Self {
        Self { value: cx.input(value) }
    }
}

#[derive(Clone, Copy)]
struct Nested<'b> {
    generic: Generic<'b, String>,
    visible: Input<'b, bool>,
}

impl<'b> Nested<'b> {
    fn new(cx: &mut Ui<'b>) -> Self {
        Self { generic: Generic::new(cx, String::from("A")), visible: cx.input(true) }
    }

    fn toolbar(self) -> Button<'b> {
        Button::new(Text::untranslated("Toggle")).on_click(move |cx| cx[self.visible] = !cx[self.visible])
    }

    fn sidebar(self, cx: &mut Ui<'b>) -> Element<'b> {
        let local = cx.input(0u32);
        column()
            .child(Button::new(Text::untranslated("Edit")).on_click(move |cx| {
                cx[self.generic.value].push('!');
                cx[local] += 1;
            }))
            .child(text(move |cx| Text::data(cx[local].to_string())))
    }
}

impl<'b> Component<'b> for Nested<'b> {
    fn view(self, _cx: &mut Ui<'b>) -> impl IntoView<'b> {
        column()
            .child(self.toolbar())
            .child(text_of(move |cx| &cx[self.generic.value]))
            .child(show(move |cx| cx[self.visible]).then_element(move |row| self.sidebar(row.cx)))
    }
}

#[derive(Clone)]
struct Owned<'b> {
    value: Input<'b, String>,
    label: String,
}

#[derive(ViewState)]
struct Conditional<'b, T: 'static> {
    value: Input<'b, T>,
    owned: T,
}

struct Custom<'b> {
    value: Input<'b, u32>,
}

impl<'b> Custom<'b> {
    fn new(cx: &mut Ui<'b>) -> Self {
        Self { value: cx.input(0) }
    }
}

#[test]
fn copied_handles_do_not_require_copy_payloads() {
    fn copy<T: Copy>(value: T) -> T { value }
    #[view]
    fn app(cx: &mut Ui, reads: Rc<Cell<usize>>) {
        let state = Nested::new(cx);
        let _ = copy(state.generic);
        let _ = copy(state);
        let owned = Owned { value: state.generic.value, label: String::from("label") };
        let cloned = owned.clone();
        assert_eq!(cloned.label, owned.label);
        assert_eq!(cx[cloned.value], "A");
        let conditional = Conditional { value: cx.input(42), owned: 42 };
        let duplicate = copy(conditional);
        assert_eq!(cx[duplicate.value], duplicate.owned);
        let conditional = Conditional { value: cx.input(String::from("B")), owned: String::from("C") };
        let duplicate = conditional.clone();
        assert_eq!(cx[duplicate.value], "B");
        assert_eq!(duplicate.owned, "C");
        let custom = Custom::new(cx);
        assert_eq!(cx[custom.value], 0);
        column().child(state).child(text(move |cx| {
            reads.set(reads.get() + 1);
            Text::data(cx[state.visible].to_string())
        }))
    }
    let reads = Rc::new(Cell::new(0));
    let counter = reads.clone();
    let mut app = Harness::rx(300.0, 300.0, move |cx| app(cx, counter));
    let before = reads.get();
    assert!(before > 0);
    app.click("Edit");
    assert_eq!(reads.get(), before, "editing title must not rerun visibility");
    assert!(app.exists("A!") && app.exists("1"));
    app.click("Toggle");
    assert!(!app.exists("Edit") && app.exists("A!"));
    app.click("Toggle");
    assert!(app.exists("A!") && app.exists("0"));
    assert_eq!(reads.get(), before + 2);
}

#[test]
fn view_only_supplies_the_result_and_context_scope() {
    // User types may share a name with a kit builder. The label only needs
    // to survive the call, while the returned view lives in the UI scope.
    struct Button(String);
    #[view]
    fn heading<'b>(cx: &mut Ui<'b>, title: &'_ Button) {
        let value = cx.input(title.0.clone());
        text_of(move |cx| &cx[value])
    }
    let app = Harness::rx(200., 100., |cx| {
        let title = heading(cx, &Button(String::from("Temporary")));
        let another = heading(cx, &Button(String::from("Second")));
        column().child(title).child(another).into()
    });
    assert!(app.exists("Temporary") && app.exists("Second"));
}
