//! GPUI-Kit's `elements/{field,form,text_field,textarea}.rs` tests, ported:
//! the same names and the same user-visible behavior, driven through
//! craft_ui's headless window. GPUI-Kit's `form` scope is craft_ui's
//! `Fieldset` (a disabled scope carried by the view tree), its `field` is
//! `Field`, and its text field and textarea are `TextInput` (several lines
//! with `.multiline(n)`).

use craft_ui::a11y::{A11yNode, Role};
use craft_ui::events::Key;
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::*};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Street, Billing, Inside, Outside, Before, After, One, Two, Value, Left }
impl Names<kind::Id> for Ids {}

fn nodes(app: &Harness, role: Role) -> Vec<A11yNode> { app.accessibility().into_iter().filter(|n| n.role == role).collect() }
fn named(app: &Harness, role: Role, name: &str) -> A11yNode {
    nodes(app, role).into_iter().find(|n| n.name == name).unwrap_or_else(|| panic!("no {role:?} named {name:?} in {:#?}", app.accessibility()))
}
fn focused(app: &Harness) -> Option<A11yNode> { app.accessibility().into_iter().find(|n| n.focused) }
fn t(s: &'static str) -> Text { Text::untranslated(s) }

mod field {
    use super::*;

    /// A field over any control announces its label as a group, under its id.
    #[test]
    fn a_field_announces_its_label_as_a_group() {
        let app = Harness::rx(400.0, 300.0, |_| rx::column().child(rx::view(|cx| {
            let on = cx.input(false);
            Field::control(t("Street"), Checkbox::new(on).label(t("Use my home address"))).id(Ids::Street)
        })).into());
        let (group, field) = (named(&app, Role::Group, "Street").bounds, app.bounds(Ids::Street));
        assert!(group.x >= field.x && group.y >= field.y && group.x + group.width <= field.x + field.width && group.y + group.height <= field.y + field.height,
            "the group is inside the field under its id: {group:?} {field:?}");
    }

    /// The name the field gives its text control is the label it shows:
    /// one string, read once.
    #[test]
    fn a_field_publishes_its_label_as_the_ambient_name() {
        let app = Harness::rx(400.0, 300.0, |_| rx::column().child(rx::view(|cx| {
            let street = cx.input(String::new());
            Field::new(t("Street"), TextInput::new(street))
        })).into());
        assert_eq!(nodes(&app, Role::TextInput)[0].name, "Street");
        assert!(app.exists("Street"), "the label is shown");
        assert_eq!(app.accessibility().iter().filter(|n| n.name == "Street").count(), 1, "and read once, through the control");
    }

    /// A field inside a disabled group is disabled, without being told.
    #[test]
    fn a_field_inherits_an_enclosing_groups_disabled() {
        let app = Harness::rx(400.0, 400.0, |_| rx::column().child(rx::view(|cx| {
            let (a, b) = (cx.input(String::new()), cx.input(String::new()));
            rx::column()
                .child(Fieldset::new(t("Address")).disabled(|_| true).child(Field::new(t("Street"), TextInput::new(a))))
                .child(Field::new(t("City"), TextInput::new(b)))
        })).into());
        assert!(named(&app, Role::TextInput, "Street").disabled, "inside the disabled group");
        assert!(!named(&app, Role::TextInput, "City").disabled, "outside it");
    }
}

mod form {
    use super::*;

    /// Nothing open: a control is enabled, and its own flag still wins.
    #[test]
    fn an_empty_stack_reads_as_nothing() {
        let app = Harness::rx(400.0, 300.0, |_| rx::column().child(rx::view(|cx| {
            let (a, b) = (cx.input(String::new()), cx.input(String::new()));
            rx::column()
                .child(TextInput::new(a).label(t("Plain")))
                .child(TextInput::new(b).label(t("Own flag")).disabled(|_| true))
        })).into());
        let plain = named(&app, Role::TextInput, "Plain");
        assert!(!plain.disabled);
        assert!(named(&app, Role::TextInput, "Own flag").disabled, "a control's own flag still wins");
        assert!(nodes(&app, Role::Group).is_empty(), "no group around either");
        assert!(focused(&app).is_none());
    }

    /// A disabled group reaches what is inside it, not what follows it.
    #[test]
    fn a_scope_is_visible_inside_it_and_not_after_it() {
        let app = Harness::rx(400.0, 400.0, |_| rx::column().child(rx::view(|cx| {
            let (a, b) = (cx.input(false), cx.input(false));
            rx::column()
                .child(Fieldset::new(t("Street")).disabled(|_| true).child(Checkbox::new(a).label(t("Inside"))))
                .child(Checkbox::new(b).label(t("After")))
        })).into());
        assert!(named(&app, Role::Checkbox, "Inside").disabled);
        assert!(!named(&app, Role::Checkbox, "After").disabled);
        assert_eq!(named(&app, Role::Group, "Street").name, "Street");
    }

    /// An inner group saying nothing about disabled does not re-enable.
    #[test]
    fn nesting_cannot_re_enable() {
        let app = Harness::rx(400.0, 400.0, |_| rx::column().child(rx::view(|cx| {
            let a = cx.input(false);
            Fieldset::new(t("Outer")).disabled(|_| true)
                .child(Fieldset::new(t("Inner")).child(Checkbox::new(a).label(t("Deep"))))
        })).into());
        assert!(named(&app, Role::Group, "Inner").disabled, "the inner group is disabled too");
        assert!(named(&app, Role::Checkbox, "Deep").disabled, "an inner scope saying nothing about disabled must not re-enable");
    }

    /// The field's label names its control until the control answers
    /// with a name of its own.
    #[test]
    fn a_name_is_inherited_until_something_nearer_answers() {
        let app = Harness::rx(400.0, 400.0, |_| rx::column().child(rx::view(|cx| {
            let (a, b) = (cx.input(String::new()), cx.input(String::new()));
            rx::column()
                .child(Field::new(t("outer"), TextInput::new(a).id(Ids::One)))
                .child(Field::new(t("outer two"), TextInput::new(b).label(t("inner")).id(Ids::Two)))
        })).into());
        let inputs = nodes(&app, Role::TextInput);
        assert_eq!(inputs[0].name, "outer");
        assert_eq!(inputs[1].name, "inner");
    }

    #[test]
    fn a_fieldset_announces_its_legend_as_a_group() {
        let app = Harness::rx(400.0, 300.0, |_| rx::column().child(rx::view(|cx| {
            let a = cx.input(String::new());
            Fieldset::new(t("Billing address")).id(Ids::Billing).child(Field::new(t("Street"), TextInput::new(a)))
        })).into());
        let group = named(&app, Role::Group, "Billing address");
        assert_eq!(group.bounds, app.bounds(Ids::Billing));
    }

    /// A fieldset with an empty legend is a nameless group, not an error.
    #[test]
    fn a_fieldset_without_a_legend_still_announces() {
        let app = Harness::rx(400.0, 300.0, |_| rx::column().child(rx::view(|cx| {
            let a = cx.input(String::new());
            Fieldset::new(t("")).id(Ids::Billing).child(Field::new(t("Street"), TextInput::new(a)))
        })).into());
        let group = nodes(&app, Role::Group).into_iter().find(|n| n.bounds == app.bounds(Ids::Billing)).expect("still a group");
        assert_eq!(group.name, "");
    }

    /// Neither the checkbox nor its field says disabled; the fieldset does.
    #[test]
    fn a_group_disables_a_checkbox_that_says_nothing_about_it() {
        let mut app = Harness::rx(400.0, 400.0, |_| rx::column().child(rx::view(|cx| {
            let (a, b) = (cx.input(false), cx.input(false));
            rx::column()
                .child(Field::control(t("Enabled"), Checkbox::new(a).label(t("Outside")).id(Ids::Outside)))
                .child(Fieldset::new(t("Off")).disabled(|_| true)
                    .child(Field::control(t("Disabled"), Checkbox::new(b).label(t("Inside")).id(Ids::Inside))))
        })).into());
        app.click(Ids::Outside).click(Ids::Inside);
        assert_eq!(named(&app, Role::Checkbox, "Outside").checked, Some(true), "the checkbox outside the disabled group still toggles");
        assert_eq!(named(&app, Role::Checkbox, "Inside").checked, Some(false), "a checkbox inside a disabled fieldset must not toggle");
    }

    /// A click on a field's label focuses its control, and does not operate it.
    #[test]
    fn a_click_on_a_field_label_focuses_the_control_it_names() {
        let mut app = Harness::rx(400.0, 300.0, |_| rx::column().child(rx::view(|cx| {
            let on = cx.input(false);
            Field::control(t("Newsletter"), Checkbox::new(on).label(t("Send me news")).id(Ids::Inside))
        })).into());
        assert!(focused(&app).is_none(), "nothing is focused before the click");
        app.click("Newsletter");
        assert!(app.is_focused(Ids::Inside), "the label click focused the control");
        assert_eq!(named(&app, Role::Checkbox, "Send me news").checked, Some(false), "focusing a control is not operating it");
    }

    /// Each label lands on its own control, frame after frame.
    #[test]
    fn a_field_focus_handle_is_stable_per_id() {
        let mut app = Harness::rx(400.0, 400.0, |_| rx::column().child(rx::view(|cx| {
            let (a, b) = (cx.input(String::new()), cx.input(String::new()));
            rx::column()
                .child(Field::new(t("First"), TextInput::new(a).id(Ids::One)))
                .child(Field::new(t("Second"), TextInput::new(b).id(Ids::Two)))
        })).into());
        app.click("First");
        assert!(app.is_focused(Ids::One));
        app.type_text("a");
        app.click("Second");
        assert!(app.is_focused(Ids::Two), "the other label lands on the other control");
        app.click("First");
        assert!(app.is_focused(Ids::One), "and the first label still lands on its own after a re-render");
    }
}

mod text_field {
    use super::*;

    /// A one-line field holding "kept", made disabled or read-only by
    /// `make`, focused and typed into; its value as shown.
    fn typed(make: fn(TextInput<'_>) -> TextInput<'_>, multiline: bool) -> String {
        let mut app = Harness::rx(400.0, 300.0, move |cx| {
            let value = cx.input(String::from("kept"));
            let input = make(TextInput::new(value).label(t("Field")).id(Ids::Street));
            let input = if multiline { input.multiline(3) } else { input };
            rx::column()
                .child(input)
                .child(rx::text(move |cx| Text::data(cx[value].clone())).id(Ids::Value))
                .into()
        });
        app.focus(Ids::Street);
        app.press(Key::Home).type_text("x");
        app.text(Ids::Value)
    }
    pub(super) fn read_only(i: TextInput<'_>) -> TextInput<'_> { i.read_only() }
    pub(super) fn editable(i: TextInput<'_>) -> TextInput<'_> { i }
    pub(super) fn typed_into(make: fn(TextInput<'_>) -> TextInput<'_>, multiline: bool) -> String { typed(make, multiline) }

    #[test]
    fn a_read_only_field_does_not_take_a_keystroke() {
        assert_eq!(typed(read_only, false), "kept");
    }

    /// The check that the harness bites.
    #[test]
    fn an_editable_field_takes_a_keystroke() {
        assert_eq!(typed(editable, false), "xkept");
    }

    /// Two fields render under their own values; typing in one leaves the
    /// other; an explicit id names the field.
    #[test]
    fn each_field_renders_under_its_own_state() {
        let mut app = Harness::rx(400.0, 300.0, |cx| {
            let (a, b) = (cx.input(String::from("one")), cx.input(String::from("two")));
            rx::column()
                .child(TextInput::new(a).label(t("A")).id(Ids::One))
                .child(TextInput::new(b).label(t("B")).id(Ids::Left))
                .into()
        });
        assert!(app.exists("one") && app.exists("two"));
        assert_ne!(app.bounds(Ids::One), app.bounds(Ids::Left));
        app.click(Ids::One).type_text("!");
        assert!(app.exists("one!") && app.exists("two"), "typing in one leaves the other");
    }

    /// Clicking the field's box focuses the field that takes the typing.
    #[test]
    fn the_fields_focus_handle_is_the_states() {
        let mut app = Harness::rx(400.0, 300.0, |cx| {
            let a = cx.input(String::new());
            rx::column().child(TextInput::new(a).label(t("A")).id(Ids::One))
                .child(rx::text(move |cx| Text::data(cx[a].clone())).id(Ids::Value)).into()
        });
        app.click(Ids::One);
        assert!(app.is_focused(Ids::One));
        assert!(named(&app, Role::TextInput, "A").focused, "the text control is the focused node");
        app.type_text("hi");
        assert_eq!(app.text(Ids::Value), "hi");
    }

    /// Disabled, a field shows its value; empty, its placeholder.
    #[test]
    fn a_disabled_field_shows_its_value_then_its_placeholder() {
        let app = Harness::rx(400.0, 300.0, |cx| {
            let (a, b) = (cx.input(String::from("typed")), cx.input(String::new()));
            rx::column()
                .child(TextInput::new(a).label(t("A")).placeholder(t("Hint A")).disabled(|_| true))
                .child(TextInput::new(b).label(t("B")).placeholder(t("Hint B")).disabled(|_| true))
                .into()
        });
        assert!(app.exists("typed"), "the value shows");
        assert!(!app.exists("Hint A"), "not the placeholder over a value");
        assert!(app.exists("Hint B"), "empty, the placeholder shows");
    }
}

mod textarea {
    use super::*;
    use super::text_field::{editable, read_only, typed_into};

    #[test]
    fn each_textarea_renders_under_its_own_state() {
        let mut app = Harness::rx(400.0, 400.0, |cx| {
            let (a, b) = (cx.input(String::from("one")), cx.input(String::from("two")));
            rx::column()
                .child(TextInput::new(a).label(t("A")).multiline(3).id(Ids::One))
                .child(TextInput::new(b).label(t("B")).multiline(3).id(Ids::Left))
                .into()
        });
        assert_ne!(app.bounds(Ids::One), app.bounds(Ids::Left));
        app.click(Ids::One).type_text("!");
        assert!(app.exists("one!") && app.exists("two"), "typing in one leaves the other");
    }

    #[test]
    fn a_read_only_textarea_does_not_take_a_keystroke() {
        assert_eq!(typed_into(read_only, true), "kept");
    }

    #[test]
    fn an_editable_textarea_takes_a_keystroke() {
        assert_eq!(typed_into(editable, true), "xkept");
    }

    /// A plain textarea over the same value as a read-only one does not
    /// make the read-only one editable: read-only belongs to the field.
    #[test]
    fn a_plain_textarea_does_not_clear_a_read_only_state() {
        let mut app = Harness::rx(400.0, 400.0, |cx| {
            let a = cx.input(String::from("kept"));
            rx::column()
                .child(TextInput::new(a).label(t("Locked")).multiline(3).read_only().id(Ids::Before))
                .child(TextInput::new(a).label(t("Plain")).multiline(3).id(Ids::After))
                .child(rx::text(move |cx| Text::data(cx[a].clone())).id(Ids::Value))
                .into()
        });
        assert!(named(&app, Role::TextInput, "Locked").read_only);
        assert!(!named(&app, Role::TextInput, "Plain").read_only);
        app.focus(Ids::Before);
        app.press(Key::Home).type_text("x");
        assert_eq!(app.text(Ids::Value), "kept", "the read-only field still refuses");
        assert!(named(&app, Role::TextInput, "Locked").read_only, "and is still read as read-only");
    }
}
