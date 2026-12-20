//! GPUI-Kit's core tests (`a11y.rs`, `date.rs`, `element_id.rs`,
//! `keymap/*`, `selection.rs`, `theme/*`), ported: the same names and the
//! same user-visible or API-visible behavior, through craft_ui's headless
//! window or its public API. See `tests/gpuikit/core.ledger` for the ones
//! that do not apply here or that craft_ui lacks.

use craft_ui::a11y::{A11yNode, Role};
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::*};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Save, Plain, Timezone, Off, One, Two, Value, Left, Right, Box }
impl Names<kind::Id> for Ids {}

fn t(s: &'static str) -> Text { Text::untranslated(s) }

fn nodes(app: &Harness, role: Role) -> Vec<A11yNode> {
    app.accessibility().into_iter().filter(|node| node.role == role).collect()
}

fn focused(app: &Harness) -> Option<String> {
    app.accessibility().into_iter().find(|node| node.focused).map(|node| node.name)
}

fn center(b: Bounds) -> Target<'static> { Target::Point(b.x + b.width / 2.0, b.y + b.height / 2.0) }

// --------------------------------------------------------------------- a11y

mod a11y {
    //! GPUI-Kit's `A11y` value is craft_ui's element semantics (`.role`,
    //! `.aria_label`, `.aria_value_text`); what reaches "the node" is the
    //! node `Harness::accessibility` gives. GPUI-Kit's debug assertions on
    //! a nameless control are craft_ui's audit (`Harness::audit`).
    use super::*;
    use craft_ui::a11y::audit::Rule;

    /// A window holding one element.
    macro_rules! one {
        ($element:expr) => { Harness::rx(300.0, 200.0, |_| rx::column().p_4().child($element).into()) };
    }

    fn findings(app: &Harness, rule: Rule) -> usize { app.audit().into_iter().filter(|f| f.rule == rule).count() }

    #[test]
    fn a_role_and_a_name_reach_the_node() {
        let app = one!(rx::div().id(Ids::Save).size_8().role(Role::Button).aria_label(t("Save")).focusable());
        let node = nodes(&app, Role::Button).into_iter().next().expect("a button node");
        assert_eq!(node.role, Role::Button);
        assert_eq!(node.name, "Save");
    }

    #[test]
    fn an_element_that_does_not_announce_has_no_node() {
        let app = one!(rx::div().id(Ids::Plain).size_8());
        assert!(app.exists(Ids::Plain), "the element is drawn");
        assert!(app.accessibility().is_empty(), "an element with no role is not in the tree at all: {:#?}", app.accessibility());
    }

    #[test]
    fn a_text_value_reaches_the_node() {
        let app = one!(rx::div().id(Ids::Timezone).size_8().role(Role::Combobox).aria_label(t("Timezone")).aria_value_text(|_| t("UTC")).focusable());
        let node = nodes(&app, Role::Combobox).into_iter().next().expect("a combo box node");
        assert_eq!(node.name, "Timezone", "the name is not the value");
        assert_eq!(node.value_text.as_deref(), Some("UTC"));
    }

    /// The three states a required name can be in, and only silence and
    /// blank are findings; a role named by what it contains needs none.
    #[test]
    fn a_required_name_is_absent_blank_or_given() {
        let silent = one!(rx::div().size_8().role(Role::Button).focusable());
        assert_eq!(findings(&silent, Rule::ButtonName), 1, "no name");
        let blank = one!(rx::div().size_8().role(Role::Button).aria_label(t("  ")).focusable());
        assert_eq!(findings(&blank, Rule::ButtonName), 1, "a blank name");
        let named = one!(rx::div().size_8().role(Role::Button).aria_label(t("Save")).focusable());
        assert_eq!(findings(&named, Rule::ButtonName), 0);
        let node = nodes(&named, Role::Button).remove(0);
        assert_eq!((node.role, node.name.as_str()), (Role::Button, "Save"));
        let region = one!(rx::div().size_8().role(Role::Region));
        assert!(region.audit().is_empty(), "a region needs no name: {:?}", region.audit());
        assert_eq!(Rule::unnamed(Role::Region), None);
    }

    /// GPUI-Kit panics in debug on a nameless button; craft_ui's audit
    /// reports it as axe's `button-name`.
    #[test]
    fn a_nameless_button_is_a_bug() {
        let app = Harness::rx(300.0, 200.0, |_| rx::column().child(rx::button().id(Ids::Save).size_8()).into());
        let found: Vec<_> = app.audit().into_iter().filter(|f| f.rule == Rule::ButtonName).collect();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].rule.id(), "button-name");
    }

    #[test]
    fn an_empty_name_is_no_name() {
        let app = Harness::rx(300.0, 200.0, |_| rx::column().child(Button::new(t("")).id(Ids::Save)).into());
        assert_eq!(findings(&app, Rule::ButtonName), 1, "{:?}", app.audit());
    }

    /// Declining focus (a disabled button) is a decision: it still
    /// announces its role and name.
    #[test]
    fn a_declined_control_still_announces() {
        let app = Harness::rx(300.0, 200.0, |_| rx::column().child(Button::new(t("Save")).id(Ids::Off).disabled(|_| true)).into());
        let node = nodes(&app, Role::Button).into_iter().next().expect("a declined button is still a node");
        assert_eq!((node.role, node.name.as_str()), (Role::Button, "Save"));
        assert!(!craft_ui::a11y::audit::tab_stop(&node), "and it is no tab stop");
    }
}

