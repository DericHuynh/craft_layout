//! GPUI-Kit's tests for its context menu, dialog and toast
//! (`elements/context_menu.rs`, `dialog.rs`, `toast.rs`), ported: the same
//! names and the same user-visible behavior, driven through craft_ui's
//! headless window. GPUI-Kit's popover and tooltip have no tests.
//!
//! Where GPUI-Kit tests a helper (`next_focus`, `selectable_indices`) this
//! drives the menu that helper serves with keys and the pointer instead.

use craft_ui::a11y::Role;
use craft_ui::name::{Id, Part};
use craft_ui::prelude::Key;
use craft_ui::prelude::*;
use craft_ui::rx::components::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Area,
    Other,
    D,
    Open,
    Value,
}

impl Names<kind::Id> for Ids {}

/// The focused node's name, as assistive technology sees it.
fn focused(app: &Harness) -> Option<String> {
    app.accessibility().into_iter().find(|node| node.focused).map(|node| node.name)
}

fn nodes(app: &Harness, role: Role) -> Vec<craft_ui::a11y::A11yNode> {
    app.accessibility().into_iter().filter(|node| node.role == role).collect()
}

fn node(app: &Harness, role: Role) -> craft_ui::a11y::A11yNode {
    nodes(app, role).into_iter().next().unwrap_or_else(|| panic!("no {role:?} in {:#?}", app.accessibility()))
}

/// Long enough for any overlay's exit to finish.
const SETTLE: f64 = 500.0;

mod context_menu {
    use super::*;

    /// What the menu's items ran, in order.
    type Chosen = Rc<RefCell<Vec<&'static str>>>;

    /// GPUI-Kit's `TestView`: a 400 x 300 area whose menu is Copy, a
    /// disabled Paste, a separator and Delete, in a larger window.
    fn area() -> (Chosen, Harness) {
        let chosen: Chosen = Rc::new(RefCell::new(Vec::new()));
        let c = chosen.clone();
        let app = Harness::rx(1000.0, 800.0, move |_| {
            let (copy, paste, delete) = (c.clone(), c.clone(), c.clone());
            ContextMenu::new().id(Ids::Area)
                .menu(move |menu| {
                    menu.item(Text::untranslated("Copy"), move |_| copy.borrow_mut().push("Copy"))
                        // Both skipped by the keyboard, for different reasons.
                        .entry(MenuItem::new(Text::untranslated("Paste")).disabled(true).on_click(move |_| paste.borrow_mut().push("Paste")))
                        .separator()
                        .item(Text::untranslated("Delete"), move |_| delete.borrow_mut().push("Delete"))
                })
                .child(div().w(px(400.0)).h(px(300.0)))
                .into()
        });
        (chosen, app)
    }

    /// The area with its menu opened at (50, 50).
    fn open_menu() -> (Chosen, Harness) {
        let (chosen, mut app) = area();
        app.right_click((50.0, 50.0));
        (chosen, app)
    }

    fn menu_part(of: Ids) -> Id { Id::new(of).child(Part::Content) }

    fn is_open(app: &Harness) -> bool { !nodes(app, Role::Menu).is_empty() }

    /// GPUI-Kit derives each area's popup id from the area's; here two
    /// areas each open their own menu, under their own id.
    #[test]
    fn each_menu_pops_up_under_its_own_id() {
        let mut app = Harness::rx(800.0, 400.0, |_| {
            row()
                .child(ContextMenu::new().id(Ids::Area).menu(|m| m.item(Text::untranslated("Row 3 action"), |_| {})).child(div().w(px(300.0)).h(px(300.0))))
                .child(ContextMenu::new().id(Ids::Other).menu(|m| m.item(Text::untranslated("Row 4 action"), |_| {})).child(div().w(px(300.0)).h(px(300.0))))
                .into()
        });
        app.right_click((450.0, 50.0));
        assert!(app.exists(menu_part(Ids::Other)) && !app.exists(menu_part(Ids::Area)));
        assert!(app.exists("Row 4 action") && !app.exists("Row 3 action"));
        app.press(Key::Escape);
        app.advance(SETTLE);
        app.right_click((50.0, 50.0));
        assert!(app.exists(menu_part(Ids::Area)) && !app.exists(menu_part(Ids::Other)));
        assert!(app.exists("Row 3 action"));
    }

