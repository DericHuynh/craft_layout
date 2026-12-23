//! A component value exposes its state to its caller and mounts its view on
//! demand in the current scope.
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use std::{cell::Cell, rc::Rc};

#[name(Id)]
enum Ids { Increment, Local, Toggle, Reset, Status, Value, LocalValue, Styled, Instance(u8) }

#[derive(Clone, Copy)]
struct Counter<'b> {
    pub count: Input<'b, i32>,
    pub doubled: Derived<'b, i32>,
    mounts: &'b Cell<u32>,
    cleanups: &'b Cell<u32>,
}

impl<'b> Counter<'b> {
    fn new(cx: &mut Ui<'b>, mounts: &'b Cell<u32>, cleanups: &'b Cell<u32>) -> Self {
        let count = cx.input(0);
        let doubled = cx.derive(move |cx| 2 * cx[count]);
        Self { count, doubled, mounts, cleanups }
    }

    fn reset(self, cx: &mut Ui<'b>) { cx[self.count] = 0; }

}

impl<'b> Component<'b> for Counter<'b> {
    fn view(self, cx: &mut Ui<'b>) -> impl IntoView<'b> {
        self.mounts.set(self.mounts.get() + 1);
        cx.on_cleanup(move |_| self.cleanups.set(self.cleanups.get() + 1));
        // This is view-local state: the parent's count outlives a branch.
        let local = cx.input(0);
        column()
            .child(Button::new(Text::untranslated("Increment")).id(Ids::Increment)
                .on_click(move |cx| cx[self.count] += 1))
            .child(Button::new(Text::untranslated("Local")).id(Ids::Local)
                .on_click(move |cx| cx[local] += 1))
            .child(text(move |cx| Text::data(cx[local].to_string())).id(Ids::LocalValue))
    }
}

#[test]
fn parent_can_read_write_and_derive_from_a_child_without_remounting_it() {
    let mounts = Rc::new(Cell::new(0));
    let cleanups = Rc::new(Cell::new(0));
    let m = mounts.clone();
    let c = cleanups.clone();
    let mut app = Harness::rx(320.0, 300.0, move |cx| {
        let m = cx.alloc_owned(m);
        let c = cx.alloc_owned(c);
        let counter = Counter::new(cx, m, c);
        cx[counter.count] = 2;
        let view: View = counter.into();
        assert_eq!(m.get(), 0, "conversion must defer building the view");
        column()
            .child(view)
            .child(text(move |cx| Text::data(cx[counter.doubled].to_string())).id(Ids::Value))
            .child(Button::new(Text::untranslated("Reset")).id(Ids::Reset)
                .on_click(move |cx| counter.reset(cx)))
            .into()
    });
    assert_eq!(mounts.get(), 1);
    assert_eq!(app.text(Ids::Value), "4");
    app.click(Ids::Increment).click(Ids::Increment);
    assert_eq!(app.text(Ids::Value), "8");
    app.click(Ids::Reset);
    assert_eq!(app.text(Ids::Value), "0");
    assert_eq!(mounts.get(), 1);
    assert_eq!(cleanups.get(), 0);
    drop(app);
    assert_eq!(cleanups.get(), 1);
}

#[test]
fn parent_state_survives_conditional_views_and_local_state_does_not() {
    let mounts = Rc::new(Cell::new(0));
    let cleanups = Rc::new(Cell::new(0));
    let m = mounts.clone();
    let c = cleanups.clone();
    let mut app = Harness::rx(320.0, 300.0, move |cx| {
        let m = cx.alloc_owned(m);
        let c = cx.alloc_owned(c);
        let counter = Counter::new(cx, m, c);
        let visible = cx.input(true);
        column()
            .child(Button::new(Text::untranslated("Toggle")).id(Ids::Toggle)
                .on_click(move |cx| cx[visible] = !cx[visible]))
            .child(show(move |cx| cx[visible])
                .then(move |_| counter.into_view()))
            .child(text(move |cx| Text::data(cx[counter.count].to_string())).id(Ids::Value))
            .into()
    });
    app.click(Ids::Increment).click(Ids::Local);
    assert_eq!(app.text(Ids::Value), "1");
    assert_eq!(app.text(Ids::LocalValue), "1");
    app.click(Ids::Toggle);
    assert!(!app.exists(Ids::LocalValue));
    assert_eq!(app.text(Ids::Value), "1");
    assert_eq!(cleanups.get(), 1);
    app.click(Ids::Toggle);
    assert_eq!(app.text(Ids::LocalValue), "0");
    assert_eq!(app.text(Ids::Value), "1");
    assert_eq!(mounts.get(), 2);
    drop(app);
    assert_eq!(cleanups.get(), 2);
}

#[test]
fn two_mounts_share_constructor_state_but_have_distinct_view_state() {
    let mut app = Harness::rx(320.0, 300.0, |cx| {
        let m = cx.alloc(Cell::new(0));
        let c = cx.alloc(Cell::new(0));
        let counter = Counter::new(cx, m, c);
        column()
            .child(id_scope(Ids::Instance(0), counter))
            .child(id_scope(Ids::Instance(1), counter))
            .child(text(move |cx| Text::data(cx[counter.count].to_string())).id(Ids::Value))
            .into()
    });
    let id = |n, child| Id::new(Ids::Instance(n)).child(child);
    app.click(id(0, Ids::Increment)).click(id(1, Ids::Increment));
    app.click(id(0, Ids::Local));
    assert_eq!(app.text(Ids::Value), "2");
    assert_eq!(app.text(id(0, Ids::LocalValue)), "1");
    assert_eq!(app.text(id(1, Ids::LocalValue)), "0");
}

struct CardTitle<T = String, const N: usize = 1> where T: AsRef<str> {
    title: T,
}

impl<'b, T: AsRef<str> + 'b, const N: usize> Component<'b> for CardTitle<T, N> {
    // A typed element method works too, and the struct need not be Copy.
    fn view(self, _: &mut Ui<'b>) -> impl IntoView<'b> {
        label(Text::data(format!("{} ({N})", self.title.as_ref()))).id(Ids::Styled)
    }
}

struct Borrowed<'b, T: AsRef<str>>(&'b T);

