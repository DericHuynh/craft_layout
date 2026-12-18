//! Scoped component state, keyed replacement, and element-returning builders.
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use std::cell::Cell;
use std::rc::Rc;

#[name(Id)]
enum Ids { Toggle, Increment, Value, Same, Next, Child, Fallback }

#[derive(Clone, Copy, Scoped)]
struct Counter<'b>(Input<'b, u32>);

#[derive(Clone, Copy, Scoped)]
struct Editor<'b, T: 'static> {
    counter: Counter<'b>,
    visible: Input<'b, bool>,
    heading: &'b str,
    extra: T,
}

impl<'b> Editor<'b, u32> {
    #[component]
    fn toolbar(self, _cx: &mut Ui<'b>) {
        Button::new(Text::data(self.heading)).id(Ids::Toggle)
            .on_click(move |cx| cx[self.visible] = !cx[self.visible])
    }

    #[component]
    fn sidebar(self, _cx: &mut Ui<'b>) {
        Button::new(Text::untranslated("Add")).id(Ids::Increment)
            .on_click(move |cx| cx[self.counter.0] += self.extra)
    }

    #[component]
    fn content(self, cx: &mut Ui<'b>) {
        column().child(self.toolbar(cx))
            .child(show(move |cx| cx[self.visible])
                .then_with(self, |cx, this| this.sidebar(cx))
                .otherwise_with(self, |_, this| label(Text::data(this.heading)).id(Ids::Fallback).into()))
            .child(for_each(|_| [()]).row_element(move |row| {
                self.scoped(row.cx, |_, this| text(move |cx| Text::data(cx[this.counter.0].to_string())).id(Ids::Value))
            }))
    }
}

#[test]
fn methods_share_the_parent_cells_across_remounts() {
    let mut app = Harness::rx(320.0, 240.0, |cx| {
        let editor = Editor { counter: Counter(cx.input(0)), visible: cx.input(true), heading: "Toggle", extra: 2 };
        editor.content(cx)
    });
    app.click(Ids::Increment).click(Ids::Toggle);
    assert!(app.exists(Ids::Fallback) && !app.exists(Ids::Increment));
    app.click(Ids::Toggle).click(Ids::Increment);
    assert_eq!(app.text(Ids::Value), "4");
}

#[test]
fn equal_keys_retain_local_state_and_key_changes_dispose_it_once() {
    let dropped = Rc::new(Cell::new(0));
    let count = dropped.clone();
    let mut app = Harness::rx(320.0, 240.0, move |cx| {
        let n = cx.input(0);
        column()
            .child(Button::new(Text::untranslated("Same")).id(Ids::Same).on_click(move |cx| cx[n] += 2))
            .child(Button::new(Text::untranslated("Next")).id(Ids::Next).on_click(move |cx| cx[n] += 1))
            .child(dynamic(move |cx| cx[n] % 2, move |cx, key| {
                let count = count.clone();
                cx.on_cleanup(move |_| count.set(count.get() + 1));
                let local = cx.input(0);
                column()
                    .child(Button::new(Text::untranslated("Child")).id(Ids::Child).on_click(move |cx| cx[local] += 1))
                    .child(text(move |cx| Text::data(format!("{key}/{}", cx[local]))).id(Ids::Value))
                    .into()
            })).into()
    });
    app.click(Ids::Child).click(Ids::Same);
    assert_eq!(app.text(Ids::Value), "0/1");
    assert_eq!(dropped.get(), 0);
    app.click(Ids::Next);
    assert_eq!(app.text(Ids::Value), "1/0");
    assert_eq!(dropped.get(), 1);
}

