//! GPUI-Kit tests for menus, the select, dialogs and the slider that
//! craft_ui lacked the behavior for, ported once it was added: the same
//! names and the same user-visible behavior, driven through craft_ui's
//! headless window (`elements/context_menu.rs`, `select.rs`, `dialog.rs`,
//! `slider.rs`).

use craft_ui::a11y::{A11yNode, Role};
use craft_ui::prelude::Key;
use craft_ui::prelude::*;
use craft_ui::rx::components::*;
use std::cell::RefCell;
use std::rc::Rc;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Area,
    Fruit,
    Value,
    D,
    Volume,
}

impl Names<kind::Id> for Ids {}

fn nodes(app: &Harness, role: Role) -> Vec<A11yNode> {
    app.accessibility().into_iter().filter(|node| node.role == role).collect()
}

fn node(app: &Harness, role: Role) -> A11yNode {
    nodes(app, role).into_iter().next().unwrap_or_else(|| panic!("no {role:?} in {:#?}", app.accessibility()))
}

/// The focused node's name, as assistive technology sees it.
fn focused(app: &Harness) -> Option<String> {
    app.accessibility().into_iter().find(|node| node.focused).map(|node| node.name)
}

fn t(s: &'static str) -> Text { Text::untranslated(s) }

mod context_menu {
    //! GPUI-Kit tidies its `MenuItems` as they are built; here the menu is
    //! opened and what it shows is read: its items by name, its headers by
    //! text, and its separators by role.
    use super::*;

    /// A context menu built by `build`, opened with a right-click.
    fn opened(build: impl for<'b> Fn(PopupMenu<'b>) -> PopupMenu<'b> + 'static) -> Harness {
        let mut app = Harness::rx(600.0, 400.0, move |_| {
            ContextMenu::new().id(Ids::Area).menu(&build).child(div().w(px(300.0)).h(px(300.0))).into()
        });
        app.right_click((40.0, 40.0));
        app
    }

    /// The menu's rows top to bottom: an item's name, a header's text,
    /// `---` for a separator.
    fn labels(app: &Harness) -> Vec<String> {
        let Some(menu) = nodes(app, Role::Menu).into_iter().next() else { return Vec::new() };
        let all = app.accessibility();
        let mut rows: Vec<(f32, String)> = Vec::new();
        for n in &all {
            if n.parent != Some(menu.id) { continue; }
            let label = match n.role {
                Role::MenuItem => n.name.clone(),
                Role::Separator => "---".to_string(),
                _ => {
                    // A header: its text.
                    let text: Vec<_> = all.iter().filter(|c| c.parent == Some(n.id) && !c.name.is_empty()).map(|c| c.name.clone()).collect();
                    if !n.name.is_empty() { n.name.clone() } else if text.is_empty() { "---".to_string() } else { text.join(" ") }
                }
            };
            rows.push((n.bounds.y, label));
        }
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|(_, l)| l).collect()
    }

    #[test]
    fn separators_never_lead_or_double_up() {
        let app = opened(|m| m.separator().item(t("Copy"), |_| {}).separator().separator().item(t("Delete"), |_| {}));
        assert_eq!(labels(&app), ["Copy", "---", "Delete"]);
    }

    /// The shape a conditionally built menu takes when its last group is
    /// empty.
    #[test]
    fn trailing_separators_are_dropped() {
        let more = false;
        let app = opened(move |m| {
            let m = m.item(t("Copy"), |_| {}).separator();
            if more { m.item(t("Delete"), |_| {}) } else { m }
        });
        assert_eq!(labels(&app), ["Copy"]);
    }

    #[test]
    fn an_empty_trailing_section_leaves_nothing_behind() {
        let more = false;
        let app = opened(move |m| {
            let m = m.item(t("Copy"), |_| {}).separator().label(t("Danger"));
            if more { m.item(t("Delete"), |_| {}) } else { m }
        });
        assert_eq!(labels(&app), ["Copy"]);
        assert!(!app.exists("Danger"));
    }

    /// A menu left with nothing to choose does not open at all.
    #[test]
    fn a_menu_that_reduces_to_nothing_is_empty() {
        let more = false;
        let app = opened(move |m| {
            let m = m.label(t("Danger"));
            if more { m.item(t("Delete"), |_| {}) } else { m }
        });
        assert!(nodes(&app, Role::Menu).is_empty(), "an empty menu opened");
        assert!(!app.exists("Danger"));
        // A dropdown's trigger opens nothing either.
        let mut app = Harness::rx(600.0, 400.0, |_| {
            DropdownMenu::new().trigger(Button::new(t("More"))).menu(|m| m.label(t("Danger")).separator()).into()
        });
        app.click("More");
        assert!(nodes(&app, Role::Menu).is_empty(), "an empty dropdown menu opened");
    }

    #[test]
    fn a_separator_after_a_header_is_dropped() {
        let app = opened(|m| m.item(t("Copy"), |_| {}).separator().label(t("Danger")).separator().item(t("Delete"), |_| {}));
        assert_eq!(labels(&app), ["Copy", "---", "Danger", "Delete"]);
    }

    /// The pointer over a disabled row takes the highlight with it, so
    /// Enter does not run the enabled row the pointer left.
    #[test]
    fn hovering_a_disabled_item_clears_the_highlight() {
        let chosen: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(Vec::new()));
        let c = chosen.clone();
        let mut app = Harness::rx(1000.0, 800.0, move |_| {
            let (copy, paste, delete) = (c.clone(), c.clone(), c.clone());
            ContextMenu::new().id(Ids::Area)
                .menu(move |menu| {
                    menu.item(t("Copy"), move |_| copy.borrow_mut().push("Copy"))
                        .entry(MenuItem::new(t("Paste")).disabled(true).on_click(move |_| paste.borrow_mut().push("Paste")))
                        .separator()
                        .item(t("Delete"), move |_| delete.borrow_mut().push("Delete"))
                })
                .child(div().w(px(400.0)).h(px(300.0)))
                .into()
        });
        app.right_click((50.0, 50.0));
        app.hover("Copy");
        assert_eq!(focused(&app).as_deref(), Some("Copy"));
        app.hover("Paste");
        assert_ne!(focused(&app).as_deref(), Some("Copy"), "the highlight stayed on Copy under a pointer on Paste");
        app.press(Key::Enter);
        assert!(chosen.borrow().is_empty(), "Enter ran {:?} while the pointer was on a disabled row", chosen.borrow());
        // The arrows still pass the disabled row over.
        app.press(Key::Down);
        assert_eq!(focused(&app).as_deref(), Some("Delete"));
    }
}