impl<'b, T: AsRef<str>> Component<'b> for Borrowed<'b, T> {
    fn view(self, _: &mut Ui<'b>) -> impl IntoView<'b> {
        label(Text::data(self.0.as_ref())).id(Ids::Status)
    }
}

#[test]
fn components_support_generics_noncopy_state_and_view_styles() {
    #[view]
    fn app(cx: &mut Ui) {
        let title = cx.alloc_owned(String::from("Borrowed"));
        let title_card: View = CardTitle::<_, 3> { title: String::from("Title") }.into_view();
        column().items_start()
            .child(title_card.w(px(180.0)))
            .child(Borrowed(title))
    }
    let app = Harness::rx(320.0, 200.0, app);
    assert_eq!(app.text(Ids::Styled), "Title (3)");
    assert_eq!(app.bounds(Ids::Styled).width, 180.0);
    assert_eq!(app.text(Ids::Status), "Borrowed");
}

struct Density;
impl env::EnvKey for Density {
    type Value = u32;
    fn default() -> u32 { 8 }
}

struct DensityLabel;

impl<'b> Component<'b> for DensityLabel {
    fn view(self, cx: &mut Ui<'b>) -> impl IntoView<'b> {
        // Read during construction, so this checks the mounting context
        // rather than the environment of a later text binding.
        label(Text::data(env::get(cx, Density).to_string()))
    }
}

#[test]
fn deferred_component_build_uses_the_mounting_environment() {
    let app = Harness::rx(320.0, 200.0, |_| {
        column()
            .child(column().provide(Density, 4).child(DensityLabel))
            .child(DensityLabel)
            .into()
    });
    assert_eq!(app.texts(), ["4", "8"]);
}

#[test]
fn functions_and_collections_are_views_without_explicit_conversions() {
    fn heading<'b>(_: &mut Ui<'b>) -> Element<'b> {
        label(Text::untranslated("Heading"))
    }
    struct Root;
    impl<'b> Component<'b> for Root {
        fn view(self, _: &mut Ui<'b>) -> impl IntoView<'b> {
            column()
                .child(heading)
                .child((
                    Text::untranslated("Tuple"),
                    Some(label(Text::untranslated("Optional"))),
                    [Text::untranslated("Array")],
                    vec![label(Text::untranslated("Vector"))],
                    None::<Element<'b>>,
                ))
        }
    }
    let app = Harness::component(320.0, 200.0, Root);
    assert_eq!(app.texts(), ["Heading", "Tuple", "Optional", "Array", "Vector"]);
    let app = Harness::component(320.0, 200.0, heading);
    assert_eq!(app.texts(), ["Heading"]);
}

#[test]
fn scope_narrowing_keeps_cell_handles_compact() {
    use core::mem::size_of;
    #[derive(Clone, Copy)]
    struct State<'b> {
        input: Input<'b, u32>,
        derived: Derived<'b, u32>,
        collection: Keyed<'b, u32, String>,
    }
    fn narrow<'p: 'c, 'c>(state: State<'p>) -> State<'c> { state }
    assert_eq!(size_of::<Input<'_, u32>>(), size_of::<u64>());
    assert_eq!(size_of::<State<'_>>(), 3 * size_of::<u64>());
    let app = Harness::rx(320.0, 200.0, |cx| {
        let input = cx.input(2u32);
        let derived = cx.derive(move |cx| 3 * cx[input]);
        let collection = cx.keyed();
        cx.insert(collection, 1, String::from("Value"));
        let state = State { input, derived, collection };
        show(|_| true).then(move |row| {
            let State { input, derived, collection } = narrow(state);
            assert_eq!(row.cx[input], 2);
            assert_eq!(row.cx[derived], 6);
            assert_eq!(row.cx.get(collection, &1).unwrap(), "Value");
            label(Text::untranslated("Narrow")).into()
        }).into()
    });
    assert!(app.exists("Narrow"));
}
