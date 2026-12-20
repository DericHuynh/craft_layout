//! GPUI-Kit tests that named behavior craft_ui lacked in `Resizable`,
//! `Sidebar`, `Calendar`, `Table` and `List`, ported once craft_ui gained
//! it: the same names, the same user-visible behavior, driven through
//! craft_ui's headless window. GPUI-Kit's splitter is craft_ui's
//! `Resizable` (pixel sizes rather than a ratio), and GPUI-Kit's
//! `SelectionModel` range selection is a `Table`'s or `List`'s checked
//! items, extended with Shift.
//!
//! The ledgers (`tests/gpuikit/elements_d.ledger`, `core.ledger`) point
//! here.

use craft_ui::a11y::{A11yNode, Orientation, Role};
use craft_ui::components::{IconName, Size};
use craft_ui::intl::Date;
use craft_ui::prelude::*;
use craft_ui::rx::components::*;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Left, Right, Nav, Trigger, Value, Log, November4, November30 }
impl Names<kind::Id> for Ids {}

fn t(s: &'static str) -> Text { Text::untranslated(s) }
fn nodes(app: &Harness, role: Role) -> Vec<A11yNode> { app.accessibility().into_iter().filter(|n| n.role == role).collect() }
fn node(app: &Harness, role: Role) -> A11yNode { nodes(app, role).into_iter().next().unwrap_or_else(|| panic!("no {role:?} in {:#?}", app.accessibility())) }
fn named(app: &Harness, name: &str) -> A11yNode { app.accessibility().into_iter().find(|n| n.name == name).unwrap_or_else(|| panic!("no node named {name}")) }
fn center(b: Bounds) -> (f32, f32) { (b.x + b.width / 2.0, b.y + b.height / 2.0) }
fn shift() -> Modifiers { Modifiers { shift: true, ..Default::default() } }

const SIZES: [Size; 4] = [Size::XSmall, Size::Small, Size::Medium, Size::Large];

mod splitter {
    //! GPUI-Kit's `splitter`: what a group of two panels does when its
    //! floors do not fit, with negative inputs, at each control size, as
    //! assistive technology hears it, and when a release is lost.
    use super::*;

    /// Two panels in a group `extent` wide (one pixel of it the handle's
    /// line), each with a range when given one, at `size` when given one,
    /// named when `name` is.
    fn group(extent: f32, ranges: Option<[(f32, f32); 2]>, size: Option<Size>, name: Option<&'static str>, vertical: bool) -> Harness {
        Harness::rx(1200.0, 1200.0, move |_| {
            let mut first = ResizablePanel::new(div().id(Ids::Left).size_full());
            let mut second = ResizablePanel::new(div().id(Ids::Right).size_full());
            if let Some([a, b]) = ranges { first = first.range(a.0, a.1); second = second.range(b.0, b.1); }
            let mut g = if vertical { Resizable::vertical() } else { Resizable::horizontal() }.panel(first).panel(second);
            if let Some(size) = size { g = g.with_size(size); }
            if let Some(name) = name { g = g.label(t(name)); }
            let frame = if vertical { div().w(px(100.0)).h(px(extent)) } else { div().w(px(extent)).h(px(100.0)) };
            column().p_0().child(frame.child(g)).into()
        })
    }

    fn widths(app: &Harness) -> (f32, f32) { (app.bounds(Ids::Left).width, app.bounds(Ids::Right).width) }
    fn close(a: (f32, f32), b: (f32, f32)) -> bool { (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01 }

    /// Floors of 200 and 100 in 100 pixels: the panels split two thirds
    /// to one third, and the handle cannot move off that. Sizes the app
    /// sets are held inside the floors the same way.
    #[test]
    fn unsatisfiable_floors_collapse_to_a_proportional_split() {
        let mut app = group(101.0, Some([(200.0, f32::INFINITY), (100.0, f32::INFINITY)]), None, None, false);
        let split = (200.0 / 3.0, 100.0 / 3.0);
        assert!(close(widths(&app), split), "a 200/100 pair of floors splits two thirds to the first, not {:?}", widths(&app));
        app.press(Key::Tab);
        for key in [Key::Home, Key::Left, Key::End, Key::Right] {
            app.press(key);
            assert!(close(widths(&app), split), "{key:?} moved it to {:?}", widths(&app));
        }
        let at = node(&app, Role::Separator).bounds;
        app.drag_by(Target::Point(center(at).0, center(at).1), (-50.0, 0.0));
        assert!(close(widths(&app), split), "a drag moved it to {:?}", widths(&app));

        // The app's own sizes, below a floor, are clamped.
        let app = Harness::rx(800.0, 300.0, |cx| {
            let sizes = cx.input(vec![10.0f32, 390.0]);
            column().p_0().child(div().w(px(401.0)).h(px(100.0)).child(Resizable::horizontal().sizes(sizes)
                .panel(ResizablePanel::new(div().id(Ids::Left).size_full()).range(100.0, f32::INFINITY))
                .panel(ResizablePanel::new(div().id(Ids::Right).size_full()).range(50.0, f32::INFINITY)))).into()
        });
        assert_eq!(widths(&app), (100.0, 300.0), "an app-set size below the floor");
    }

    /// A negative minimum is no minimum: Home drives the first panel to
    /// 0, not below, and that is what is announced.
    #[test]
    fn negative_inputs_are_treated_as_zero() {
        let mut app = group(401.0, Some([(-50.0, -10.0), (-30.0, f32::INFINITY)]), None, None, false);
        app.press(Key::Tab);
        app.press(Key::End);
        assert_eq!(widths(&app), (0.0, 400.0), "a negative maximum is 0 too");
        app.press(Key::Home);
        assert_eq!(widths(&app), (0.0, 400.0));
        assert_eq!(node(&app, Role::Separator).value, Some([0.0, 0.0, 400.0]));
    }

    /// A group's grip, step and floor at a size.
    fn metrics(size: Option<Size>, provided: Option<Size>) -> (f32, f32, f32) {
        let mut app = Harness::rx(1200.0, 300.0, move |cx| {
            let build = move |_: &mut Ui<'_>| -> View<'_> {
                let mut g = Resizable::horizontal()
                    .panel(ResizablePanel::new(div().id(Ids::Left).size_full()))
                    .panel(ResizablePanel::new(div().id(Ids::Right).size_full()));
                if let Some(size) = size { g = g.with_size(size); }
                column().p_0().child(div().w(px(1001.0)).h(px(100.0)).child(g)).into()
            };
            match provided { Some(p) => env::provide(env::ControlSize, Some(p), build), None => build(cx) }
        });
        let grip = node(&app, Role::Separator).bounds.width;
        app.press(Key::Tab);
        let before = widths(&app).0;
        app.press(Key::Right);
        let step = widths(&app).0 - before;
        app.press(Key::Home);
        let floor = widths(&app).0;
        (grip, step, floor)
    }

    /// The grip is two of a control's gaps, an arrow press one control's
    /// height, the default floor three heights; set on the group or
    /// provided to its subtree.
    #[test]
    fn every_dimension_comes_off_the_rung() {
        let expected = |size: Size| (size.gap() * 2.0, size.height(), size.height() * 3.0);
        for size in SIZES {
            assert_eq!(metrics(Some(size), None), expected(size), "{size:?}");
            assert_eq!(metrics(None, Some(size)), expected(size), "{size:?} from the subtree");
        }
        assert_eq!(metrics(None, None), expected(Size::Medium), "unsized, medium");
    }

    #[test]
    fn the_metrics_grow_with_the_rung() {
        let all: Vec<_> = SIZES.iter().map(|&s| metrics(Some(s), None)).collect();
        for pair in all.windows(2) {
            assert!(pair[0].0 < pair[1].0, "grip {pair:?}");
            assert!(pair[0].1 < pair[1].1, "step {pair:?}");
            assert!(pair[0].2 < pair[1].2, "floor {pair:?}");
        }
    }

    /// A panel with no range keeps more than the grip: a drag to the end
    /// leaves a panel, not a sliver.
    #[test]
    fn the_default_floor_is_bigger_than_the_band() {
        for size in SIZES {
            let (grip, _, floor) = metrics(Some(size), None);
            assert!(floor > grip, "{size:?}: a floor no bigger than the divider is not a floor");
            let mut app = group(1001.0, None, Some(size), None, false);
            let at = node(&app, Role::Separator).bounds;
            app.drag_by(Target::Point(center(at).0, center(at).1), (2000.0, 0.0));
            assert_eq!(widths(&app).1, floor, "{size:?}");
        }
    }

    /// The handle is a separator named by the group's label, with its
    /// position, range and step.
    #[test]
    fn a_splitter_announces_a_named_splitter_with_its_position() {
        let app = group(401.0, Some([(40.0, f32::INFINITY), (40.0, f32::INFINITY)]), None, Some("Editor and preview"), false);
        let handle = node(&app, Role::Separator);
        assert_eq!(handle.name, "Editor and preview");
        assert_eq!(handle.value, Some([200.0, 0.0, 400.0]));
        assert_eq!(handle.value_step, Some(Size::Medium.height()));
        assert!(app.audit().iter().all(|f| !format!("{f:?}").contains("Separator")), "{:?}", app.audit());
    }

    /// Between panels side by side the divider runs down; between stacked
    /// ones, across.
    #[test]
    fn the_divider_announces_which_way_it_runs() {
        let side_by_side = group(401.0, None, None, None, false);
        assert_eq!(node(&side_by_side, Role::Separator).orientation, Some(Orientation::Vertical));
        let stacked = group(401.0, None, None, None, true);
        assert_eq!(node(&stacked, Role::Separator).orientation, Some(Orientation::Horizontal));
    }

    /// The release the window never saw: a move with no button held ends
    /// the drag, and a later move with the button down does not resume it.
    #[test]
    fn a_move_with_no_button_held_ends_the_drag() {
        let mut app = group(401.0, Some([(0.0, f32::INFINITY), (0.0, f32::INFINITY)]), None, None, false);
        let (x, y) = center(node(&app, Role::Separator).bounds);
        app.pointer_down((x, y));
        app.pointer_move((x + 40.0, y), true);
        assert_eq!(widths(&app), (240.0, 160.0), "the drag follows the pointer");
        app.pointer_move((x + 100.0, y), false);
        let after_release = widths(&app);
        app.pointer_move((x + 156.0, y), true);
        assert_eq!(widths(&app), after_release, "the drag survived a move with no button held");
        app.pointer_up((x + 156.0, y));
        assert_eq!(widths(&app), after_release);
    }
}

mod sidebar {
    //! GPUI-Kit's `sidebar`: a trigger that can be disabled, and a panel
    //! held within the window.
    use super::*;

    fn sidebar(window: f32, width: Option<f32>, disabled: bool) -> Harness {
        Harness::rx(window, 500.0, move |cx| {
            let state = cx.input(false);
            let mut nav = Sidebar::new().label(t("Navigation")).id(Ids::Nav).collapsed(move |cx| cx[state])
                .group(SidebarGroup::new(t("Mailboxes")).child(SidebarItem::new(t("Inbox")).icon(IconName::Inbox)));
            if let Some(w) = width { nav = nav.w(px(w)); }
            let mut trigger = SidebarTrigger::new(state).id(Ids::Trigger);
            if disabled { trigger = trigger.disabled(|_| true); }
            row().size_full().child(nav).child(column().flex_1().child(trigger)).into()
        })
    }

    /// Whether Tab, round the window's stops, reaches the trigger.
    fn tab_reaches(app: &mut Harness) -> bool {
        (0..4).any(|_| { app.press(Key::Tab); named(app, "Toggle sidebar").focused })
    }

    /// The trigger takes focus; a disabled one declines it, says so, and a
    /// click on it changes nothing.
    #[test]
    fn the_trigger_takes_focus_and_a_disabled_one_declines_it() {
        let mut app = sidebar(1000.0, None, false);
        let trigger = named(&app, "Toggle sidebar");
        assert!(trigger.focusable && !trigger.disabled);
        assert!(tab_reaches(&mut app));

        let mut app = sidebar(1000.0, None, true);
        let trigger = named(&app, "Toggle sidebar");
        assert!(trigger.disabled, "it says why it declines focus");
        assert!(!tab_reaches(&mut app), "Tab passes it");
        app.click(Ids::Trigger);
        assert!(!named(&app, "Toggle sidebar").focused);
        assert_eq!(named(&app, "Toggle sidebar").expanded, Some(true), "a click on it collapses nothing");
        assert_eq!(app.bounds(Ids::Nav).width, 256.0);
    }

    /// 2000 pixels in an 800-pixel window is the window's width; 10 is the
    /// rail's 56.
    #[test]
    fn the_width_is_clamped_into_the_window() {
        let wide = sidebar(800.0, Some(2000.0), false);
        assert_eq!(wide.bounds(Ids::Nav).width, 800.0);
        let narrow = sidebar(800.0, Some(10.0), false);
        assert_eq!(narrow.bounds(Ids::Nav).width, 56.0, "never narrower than the rail");
    }
}

mod calendar {
    //! GPUI-Kit's `calendar`: a grid of six weeks, and a month the app can
    //! set.
    use super::*;
    use craft_ui::intl::Weekday;

    fn day(y: i32, m: u8, d: u8) -> Date { Date::new(y, m, d).unwrap() }

    /// The day cells' names, in order.
    fn days(app: &Harness) -> Vec<String> {
        // Day buttons live in grid cells, including the one prefixed with "Today".
        let tree = app.accessibility();
        let grid_cells: std::collections::HashSet<_> = tree.iter()
            .filter(|n| n.role == Role::GridCell).map(|n| n.id).collect();
        let mut cells: Vec<_> = tree.into_iter()
            .filter(|n| n.role == Role::Button && n.parent.is_some_and(|id| grid_cells.contains(&id)))
            .collect();
        cells.sort_by(|a, b| (a.bounds.y, a.bounds.x).partial_cmp(&(b.bounds.y, b.bounds.x)).unwrap());
        cells.into_iter().map(|n| n.name).collect()
    }

    fn calendar(today: Date, first: Weekday) -> Harness {
        Harness::rx(400.0, 600.0, move |cx| {
            let value = cx.input(None::<Date>);
            column().child(Calendar::new(value).today(today).first_day_of_week(first)).into()
        })
    }

    /// Always 42 days, from the first weekday on or before the first:
    /// August 2026 starts on a Saturday; February 2026 on a Sunday, and
    /// fills four weeks, and still shows six.
    #[test]
    fn the_grid_is_always_forty_two_days_starting_on_the_first_day_of_week() {
        let sunday = days(&calendar(day(2026, 8, 20), Weekday::Sunday));
        assert_eq!(sunday.len(), 42);
        assert_eq!(sunday[0], "Sunday, July 26, 2026");
        assert_eq!(sunday[25], "Today, Thursday, August 20, 2026");
        assert!(sunday.contains(&"Saturday, August 1, 2026".into()) && sunday.contains(&"Monday, August 31, 2026".into()));
        let monday = days(&calendar(day(2026, 8, 20), Weekday::Monday));
        assert_eq!(monday.len(), 42);
        assert_eq!(monday[0], "Monday, July 27, 2026");
        assert_eq!(monday[41], "Sunday, September 6, 2026", "42 days in a row");
        let february = days(&calendar(day(2026, 2, 10), Weekday::Sunday));
        assert_eq!(february.len(), 42);
        assert_eq!(february[0], "Sunday, February 1, 2026");
        assert_eq!(february[41], "Saturday, March 14, 2026");
    }

    /// The app turns the calendar to November (any day of it); the
    /// calendar says so once, and not again for another day of the same
    /// month, nor for the month it opened on.
    #[test]
    fn the_month_can_be_set_from_outside_and_says_so_once() {
        let heard: Rc<RefCell<Vec<Date>>> = Default::default();
        let h = heard.clone();
        let mut app = Harness::rx(400.0, 700.0, move |cx| {
            let value = cx.input(None::<Date>);
            let month = cx.input(day(2026, 8, 20));
            let h = h.clone();
            column()
                .child(Calendar::new(value).today(day(2026, 8, 20)).first_day_of_week(Weekday::Sunday).visible_month(month)
                    .on_month_change(move |_, first| h.borrow_mut().push(first)))
                .child(Button::new(t("November 4")).id(Ids::November4).on_click(move |cx| cx[month] = day(2026, 11, 4)))
                .child(Button::new(t("November 30")).id(Ids::November30).on_click(move |cx| cx[month] = day(2026, 11, 30)))
                .child(text(move |cx| Text::data(format!("{:?}", cx[month]))).id(Ids::Value))
                .into()
        });
        assert!(app.exists("August 2026"));
        assert!(heard.borrow().is_empty(), "the month it opens on is not a change");
        app.click(Ids::November4);
        app.click(Ids::November30);
        assert!(app.exists("November 2026"));
        assert_eq!(*heard.borrow(), [day(2026, 11, 1)]);
        // Its own arrows write the month back, and are heard too.
        app.click(Role::Button.named(craft_ui::strings::KitMessage::Next));
        assert!(app.exists("December 2026"));
        assert_eq!(app.text(Ids::Value), format!("{:?}", day(2026, 12, 1)));
        assert_eq!(*heard.borrow(), [day(2026, 11, 1), day(2026, 12, 1)]);
    }
}

mod table {
    //! GPUI-Kit's `table`: a cell of a wrapping column wraps.
    use super::*;

    /// In a 120-pixel column that wraps, a long name takes more lines,
    /// not more width.
    #[test]
    fn a_long_cell_wraps_instead_of_running_off_the_edge() {
        let long = "a repository name far too long to fit inside one hundred and twenty pixels";
        let app = Harness::rx(600.0, 400.0, move |cx| {
            let rows = cx.keyed::<u32, &'static str>();
            cx.insert(rows, 1, "gpui");
            cx.insert(rows, 2, long);
            column().size_full().child(div().h(px(300.0)).w(px(600.0)).child(Table::new(rows)
                .column(|c| c.text(t("Repository"), |_, name: &&'static str| Text::data(*name)).width(px(120.0)).wrap()))).into()
        });
        let cells = nodes(&app, Role::Cell);
        let (short, wrapped) = (cells[0].bounds, cells[1].bounds);
        assert_eq!(wrapped.width, short.width, "the long cell widened its column instead of wrapping");
        assert!(wrapped.height > short.height, "the long cell is one line tall, so it did not wrap: {short:?} {wrapped:?}");
        let words = app.bounds(long);
        assert!(words.x + words.width <= wrapped.x + wrapped.width + 0.5, "the text stays in its cell: {words:?} in {wrapped:?}");
    }
}

mod selection {
    //! GPUI-Kit's `SelectionModel::extend_to`: Shift selects the inclusive
    //! run from the anchor. Here, a `Table`'s checked rows and a `List`'s
    //! checked items, with Shift+click and Shift+Up and Down.
    use super::*;

    /// A table of rows 0 to 7, its checked rows' keys under `Ids::Log`.
    fn table() -> Harness {
        Harness::rx(600.0, 600.0, |cx| {
            let rows = cx.keyed::<u32, String>();
            for i in 0..8 { cx.insert(rows, i, format!("row {i}")); }
            let checked = cx.input(Vec::<u32>::new());
            column().size_full()
                .child(div().h(px(450.0)).w(px(600.0)).child(Table::new(rows).checked(checked)
                    .column(|c| c.text(t("Name"), |_, s: &String| Text::data(s.clone())))))
                .child(text(move |cx| Text::data(format!("{:?}", cx[checked]))).id(Ids::Log))
                .into()
        })
    }

    /// A list of a to h, its checked items under `Ids::Log`.
    fn list() -> Harness {
        Harness::rx(400.0, 600.0, |cx| {
            let selected = cx.input(None::<&'static str>);
            let checked = cx.input(Vec::<&'static str>::new());
            column()
                .child(List::new(selected).items(["a", "b", "c", "d", "e", "f", "g", "h"]).checked_items(checked))
                .child(text(move |cx| Text::data(format!("{:?}", cx[checked]))).id(Ids::Log))
                .into()
        })
    }

    fn row(i: u32) -> String { format!("row {i}") }

    #[test]
    fn extend_to_selects_the_inclusive_run_from_the_anchor() {
        let mut app = table();
        app.click(row(2).as_str());
        assert_eq!(app.text(Ids::Log), "[2]", "a plain click toggles the row's check, as React Aria's toggle selection does");
        app.click_with(row(5).as_str(), shift());
        assert_eq!(app.text(Ids::Log), "[2, 3, 4, 5]");
        // From the keyboard: Shift+Down twice from the anchor.
        let mut app = table();
        app.click(row(2).as_str());
        app.press_with(Key::Down, shift());
        app.press_with(Key::Down, shift());
        assert_eq!(app.text(Ids::Log), "[2, 3, 4]");
        assert_eq!(nodes(&app, Role::Row).iter().filter(|r| r.selected == Some(true)).count(), 3, "the checked rows are the selected ones");

        let mut app = list();
        app.click("c");
        app.press_with(Key::Down, shift());
        app.press_with(Key::Down, shift());
        assert_eq!(app.text(Ids::Log), r#"["c", "d", "e"]"#);
        assert_eq!(named(&app, "e").selected, Some(true), "the cursor moved on");
        assert_eq!(named(&app, "d").checked, Some(true));
    }

    #[test]
    fn extend_to_runs_backwards_from_the_anchor_too() {
        let mut app = table();
        app.click(row(5).as_str());
        app.click_with(row(2).as_str(), shift());
        assert_eq!(app.text(Ids::Log), "[2, 3, 4, 5]");
        let mut app = table();
        app.click(row(5).as_str());
        for _ in 0..3 { app.press_with(Key::Up, shift()); }
        assert_eq!(app.text(Ids::Log), "[2, 3, 4, 5]");

        let mut app = list();
        app.click("f");
        app.click_with("c", shift());
        assert_eq!(app.text(Ids::Log), r#"["c", "d", "e", "f"]"#);
    }

    /// Each extension measures from the same anchor: 2 to 5, then 2 to 3
    /// shrinks the run rather than adding to it.
    #[test]
    fn extend_to_measures_every_step_from_the_same_anchor() {
        let mut app = table();
        app.click(row(2).as_str());
        app.click_with(row(5).as_str(), shift());
        app.click_with(row(3).as_str(), shift());
        assert_eq!(app.text(Ids::Log), "[2, 3]");
        // Across the anchor, the run turns round it.
        app.click_with(row(0).as_str(), shift());
        assert_eq!(app.text(Ids::Log), "[0, 1, 2]");

        let mut app = list();
        app.click("b");
        for _ in 0..3 { app.press_with(Key::Down, shift()); }
        app.press_with(Key::Up, shift());
        assert_eq!(app.text(Ids::Log), r#"["b", "c", "d"]"#);
    }

    /// With nothing selected yet there is no anchor: Shift selects the one
    /// row, which becomes the anchor.
    #[test]
    fn extend_to_with_no_anchor_is_a_plain_select() {
        let mut app = table();
        app.click_with(row(4).as_str(), shift());
        assert_eq!(app.text(Ids::Log), "[4]");
        app.click_with(row(6).as_str(), shift());
        assert_eq!(app.text(Ids::Log), "[4, 5, 6]", "4 became the anchor");

        let mut app = list();
        app.click_with("d", shift());
        assert_eq!(app.text(Ids::Log), r#"["d"]"#);
        app.click_with("b", shift());
        assert_eq!(app.text(Ids::Log), r#"["b", "c", "d"]"#);
    }
}