// --------------------------------------------------------------------- date

mod date {
    //! GPUI-Kit's `Date` is craft_ui's `intl::Date`: days since the epoch
    //! are `days_since(1970-01-01)`, a weekday is `Weekday as u8`, and names
    //! are ICU's for English.
    use craft_ui::intl::{self, Date, DatePart, Language, Weekday};
    use craft_ui::strings::MessageArg;

    fn date(y: i32, m: u8, d: u8) -> Date { Date::new(y, m, d).unwrap_or_else(|| panic!("{y}-{m}-{d} is a date")) }
    fn epoch() -> Date { date(1970, 1, 1) }
    fn to_days(d: Date) -> i64 { d.days_since(epoch()) }
    fn from_days(days: i64) -> Date { epoch().add_days(days as i32) }
    fn english(d: Date, part: DatePart) -> String { intl::date_part_in(&Language::english(), d, part) }

    /// craft_ui's months are a `Date`'s, so one out of range is no date
    /// rather than an empty name; in range, they are the English names.
    #[test]
    fn month_name_is_empty_out_of_range_and_never_panics() {
        assert_eq!(english(date(2026, 1, 1), DatePart::Month { short: false }), "January");
        assert_eq!(english(date(2026, 12, 1), DatePart::Month { short: false }), "December");
        assert!(Date::new(2026, 0, 1).is_none());
        assert!(Date::new(2026, 13, 1).is_none());
        assert!(Date::new(2026, u8::MAX, 1).is_none());
    }

    #[test]
    fn a_day_that_does_not_exist_is_not_a_date() {
        assert!(Date::new(2026, 2, 29).is_none());
        assert!(Date::new(2024, 2, 29).is_some());
        assert!(Date::new(2026, 13, 1).is_none());
        assert!(Date::new(2026, 0, 1).is_none());
        assert!(Date::new(2026, 4, 31).is_none());
        assert!(Date::new(2026, 1, 0).is_none());
    }

    #[test]
    fn leap_years_follow_the_gregorian_rule() {
        assert_eq!(Date::days_in_month(2000, 2), 29);
        assert_eq!(Date::days_in_month(1900, 2), 28);
        assert_eq!(Date::days_in_month(2024, 2), 29);
        assert_eq!(Date::days_in_month(2026, 2), 28);
    }

    #[test]
    fn the_epoch_is_a_thursday() {
        assert_eq!(to_days(epoch()), 0);
        assert_eq!(epoch().weekday(), Weekday::Thursday as u8);
    }

    #[test]
    fn known_weekdays() {
        assert_eq!(date(2026, 8, 20).weekday(), Weekday::Thursday as u8);
        assert_eq!(date(2000, 1, 1).weekday(), Weekday::Saturday as u8);
        assert_eq!(date(1900, 1, 1).weekday(), Weekday::Monday as u8);
    }