    /// Keyboard navigation visits Copy and Delete only: the header, the
    /// disabled Paste and the separator are passed over.
    #[test]
    fn keyboard_navigation_skips_headers_separators_and_disabled_items() {
        let mut app = Harness::rx(600.0, 400.0, |_| {
            ContextMenu::new().id(Ids::Area)
                .menu(|m| m.label(Text::untranslated("Group")).item(Text::untranslated("Copy"), |_| {}).disabled_item(Text::untranslated("Paste")).separator().item(Text::untranslated("Delete"), |_| {}))
                .child(div().w(px(300.0)).h(px(300.0)))
                .into()
        });
        app.right_click((40.0, 40.0));
        let items: Vec<_> = nodes(&app, Role::MenuItem).into_iter().map(|n| (n.name, n.disabled)).collect();
        assert_eq!(items, [("Copy".to_string(), false), ("Paste".to_string(), true), ("Delete".to_string(), false)], "the header and separator are no items");
        let mut seen = vec![focused(&app).unwrap()];
        for _ in 0..3 {
            app.press(Key::Down);
            seen.push(focused(&app).unwrap());
        }
        assert_eq!(seen, ["Copy", "Delete", "Copy", "Delete"]);
    }

    /// A fresh menu opens on its first enabled item (where Down would
    /// enter); Up from there enters from the other end, the last one.
    #[test]
    fn arrowing_into_a_fresh_menu_enters_from_the_end_it_moves_from() {
        let (_, app) = open_menu();
        assert_eq!(focused(&app).as_deref(), Some("Copy"));
        let (_, mut app) = open_menu();
        app.press(Key::Up);
        assert_eq!(focused(&app).as_deref(), Some("Delete"));
    }

    #[test]
    fn focus_wraps_at_both_ends() {
        let (_, mut app) = open_menu();
        app.press(Key::Down);
        assert_eq!(focused(&app).as_deref(), Some("Delete"));
        app.press(Key::Down);
        assert_eq!(focused(&app).as_deref(), Some("Copy"), "Down from the last wraps to the first");
        app.press(Key::Up);
        assert_eq!(focused(&app).as_deref(), Some("Delete"), "Up from the first wraps to the last");
    }

    #[test]
    fn a_menu_with_nothing_selectable_never_focuses() {
        let mut app = Harness::rx(600.0, 400.0, |_| {
            ContextMenu::new().id(Ids::Area)
                .menu(|m| m.label(Text::untranslated("Group")).disabled_item(Text::untranslated("Copy")))
                .child(div().w(px(300.0)).h(px(300.0)))
                .into()
        });
        app.right_click((40.0, 40.0));
        assert!(is_open(&app));
        let on_an_item = |app: &Harness| nodes(app, Role::MenuItem).iter().any(|n| n.focused);
        assert!(!on_an_item(&app));
        app.press(Key::Down);
        assert!(!on_an_item(&app));
        app.press(Key::Up);
        assert!(!on_an_item(&app));
    }

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Clip { Copy }
    impl craft_ui::keymap::Action for Clip {}

    /// craft_ui's menus are built once; an item whose availability can
    /// change while the menu is open is an action's. Focused when it
    /// becomes unavailable, the keyboard still moves on from it.
    #[test]
    fn focus_survives_an_entry_that_is_no_longer_selectable() {
        let available = HostCell::new(true);
        let chosen: Chosen = Rc::new(RefCell::new(Vec::new()));
        let (a, c) = (available.clone(), chosen.clone());
        let mut app = Harness::rx(600.0, 400.0, move |cx| {
            let a = a.clone();
            cx.enable(Clip::Copy, move |cx| a.get(cx));
            let c = c.clone();
            ContextMenu::new().id(Ids::Area)
                .menu(move |m| m.action_item(Text::untranslated("Copy"), Clip::Copy).item(Text::untranslated("Delete"), move |_| c.borrow_mut().push("Delete")))
                .child(div().w(px(300.0)).h(px(300.0)))
                .into()
        });
        app.right_click((40.0, 40.0));
        assert_eq!(focused(&app).as_deref(), Some("Copy"));
        available.set(false);
        app.frame();
        assert!(nodes(&app, Role::MenuItem).iter().any(|n| n.name == "Copy" && n.disabled), "Copy is unavailable now");
        app.press(Key::Down);
        assert_eq!(focused(&app).as_deref(), Some("Delete"));
        app.press(Key::Enter);
        assert_eq!(*chosen.borrow(), ["Delete"]);
    }

