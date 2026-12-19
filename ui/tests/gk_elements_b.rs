//! GPUI-Kit's `elements/select.rs`, `elements/combobox.rs` and
//! `elements/command.rs` tests, ported: the same names and the same
//! user-visible behavior, driven through craft_ui's headless window.
//!
//! Where GPUI-Kit reads its element state (`highlighted`, `selected`,
//! `visible`), these read what assistive technology is told: the options
//! shown, which one is focused or selected, the combo box's value and
//! whether it is expanded.

use craft_ui::a11y::{A11yNode, Role};
use craft_ui::prelude::Key;
use craft_ui::prelude::*;
use craft_ui::rx::components::*;
use std::cell::RefCell;
use std::rc::Rc;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Fruit,
    After,
    Value,
    Palette,
    Commands,
}

impl Names<kind::Id> for Ids {}

fn nodes(app: &Harness, role: Role) -> Vec<A11yNode> {
    app.accessibility().into_iter().filter(|node| node.role == role).collect()
}

fn node(app: &Harness, role: Role) -> A11yNode {
    nodes(app, role).into_iter().next().unwrap_or_else(|| panic!("no {role:?} in {:#?}", app.accessibility()))
}

/// The focused node's name.
fn focused(app: &Harness) -> Option<String> {
    app.accessibility().into_iter().find(|node| node.focused).map(|node| node.name)
}

/// The options shown, by name.
fn options(app: &Harness) -> Vec<String> {
    nodes(app, Role::Option).into_iter().map(|o| o.name).collect()
}

/// The options marked selected, by name.
fn selected(app: &Harness) -> Vec<String> {
    nodes(app, Role::Option).into_iter().filter(|o| o.selected == Some(true)).map(|o| o.name).collect()
}

/// Whether the combo box says its popup is open.
fn open(app: &Harness) -> bool {
    node(app, Role::Combobox).expanded == Some(true)
}

/// The value shown under `Ids::Value` (`{:?}` of the app's cell).
fn shown(app: &Harness) -> String {
    app.text(Ids::Value)
}

fn ctrl() -> Modifiers {
    Modifiers { control: true, ..Modifiers::default() }
}

mod select {
    //! GPUI-Kit's `Select` is craft_ui's `Select`. Its highlight is the
    //! focused option: the popup moves focus between its rows (a roving
    //! focus) where GPUI-Kit declares an active descendant.
    use super::*;