    /// Every day from 1800 to 2200, walked by hand, agrees with the day
    /// count both ways.
    #[test]
    fn round_trips_every_day_from_1800_to_2200() {
        let (mut y, mut m, mut d) = (1800, 1u8, 1u8);
        let mut days = to_days(date(1800, 1, 1));
        while y < 2200 {
            let expected = date(y, m, d);
            let actual = from_days(days);
            assert_eq!(actual, expected, "day {days} disagrees with the walk");
            assert_eq!(to_days(actual), days);
            d += 1;
            if d > Date::days_in_month(y, m) { d = 1; m += 1; }
            if m > 12 { m = 1; y += 1; }
            days += 1;
        }
    }

    #[test]
    fn days_before_the_epoch_are_negative() {
        assert_eq!(to_days(date(1969, 12, 31)), -1);
        assert_eq!(from_days(-1), date(1969, 12, 31));
    }

    #[test]
    fn add_months_clamps_and_does_not_round_trip() {
        assert_eq!(date(2026, 1, 31).add_months(1), date(2026, 2, 28));
        assert_eq!(date(2026, 1, 31).add_months(1).add_months(-1), date(2026, 1, 28));
        assert_eq!(date(2024, 1, 31).add_months(1), date(2024, 2, 29));
        assert_eq!(date(2026, 12, 15).add_months(1), date(2027, 1, 15));
    }

    #[test]
    fn add_months_across_year_zero_uses_euclidean_division() {
        assert_eq!(date(1, 1, 15).add_months(-13), date(-1, 12, 15));
        assert_eq!(date(-1, 12, 15).add_months(13), date(1, 1, 15));
    }

    /// English month and weekday names, and the ISO form a date takes as a
    /// message key. (GPUI-Kit's two-letter `min_name` has no counterpart:
    /// the calendar heads its columns with the short name.)
    #[test]
    fn names_are_the_english_defaults() {
        assert_eq!(english(date(2026, 8, 1), DatePart::Month { short: false }), "August");
        assert_eq!(english(date(2026, 12, 1), DatePart::Month { short: false }), "December");
        // 2026-08-19 is a Wednesday.
        assert_eq!(english(date(2026, 8, 19), DatePart::Weekday), "Wed");
        assert_eq!(date(2026, 8, 20).encode(), "2026-08-20");
    }

    #[test]
    fn ordering_is_chronological() {
        assert!(date(2026, 1, 31) < date(2026, 2, 1));
        assert!(date(2025, 12, 31) < date(2026, 1, 1));
        assert_eq!(date(2026, 8, 1), date(2026, 8, 20).first_of_month());
        let same_month = |a: Date, b: Date| a.first_of_month() == b.first_of_month();
        assert!(same_month(date(2026, 8, 1), date(2026, 8, 31)));
        assert!(!same_month(date(2026, 8, 1), date(2027, 8, 1)));
    }
}

// --------------------------------------------------------------- element id

mod element_id {
    //! GPUI-Kit derives an element's id from its entity or its parent's;
    //! craft_ui ids are typed paths (`Id::new(..).child(..)`) and a kit
    //! component's parts are named under its own id.
    use super::*;
    use craft_ui::name::{Id, Part};

    /// Two instances of one element (two text fields) are two elements:
    /// focus and typing reach one alone, and no id collides.
    #[test]
    fn for_entity_separates_two_instances() {
        let _ = craft_ui::debug::take_warnings();
        let mut app = Harness::rx(400.0, 300.0, |cx| {
            let (a, b) = (cx.input(String::new()), cx.input(String::new()));
            rx::column().gap_2()
                .child(TextInput::new(a).w(px(200.0)))
                .child(TextInput::new(b).w(px(200.0)))
                .child(rx::text(move |cx| Text::data(format!("{}|{}", cx[a], cx[b]))).id(Ids::Value))
                .into()
        });
        let fields = nodes(&app, Role::TextInput);
        assert_eq!(fields.len(), 2);
        assert_ne!(fields[0].id, fields[1].id);
        app.click(center(fields[1].bounds));
        app.type_text("two");
        app.click(center(fields[0].bounds));
        app.type_text("one");
        assert_eq!(app.text(Ids::Value), "one|two");
        assert!(!craft_ui::debug::take_warnings().iter().any(|w| w.contains("duplicate")));
    }