    /// craft_ui's menu opens on its first item (GPUI-Kit's opens on none
    /// and needs a Down first), so Enter alone chooses Copy.
    #[test]
    fn right_click_opens_the_menu_and_enter_chooses() {
        let (chosen, mut app) = open_menu();
        app.press(Key::Enter);
        assert_eq!(*chosen.borrow(), ["Copy"]);
    }

    #[test]
    fn arrowing_past_a_disabled_item_lands_on_the_next_enabled_one() {
        let (chosen, mut app) = open_menu();
        // From Copy, past disabled Paste and the separator.
        app.press(Key::Down);
        app.press(Key::Enter);
        assert_eq!(*chosen.borrow(), ["Delete"]);
    }

    #[test]
    fn escape_closes_the_menu_without_choosing() {
        let (chosen, mut app) = open_menu();
        app.press(Key::Down);
        app.press(Key::Escape);
        app.advance(SETTLE);
        assert!(!is_open(&app) && !app.exists(menu_part(Ids::Area)));
        // Would choose something if the menu were still open and focused.
        app.press(Key::Down);
        app.press(Key::Enter);
        assert!(chosen.borrow().is_empty(), "{:?}", chosen.borrow());
    }

    #[test]
    fn clicking_away_closes_the_menu() {
        let (chosen, mut app) = open_menu();
        app.click((900.0, 700.0));
        app.advance(SETTLE);
        assert!(!app.exists(menu_part(Ids::Area)));
        app.press(Key::Down);
        app.press(Key::Enter);
        assert!(chosen.borrow().is_empty(), "{:?}", chosen.borrow());
    }

    #[test]
    fn clicking_an_item_chooses_it() {
        let (chosen, mut app) = open_menu();
        app.click("Delete");
        assert_eq!(*chosen.borrow(), ["Delete"]);
        app.advance(SETTLE);
        assert!(!is_open(&app), "choosing closes the menu");
    }

    /// The highlight follows the pointer, so hovering a row arms Enter.
    #[test]
    fn hovering_an_item_arms_enter_for_it() {
        let (chosen, mut app) = open_menu();
        app.hover("Delete");
        assert_eq!(focused(&app).as_deref(), Some("Delete"));
        app.press(Key::Enter);
        assert_eq!(*chosen.borrow(), ["Delete"]);
    }

    #[test]
    fn clicking_a_disabled_item_does_nothing() {
        let (chosen, mut app) = open_menu();
        app.click("Paste");
        assert!(chosen.borrow().is_empty(), "{:?}", chosen.borrow());
        // Still open: a dead click inside the menu does not dismiss it.
        app.advance(SETTLE);
        assert!(is_open(&app));
        // The highlight is on Paste, under the pointer: Enter there runs
        // nothing; the arrows go on from it (GPUI-Kit's clears it, so its
        // Down enters at Copy).
        app.press(Key::Enter);
        assert!(chosen.borrow().is_empty(), "{:?}", chosen.borrow());
        app.press(Key::Up);
        app.press(Key::Enter);
        assert_eq!(*chosen.borrow(), ["Copy"]);
    }

    #[test]
    fn right_clicking_again_moves_the_open_menu() {
        let (chosen, mut app) = open_menu();
        let first = app.bounds(menu_part(Ids::Area));
        assert_eq!((first.x, first.y), (50.0, 50.0));
        app.right_click((300.0, 250.0));
        app.advance(SETTLE);
        let moved = app.bounds(menu_part(Ids::Area));
        assert_eq!((moved.x, moved.y), (300.0, 250.0), "the open menu moves rather than closing");
        assert_eq!(nodes(&app, Role::Menu).len(), 1);
        app.press(Key::Enter);
        assert_eq!(*chosen.borrow(), ["Copy"]);
    }
}

mod dialog {
    use super::*;
    use craft_ui::script::Check;