    /// `Option 0` .. `Option {n-1}`, as GPUI-Kit's `open_select` names them.
    fn numbered(n: usize) -> Vec<&'static str> {
        (0..n).map(|i| &*Box::leak(format!("Option {i}").into_boxed_str())).collect()
    }

    /// A select named "Test select" over `labels` holding `initial`, `top`
    /// pixels down a `width` x `height` window, then an After button.
    fn select_in(width: f32, height: f32, top: f32, labels: Vec<&'static str>, initial: Option<usize>, disabled: bool) -> Harness {
        let chosen = initial.map(|i| labels[i]);
        Harness::rx(width, height, move |cx| {
            let value = cx.input(chosen);
            column()
                .child(div().h(px(top)).flex_shrink_0())
                // With no items a select does not open unless it shows its emptiness.
                .child({
                    let select = Select::new(value).id(Ids::Fruit).items(labels.clone()).accessibility_label(Text::untranslated("Test select")).placeholder(Text::untranslated("Pick one")).disabled(move |_| disabled);
                    if labels.is_empty() { select.allows_empty() } else { select }
                })
                .child(Button::new(Text::untranslated("After")).id(Ids::After))
                .child(text(move |cx| Text::data(format!("{:?}", cx[value]))).id(Ids::Value))
                .into()
        })
    }

    /// GPUI-Kit's `open_select`: a 320 x 800 window, the select 40px down,
    /// opened by a click on its trigger.
    fn opened(labels: Vec<&'static str>, initial: Option<usize>) -> Harness {
        let mut app = select_in(320.0, 800.0, 40.0, labels, initial, false);
        app.click(Ids::Fruit);
        assert!(open(&app));
        app
    }

    #[test]
    fn the_highlight_starts_on_the_chosen_row_or_the_first_one() {
        let app = opened(numbered(4), Some(2));
        assert_eq!(focused(&app).as_deref(), Some("Option 2"), "an open popup starts the keyboard on the value the control holds");
        let app = opened(numbered(4), None);
        assert_eq!(focused(&app).as_deref(), Some("Option 0"), "with nothing chosen there is still somewhere for the keyboard to be");
    }

    #[test]
    fn an_arrow_key_moves_the_highlight_and_chooses_nothing() {
        let mut app = opened(numbered(4), Some(1));
        app.press(Key::Down);
        assert_eq!(focused(&app).as_deref(), Some("Option 2"));
        app.press(Key::Up);
        app.press(Key::Up);
        assert_eq!(focused(&app).as_deref(), Some("Option 0"));
        assert!(open(&app), "arrows do not close");
        assert_eq!(shown(&app), "Some(\"Option 1\")", "moving the highlight changed the control's value");
    }

    #[test]
    fn the_highlight_wraps_at_both_ends() {
        let mut app = opened(numbered(3), Some(0));
        app.press(Key::Up);
        assert_eq!(focused(&app).as_deref(), Some("Option 2"), "up from the first row wraps to the last");
        app.press(Key::Down);
        assert_eq!(focused(&app).as_deref(), Some("Option 0"), "down from the last row wraps to the first");
    }

    #[test]
    fn home_and_end_jump_to_the_ends() {
        let mut app = opened(numbered(5), Some(2));
        app.press(Key::End);
        assert_eq!(focused(&app).as_deref(), Some("Option 4"));
        app.press(Key::Home);
        assert_eq!(focused(&app).as_deref(), Some("Option 0"));
        assert!(open(&app));
    }

    #[test]
    fn enter_chooses_the_highlighted_row_and_closes() {
        let mut app = opened(numbered(4), Some(0));
        app.press(Key::Down);
        app.press(Key::Down);
        app.press(Key::Enter);
        assert_eq!(shown(&app), "Some(\"Option 2\")");
        assert!(!open(&app), "Enter closes the popup");
    }

    #[test]
    fn escape_closes_without_choosing_and_gives_the_trigger_its_focus_back() {
        let mut app = opened(numbered(3), Some(1));
        app.press(Key::Down);
        app.press(Key::Escape);
        assert!(!open(&app), "Escape closes");
        assert_eq!(shown(&app), "Some(\"Option 1\")", "Escape left the highlight where it was and the value alone");
        assert!(node(&app, Role::Combobox).focused, "the trigger has its focus back");
        app.press(Key::Enter);
        assert!(open(&app), "Enter reopened nothing, so Escape did not give the trigger its focus back");
    }

    #[test]
    fn tab_closes_the_popup_on_its_way_past() {
        let mut app = opened(numbered(3), Some(1));
        app.press(Key::Tab);
        assert!(!open(&app), "Tab moved focus and left an orphaned popup behind it");
        assert_eq!(shown(&app), "Some(\"Option 1\")", "Tab is not a way of choosing");
    }

    #[test]
    fn exactly_one_row_claims_the_active_descendant() {
        let mut app = opened(numbered(4), Some(1));
        app.press(Key::Down);
        let claiming: Vec<String> = nodes(&app, Role::Option).into_iter().filter(|o| o.focused).map(|o| o.name).collect();
        assert_eq!(claiming, ["Option 2"], "the highlighted row, and only it, has the keyboard");
        assert_eq!(selected(&app), ["Option 1"], "the choice stayed on row 1 while the highlight moved to row 2");
    }

    #[test]
    fn an_empty_listbox_answers_every_key_by_doing_nothing() {
        let mut app = opened(Vec::new(), None);
        for (name, key) in [("down", Key::Down), ("up", Key::Up), ("home", Key::Home), ("end", Key::End), ("enter", Key::Enter), ("space", Key::Space), ("a", Key::Char('a'))] {
            app.press(key);
            assert!(open(&app), "{name} closed a popup that had nothing to choose");
            assert!(options(&app).is_empty());
            assert_eq!(nodes(&app, Role::Option).iter().filter(|o| o.focused).count(), 0);
            assert_eq!(shown(&app), "None");
        }
        app.press(Key::Escape);
        assert!(!open(&app), "Escape closes an empty popup — there is always a way out");
    }

    #[test]
    fn the_trigger_announces_a_named_combo_box_valued_by_its_choice() {
        let app = opened(numbered(3), Some(1));
        let combo = node(&app, Role::Combobox);
        assert_eq!(combo.name, "Test select");
        assert_eq!(combo.value_text.as_deref(), Some("Option 1"), "a select's visible text is its value, not its name");
        assert_eq!(combo.expanded, Some(true), "the popup is open");
    }

    #[test]
    fn an_unchosen_select_reports_no_value() {
        let app = select_in(320.0, 800.0, 40.0, vec!["Option 0", "Option 1"], None, false);
        let combo = node(&app, Role::Combobox);
        assert_eq!(combo.name, "Test select");
        assert_eq!(combo.value_text.as_deref().unwrap_or(""), "", "the placeholder is not a value");
        assert_eq!(combo.expanded, Some(false));
        assert!(app.exists("Pick one"), "the placeholder is shown, not announced as the value");
    }

    #[test]
    fn the_trigger_takes_keyboard_focus() {
        let mut app = select_in(320.0, 800.0, 40.0, vec!["Option 0"], None, false);
        assert!(node(&app, Role::Combobox).focusable);
        app.press(Key::Tab);
        assert!(node(&app, Role::Combobox).focused, "Tab reaches the trigger");
        app.press(Key::Enter);
        assert!(open(&app), "and Enter opens the popup");

        let mut off = select_in(320.0, 800.0, 40.0, vec!["Option 0"], None, true);
        let combo = node(&off, Role::Combobox);
        assert!(combo.disabled, "a disabled select says why it is out of the tab order");
        off.press(Key::Tab);
        assert_eq!(focused(&off).as_deref(), Some("After"), "a disabled select leaves the tab order");
    }

    #[test]
    fn a_popup_opened_at_the_bottom_of_the_window_stays_inside_it() {
        let (height, top) = (240.0, 120.0);
        let mut app = select_in(320.0, height, top, numbered(5), Some(0), false);
        app.click(Ids::Fruit);
        let popup = node(&app, Role::Listbox).bounds;
        assert!(popup.height < height, "the popup is {} tall in a {height}-tall window, so this test measures nothing", popup.height);
        assert!(popup.y + popup.height <= height + 0.5, "the popup spans {} to {} in a {height}-tall window", popup.y, popup.y + popup.height);
        assert!(popup.y >= -0.5, "the popup starts {} above the window", -popup.y);
    }

    #[test]
    fn a_popup_hangs_one_gap_below_its_trigger() {
        let app = opened(numbered(3), Some(0));
        let trigger = node(&app, Role::Combobox).bounds;
        let popup = node(&app, Role::Listbox).bounds;
        let gap = popup.y - (trigger.y + trigger.height);
        assert!((gap - 4.0).abs() <= 1.0, "the popup hangs {gap} below the trigger, expected 4");
    }

    #[test]
    fn an_unselected_select_marks_no_row_and_a_selected_one_marks_its_own() {
        let app = opened(numbered(3), None);
        assert!(selected(&app).is_empty(), "a select with no value marked a row anyway");
        let app = opened(numbered(3), Some(2));
        assert_eq!(selected(&app), ["Option 2"], "a select holding the third option marked the wrong row");
    }
}