    #[test]
    fn scoped_parts_follow_their_parent() {
        let (left, right) = (Id::new(Ids::Left), Id::new(Ids::Right));
        assert_ne!(left.child(Part::Close), right.child(Part::Close));
        assert_ne!(left.child(Part::Close), left.child(Part::Content));
        assert_eq!(left.child(Part::Close), left.child(Part::Close));
        assert_ne!(left.child(Part::Close), left, "the part is a child of the parent id, not a replacement for it");
    }

    /// GPUI-Kit scans its source for elements minting a constant id; the
    /// behavior that guards is that two instances of a kit component never
    /// collide. Two of each, side by side under their own ids: no
    /// duplicate-id warning, and each one's parts are under its own id.
    #[test]
    fn no_element_mints_a_constant_id() {
        let _ = craft_ui::debug::take_warnings();
        let mut app = Harness::rx(800.0, 600.0, |cx| {
            let pick = cx.input(Some(1u8));
            let tab = cx.input(0u8);
            let on = cx.input(true);
            let open = cx.input(vec![0u8]);
            let instance = move |id: Ids| {
                rx::div().id(id)
                    .child(Alert::new(craft_ui::components::AlertVariant::Info, t("Note")).dismissible())
                    .child(Select::new(pick).items([0u8, 1]).label_with(|_, n: &u8| Text::data(format!("Number {n}"))))
                    .child(TabBar::new(tab).tab(0, t("One")).tab(1, t("Two")))
                    .child(Switch::new(on).label(t("Switch")))
                    .child(Accordion::new(open).section(0u8, t("Section"), |_| rx::div().h(px(20.0)).into()))
                    .child(DropdownMenu::new().trigger(Button::new(t("Actions"))).menu(|m| m.item(t("Rename"), |_| {})))
            };
            rx::row().child(instance(Ids::One)).child(instance(Ids::Two)).into()
        });
        assert!(app.within(Ids::One).exists("@Dismiss") && app.within(Ids::Two).exists("@Dismiss"));
        app.within(Ids::Two).click("Actions");
        assert!(app.exists(Id::new(Ids::Two).child(Part::Content)) && !app.exists(Id::new(Ids::One).child(Part::Content)));
        let warnings = craft_ui::debug::take_warnings();
        assert!(!warnings.iter().any(|w| w.contains("duplicate")), "{warnings:?}");
    }
}

// ------------------------------------------------------------------- keymap

mod keymap_extensions {
    //! GPUI-Kit's binding helpers are craft_ui's `keymap::bind`: a shortcut
    //! to a typed action.
    use super::*;
    use craft_ui::keymap;
    use craft_ui::shortcut;

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Test { TestAction, AnotherAction }
    impl Action for Test {}

    fn page(log: Rc<RefCell<Vec<Test>>>) -> Harness {
        Harness::rx(300.0, 200.0, move |_| {
            let (a, b) = (log.clone(), log.clone());
            rx::column()
                .on(Test::TestAction, move |_, _| a.borrow_mut().push(Test::TestAction))
                .on(Test::AnotherAction, move |_, _| b.borrow_mut().push(Test::AnotherAction))
                .child(Button::new(t("Field")).id(Ids::Save))
                .into()
        })
    }

    #[test]
    fn test_binding_builder() {
        keymap::reset();
        keymap::bind(shortcut!("mod-s"), Test::TestAction);
        keymap::bind(shortcut!("mod-z"), Test::AnotherAction);
        assert_eq!(keymap::shortcut_for(Test::TestAction), Some(shortcut!("mod-s")));
        assert_eq!(keymap::shortcut_for(Test::AnotherAction), Some(shortcut!("mod-z")));
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut app = page(log.clone());
        app.click(Ids::Save);
        app.press_shortcut(shortcut!("mod-s"));
        app.press_shortcut(shortcut!("mod-z"));
        assert_eq!(*log.borrow(), [Test::TestAction, Test::AnotherAction], "two bindings, each running its own action");
        keymap::reset();
    }

