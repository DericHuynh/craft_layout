//! The overlay, navigation and data components' options after the kit's
//! (gpuikit's): a destructive menu item, a command's icon and subtitle, a
//! popover's offset, a toast's icon, action, dismissal and corner, a
//! calendar's first weekday and today, a sidebar's edge, drawer and
//! trigger, and a table's checkboxes, empty message, growing columns and
//! row clicks.

use craft_ui::a11y::{A11yNode, Role};
use craft_ui::components::{IconName, Notification};
use craft_ui::intl::{Date, Weekday};
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::*};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Open, Panel, Log, Nav, Trigger, Save, Content }
impl Names<kind::Id> for Ids {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Toast { Undo, Gone }
impl Action for Toast {}

type Log = Rc<RefCell<Vec<&'static str>>>;

fn nodes(app: &Harness, role: Role) -> Vec<A11yNode> { app.accessibility().into_iter().filter(|n| n.role == role).collect() }
fn named(app: &Harness, name: &str) -> A11yNode { app.accessibility().into_iter().find(|n| n.name == name).unwrap_or_else(|| panic!("no node named {name}")) }
fn painted(app: &Harness, icon: IconName) -> bool { format!("{:?}", app.paint().ops).contains(icon.path()) }
fn day(y: i32, m: u8, d: u8) -> Date { Date::new(y, m, d).unwrap() }

// Menus

#[test]
fn a_destructive_item_is_drawn_as_danger() {
    let paint = |destructive: bool| {
        let mut app = Harness::rx(500.0, 400.0, move |_| {
            let item = MenuItem::new(Text::untranslated("Delete"));
            let item = if destructive { item.destructive() } else { item };
            rx::column().p_4().child(DropdownMenu::new().trigger(Button::new(Text::untranslated("Actions")).id(Ids::Open)).menu(move |menu| menu.entry(item))).into()
        });
        app.click(Ids::Open);
        app.advance(400.0);
        assert_eq!(nodes(&app, Role::MenuItem).len(), 1);
        format!("{:?}", app.paint().ops)
    };
    assert_ne!(paint(true), paint(false), "the destructive item takes another color");
}

// Commands

#[test]
fn a_command_shows_its_icon_and_subtitle_and_is_found_by_it() {
    let mut app = Harness::rx(700.0, 600.0, |cx| {
        let open = cx.input(true);
        rx::column().child(CommandPalette::new(open).commands([
            Command::new(Text::untranslated("Deploy"), |_| {}).icon(IconName::Upload).subtitle(Text::untranslated("Ship to production")),
            Command::new(Text::untranslated("Rollback"), |_| {}),
        ])).into()
    });
    assert!(painted(&app, IconName::Upload), "the icon shows");
    assert!(app.exists("Ship to production"), "the subtitle shows");
    let deploy = nodes(&app, Role::Option).into_iter().find(|n| n.name == "Deploy").expect("named by its label alone");
    assert_eq!(deploy.description, "Ship to production", "the subtitle describes it");
    app.type_text("production");
    let shown: Vec<String> = nodes(&app, Role::Option).into_iter().map(|n| n.name).collect();
    assert_eq!(shown, ["Deploy"], "the subtitle is searched");
}

// Popovers

#[test]
fn a_popover_sits_its_offset_from_the_trigger() {
    let gap = |offset: f32| {
        let mut app = Harness::rx(500.0, 400.0, move |_| {
            rx::column().p_4().child(Popover::new().offset(px(offset)).trigger(Button::new(Text::untranslated("More")).id(Ids::Open))
                .content(|_| rx::column().id(Ids::Panel).child(Text::untranslated("Inside")).into())).into()
        });
        app.click(Ids::Open);
        let (trigger, panel) = (app.bounds(Ids::Open), app.bounds(Ids::Panel));
        panel.y - (trigger.y + trigger.height)
    };
    let (near, far) = (gap(4.0), gap(24.0));
    assert!((far - near - 20.0).abs() < 0.5, "20 px further: {near} then {far}");
}

// Toasts

fn toasts(log: Log, position: ToastPosition, make: fn() -> Notification) -> Harness {
    Harness::rx(800.0, 600.0, move |cx| {
        let toasts = Toasts::new(cx);
        let (undo, gone) = (log.clone(), log.clone());
        // The handlers are on a part of the page, not its root: a toast's
        // action runs from where its toaster is mounted.
        rx::column().size_full().child(rx::column()
            .on(Toast::Undo, move |_, _| undo.borrow_mut().push("undo"))
            .on(Toast::Gone, move |_, _| gone.borrow_mut().push("gone"))
            .child(Button::new(Text::untranslated("Save")).id(Ids::Save).on_click(move |cx| { toasts.push(cx, make()); }))
            .child(toaster_at(toasts, position)))
            .into()
    })
}

#[test]
fn a_toast_takes_another_icon_or_none() {
    let mut app = toasts(Log::default(), ToastPosition::BottomRight, || Notification::success(Text::untranslated("Saved")).icon(IconName::Star));
    app.click(Ids::Save);
    app.advance(400.0);
    assert!(painted(&app, IconName::Star));
    let mut app = toasts(Log::default(), ToastPosition::BottomRight, || Notification::neutral(Text::untranslated("Saved")).no_icon());
    app.click(Ids::Save);
    app.advance(400.0);
    assert!(!painted(&app, IconName::Star) && !painted(&app, IconName::Info) && !painted(&app, IconName::CircleCheck));
    assert_eq!(nodes(&app, Role::AlertDialog).len(), 1, "a neutral toast is still announced");
}

#[test]
fn a_toast_action_runs_and_closes_it_and_dismissal_is_heard() {
    let log = Log::default();
    let mut app = toasts(log.clone(), ToastPosition::BottomRight, || Notification::info(Text::untranslated("Moved to trash")).action(Text::untranslated("Undo"), Toast::Undo).on_dismiss(Toast::Gone).autohide(None));
    app.click(Ids::Save);
    app.advance(400.0);
    assert_eq!(nodes(&app, Role::Button).iter().filter(|n| n.name == "Undo").count(), 1, "the action is a button");
    app.click("Undo");
    app.advance(400.0);
    assert!(nodes(&app, Role::AlertDialog).is_empty(), "the action closes the toast");
    assert_eq!(*log.borrow(), ["undo", "gone"], "the action ran, then the dismissal was heard");
}

#[test]
fn toasts_show_at_the_corner_asked() {
    for (position, top, left) in [(ToastPosition::TopLeft, true, true), (ToastPosition::TopRight, true, false), (ToastPosition::BottomLeft, false, true), (ToastPosition::BottomCenter, false, false)] {
        let mut app = toasts(Log::default(), position, || Notification::info(Text::untranslated("Hello")));
        app.click(Ids::Save);
        let b = nodes(&app, Role::AlertDialog)[0].bounds;
        let center = b.x + b.width / 2.0;
        assert_eq!(b.y < 300.0, top, "{position:?}: {b:?}");
        match position {
            ToastPosition::BottomCenter => assert!((center - 400.0).abs() < 2.0, "{position:?}: centered, {b:?}"),
            _ => assert_eq!(center < 400.0, left, "{position:?}: {b:?}"),
        }
    }
}

#[test]
fn bottom_toasts_stay_inside_a_narrow_window_after_resize() {
    for position in [ToastPosition::BottomLeft, ToastPosition::BottomCenter, ToastPosition::BottomRight] {
        let mut app = toasts(Log::default(), position, || Notification::info(Text::untranslated("Saved")).autohide(None));
        app.click(Ids::Save);
        app.advance(400.0);
        for (width, height) in [(320.0, 568.0), (360.0, 430.0), (800.0, 600.0)] {
            app.resize(width, height);
            let toast = nodes(&app, Role::AlertDialog)[0].bounds;
            assert!(toast.x >= 16.0 && toast.right() <= width - 16.0, "{position:?}: {toast:?}");
            assert_eq!(toast.bottom(), height - 16.0, "{position:?}: {toast:?}");
        }
    }
}

// Calendar

fn calendar(first: Option<Weekday>) -> Harness {
    Harness::rx(400.0, 500.0, move |cx| {
        let value = cx.input(None::<Date>);
        let calendar = Calendar::new(value).today(day(2026, 9, 17));
        let calendar = match first { Some(w) => calendar.first_day_of_week(w), None => calendar };
        rx::column().child(calendar).into()
    })
}

#[test]
fn a_calendar_starts_its_weeks_on_the_day_asked() {
    // September 2026 begins on a Tuesday.
    // The first day cell (named by its full date, with its weekday).
    let first_cell = |app: &Harness| nodes(app, Role::Button).into_iter().find(|n| n.name.contains(", ")).map(|n| n.name).unwrap();
    let monday = calendar(Some(Weekday::Monday));
    let sunday = calendar(Some(Weekday::Sunday));
    assert!(first_cell(&monday).contains("31"), "Monday first: August 31 leads, {}", first_cell(&monday));
    assert!(first_cell(&sunday).contains("30"), "Sunday first: August 30 leads, {}", first_cell(&sunday));
}

#[test]
fn a_calendar_opens_on_the_today_it_is_given_and_marks_it() {
    let app = calendar(None);
    assert!(app.exists("September 2026"), "opens on today's month");
    let marked = |today: Date| {
        let app = Harness::rx(400.0, 500.0, move |cx| { let value = cx.input(None::<Date>); rx::column().child(Calendar::new(value).month(day(2026, 9, 1)).today(today)).into() });
        format!("{:?}", app.paint().ops)
    };
    assert_ne!(marked(day(2026, 9, 17)), marked(day(2001, 1, 1)), "today's cell is drawn apart");
}

// Sidebar

fn sidebar(width: f32, right: bool) -> (Harness, Log) {
    let log = Log::default();
    let l = log.clone();
    let app = Harness::rx(width, 500.0, move |cx| {
        let collapsed = cx.input(false);
        let l = l.clone();
        let mut nav = Sidebar::new().label(Text::untranslated("Mail")).id(Ids::Nav).collapsed(move |cx| cx[collapsed])
            .overlay_below(640.0).on_dismiss(move |cx| { l.borrow_mut().push("dismiss"); cx[collapsed] = true; })
            .group(SidebarGroup::new(Text::untranslated("Mailboxes")).child(SidebarItem::new(Text::untranslated("Inbox")).icon(IconName::Inbox)));
        if right { nav = nav.right(); }
        let content = rx::column().id(Ids::Content).flex_1().child(SidebarTrigger::new(collapsed).id(Ids::Trigger));
        let row = rx::row().size_full();
        (if right { row.child(content).child(nav) } else { row.child(nav).child(content) }).into()
    });
    (app, log)
}

#[test]
fn a_sidebar_docks_to_either_edge() {
    let (app, _) = sidebar(1000.0, true);
    let nav = app.bounds(Ids::Nav);
    assert!((nav.x + nav.width - 1000.0).abs() < 0.5, "right edge: {nav:?}");
    assert!(app.bounds(Ids::Content).x < nav.x);
}

#[test]
fn a_trigger_opens_and_closes_the_sidebar_and_says_so() {
    let (mut app, _) = sidebar(1000.0, false);
    let trigger = named(&app, "Toggle sidebar");
    assert_eq!(trigger.expanded, Some(true));
    let wide = app.bounds(Ids::Nav).width;
    app.click(Ids::Trigger);
    assert_eq!(named(&app, "Toggle sidebar").expanded, Some(false));
    assert!(app.bounds(Ids::Nav).width < wide, "collapsed to its rail");
    app.click(Ids::Trigger);
    assert_eq!(app.bounds(Ids::Nav).width, wide);
}

#[test]
fn a_wide_window_pushes_the_content() {
    let (app, _) = sidebar(1000.0, false);
    let nav = app.bounds(Ids::Nav);
    assert!(app.bounds(Ids::Content).x >= nav.x + nav.width - 0.5, "the content starts after the sidebar");
}

#[test]
fn a_narrow_window_lays_the_sidebar_over_the_content_and_dismisses_it() {
    let (mut app, log) = sidebar(500.0, false);
    let (nav, content) = (app.bounds(Ids::Nav), app.bounds(Ids::Content));
    assert!(content.x < nav.x + nav.width, "a drawer over the content: {nav:?} {content:?}");
    assert!(content.x <= 60.0, "only the rail keeps its place: {content:?}");
    // A press on the scrim, beside the drawer.
    app.click(Target::Point(450.0, 250.0));
    assert_eq!(*log.borrow(), ["dismiss"]);
    assert_eq!(named(&app, "Toggle sidebar").expanded, Some(false));
    app.click(Ids::Trigger);
    app.click(Target::Named("Inbox"));
    app.press(Key::Escape);
    assert_eq!(*log.borrow(), ["dismiss", "dismiss"], "Escape dismisses it too");
}

// Table

#[derive(Clone, PartialEq, Debug)]
struct Person { id: u32, name: &'static str }

const PEOPLE: [Person; 3] = [Person { id: 1, name: "Grace" }, Person { id: 2, name: "Ada" }, Person { id: 3, name: "Linus" }];

fn table(rows: &'static [Person], clicks: Log) -> Harness {
    Harness::rx(600.0, 400.0, move |cx| {
        let checked = cx.input(Vec::<u32>::new());
        let people = cx.keyed::<u32, Person>();
        for p in rows { cx.insert(people, p.id, p.clone()); }
        let c = clicks.clone();
        rx::column().size_full()
            .child(rx::div().h(px(300.0)).w(px(600.0)).child(Table::new(people).label(Text::untranslated("People")).checked(checked).empty(Text::untranslated("Nobody here"))
                .column(|c| c.text(Text::untranslated("Name"), |_, p: &Person| Text::data(p.name)).width(px(100.0)).flex(1.0))
                .column(|c| c.text(Text::untranslated("Id"), |_, p: &Person| Text::data(p.id.to_string())).width(px(80.0)))
                .on_row_click(move |cx, id| c.borrow_mut().push(cx.get(people, id).map_or("", |p| p.name)))))
            .child(rx::text(move |cx| Text::data(format!("{:?}", cx[checked]))).id(Ids::Log))
            .into()
    })
}

fn checkbox(app: &Harness, name: &str, nth: usize) -> A11yNode { nodes(app, Role::Checkbox).into_iter().filter(|n| n.name == name).nth(nth).unwrap() }

#[test]
fn a_table_checks_rows_and_all_of_them() {
    let mut app = table(&PEOPLE, Log::default());
    assert_eq!(nodes(&app, Role::Checkbox).len(), 4, "one per row and one for all");
    let row = checkbox(&app, "Select row", 1);
    app.click(Target::Point(row.bounds.x + row.bounds.width / 2.0, row.bounds.y + row.bounds.height / 2.0));
    assert_eq!(app.text(Ids::Log), "[2]");
    assert!(painted(&app, IconName::Minus), "some checked: mixed");
    app.click(Target::Named("Select all rows"));
    assert_eq!(app.text(Ids::Log), "[1, 2, 3]", "every row shown");
    assert_eq!(checkbox(&app, "Select all rows", 0).checked, Some(true));
    app.click(Target::Named("Select all rows"));
    assert_eq!(app.text(Ids::Log), "[]", "and none");
}

#[test]
fn space_checks_the_selected_row() {
    let mut app = table(&PEOPLE, Log::default());
    // A click toggles the row's check (React Aria's toggle selection);
    // Space toggles it again.
    app.click("Linus");
    assert_eq!(app.text(Ids::Log), "[3]");
    app.press(Key::Space);
    assert_eq!(app.text(Ids::Log), "[]");
    app.press(Key::Space);
    assert_eq!(app.text(Ids::Log), "[3]");
}

#[test]
fn a_checkbox_click_does_not_select_or_click_the_row() {
    let clicks = Log::default();
    let mut app = table(&PEOPLE, clicks.clone());
    let row = checkbox(&app, "Select row", 0);
    app.click(Target::Point(row.bounds.x + row.bounds.width / 2.0, row.bounds.y + row.bounds.height / 2.0));
    assert!(clicks.borrow().is_empty());
    app.click("Ada");
    assert_eq!(*clicks.borrow(), ["Ada"], "a click on the row is heard");
}

#[test]
fn a_growing_column_fills_the_row() {
    let app = table(&PEOPLE, Log::default());
    let headers = nodes(&app, Role::ColumnHeader);
    let name = headers.iter().find(|n| n.name == "Name").unwrap().bounds;
    // 600 wide: 40 for the checkboxes, 80 for the ids, the rest the names'.
    assert!((name.width - 480.0).abs() < 1.0, "{name:?}");
}

#[test]
fn an_empty_table_says_so() {
    let app = table(&[], Log::default());
    assert!(app.exists("Nobody here"));
    let app = table(&PEOPLE, Log::default());
    assert!(!app.exists("Nobody here"));
}