mod combobox {
    //! GPUI-Kit's `Combobox` is craft_ui's `Combobox`: a text field that
    //! filters a list into an `Option<T>`.
    use super::*;

    const FRUIT: [&str; 4] = ["Apple", "Apricot", "Banana", "Cherry"];

    /// A combobox named "Fruit" over `FRUIT` holding `initial`, then an
    /// After button to blur to; the value shows under `Ids::Value`.
    fn combobox(initial: Option<usize>, configure: impl for<'b> FnOnce(Combobox<'b, &'static str>) -> Combobox<'b, &'static str> + 'static) -> Harness {
        Harness::rx(400.0, 300.0, move |cx| {
            let value = cx.input(initial.map(|i| FRUIT[i]));
            column().p_4().gap_2()
                .child(configure(Combobox::new(value).id(Ids::Fruit).items(FRUIT.to_vec()).placeholder(Text::untranslated("Fruit"))))
                .child(Button::new(Text::untranslated("After")).id(Ids::After))
                .child(text(move |cx| Text::data(format!("{:?}", cx[value]))).id(Ids::Value))
                .into()
        })
    }

    /// What the field shows.
    fn field(app: &Harness) -> String {
        node(app, Role::Combobox).value_text.unwrap_or_default()
    }

    /// Focuses the field and replaces its text with `text`.
    fn type_into(app: &mut Harness, text: &str) {
        if !node(app, Role::Combobox).focused {
            app.press(Key::Tab);
        }
        app.press_with(Key::Char('a'), ctrl());
        app.type_text(text);
    }