    #[test]
    fn test_create_bindings() {
        keymap::reset();
        for shortcut in [shortcut!("mod-s"), shortcut!("mod-z"), shortcut!("mod-y")] {
            keymap::bind(shortcut, Test::TestAction);
        }
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut app = page(log.clone());
        app.click(Ids::Save);
        for shortcut in [shortcut!("mod-s"), shortcut!("mod-z"), shortcut!("mod-y")] {
            app.press_shortcut(shortcut);
        }
        assert_eq!(log.borrow().len(), 3, "three bindings of one action");
        assert_eq!(keymap::shortcut_for(Test::TestAction), Some(shortcut!("mod-y")), "the newest is the one shown");
        keymap::reset();
    }

    #[test]
    fn test_bind() {
        keymap::reset();
        keymap::bind(shortcut!("mod-s"), Test::TestAction);
        assert_eq!(keymap::shortcut_for(Test::TestAction), Some(shortcut!("mod-s")));
        keymap::reset();
        assert_eq!(keymap::shortcut_for(Test::TestAction), None);
    }
}

mod keymap_mod {
    //! A context is a subtree: keys bound on an element apply while focus
    //! is inside it.
    use super::*;
    use craft_ui::keymap;
    use craft_ui::shortcut;

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Edit { Save, Cut }
    impl Action for Edit {}

    /// A global binding answers in every context; a context's own binding
    /// only inside it.
    #[test]
    fn test_find_action() {
        keymap::reset();
        keymap::bind(shortcut!("mod-s"), Edit::Save);
        let log = Rc::new(RefCell::new(Vec::new()));
        let l = log.clone();
        let mut app = Harness::rx(400.0, 300.0, move |_| {
            let (a, b) = (l.clone(), l.clone());
            rx::column()
                .on(Edit::Save, move |_, _| a.borrow_mut().push("save"))
                .on(Edit::Cut, move |_, _| b.borrow_mut().push("cut"))
                .child(rx::column().shortcut(shortcut!("mod-x"), Edit::Cut).child(Button::new(t("Editor"))))
                .child(rx::column().child(Button::new(t("Menu"))))
                .child(Button::new(t("Outside")))
                .into()
        });
        let run = |app: &mut Harness, at: &'static str, key: craft_ui::keymap::Shortcut| {
            log.borrow_mut().clear();
            app.click(at);
            app.press_shortcut(key);
            log.borrow().clone()
        };
        assert_eq!(run(&mut app, "Outside", shortcut!("mod-s")), ["save"]);
        assert_eq!(run(&mut app, "Editor", shortcut!("mod-s")), ["save"], "a global binding answers in a context");
        assert_eq!(run(&mut app, "Editor", shortcut!("mod-x")), ["cut"]);
        assert!(run(&mut app, "Outside", shortcut!("mod-x")).is_empty(), "outside the context its binding is not found");
        assert!(run(&mut app, "Menu", shortcut!("mod-x")).is_empty(), "nor in another context");
        keymap::reset();
    }
}

// ---------------------------------------------------------------- selection

mod selection {
    //! GPUI-Kit's `SelectionModel` is shared arithmetic; craft_ui's
    //! counterparts are the controls that use it: a menu wraps its
    //! highlight, a table clamps its selected row, and a table's checked
    //! rows give its heading's checkbox.
    use super::*;

    #[derive(Clone, PartialEq, Debug)]
    struct Repo { name: String }

    fn table(rows: u32, checked: Option<Vec<u32>>) -> Harness {
        Harness::rx(600.0, 600.0, move |cx| {
            let picked = cx.input(checked.clone().unwrap_or_default());
            let data = cx.keyed::<u32, Repo>();
            for i in 1..=rows { cx.insert(data, i, Repo { name: format!("repo-{i}") }); }
            let mut table = Table::new(data).label(t("Repos")).column(|c| c.text(t("Name"), |_, r: &Repo| Text::data(r.name.clone())).width(px(200.0)));
            if checked.is_some() { table = table.checked(picked); }
            rx::column().size_full().child(rx::div().h(px(400.0)).w(px(600.0)).child(table)).into()
        })
    }