mod select {
    use super::*;

    /// A select named "Test select" over `labels` holding `initial`.
    fn select(labels: Vec<&'static str>, initial: Option<usize>) -> Harness {
        let chosen = initial.map(|i| labels[i]);
        Harness::rx(320.0, 800.0, move |cx| {
            let value = cx.input(chosen);
            column()
                .p_4()
                .child(Select::new(value).id(Ids::Fruit).items(labels.clone()).accessibility_label(t("Test select")))
                .child(text(move |cx| Text::data(format!("{:?}", cx[value]))).id(Ids::Value))
                .into()
        })
    }

    fn opened(labels: Vec<&'static str>, initial: Option<usize>) -> Harness {
        let mut app = select(labels, initial);
        app.click(Ids::Fruit);
        assert!(is_open(&app));
        app
    }

    fn is_open(app: &Harness) -> bool { node(app, Role::Combobox).expanded == Some(true) }

    /// One character, searched for after the highlight: the same letter
    /// again walks the options that share it.
    #[test]
    fn a_printable_character_jumps_to_the_next_option_that_starts_with_it() {
        let mut app = opened(vec!["Apricot", "Banana", "Blueberry", "Cherry"], None);
        app.press(Key::Char('b'));
        assert_eq!(focused(&app).as_deref(), Some("Banana"));
        app.press(Key::Char('b'));
        assert_eq!(focused(&app).as_deref(), Some("Blueberry"), "the same letter again walks to Blueberry");
        app.press(Key::Char('b'));
        assert_eq!(focused(&app).as_deref(), Some("Banana"), "and wraps back round to Banana");
        // React Aria's typeahead: letters within a second make one search
        // ("bc" finds nothing), so a pause comes before a new letter.
        app.press(Key::Char('c'));
        assert_eq!(focused(&app).as_deref(), Some("Banana"), "\"bc\" finds nothing");
        app.advance(1100.0);
        app.press(Key::Char('c'));
        assert_eq!(focused(&app).as_deref(), Some("Cherry"));
        app.advance(1100.0);
        app.press(Key::Char('A'));
        assert_eq!(focused(&app).as_deref(), Some("Apricot"), "a search that runs off the end wraps to the front");
        assert!(is_open(&app), "type-ahead moves the highlight; it does not choose");
        assert_eq!(app.text(Ids::Value), "None");

        // Closed and focused, a letter chooses, as a native select does.
        let mut app = select(vec!["Apricot", "Banana", "Blueberry", "Cherry"], Some(0));
        app.focus(Ids::Fruit);
        app.press(Key::Char('b'));
        assert_eq!(app.text(Ids::Value), "Some(\"Banana\")");
        app.press(Key::Char('b'));
        assert_eq!(app.text(Ids::Value), "Some(\"Blueberry\")");
        assert!(!is_open(&app));
    }

