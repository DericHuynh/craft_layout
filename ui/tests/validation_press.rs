use craft_ui::a11y::A11yNode;
use craft_ui::events::{Key, Modifiers, MouseButton};
use craft_ui::input::{Host, Input};
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::*};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Submit, Count }
impl Names<kind::Id> for Ids {}

#[derive(Clone, Copy, Debug)]
enum FieldKind { Choice, Search }

#[derive(Clone, Copy, Debug)]
enum Release { OverSubmit, Away, Cancel }

impl FieldKind {
    fn role(self) -> Role {
        match self { Self::Choice => Role::Combobox, Self::Search => Role::Searchbox }
    }
    fn message(self) -> &'static str {
        match self {
            Self::Choice => "Choose one of these options.",
            Self::Search => "Enter a search term.",
        }
    }
    fn correct(self, app: &mut Harness) {
        match self {
            Self::Choice => { app.press(Key::Down).press(Key::Enter); }
            Self::Search => { app.type_text("Devon"); }
        }
    }
}

fn form(kind: FieldKind, required: bool, initially_valid: bool) -> Harness {
    Harness::rx(500.0, 300.0, move |cx| {
        let field: rx::View<'_> = match kind {
            FieldKind::Choice => {
                let value = cx.input(initially_valid.then_some("Rust"));
                let combo = Combobox::labeled(value, |_, item| Text::untranslated(*item))
                    .items(["Rust", "Go"]).accessibility_label(Text::untranslated("Pick a language")).w(px(220.0));
                if required { combo.required().into() } else { combo.into() }
            }
            FieldKind::Search => {
                let query = cx.input(if initially_valid { String::from("Devon") } else { String::new() });
                let input = TextInput::new(query).label(Text::untranslated("Find a contact")).search().w(px(220.0));
                if required { input.required().into() } else { input.into() }
            }
        };
        let submissions = cx.input(0usize);
        rx::column().gap_2().child(Form::new().child(field)
            .child(Button::new(Text::untranslated("Submit")).id(Ids::Submit).submit())
            .on_submit(move |cx| cx[submissions] += 1))
            .child(rx::div().id(Ids::Count).child(rx::text(move |cx| Text::data(cx[submissions].to_string()))))
            .into()
    })
}

fn field(app: &Harness, kind: FieldKind) -> A11yNode {
    app.accessibility().into_iter().find(|node| node.role == kind.role()).unwrap()
}

fn gap(app: &Harness, kind: FieldKind) -> f32 {
    let input = field(app, kind).bounds;
    app.bounds(Ids::Submit).y - input.y - input.height
}

fn clear_error(app: &Harness, kind: FieldKind) {
    let field = field(app, kind);
    assert!(!field.invalid && field.described_by.is_none(), "{kind:?}: {field:?}");
    assert!(!app.accessibility().iter().any(|node| node.name == kind.message()), "{kind:?}");
}

fn report_then_correct(app: &mut Harness, kind: FieldKind) {
    app.click(Ids::Submit);
    let invalid = field(app, kind);
    let description = invalid.described_by.expect("the native error names its real text node");
    assert!(invalid.invalid && invalid.focused);
    assert!(app.accessibility().iter().any(|node| node.id == description && node.name == kind.message()));
    assert_eq!(app.text(Ids::Count), "0");
    kind.correct(app);
    let corrected = field(app, kind);
    assert!(corrected.focused && !corrected.invalid, "{kind:?}: {corrected:?}");
    assert_eq!(corrected.described_by, Some(description), "the native error remains until blur");
    if matches!(kind, FieldKind::Choice) {
        assert_eq!(corrected.expanded, Some(false));
        assert!(!app.accessibility().iter().any(|node| node.role == Role::Listbox));
    }
}

#[test]
fn a_valid_required_control_reserves_no_error_row() {
    for kind in [FieldKind::Choice, FieldKind::Search] {
        let baseline = form(kind, false, true);
        let valid = form(kind, true, true);
        let empty = form(kind, true, false);
        clear_error(&valid, kind);
        clear_error(&empty, kind);
        assert_eq!(gap(&valid, kind), gap(&baseline, kind), "{kind:?}");
        assert_eq!(gap(&empty, kind), gap(&baseline, kind), "{kind:?}");
    }
}

#[test]
fn correcting_a_native_error_and_tabbing_away_collapses_it_immediately() {
    for kind in [FieldKind::Choice, FieldKind::Search] {
        let mut app = form(kind, true, false);
        let baseline = gap(&app, kind);
        report_then_correct(&mut app, kind);
        assert!(gap(&app, kind) > baseline, "{kind:?}");
        app.press(Key::Tab);
        clear_error(&app, kind);
        assert!(app.is_focused(Ids::Submit));
        assert_eq!(gap(&app, kind), baseline, "{kind:?}");
        app.press(Key::Enter);
        assert_eq!(app.text(Ids::Count), "1", "{kind:?}");
    }
}

#[test]
fn pointer_blur_keeps_geometry_only_for_a_press_and_preserves_release_rules() {
    for kind in [FieldKind::Choice, FieldKind::Search] {
        for release in [Release::OverSubmit, Release::Away, Release::Cancel] {
            let mut app = form(kind, true, false);
            let baseline = gap(&app, kind);
            report_then_correct(&mut app, kind);
            let held_gap = gap(&app, kind);
            let before = app.bounds(Ids::Submit);
            let (x, y) = (before.x + before.width / 2.0, before.y + before.height - 3.0);
            assert!(held_gap > baseline, "{kind:?}");
            app.send(Input::PointerDown { x, y, button: MouseButton::Left, modifiers: Modifiers::default() }).unwrap();
            assert!(app.is_focused(Ids::Submit), "{kind:?} must blur on pointer down");
            clear_error(&app, kind);
            assert_eq!(gap(&app, kind), held_gap, "{kind:?} must keep the pressed target still");
            assert_eq!(app.text(Ids::Count), "0");
            let event = match release {
                Release::OverSubmit => Input::PointerUp { x, y, button: MouseButton::Left, modifiers: Modifiers::default() },
                Release::Away => Input::PointerUp { x: 490.0, y: 290.0, button: MouseButton::Left, modifiers: Modifiers::default() },
                Release::Cancel => Input::Cancel,
            };
            app.send(event).unwrap();
            assert_eq!(gap(&app, kind), baseline, "{kind:?} {release:?} must release the reserved height");
            assert_eq!(app.text(Ids::Count), if matches!(release, Release::OverSubmit) { "1" } else { "0" }, "{kind:?} {release:?}");
        }
    }
}
