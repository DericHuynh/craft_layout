//! Check inference at the public API boundary with ordinary Rust code.
use craft_ui::prelude::*;
use craft_ui::rx::{Model, components::Button};

#[derive(Clone, PartialEq, Model)]
struct Counter {
    title: String,
    value: u32,
}

impl Counter {
    fn render(self) -> impl ViewBuilder {
        move |cx| {
            let state = cx.model(self);
            column()
                .child(text_of(move |cx| &cx[state.title]))
                .child(
                    Button::new(Text::untranslated("Increment"))
                        .on_press(move |cx| cx[state.value] += 1),
                )
                .child(text(move |cx| Text::data(cx[state.value].to_string())))
                .into()
        }
    }
}

#[test]
fn a_builder_is_a_component_at_the_root_and_as_a_child() {
    fn panel(content: impl ViewBuilder) -> impl ViewBuilder {
        move |_| column().child(content).into()
    }
    let counter = Counter {
        title: "Unread".into(),
        value: 41,
    };
    let mut app = Harness::component(320., 200., panel(counter.render()));
    assert!(app.exists("Unread"));
    app.click("@Increment");
    assert!(app.exists("42"));
}

fn editor(total: Input<u32>) -> impl ScopedViewBuilder {
    move |cx| {
        let local = cx.input(0u32);
        column()
            .child(
                Button::new(Text::untranslated("Count")).on_press(move |cx| {
                    cx[local] += 1;
                    cx[total] += 1;
                }),
            )
            .child(text(move |cx| Text::data(format!("local {}", cx[local]))))
            .into()
    }
}

#[test]
fn the_parent_handle_survives_remounting_and_local_state_starts_fresh() {
    let mut app = Harness::rx(320., 260., |cx| {
        let total = cx.input(0u32);
        let visible = cx.input(true);
        column()
            .child(
                Button::new(Text::untranslated("Toggle"))
                    .on_press(move |cx| cx[visible] = !cx[visible]),
            )
            .child(show(move |cx| cx[visible]).then(move |_| editor(total).into()))
            .child(text(move |cx| Text::data(format!("total {}", cx[total]))))
            .into()
    });
    app.click("@Count");
    assert!(app.exists("local 1"));
    app.click("@Toggle");
    assert!(!app.exists("local 1"));
    app.click("@Toggle");
    assert!(app.exists("local 0"));
    app.click("@Count");
    assert!(app.exists("local 1"));
    assert!(app.exists("total 2"));
}

#[test]
fn invoking_a_builder_releases_the_temporary_context_borrow() {
    let app = Harness::rx(320., 260., |cx| {
        let total = cx.input(0);
        let first = editor(total)(cx);
        let second = editor(total)(cx);
        let title = cx.input(String::from("Two editors"));
        column()
            .child(text_of(move |cx| &cx[title]))
            .child(first)
            .child(second)
            .into()
    });
    assert!(app.exists("Two editors"));
    assert_eq!(
        app.texts()
            .iter()
            .filter(|s| s.as_str() == "local 0")
            .count(),
        2
    );
}

struct Increment;

impl ValueView for Increment {
    type Value = u32;

    fn render(count: Bound<u32>) -> impl IntoView {
        Button::new(Text::untranslated("Increment")).on_press(move |cx| cx[count] += 1)
    }
}

#[test]
fn a_value_view_shares_its_parent_input_and_reports_only_edits() {
    let mut app = Harness::rx(320., 200., |cx| {
        let count = cx.input(41u32);
        let events = cx.input(Vec::<u32>::new());
        column()
            .child(Increment::new(count).on_change(move |cx, &value| {
                assert_eq!(cx[count], value);
                cx[events].push(value);
            }))
            .child(Button::new(Text::untranslated("Reset")).on_press(move |cx| cx[count] = 0))
            .child(text(move |cx| {
                Text::data(format!("{} {:?}", cx[count], cx[events]))
            }))
            .into()
    });
    app.click("@Increment");
    assert!(app.exists("42 [42]"));
    app.click("@Reset");
    assert!(app.exists("0 [42]"));
    app.click("@Increment");
    assert!(app.exists("1 [42, 1]"));
}