    /// The rows marked selected, by their cell's text.
    fn selected(app: &Harness) -> Vec<String> {
        let all = app.accessibility();
        all.iter().filter(|n| n.role == Role::Row && n.selected == Some(true))
            .map(|row| all.iter().filter(|n| n.role == Role::Cell && n.parent == Some(row.id)).map(|n| n.name.clone()).collect::<Vec<_>>().join(" "))
            .collect()
    }

    fn menu() -> Harness {
        let mut app = Harness::rx(600.0, 400.0, |_| {
            ContextMenu::new().id(Ids::Box)
                .menu(|m| m.item(t("Copy"), |_| {}).item(t("Paste"), |_| {}).item(t("Delete"), |_| {}))
                .child(rx::div().w(px(300.0)).h(px(300.0)))
                .into()
        });
        app.right_click((40.0, 40.0));
        app
    }

    /// With nothing highlighted, Up enters at the bottom (Down at the top:
    /// a fresh menu starts there); a menu with nothing to highlight
    /// highlights nothing.
    #[test]
    fn wrap_index_enters_from_the_near_end_and_is_empty_on_nothing() {
        let app = menu();
        assert_eq!(focused(&app).as_deref(), Some("Copy"), "forward enters at the top");
        let mut app = menu();
        app.press(Key::Up);
        assert_eq!(focused(&app).as_deref(), Some("Delete"), "backward enters at the bottom");
        let mut empty = Harness::rx(600.0, 400.0, |_| {
            ContextMenu::new().id(Ids::Box).menu(|m| m.disabled_item(t("Copy"))).child(rx::div().w(px(300.0)).h(px(300.0))).into()
        });
        empty.right_click((40.0, 40.0));
        for key in [Key::Down, Key::Up] {
            empty.press(key);
            assert!(!nodes(&empty, Role::MenuItem).iter().any(|n| n.focused), "an empty list highlights nothing");
        }
    }

    #[test]
    fn clamp_index_holds_at_both_ends() {
        let mut app = table(3, None);
        app.click("repo-2");
        app.press(Key::Down);
        assert_eq!(selected(&app), ["repo-3"]);
        app.press(Key::Down);
        assert_eq!(selected(&app), ["repo-3"], "the last row holds");
        app.click("repo-1");
        app.press(Key::Up);
        assert_eq!(selected(&app), ["repo-1"], "the first row holds");
    }

    #[test]
    fn single_select_replaces() {
        let mut app = table(3, None);
        app.click("repo-1");
        app.click("repo-3");
        assert_eq!(selected(&app), ["repo-3"], "single-select replaces, not adds");
    }

    #[test]
    fn single_toggle_does_not_deselect_by_reclicking() {
        let mut app = table(3, None);
        app.click("repo-2");
        assert_eq!(selected(&app), ["repo-2"]);
        app.click("repo-2");
        assert_eq!(selected(&app), ["repo-2"], "re-clicking the selected row leaves it selected");
    }

    /// A popup's highlight wraps at the ends; a persistent list's
    /// selection clamps. The same key, from the last row, both ways.
    #[test]
    fn move_highlight_wraps_or_clamps_by_policy() {
        let mut popup = menu();
        popup.press(Key::End);
        popup.press(Key::Down);
        assert_eq!(focused(&popup).as_deref(), Some("Copy"), "a chooser wraps");
        let mut list = table(3, None);
        list.click("repo-3");
        list.press(Key::Down);
        assert_eq!(selected(&list), ["repo-3"], "a persistent list clamps");
    }

    /// A checked key the rows no longer hold (5 of a list of 3) does not
    /// count toward "all".
    #[test]
    fn check_state_ignores_indices_a_shrunk_list_left_behind() {
        let all = |app: &Harness| app.accessibility().into_iter().find(|n| n.name == "Select all rows").expect("the heading's checkbox");
        let mixed = |app: &Harness| format!("{:?}", app.paint().ops).contains(craft_ui::components::IconName::Minus.path());
        let app = table(3, Some(vec![1, 2, 5]));
        assert_eq!(all(&app).checked, Some(false), "the stale key 5 does not count toward 'all of 3'");
        assert!(mixed(&app), "some are checked: mixed");
        let app = table(3, Some(vec![1, 2, 3, 5]));
        assert_eq!(all(&app).checked, Some(true));
    }
}

