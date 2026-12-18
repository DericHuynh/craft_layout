//! The surface syntax is exercised with both Rust lifetime lints denied.
#![deny(mismatched_lifetime_syntaxes, elided_lifetimes_in_paths)]
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use std::{cell::Cell, rc::Rc};

#[view]
struct Generic<T: 'static> {
    value: Input<T>,
}

#[view]
impl<T: 'static> Generic<T> {
    fn new(cx: &mut Ui, value: T) -> Self {
        Self { value: cx.input(value) }
    }
}

#[view]
struct Nested {
    generic: Generic<'_, String>,
    visible: Input<bool>,
}

#[view]
impl Nested {
    fn new(cx: &mut Ui) -> Self {
        Self { generic: Generic::new(cx, String::from("A")), visible: cx.input(true) }
    }

    fn toolbar(self) -> Button {
        Button::new(Text::untranslated("Toggle")).on_click(move |cx| cx[self.visible] = !cx[self.visible])
    }

    fn sidebar(self, cx: &mut Ui) -> Element {
        let local = cx.input(0u32);
        column()
            .child(Button::new(Text::untranslated("Edit")).on_click(move |cx| {
                cx[self.generic.value].push('!');
                cx[local] += 1;
            }))
            .child(text(move |cx| Text::data(cx[local].to_string())))
    }
}

#[view]
impl Component for Nested {
    fn view(self, _cx: &mut Ui) -> impl IntoView {
        column()
            .child(self.toolbar())
            .child(text_of(move |cx| &cx[self.generic.value]))
            .child(show(move |cx| cx[self.visible]).then_element(move |row| self.sidebar(row.cx)))
    }
}

#[view]
struct Owned {
    value: Input<String>,
    label: String,
}

#[view]
struct Conditional<T: 'static> {
    value: Input<T>,
    owned: T,
}

#[view(no_derive)]
struct Custom {
    value: Input<u32>,
}

#[view]
impl Custom {
    fn new(cx: &mut Ui) -> Self {
        Self { value: cx.input(0) }
    }
}

#[test]
fn automatic_copies_do_not_require_copy_payloads() {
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