    /// The pointer and the keyboard share one highlight.
    #[test]
    fn hovering_a_row_moves_the_highlight() {
        let mut app = opened(vec!["Option 0", "Option 1", "Option 2", "Option 3"], Some(0));
        app.hover("Option 2");
        assert_eq!(focused(&app).as_deref(), Some("Option 2"), "the pointer moved over the third row and the highlight stayed put");
        assert_eq!(app.text(Ids::Value), "Some(\"Option 0\")", "hovering is not choosing");
        app.press(Key::Down);
        assert_eq!(focused(&app).as_deref(), Some("Option 3"), "the keyboard carries on from where the pointer left the highlight");
    }

    #[test]
    fn the_popup_is_a_listbox_named_after_its_control() {
        let app = opened(vec!["Option 0", "Option 1", "Option 2"], Some(0));
        let list = node(&app, Role::Listbox);
        assert_eq!(list.name, "Test select");
    }
}

mod dialog {
    use super::*;

    #[test]
    fn a_confirmation_announces_an_alert_dialog_named_by_its_question() {
        env::set(env::ReducedMotion, true);
        let app = Harness::rx(800.0, 600.0, |cx| {
            let open = cx.input(true);
            AlertDialog::new(open).id(Ids::D)
                .title(t("Delete this project?"))
                .description(t("Its 42 tasks are deleted with it. This cannot be undone."))
                .ok_text(t("Delete"))
                .danger()
                .into()
        });
        let dialog = node(&app, Role::AlertDialog);
        assert_eq!(dialog.name, "Delete this project?");
        assert_eq!(dialog.description, "Its 42 tasks are deleted with it. This cannot be undone.");
    }
}

mod slider {
    use super::*;
    use craft_ui::events::MouseButton;
    use craft_ui::input::{Host, Input};

    /// A press on the thumb leaves the value where it is, yet the thumb
    /// shows it is held until the release.
    #[test]
    fn a_press_that_does_not_move_the_value_still_repaints() {
        let mut app = Harness::rx(400.0, 100.0, |cx| {
            let v = cx.input(50.0f32);
            column()
                .child(div().w(px(200.0)).p_4().child(Slider::new(v).id(Ids::Volume).accessibility_label(t("Volume"))))
                .child(text(move |cx| Text::data(format!("{}", cx[v]))).id(Ids::Value))
                .into()
        });
        let b = app.bounds(Ids::Volume);
        let (x, y) = (b.x + b.width * 0.5, b.y + b.height / 2.0);
        app.send(Input::PointerMove { x, y, modifiers: Modifiers::default() }).unwrap();
        let idle = app.paint();
        app.send(Input::PointerDown { x, y, button: MouseButton::Left, modifiers: Modifiers::default() }).unwrap();
        assert_eq!(app.text(Ids::Value), "50", "this test only means anything if the press leaves the value alone");
        let held = app.paint();
        app.send(Input::PointerUp { x, y, button: MouseButton::Left, modifiers: Modifiers::default() }).unwrap();
        let released = app.paint();
        assert_ne!(held, released, "a press that does not move the value drew nothing new: the thumb keeps its idle look while dragged");
        assert_eq!(idle, released, "the release puts the idle look back");
    }
}