#[test]
fn tree_options_preserve_open_folders_and_row_identity() {
    use craft_ui::rx::components::{Tree, TreeItem};
    let mut app = Harness::rx(400.0, 360.0, |cx| {
        let off = cx.input(false);
        let boxes = cx.input(false);
        let rtl = cx.input(false);
        let selection = cx.input(Some(1));
        column()
            .child(Button::new(Text::untranslated("Lock")).id(Ids::Toggle).on_click(move |cx| cx[off] = !cx[off]))
            .child(Button::new(Text::untranslated("Boxes")).id(Ids::Same).on_click(move |cx| cx[boxes] = !cx[boxes]))
            .child(Button::new(Text::untranslated("RTL")).id(Ids::Next).on_click(move |cx| cx[rtl] = !cx[rtl]))
            .child(Tree::new(selection, |_| vec![TreeItem::new(1, Text::data("Folder")).expanded(true)
                .child(TreeItem::new(2, Text::data("File")))])
                .label(Text::untranslated("Files"))
                .rtl_when(move |cx| cx[rtl])
                .checkboxes_when(move |cx| cx[boxes])
                .disabled_when(move |cx| cx[off]))
            .into()
    });
    let folder = |app: &Harness| app.accessibility().into_iter()
        .find(|n| n.role == Role::Row && n.name == "Folder").unwrap();
    let id = folder(&app).id;
    app.click(Ids::Toggle);
    assert!(folder(&app).disabled);
    app.click(Ids::Toggle).click(Ids::Same).click(Ids::Next);
    assert!(!folder(&app).disabled);
    assert_eq!(folder(&app).id, id);
    assert_eq!(folder(&app).expanded, Some(true));
    assert!(app.accessibility().iter().any(|n| n.checked.is_some()));
}

#[cfg(feature = "inspector")]
#[test]
fn report_contains_real_reads_and_escapes_app_text() {
    let mut app = Harness::instrumented(360.0, 160.0, |cx| {
        let n = cx.input(0u32);
        column()
            .child(Button::new(Text::untranslated("Add")).id(Ids::Increment).on_click(move |cx| cx[n] += 1))
            .child(text(move |cx| Text::data(format!("<script>alert(1)</script> {}", cx[n]))).id(Ids::Value))
            .into()
    });
    app.frame();
    app.work();
    app.click(Ids::Increment);
    let report = app.inspector_html();
    assert!(report.contains("text · 2 runs  "));
    assert!(report.contains("&lt;script&gt;alert(1)&lt;/script&gt; 1"));
    assert!(!report.contains("<script>alert(1)"));
    assert!(report.contains("layout evaluations"));
}

#[test]
fn component_preserves_signatures_and_converts_only_view_results() {
    #[component]
    fn app(cx: &mut Ui) {
        let title = cx.input(String::from("saved"));
        let part = Editor { counter: Counter(cx.input(0)), visible: cx.input(true), heading: "Title", extra: 1 };
        column()
            .child(part.caption())
            .child(choice(cx, 0u8))
            .child(choice(cx, 1u8))
            .child(choice(cx, 2u8))
            .child(text_of(move |cx| &cx[title]))
    }
    #[component]
    fn choice<T>(_: &mut craft_ui::rx::Ui<'_>, n: T) where T: Into<u8> {
        fn number(n: u8) -> u8 { return n; }
        let get = |n| { return number(n); };
        let n = get(n.into());
        if n == 0 { return Button::new(Text::untranslated("Zero")) }
        match n {
            1 => label(Text::untranslated("One")),
            _ => if n == 2 { Text::untranslated("Two") } else { column() },
        }
    }
    let build: for<'b> fn(&mut Ui<'b>) -> View<'b> = app;
    let window = Harness::rx(320.0, 240.0, build);
    for label in ["Title", "Zero", "One", "Two", "saved"] {
        assert!(window.exists(label), "{label}");
    }
}

impl<'b> Editor<'b, u32> {
    #[component('b)]
    fn caption(self) {
        label(Text::data(self.heading))
    }
}

#[test]
fn legacy_derive_and_field_attributes_remain_usable() {
    use core::marker::PhantomData;
    #[derive(Clone, Copy, craft_ui::rx::Within)]
    struct Legacy<'a> {
        visible: Input<'a, bool>,
        #[within(skip)]
        marker: PhantomData<&'a ()>,
    }
    #[component]
    fn app(cx: &mut Ui) {
        let state = Legacy { visible: cx.input(true), marker: PhantomData };
        show(move |cx| cx[state.visible]).then_with(state, |cx, this| {
            assert!(cx[this.visible]);
            label(Text::untranslated("Legacy")).into()
        })
    }
    assert!(Harness::rx(180.0, 80.0, app).exists("Legacy"));
}