// -------------------------------------------------------------------- theme

mod theme_control {
    //! GPUI-Kit's control rungs are craft_ui's `components::Size`.
    use super::*;
    use craft_ui::components::Size;

    const SIZES: [Size; 4] = [Size::XSmall, Size::Small, Size::Medium, Size::Large];

    /// The line box plus a 1px border on each side fits inside the rung.
    #[test]
    fn the_line_box_fits_inside_the_rung() {
        for size in SIZES {
            let (_, line) = size.text();
            assert!(line + 2.0 <= size.height(), "{size:?}: a {line}px line box plus 2px of border does not fit in {}px", size.height());
        }
    }

    #[test]
    fn ink_is_smaller_than_the_box_it_fills() {
        for size in SIZES {
            assert!(size.indicator() < size.height(), "{size:?}: indicator {} is not smaller than {}", size.indicator(), size.height());
            assert!(size.icon() < size.height(), "{size:?}: icon {} is not smaller than {}", size.icon(), size.height());
        }
    }

    /// A switch's thumb, drawn, lies inside its track, which is wider than
    /// it is tall.
    #[test]
    fn the_thumb_fits_inside_its_track() {
        use craft_ui::render::PaintOp;
        for size in SIZES {
            let app = Harness::rx(300.0, 200.0, move |cx| {
                let on = cx.input(true);
                rx::row().items_start().child(rx::div().id(Ids::Box).child(Switch::new(on).with_size(size))).into()
            });
            let quads: Vec<Bounds> = app.paint_of(Ids::Box).ops.iter().filter_map(|op| match op {
                PaintOp::Quad { bounds, background: Some(_), .. } => Some(*bounds),
                _ => None,
            }).collect();
            let track = quads.iter().copied().filter(|b| b.width > b.height).fold(None::<Bounds>, |best, b| match best { Some(x) if x.width >= b.width => Some(x), _ => Some(b) }).unwrap_or_else(|| panic!("{size:?}: no track in {quads:?}"));
            let thumb = quads.iter().copied().find(|b| (b.width - b.height).abs() < 0.5 && b.width < track.height + 0.01).unwrap_or_else(|| panic!("{size:?}: no thumb in {quads:?}"));
            assert!(thumb.x >= track.x && thumb.y >= track.y && thumb.x + thumb.width <= track.x + track.width && thumb.y + thumb.height <= track.y + track.height,
                "{size:?}: thumb {thumb:?} does not fit the track {track:?}");
            assert!(track.width > track.height, "{size:?}: a track that is not wider than it is tall has nowhere to slide the thumb");
        }
    }

    #[test]
    fn multiline_text_gets_a_looser_line_box() {
        for size in SIZES {
            let (text, line) = size.text();
            assert!(line > text, "{size:?}: wrapped lines would collide");
        }
        // Drawn: three lines of 14px text take more than 3 x 14px.
        let app = Harness::rx(400.0, 300.0, |cx| {
            let text = cx.input(String::new());
            rx::column().items_start().child(rx::div().id(Ids::Box).child(TextInput::new(text).multiline(3).w(px(200.0)))).into()
        });
        assert!(app.bounds(Ids::Box).height > 3.0 * 14.0, "a three-line field is {}px", app.bounds(Ids::Box).height);
    }

    #[test]
    fn medium_is_the_default_rung() {
        assert_eq!(Size::default(), Size::Medium);
        assert_eq!(Size::ALL.len(), 4);
    }
}

mod theme_mod {
    use craft_ui::style::{Rgba, rgb};
    use craft_ui::theme::{ColorToken, Theme, ThemeEdit};