    fn chevron() -> craft_ui::app::RoleTarget<'static> {
        Role::Button.named(craft_ui::strings::KitMessage::ShowOptions)
    }

    /// Focus leaves for the After button.
    fn blur(app: &mut Harness) {
        app.press(Key::Tab);
        assert_eq!(focused(app).as_deref(), Some("After"));
    }

    #[test]
    fn clicking_the_chevron_opens_the_popup() {
        let mut app = combobox(Some(0), |c| c);
        assert!(!open(&app));
        app.click(chevron());
        assert!(open(&app), "clicking the chevron did not open the popup");
        assert_eq!(options(&app), FRUIT);
    }

    #[test]
    fn clicking_the_chevron_again_closes_the_popup() {
        let mut app = combobox(Some(0), |c| c);
        app.click(chevron());
        assert!(open(&app));
        app.click(chevron());
        assert!(!open(&app), "a second press on the chevron left the popup open");
    }

    #[test]
    fn clicking_the_chevron_of_a_disabled_combobox_does_nothing() {
        let mut app = combobox(Some(0), |c| c.disabled(|_| true));
        app.click(chevron());
        assert!(!open(&app));
    }

    #[test]
    fn a_row_index_under_a_filter_is_not_an_option_index() {
        let mut app = combobox(None, |c| c);
        type_into(&mut app, "an");
        assert_eq!(options(&app), ["Banana"], "\"an\" matches only Banana, the third option");
        app.click(Role::Option.labeled("Banana"));
        assert_eq!(shown(&app), "Some(\"Banana\")");
        assert_eq!(field(&app), "Banana");
    }

    #[test]
    fn typing_clears_the_value() {
        let mut app = combobox(Some(0), |c| c);
        assert_eq!(shown(&app), "Some(\"Apple\")");
        assert_eq!(field(&app), "Apple");
        type_into(&mut app, "Ap");
        assert_eq!(shown(&app), "None", "typing must clear the value");
        assert!(open(&app), "typing opens the popup");
        assert_eq!(options(&app), ["Apple", "Apricot"]);
    }

    #[test]
    fn blur_reverts_to_the_value_which_typing_cleared() {
        let mut app = combobox(Some(0), |c| c);
        type_into(&mut app, "nonsense");
        blur(&mut app);
        assert_eq!(field(&app), "");
        assert!(!open(&app));
    }

    #[test]
    fn blur_leaves_a_committed_value_alone() {
        let mut app = combobox(Some(0), |c| c);
        app.click(chevron());
        app.click(Role::Option.labeled("Banana"));
        blur(&mut app);
        assert_eq!(field(&app), "Banana");
        assert_eq!(shown(&app), "Some(\"Banana\")");
    }

    #[test]
    fn a_committed_value_survives_the_effect_flush() {
        let mut app = combobox(None, |c| c);
        type_into(&mut app, "an");
        assert_eq!(options(&app), ["Banana"], "\"an\" matches only Banana");
        app.press(Key::Enter);
        app.advance(0.0);
        app.advance(16.0);
        assert_eq!(shown(&app), "Some(\"Banana\")", "the committed value must survive the effect flush");
        assert_eq!(field(&app), "Banana");
        assert!(!open(&app), "committing must not reopen the popup after the flush");
    }

    #[test]
    fn blur_revert_stays_closed_across_the_flush() {
        let mut app = combobox(Some(0), |c| c);
        type_into(&mut app, "nonsense");
        blur(&mut app);
        app.advance(0.0);
        app.advance(16.0);
        assert!(!open(&app), "reverting on blur must not reopen the popup after the flush");
        assert_eq!(field(&app), "");
    }

    #[test]
    fn blur_reverts_to_empty_with_no_value() {
        let mut app = combobox(None, |c| c);
        type_into(&mut app, "nonsense");
        blur(&mut app);
        assert_eq!(field(&app), "");
    }

    #[test]
    fn keep_leaves_unmatched_text_alone() {
        let mut app = combobox(None, |c| c.keep_unmatched_text());
        type_into(&mut app, "nonsense");
        blur(&mut app);
        assert_eq!(field(&app), "nonsense");
        assert_eq!(shown(&app), "None");
    }

    #[test]
    fn create_hands_the_text_to_the_handler() {
        let seen: Rc<RefCell<Vec<String>>> = Default::default();
        let s = seen.clone();
        let mut app = combobox(None, move |c| c.on_create(move |_, text| s.borrow_mut().push(text)));
        type_into(&mut app, "Durian");
        blur(&mut app);
        assert_eq!(*seen.borrow(), ["Durian"]);
    }

    #[test]
    fn the_default_filter_is_a_case_insensitive_substring() {
        let mut app = combobox(None, |c| c);
        type_into(&mut app, "AP");
        assert_eq!(options(&app), ["Apple", "Apricot"]);
        type_into(&mut app, "rr");
        assert_eq!(field(&app), "rr", "the new query replaces the old one");
        assert_eq!(options(&app), ["Cherry"]);
        app.press(Key::Backspace);
        app.press(Key::Backspace);
        app.click(chevron());
        if !open(&app) { app.click(chevron()); }
        assert_eq!(options(&app).len(), 4, "an empty query keeps every option");
    }

    /// The field keeps keyboard focus and owns the active descendant. The
    /// highlighted row is its target.
    #[test]
    fn no_row_claims_active_descendant() {
        let mut app = combobox(None, |c| c);
        type_into(&mut app, "a");
        assert!(!selected(&app).is_empty(), "a row is highlighted");
        let options = nodes(&app, Role::Option);
        assert!(options.iter().all(|o| !o.focused && o.active_descendant.is_none()), "the rows leave keyboard focus and active-descendant ownership to the field");
        let field = node(&app, Role::Combobox);
        assert!(field.focused, "the field keeps the keyboard");
        let highlighted = options.iter().find(|o| o.selected == Some(true)).expect("a highlighted option");
        assert_eq!(field.active_descendant, Some(highlighted.id));
    }
}