    /// A page with an Open button and the dialog `make` builds over a
    /// cell; whether it is open shows under `Ids::Value`.
    fn page(make: impl for<'b> FnOnce(&mut Ui<'b>, Input<'b, bool>) -> View<'b> + 'static) -> Harness {
        env::set(env::ReducedMotion, true);
        Harness::rx(800.0, 600.0, move |cx| {
            let open = cx.input(false);
            column()
                .p_4()
                .gap_2()
                .child(Button::new(Text::untranslated("Open")).id(Ids::Open).on_click(move |cx| cx[open] = true))
                .child(text(move |cx| Text::data(format!("{}", cx[open]))).id(Ids::Value))
                .child(make(cx, open))
                .into()
        })
    }

    fn is_open(app: &Harness) -> bool { app.text(Ids::Value) == "true" }

    /// Counts of OK and Cancel.
    struct Answers {
        confirmed: Rc<Cell<u32>>,
        cancelled: Rc<Cell<u32>>,
    }

    /// GPUI-Kit's destructive confirmation.
    fn confirmation() -> (Answers, Harness) {
        let (confirmed, cancelled) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (c, n) = (confirmed.clone(), cancelled.clone());
        let app = page(move |_, open| {
            AlertDialog::new(open).id(Ids::D)
                .title(Text::untranslated("Delete this project?"))
                .description(Text::untranslated("Its 42 tasks are deleted with it. This cannot be undone."))
                .ok_text(Text::untranslated("Delete"))
                .danger()
                .on_ok(move |_| c.set(c.get() + 1))
                .on_cancel(move |_| n.set(n.get() + 1))
                .into()
        });
        (Answers { confirmed, cancelled }, app)
    }

    fn settings<'b>(_: &mut Ui<'b>, open: Input<'b, bool>) -> View<'b> {
        Dialog::new(open).id(Ids::D).title(Text::untranslated("Settings")).into()
    }

    /// GPUI-Kit leaves its plain dialog unannounced for want of
    /// `aria-modal`; craft_ui's is modal, so it is announced, as a plain
    /// dialog named by its title and never as an alert.
    #[test]
    fn a_plain_dialog_is_not_announced() {
        let mut app = page(settings);
        app.click("Open");
        assert_eq!(node(&app, Role::Dialog).name, "Settings");
        assert!(nodes(&app, Role::AlertDialog).is_empty());
    }

    #[test]
    fn an_untitled_dialog_has_no_name_to_announce() {
        let mut app = page(|_, open| Dialog::new(open).id(Ids::D).into());
        app.click("Open");
        assert_eq!(node(&app, Role::Dialog).name, "");
    }

    /// A plain dialog with a "Delete" button in it is still a plain
    /// dialog: only an `AlertDialog` asks a question.
    #[test]
    fn a_label_builder_does_not_conjure_a_confirmation() {
        let mut app = page(|_, open| {
            Dialog::new(open).id(Ids::D).title(Text::untranslated("Settings"))
                .footer(move |_| Button::new(Text::untranslated("Delete")).danger().on_click(move |cx| cx[open] = false).into())
                .into()
        });
        app.click("Open");
        assert!(nodes(&app, Role::AlertDialog).is_empty());
        assert_eq!(node(&app, Role::Dialog).name, "Settings");
        assert!(!app.exists("Cancel"), "no Cancel answer conjured");
    }

    #[test]
    fn a_destructive_button_reports_its_variant() {
        let app = Harness::rx(400.0, 200.0, |_| {
            row().gap_2().p_4()
                .child(Button::new(Text::untranslated("Save")))
                .child(Button::new(Text::untranslated("Delete")).danger())
                .into()
        });
        Check::unpainted("@Save", ColorToken::Danger).holds(&app).unwrap();
        Check::painted("@Delete", ColorToken::Danger).holds(&app).unwrap();
    }

    #[test]
    fn escape_cancels_a_confirmation_and_never_confirms_it() {
        let (answers, mut app) = confirmation();
        app.click("Open");
        assert!(is_open(&app));
        app.press(Key::Escape);
        app.advance(SETTLE);
        assert_eq!(answers.confirmed.get(), 0, "Escape confirmed a destruction");
        assert_eq!(answers.cancelled.get(), 1);
        assert!(!is_open(&app));
    }