    fn built_in() -> [(&'static str, Theme); 3] { [("light", Theme::light()), ("dark", Theme::dark()), ("wireframe", Theme::wireframe())] }

    /// Every token a theme is given is the one it answers with: none falls
    /// back to a derived value.
    #[test]
    fn from_themeable_is_lossless() {
        let given = |i: usize| rgb(0x010203 * (i as u32 + 1) & 0xffffff);
        let theme = ColorToken::ALL.into_iter().enumerate().fold(Theme::dark(), |theme, (i, token)| theme.with(token, given(i)));
        for (i, token) in ColorToken::ALL.into_iter().enumerate() {
            assert_eq!(theme.color(token), given(i), "`{token:?}` did not survive");
        }
    }

    /// An edit that changes nothing gives back the same theme, scales and
    /// all.
    #[test]
    fn snapshotting_a_theme_changes_nothing() {
        for (name, theme) in built_in() {
            assert_eq!(ThemeEdit::new().apply(&theme), theme, "{name} changed when it was snapshotted");
            assert_eq!(theme.clone(), theme);
        }
    }

    /// With nothing set, the window's theme is the light one.
    #[test]
    fn test_default_theme() {
        let theme = craft_ui::theme::theme();
        assert_eq!(theme.name, "Default Light");
        assert!(!theme.dark);
        assert_eq!(*theme, Theme::light());
    }

    /// A theme from one color: what sits on or beside it is derived.
    #[test]
    fn test_minimal_theme() {
        let accent = rgb(0x0066cc);
        let theme = Theme::dark().with_accent(accent);
        assert_eq!(theme.color(ColorToken::Primary), accent);
        assert!(theme.color(ColorToken::Ring).contrast_ratio(theme.color(ColorToken::Muted)) >= 3.0);
        let visible_accent = rgb(0x0077dd);
        assert_eq!(Theme::dark().with_accent(visible_accent).color(ColorToken::Ring), visible_accent);
        assert!(theme.color(ColorToken::PrimaryForeground).contrast_ratio(accent) >= 4.5);
    }

    #[test]
    fn destructive_text_clears_wcag_aa_on_every_built_in_theme() {
        for (name, theme) in built_in() {
            let ratio = theme.color(ColorToken::DangerForeground).contrast_ratio(theme.color(ColorToken::Danger));
            assert!(ratio >= 4.5, "{name}: destructive text is {ratio:.2}:1 on its own fill, under WCAG AA");
        }
    }

    /// The text craft_ui picks for a fill (`contrast_color`, and a derived
    /// accent's foreground) is the better of black and white, by
    /// luminance.
    #[test]
    fn destructive_text_is_the_better_of_black_and_white() {
        // Gruvbox Dark's red, the fill GPUI-Kit's HSL rule got wrong.
        let fills = [rgb(0xfb4934), rgb(0xff0000), rgb(0x00ffff), rgb(0x1e3a8a), rgb(0xfde68a), rgb(0x777777)];
        for (name, theme) in built_in() {
            for fill in fills.into_iter().chain([theme.color(ColorToken::Danger)]) {
                let best = fill.contrast_ratio(Rgba::BLACK).max(fill.contrast_ratio(Rgba::WHITE));
                let chosen = craft_ui::style::contrast_color(fill).resolve(&theme).contrast_ratio(fill);
                assert!((chosen - best).abs() < 0.001, "{name}: chose {chosen:.2}:1 on {} when {best:.2}:1 was available", fill.hex());
                let derived = theme.with_accent(fill).color(ColorToken::PrimaryForeground).contrast_ratio(fill);
                assert!((derived - best).abs() < 0.001, "{name}: an accent of {} got {derived:.2}:1 when {best:.2}:1 was available", fill.hex());
            }
        }
    }

    #[test]
    fn luminance_and_hsl_lightness_are_different_quantities() {
        let (red, cyan) = (rgb(0xff0000), rgb(0x00ffff));
        let hsl_l = |c: Rgba| (c.r.max(c.g).max(c.b) + c.r.min(c.g).min(c.b)) / 2.0;
        assert_eq!(hsl_l(red), hsl_l(cyan), "the premise: equal HSL lightness");
        assert!(cyan.luminance() > red.luminance() * 3.0, "cyan {:.3} is not far brighter than red {:.3}", cyan.luminance(), red.luminance());
    }

    #[test]
    fn test_hex_parsing() {
        let white = Rgba::parse_hex("#ffffff").expect("white");
        assert_eq!(white, Rgba::WHITE);
        assert_eq!(white.luminance(), 1.0);
        let black = Rgba::parse_hex("#000000").expect("black");
        assert_eq!(black.luminance(), 0.0);
    }
}