mod command {
    //! GPUI-Kit's `Command` is craft_ui's `CommandPalette`, built on `List`.
    use super::*;

    /// GPUI-Kit's `items()`: Open File (keyword "edit"), Save (disabled),
    /// Save As (subtitle "write a copy"), Quit; each run logs its label.
    fn palette(log: Rc<RefCell<Vec<&'static str>>>) -> Harness {
        Harness::rx(700.0, 600.0, move |cx| {
            let open = cx.input(false);
            let run = |name: &'static str| { let log = log.clone(); move |_: &mut Ui<'_>| log.borrow_mut().push(name) };
            column()
                .child(Button::new(Text::untranslated("Commands")).id(Ids::Palette).on_click(move |cx| cx[open] = true))
                .child(CommandPalette::new(open).id(Ids::Commands).commands([
                    Command::new(Text::untranslated("Open File"), run("open")).keywords([Text::untranslated("edit")]),
                    Command::new(Text::untranslated("Save"), run("save")).disabled(),
                    Command::new(Text::untranslated("Save As"), run("save as")).subtitle(Text::untranslated("write a copy")),
                    Command::new(Text::untranslated("Quit"), run("quit")),
                ]))
                .into()
        })
    }

    fn highlighted(app: &Harness) -> Option<String> {
        selected(app).into_iter().next()
    }

    fn opened(log: Rc<RefCell<Vec<&'static str>>>) -> Harness {
        let mut app = palette(log);
        app.click(Ids::Palette);
        app
    }

    /// GPUI-Kit's palette must not hear its own reset as a typed query.
    /// craft_ui's palette has no query event; what it pins is the reset
    /// itself: reopening after a search starts empty, every row back.
    #[test]
    fn opening_does_not_emit_query_changed() {
        let mut app = opened(Default::default());
        app.type_text("quit");
        assert_eq!(options(&app), ["Quit"]);
        app.press(Key::Escape);
        assert!(!app.exists("Quit"));
        app.click(Ids::Palette);
        assert_eq!(options(&app), ["Open File", "Save", "Save As", "Quit"], "the search starts empty again");
        assert_eq!(highlighted(&app).as_deref(), Some("Open File"));
    }

    #[test]
    fn a_disabled_row_is_shown_and_skipped() {
        let log: Rc<RefCell<Vec<&'static str>>> = Default::default();
        let mut app = opened(log.clone());
        assert_eq!(options(&app), ["Open File", "Save", "Save As", "Quit"], "Save is shown");
        assert!(nodes(&app, Role::Option).iter().any(|o| o.name == "Save" && o.disabled));
        app.press(Key::Down);
        assert_eq!(highlighted(&app).as_deref(), Some("Save As"), "Down from Open File passes Save");
        app.click(Role::Option.labeled("Save"));
        assert!(log.borrow().is_empty(), "a disabled row does not run");
    }

    #[test]
    fn the_selection_wraps_at_both_ends() {
        let mut app = opened(Default::default());
        app.press(Key::Up);
        assert_eq!(highlighted(&app).as_deref(), Some("Quit"), "up from the first runnable row wraps to the last");
        app.press(Key::Down);
        assert_eq!(highlighted(&app).as_deref(), Some("Open File"), "down from the last wraps to the first");
    }

    #[test]
    fn an_empty_result_set_selects_nothing() {
        let log: Rc<RefCell<Vec<&'static str>>> = Default::default();
        let mut app = opened(log.clone());
        app.type_text("xyz");
        assert!(options(&app).is_empty());
        assert_eq!(highlighted(&app), None);
        app.press(Key::Down);
        app.press(Key::Enter);
        assert_eq!(highlighted(&app), None);
        assert!(log.borrow().is_empty(), "Enter over no rows runs nothing");
    }

    /// With nothing highlighted, Up comes in at the bottom and Down at the
    /// top: the palette's rows are a `List`, whose selection starts empty.
    #[test]
    fn entering_from_the_far_end_comes_in_at_the_bottom() {
        let commands = |up: bool| {
            let mut app = Harness::rx(300.0, 300.0, move |cx| {
                let selected = cx.input(None::<&'static str>);
                column()
                    .child(List::new(selected).items(["Open File", "Save As", "Quit"]).label(Text::untranslated("Commands")))
                    .child(text(move |cx| Text::data(format!("{:?}", cx[selected]))).id(Ids::Value))
                    .into()
            });
            app.press(Key::Tab);
            app.press(if up { Key::Up } else { Key::Down });
            shown(&app)
        };
        assert_eq!(commands(true), "Some(\"Quit\")");
        assert_eq!(commands(false), "Some(\"Open File\")");
    }

    #[test]
    fn a_row_index_is_not_an_item_index() {
        let log: Rc<RefCell<Vec<&'static str>>> = Default::default();
        let mut app = opened(log.clone());
        app.type_text("av");
        assert_eq!(options(&app), ["Save", "Save As"], "\"av\" leaves Open File out, so row 1 is item 2");
        app.click(Role::Option.labeled("Save As"));
        assert_eq!(*log.borrow(), ["save as"], "the row clicked runs its own item");
    }

    #[test]
    fn every_runnable_row_survives_a_filter() {
        let log: Rc<RefCell<Vec<&'static str>>> = Default::default();
        let mut app = opened(log.clone());
        app.type_text("save");
        assert_eq!(options(&app), ["Save", "Save As"]);
        assert_eq!(highlighted(&app).as_deref(), Some("Save As"), "row 0 is Save, disabled; row 1 is Save As");
        app.press(Key::Enter);
        assert_eq!(*log.borrow(), ["save as"]);
    }

    #[test]
    fn a_haystack_carries_the_label_the_subtitle_and_the_keywords() {
        let mut app = opened(Default::default());
        app.type_text("Open");
        assert_eq!(options(&app), ["Open File"], "the label");
        app.press_with(Key::Char('a'), ctrl());
        app.type_text("copy");
        assert_eq!(options(&app), ["Save As"], "the subtitle");
        app.press_with(Key::Char('a'), ctrl());
        app.type_text("edit");
        assert_eq!(options(&app), ["Open File"], "the keywords");
    }
}