    #[test]
    fn dismissing_a_plain_dialog_just_closes_it() {
        let mut app = page(settings);
        app.click("Open");
        assert!(is_open(&app));
        app.press(Key::Escape);
        app.advance(SETTLE);
        assert!(!is_open(&app));
        assert!(nodes(&app, Role::Dialog).is_empty());
    }

    #[test]
    fn confirming_runs_its_handler_exactly_once() {
        let (answers, mut app) = confirmation();
        app.click("Open");
        app.click("Delete");
        app.advance(SETTLE);
        assert!(!is_open(&app));
        assert_eq!(answers.confirmed.get(), 1);
        assert_eq!(answers.cancelled.get(), 0);
    }

    #[test]
    fn a_confirmation_opens_with_the_safe_action_focused() {
        let (_, mut app) = confirmation();
        app.click("Open");
        assert_eq!(focused(&app).as_deref(), Some("Cancel"), "a confirmation opened on something other than Cancel");
    }

    /// A plain dialog has no safe answer to open on: focus moves into it,
    /// onto the one control it has (its close button).
    #[test]
    fn a_plain_dialog_focuses_only_its_root() {
        let mut app = page(settings);
        app.click("Open");
        let dialog = node(&app, Role::Dialog);
        let f = app.accessibility().into_iter().find(|n| n.focused).expect("something focused");
        assert_eq!(f.name, "Close");
        assert_eq!(f.parent, Some(dialog.id), "inside the dialog");
        assert!(!app.exists("Cancel"));
    }
}

mod toast {
    use super::*;
    use craft_ui::components::Notification;
    use craft_ui::script::{Check, Side};

    const TOAST: &str = "#Part::Toaster / ToastId::Auto(1)";

    /// A window with one toast, `make`'s, pushed and settled in.
    fn showing(make: fn() -> Notification) -> Harness {
        let mut app = Harness::rx(800.0, 600.0, move |cx| {
            let toasts = Toasts::new(cx);
            column().p_4()
                .child(Button::new(Text::untranslated("Show")).on_click(move |cx| { toasts.push(cx, make()); }))
                .child(toaster(toasts))
                .into()
        });
        app.click("Show");
        app.advance(SETTLE);
        app
    }

    /// Each variant draws in its own color.
    #[test]
    fn test_toast_variant_colors() {
        let variants: [(fn() -> Notification, ColorToken); 4] = [
            (|| Notification::info(Text::untranslated("Info")), ColorToken::Info),
            (|| Notification::success(Text::untranslated("Success")), ColorToken::Success),
            (|| Notification::warning(Text::untranslated("Warning")), ColorToken::Warning),
            (|| Notification::error(Text::untranslated("Error")), ColorToken::Danger),
        ];
        for (i, (make, token)) in variants.iter().enumerate() {
            let app = showing(*make);
            Check::painted(TOAST, *token).holds(&app).unwrap_or_else(|e| panic!("variant {i}: {e}"));
            for (j, (_, other)) in variants.iter().enumerate() {
                if i != j { Check::unpainted(TOAST, *other).holds(&app).unwrap_or_else(|e| panic!("variant {i} in {j}'s color: {e}")); }
            }
        }
    }

    #[test]
    fn test_toast_builder() {
        let mut app = showing(|| Notification::success(Text::untranslated("Test description")).title(Text::untranslated("Test Title")).autohide(Some(3000.0)));
        assert!(app.exists("Test Title") && app.exists("Test description"));
        assert_eq!(nodes(&app, Role::Alert).len(), 1);
        Check::painted(TOAST, ColorToken::Success).holds(&app).unwrap();
        Check::icons(TOAST, 1).holds(&app).unwrap();
        Check::near(TOAST, Side::Bottom).holds(&app).unwrap();
        app.advance(2000.0);
        assert!(app.exists(TOAST), "still shown before its 3 s are up");
        app.advance(1000.0 + SETTLE);
        assert!(!app.exists(TOAST), "gone after 3 s");
    }

    #[test]
    fn test_toast_no_icon() {
        let app = showing(|| Notification::success(Text::untranslated("Test")).no_icon());
        assert!(app.exists("Test"));
        Check::icons(TOAST, 0).holds(&app).unwrap();
    }
}
