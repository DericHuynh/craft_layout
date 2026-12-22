//! GPUI-Kit's `splitter`, `sidebar`, `table` and `calendar` tests, ported:
//! the same names, the same user-visible behavior, driven through
//! craft_ui's headless window. GPUI-Kit's splitter is craft_ui's
//! `Resizable`, which keeps pixel sizes rather than a ratio: a GPUI-Kit
//! ratio of the usable space is a panel's width here, and a floor is a
//! panel's minimum (`ResizablePanel::range`).
//!
//! The ledger (`tests/gpuikit/elements_d.ledger`) says which tests are
//! here, which do not apply, and which name behavior craft_ui lacks.

use craft_ui::a11y::{A11yNode, Role};
use craft_ui::components::IconName;
use craft_ui::intl::Date;
use craft_ui::prelude::*;
use craft_ui::rx::components::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Left, Right, Nav, Content, Trigger, Value, Log, Header, Footer }
impl Names<kind::Id> for Ids {}

type Log = Rc<RefCell<Vec<String>>>;

fn nodes(app: &Harness, role: Role) -> Vec<A11yNode> { app.accessibility().into_iter().filter(|n| n.role == role).collect() }
fn node(app: &Harness, role: Role) -> A11yNode { nodes(app, role).into_iter().next().unwrap_or_else(|| panic!("no {role:?} in {:#?}", app.accessibility())) }
fn named(app: &Harness, name: &str) -> A11yNode { app.accessibility().into_iter().find(|n| n.name == name).unwrap_or_else(|| panic!("no node named {name}")) }
fn center(b: Bounds) -> Target<'static> { Target::Point(b.x + b.width / 2.0, b.y + b.height / 2.0) }
fn painted(app: &Harness, icon: IconName) -> bool { format!("{:?}", app.paint().ops).contains(icon.path()) }

mod splitter {
    //! GPUI-Kit's `splitter`: a divider between two panes that a drag and
    //! the keyboard move, within each pane's floor.
    use super::*;

    /// A group of two panels, `extent` pixels along its axis (one of them
    /// the handle's line, so 401 leaves 400 to share), with ranges for its
    /// two panels; a parent that counts the keys that reach it.
    struct Split { app: Harness, resized: Rc<RefCell<Vec<Vec<f32>>>>, bubbled: Rc<Cell<u32>>, vertical: bool }

    fn split(vertical: bool, extent: f32, first: (f32, f32), second: (f32, f32)) -> Split {
        let resized: Rc<RefCell<Vec<Vec<f32>>>> = Default::default();
        let bubbled = Rc::new(Cell::new(0));
        let (r, b) = (resized.clone(), bubbled.clone());
        let app = Harness::rx(800.0, 800.0, move |_| {
            let group = if vertical { Resizable::vertical() } else { Resizable::horizontal() };
            let group = group
                .panel(ResizablePanel::new(div().id(Ids::Left).size_full()).range(first.0, first.1))
                .panel(ResizablePanel::new(div().id(Ids::Right).size_full()).range(second.0, second.1))
                .on_resize(move |_, sizes| r.borrow_mut().push(sizes.to_vec()));
            let frame = if vertical { div().w(px(100.0)).h(px(extent)) } else { div().w(px(extent)).h(px(100.0)) };
            column().p_0().on(KeyDown, move |_, _| b.set(b.get() + 1)).child(frame.child(group)).into()
        });
        Split { app, resized, bubbled, vertical }
    }

    fn free(extent: f32) -> Split { split(false, extent, (0.0, f32::INFINITY), (0.0, f32::INFINITY)) }

    impl Split {
        /// The two panels' sizes along the axis.
        fn sizes(&self) -> (f32, f32) {
            let (a, b) = (self.app.bounds(Ids::Left), self.app.bounds(Ids::Right));
            if self.vertical { (a.height, b.height) } else { (a.width, b.width) }
        }
        fn handle(&self) -> A11yNode { node(&self.app, Role::Separator) }
        fn focus(&mut self) -> &mut Self { self.app.press(Key::Tab); assert!(self.handle().focused); self }
        fn press(&mut self, key: Key) -> (f32, f32) { self.app.press(key); self.sizes() }
        fn drag_by(&mut self, by: (f32, f32)) -> (f32, f32) {
            let at = self.handle().bounds;
            self.app.drag_by(center(at), by);
            self.sizes()
        }
    }

    /// The handle's line is a real child, so it is not part of what the
    /// panels share: 401 pixels less the 1-pixel line is exactly two halves
    /// of 200.
    #[test]
    fn the_band_is_taken_out_before_the_ratio_divides_anything() {
        let s = free(401.0);
        assert_eq!(s.sizes(), (200.0, 200.0));
        assert_eq!(s.sizes().0 + s.sizes().1, 400.0, "the line's pixel is not shared");
    }

    /// A 100px floor on the first and a 50px floor on the second, in 400px
    /// of usable space: the handle reaches from 100 to 350.
    #[test]
    fn the_floors_bound_the_range_at_both_ends() {
        let mut s = split(false, 401.0, (100.0, f32::INFINITY), (50.0, f32::INFINITY));
        s.focus();
        assert_eq!(s.press(Key::Home), (100.0, 300.0), "the first's floor");
        assert_eq!(s.press(Key::End), (350.0, 50.0), "the second's floor");
    }

    /// A drag and a key both land inside the floors, from any request.
    #[test]
    fn clamping_holds_a_ratio_inside_the_floors() {
        let mut s = split(false, 401.0, (100.0, f32::INFINITY), (50.0, f32::INFINITY));
        assert_eq!(s.sizes(), (200.0, 200.0), "a size inside the floors is kept");
        assert_eq!(s.drag_by((-400.0, 0.0)), (100.0, 300.0));
        assert_eq!(s.drag_by((1000.0, 0.0)), (350.0, 50.0));
        s.focus();
        assert_eq!(s.press(Key::Right), (350.0, 50.0), "already at the floor");
        assert_eq!(s.press(Key::Home), (100.0, 300.0));
        assert_eq!(s.press(Key::Left), (100.0, 300.0));
    }

    /// A position along the group reads back as the size it means: the
    /// handle dragged to x = 100 leaves the first panel 100 wide, to 300,
    /// 300 wide.
    #[test]
    fn a_position_reads_back_as_the_ratio_it_means() {
        let mut s = free(401.0);
        let at = s.handle().bounds;
        let (x, y) = (at.x + at.width / 2.0, at.y + at.height / 2.0);
        s.app.drag(Target::Point(x, y), (100.0, y));
        assert_eq!(s.sizes(), (100.0, 300.0));
        let at = s.handle().bounds;
        let (x, y) = (at.x + at.width / 2.0, at.y + at.height / 2.0);
        s.app.drag(Target::Point(x, y), (300.0, y));
        assert_eq!(s.sizes(), (300.0, 100.0));
    }

    /// A drag that runs past the end of the group stops at the floor.
    #[test]
    fn a_drag_past_either_end_stops_at_the_floor() {
        let mut s = split(false, 401.0, (100.0, f32::INFINITY), (50.0, f32::INFINITY));
        assert_eq!(s.drag_by((-500.0, 0.0)), (100.0, 300.0));
        assert_eq!(s.drag_by((5000.0, 0.0)), (350.0, 50.0));
    }

    /// A group with no room even for its handle's line: nothing panics, and
    /// keys and drags on it leave the sizes finite.
    #[test]
    fn a_container_smaller_than_the_band_does_not_panic() {
        for extent in [0.0, 0.5] {
            let mut s = split(false, extent, (100.0, f32::INFINITY), (50.0, f32::INFINITY));
            let (a, b) = s.sizes();
            assert!(a.is_finite() && b.is_finite());
            s.app.press(Key::Tab);
            for key in [Key::Right, Key::Left, Key::Home, Key::End] { s.app.press(key); }
            let (a, b) = s.sizes();
            assert!(a.is_finite() && b.is_finite(), "{a} {b}");
        }
    }

    /// No floors: the handle reaches both ends.
    #[test]
    fn with_no_floors_the_whole_range_is_available() {
        let mut s = free(401.0);
        s.focus();
        assert_eq!(s.press(Key::Home), (0.0, 400.0));
        assert_eq!(s.press(Key::End), (400.0, 0.0));
    }

    /// One arrow press moves the handle a fixed step of the usable space,
    /// whatever the group's size: one control's height, 32 pixels.
    #[test]
    fn one_arrow_press_is_a_fraction_of_the_usable_space() {
        for extent in [401.0, 601.0] {
            let mut s = free(extent);
            let (a, b) = s.sizes();
            s.focus();
            assert_eq!(s.press(Key::Right), (a + 32.0, b - 32.0), "in {extent}");
        }
    }

    /// The handle's grip, what a pointer has to hit, is several times
    /// wider than the hairline it draws.
    #[test]
    fn the_band_is_much_wider_than_the_hairline_it_draws() {
        for vertical in [false, true] {
            let s = split(vertical, 401.0, (0.0, f32::INFINITY), (0.0, f32::INFINITY));
            let grip = s.handle().bounds;
            let (left, right) = (s.app.bounds(Ids::Left), s.app.bounds(Ids::Right));
            let (grip, line) = if vertical { (grip.height, right.y - (left.y + left.height)) } else { (grip.width, right.x - (left.x + left.width)) };
            assert_eq!(line, 1.0, "a hairline between the panels");
            assert!(grip >= 6.0 * line, "the grip is {grip} wide");
        }
    }

    /// Side by side, Left and Right move the handle; stacked, Up and Down.
    #[test]
    fn the_arrows_on_the_split_axis_move_the_divider_one_step() {
        let mut s = split(false, 401.0, (0.0, f32::INFINITY), (0.0, f32::INFINITY));
        s.focus();
        assert_eq!(s.press(Key::Right), (232.0, 168.0));
        assert_eq!(s.press(Key::Left), (200.0, 200.0));
        let mut s = split(true, 401.0, (0.0, f32::INFINITY), (0.0, f32::INFINITY));
        s.focus();
        assert_eq!(s.press(Key::Down), (232.0, 168.0));
        assert_eq!(s.press(Key::Up), (200.0, 200.0));
    }

    /// The cross-axis arrows (and Enter, Escape) are left alone, and go on
    /// to what holds the group: a splitter inside a scrolling pane must not
    /// eat the keys that scroll it.
    #[test]
    fn the_cross_axis_arrows_are_not_this_elements() {
        for (vertical, keys) in [(false, [Key::Up, Key::Down]), (true, [Key::Left, Key::Right])] {
            let mut s = split(vertical, 401.0, (0.0, f32::INFINITY), (0.0, f32::INFINITY));
            s.focus();
            let before = s.bubbled.get();
            for key in keys.into_iter().chain([Key::Enter, Key::Escape]) {
                assert_eq!(s.press(key), (200.0, 200.0), "{key:?} moved the divider");
            }
            assert_eq!(s.bubbled.get() - before, 4, "the keys reach the parent");
            // Its own keys stop with it.
            s.press(if vertical { Key::Down } else { Key::Right });
            assert_eq!(s.bubbled.get() - before, 4);
        }
    }

    /// Home and End take the handle to the two floors.
    #[test]
    fn home_and_end_go_to_the_two_floors() {
        let mut s = split(false, 401.0, (40.0, f32::INFINITY), (40.0, f32::INFINITY));
        s.focus();
        assert_eq!(s.press(Key::Home), (40.0, 360.0));
        assert_eq!(s.press(Key::End), (360.0, 40.0));
    }

    #[test]
    fn the_arrows_stop_at_the_floors_too() {
        let mut s = split(false, 401.0, (40.0, f32::INFINITY), (40.0, f32::INFINITY));
        s.focus();
        s.press(Key::Home);
        assert_eq!(s.press(Key::Left), (40.0, 360.0));
        s.press(Key::End);
        assert_eq!(s.press(Key::Right), (360.0, 40.0));
        assert_eq!(s.resized.borrow().len(), 2, "a key that moves nothing reports nothing");
    }

    /// The position assistive technology hears is the one drawn, clamped
    /// the same way: value, minimum, maximum.
    #[test]
    fn the_announced_position_is_clamped_like_the_drawn_one() {
        let mut s = split(false, 401.0, (100.0, f32::INFINITY), (50.0, f32::INFINITY));
        assert_eq!(s.handle().value, Some([200.0, 0.0, 400.0]));
        s.drag_by((-1000.0, 0.0));
        assert_eq!(s.handle().value, Some([100.0, 0.0, 400.0]));
        assert_eq!(s.sizes().0, 100.0);
    }

    /// The handle always has a name to be announced by.
    #[test]
    fn a_splitter_is_one_of_the_roles_that_must_be_named() {
        let s = free(401.0);
        assert!(!s.handle().name.is_empty());
        assert!(s.app.audit().iter().all(|f| !format!("{f:?}").contains("Separator")), "{:?}", s.app.audit());
    }

    #[test]
    fn a_splitter_declares_that_it_takes_keyboard_focus() {
        let s = free(401.0);
        let handle = s.handle();
        assert!(handle.focusable && !handle.skip_tab);
    }

    #[test]
    fn a_side_by_side_splitter_draws() {
        let s = free(401.0);
        let (a, b) = (s.app.bounds(Ids::Left), s.app.bounds(Ids::Right));
        assert_eq!((a.height, b.height), (100.0, 100.0));
        assert!(b.x > a.x + a.width - 0.5, "side by side: {a:?} {b:?}");
    }

    #[test]
    fn a_stacked_splitter_draws() {
        let s = split(true, 401.0, (0.0, f32::INFINITY), (0.0, f32::INFINITY));
        let (a, b) = (s.app.bounds(Ids::Left), s.app.bounds(Ids::Right));
        assert_eq!((a.width, b.width), (100.0, 100.0));
        assert!(b.y > a.y + a.height - 0.5, "stacked: {a:?} {b:?}");
        assert_eq!(s.sizes(), (200.0, 200.0));
    }

    /// Tab reaches the handle, and the arrows then move it.
    #[test]
    fn tab_reaches_the_band() {
        let mut s = free(401.0);
        s.app.press(Key::Tab);
        assert!(s.handle().focused);
        let (a, _) = s.press(Key::Right);
        assert!(a > 200.0, "the divider moved, but not rightwards: {a}");
        assert!(!s.resized.borrow().is_empty());
    }

    /// A 100px drag across 400px of usable space moves the boundary from
    /// the middle to three quarters, and reports it.
    #[test]
    fn dragging_the_band_moves_the_boundary() {
        let mut s = free(401.0);
        assert_eq!(s.drag_by((100.0, 0.0)), (300.0, 100.0));
        assert_eq!(*s.resized.borrow(), [vec![300.0, 100.0]]);
    }

    /// A press off the boundary's centre does not move it, and the drag
    /// that follows is relative to where it was grabbed.
    #[test]
    fn grabbing_the_band_off_centre_does_not_jump_the_divider() {
        let mut s = free(401.0);
        let grip = s.handle().bounds;
        let (x, y) = (grip.x + 1.0, grip.y + grip.height / 2.0);
        s.app.click(Target::Point(x, y));
        assert_eq!(s.sizes(), (200.0, 200.0), "pressing on the band moved the divider");
        assert!(s.resized.borrow().is_empty());
        s.app.drag(Target::Point(x, y), (x + 40.0, y));
        assert_eq!(s.sizes(), (240.0, 160.0), "a 40px drag from an off-centre grab lands 40px on");
    }

    #[test]
    fn a_stacked_splitter_drags_vertically() {
        let mut s = split(true, 401.0, (0.0, f32::INFINITY), (0.0, f32::INFINITY));
        assert_eq!(s.drag_by((0.0, -100.0)), (100.0, 300.0));
        assert_eq!(s.drag_by((100.0, 0.0)), (100.0, 300.0), "a drag across its axis moves nothing");
    }

    /// The floors hold against a real drag: a 40px floor in 400px leaves
    /// 360 as the most the first panel takes.
    #[test]
    fn a_drag_past_the_end_stops_at_the_floor() {
        let mut s = split(false, 401.0, (0.0, f32::INFINITY), (40.0, f32::INFINITY));
        assert_eq!(s.drag_by((300.0, 0.0)), (360.0, 40.0));
    }

    /// A group whose sizes the app keeps and never changes is a fixed
    /// divider: a drag and a key move nothing.
    #[test]
    fn a_splitter_with_no_handler_does_not_move() {
        let mut app = Harness::rx(800.0, 300.0, |_| {
            column().p_0().child(div().w(px(401.0)).h(px(100.0)).child(Resizable::horizontal()
                .sizes(Binding::split(|_| vec![200.0, 200.0], |_, _| {}))
                .panel(ResizablePanel::new(div().id(Ids::Left).size_full()))
                .panel(ResizablePanel::new(div().id(Ids::Right).size_full())))).into()
        });
        let grip = node(&app, Role::Separator).bounds;
        app.drag_by(center(grip), (100.0, 0.0));
        assert_eq!(app.bounds(Ids::Left).width, 200.0);
        app.press(Key::Tab);
        app.press(Key::Right);
        assert_eq!(app.bounds(Ids::Left).width, 200.0);
    }
}

mod sidebar {
    //! GPUI-Kit's `sidebar`: a panel that collapses to a rail, pushes the
    //! content in a wide window and lies over it below a breakpoint, and a
    //! trigger that opens and closes it.
    use super::*;

    /// A sidebar beside content in a window `width` wide, collapsed or
    /// not, a drawer below 640 when `overlay`.
    fn sidebar(width: f32, collapsed: bool, overlay: bool, sized: Option<f32>) -> Harness {
        Harness::rx(width, 500.0, move |cx| {
            let state = cx.input(collapsed);
            let mut nav = Sidebar::new().label(Text::untranslated("Navigation")).id(Ids::Nav).collapsed(move |cx| cx[state])
                .on_dismiss(move |cx| cx[state] = true)
                .header(Button::new(Text::untranslated("New")).id(Ids::Header))
                .group(SidebarGroup::new(Text::untranslated("Mailboxes"))
                    .child(SidebarItem::new(Text::untranslated("Inbox")).icon(IconName::Inbox))
                    .child(SidebarItem::new(Text::untranslated("Sent")).icon(IconName::Send)))
                .footer(column().child(Separator::horizontal()).child(Button::new(Text::untranslated("Settings")).id(Ids::Footer)));
            if overlay { nav = nav.overlay_below(640.0); }
            if let Some(w) = sized { nav = nav.w(px(w)); }
            row().size_full().child(nav)
                .child(column().id(Ids::Content).flex_1().child(SidebarTrigger::new(state).id(Ids::Trigger)))
                .into()
        })
    }

    /// The panel's width, and where the content starts (its footprint).
    fn layout(app: &Harness) -> (f32, f32) { (app.bounds(Ids::Nav).width, app.bounds(Ids::Content).x) }

    #[test]
    fn the_trigger_announces_a_named_button_with_its_state() {
        for collapsed in [false, true] {
            let app = sidebar(1000.0, collapsed, false, None);
            let trigger = named(&app, "Toggle sidebar");
            assert_eq!(trigger.role, Role::Button);
            assert_eq!(trigger.expanded, Some(!collapsed), "the state belongs on the control that changes it");
        }
    }

    /// The panel is a landmark, not a control: it does not take focus.
    #[test]
    fn the_region_is_not_asked_about_keyboard_focus() {
        let app = sidebar(1000.0, false, false, None);
        assert!(!node(&app, Role::Navigation).focusable);
        assert!(app.audit().iter().all(|f| !format!("{f:?}").contains("Navigation")), "{:?}", app.audit());
    }

    /// A landmark named by its label; with none, it has no name.
    #[test]
    fn the_region_is_a_landmark_named_by_its_label() {
        let app = sidebar(1000.0, false, false, None);
        assert_eq!(node(&app, Role::Navigation).name, "Navigation");
        let unnamed = Harness::rx(800.0, 400.0, |_| row().child(Sidebar::new().group(SidebarGroup::untitled().child(SidebarItem::new(Text::untranslated("Inbox"))))).into());
        assert_eq!(node(&unnamed, Role::Navigation).name, "");
    }

    /// Collapsed, it is a rail of 56, and the content starts after it, in a
    /// wide window and below the breakpoint alike.
    #[test]
    fn a_collapsed_sidebar_is_a_rail_and_always_pushes() {
        for width in [1000.0, 500.0] {
            let app = sidebar(width, true, true, None);
            assert_eq!(layout(&app), (56.0, 56.0), "in {width}");
        }
    }

    #[test]
    fn an_expanded_sidebar_pushes_in_a_wide_window() {
        let app = sidebar(1000.0, false, true, None);
        assert_eq!(layout(&app), (256.0, 256.0), "a pushed panel's footprint is its width");
    }

    /// Below the breakpoint, open, the panel keeps its width over the
    /// content, and only the rail keeps its place in the flow, so the
    /// content does not reflow as the drawer opens.
    #[test]
    fn an_expanded_sidebar_overlays_below_the_breakpoint() {
        let mut app = sidebar(500.0, false, true, None);
        assert_eq!(layout(&app), (256.0, 56.0));
        app.click(Ids::Trigger);
        app.click(Ids::Trigger);
        assert_eq!(app.bounds(Ids::Content).x, 56.0, "collapsing and opening do not move the content");
    }

    #[test]
    fn never_overlay_pushes_however_narrow_the_window_is() {
        let app = sidebar(400.0, false, false, None);
        let (panel, content) = layout(&app);
        assert!(content >= panel - 0.5, "the content starts after the panel: {panel} {content}");
    }

    /// A window narrower than the rail is a real state during a resize.
    #[test]
    fn a_window_narrower_than_the_rail_does_not_panic() {
        let mut app = sidebar(20.0, false, true, None);
        app.resize(10.0, 500.0);
        app.click(Ids::Trigger);
        assert!(app.bounds(Ids::Nav).width.is_finite());
    }

    /// The rail fits an item's icon and the panel's padding either side.
    #[test]
    fn the_rail_is_one_icon_control_plus_the_panels_padding() {
        let app = sidebar(1000.0, true, false, None);
        let rail = app.bounds(Ids::Nav);
        let item = named(&app, "Inbox").bounds;
        assert!(item.x - rail.x >= 8.0, "padding before: {item:?} in {rail:?}");
        assert!(rail.x + rail.width - (item.x + item.width) >= 8.0, "padding after: {item:?} in {rail:?}");
        assert!(item.width >= 32.0, "an icon control: {item:?}");
    }

    #[test]
    fn an_expanded_panel_draws_in_a_wide_window() {
        let app = sidebar(1000.0, false, true, None);
        assert!(app.exists("Mailboxes") && app.exists("Inbox") && app.exists("Sent"));
    }

    #[test]
    fn a_collapsed_panel_draws_its_rail() {
        let app = sidebar(1000.0, true, true, None);
        assert!(!app.exists("Mailboxes") && !app.exists("Inbox"), "labels hide");
        assert!(painted(&app, IconName::Inbox) && painted(&app, IconName::Send), "its icons draw");
        assert_eq!(named(&app, "Inbox").role, Role::Button, "and keep their names");
    }

    /// The drawer branch: over the content, above a scrim a press on
    /// dismisses.
    #[test]
    fn an_expanded_panel_draws_as_a_drawer_in_a_narrow_window() {
        let mut app = sidebar(500.0, false, true, None);
        let (nav, content) = (app.bounds(Ids::Nav), app.bounds(Ids::Content));
        assert!(content.x < nav.x + nav.width, "over the content: {nav:?} {content:?}");
        assert!(app.exists("Inbox"));
        app.click(Target::Point(450.0, 250.0));
        assert_eq!(named(&app, "Toggle sidebar").expanded, Some(false), "the scrim dismissed it");
    }

    /// Buttons and a separator in the panel's header and footer, drawn and
    /// usable inside an open drawer.
    #[test]
    fn the_documented_composition_draws_inside_a_drawer() {
        let mut app = sidebar(500.0, false, true, None);
        assert!(app.exists(Ids::Header) && app.exists(Ids::Footer));
        assert!(!nodes(&app, Role::Separator).is_empty());
        let nav = app.bounds(Ids::Nav);
        let footer = app.bounds(Ids::Footer);
        assert!(footer.x >= nav.x && footer.x + footer.width <= nav.x + nav.width, "{footer:?} in {nav:?}");
        app.click(Ids::Footer);
        assert_eq!(named(&app, "Toggle sidebar").expanded, Some(true), "a press inside the drawer does not dismiss it");
    }
}

mod table {
    //! GPUI-Kit's `table`: columns that line up, sort and select.
    use super::*;

    #[derive(Clone, PartialEq, Debug)]
    struct Repo { id: u32, name: String, stars: u32 }

    fn repos(n: u32) -> Vec<Repo> {
        (1..=n).map(|i| Repo { id: i, name: format!("repo-{i:02}"), stars: (i * 37) % 100 }).collect()
    }

    struct Options { rows: u32, checked: Option<Vec<u32>>, sortable: bool, height: f32 }

    fn table(o: Options, log: Log) -> Harness {
        let Options { rows, checked, sortable, height } = o;
        Harness::rx(600.0, 800.0, move |cx| {
            let sort = cx.input(Some((0usize, SortOrder::Ascending)));
            let picked = cx.input(checked.clone().unwrap_or_default());
            let data = cx.keyed::<u32, Repo>();
            for r in repos(rows) { cx.insert(data, r.id, r); }
            let mut t = Table::new(data).label(Text::untranslated("Repos")).sort(sort)
                .column(|c| { let c = c.text(Text::untranslated("Name"), |_, r: &Repo| Text::data(r.name.clone())).width(px(200.0)); if sortable { c.sort_by_key(|r: &Repo| r.name.clone()) } else { c } })
                .column(|c| { let c = c.text(Text::untranslated("Stars"), |_, r: &Repo| Text::data(r.stars.to_string())).width(px(100.0)); if sortable { c.sort_by_key(|r: &Repo| r.stars) } else { c } })
                .column(|c| c.text(Text::untranslated("Notes"), |_, _: &Repo| Text::data("-")).flex(1.0));
            if checked.is_some() { t = t.checked(picked); }
            let l = log.clone();
            t = t.on_row_click(move |cx, id| l.borrow_mut().push(format!("open {}", cx.get(data, id).map_or(0, |r| r.id))));
            column().size_full()
                .child(div().h(px(height)).w(px(600.0)).child(t))
                .child(text(move |cx| Text::data(format!("{:?} {:?}", cx[sort], cx[picked]))).id(Ids::Log))
                .into()
        })
    }

    fn opts(rows: u32) -> Options { Options { rows, checked: None, sortable: true, height: 400.0 } }

    fn header(app: &Harness, name: &str) -> A11yNode { nodes(app, Role::ColumnHeader).into_iter().find(|n| n.name == name).unwrap() }

    /// A column made with no options: its cells sit at its start, it does
    /// not sort, and it takes its default width (160; craft_ui's columns
    /// are fixed unless asked to grow with `flex`).
    #[test]
    fn a_column_defaults_to_flexible_leading_and_inert() {
        let mut app = Harness::rx(600.0, 400.0, |cx| {
            let data = cx.keyed::<u32, Repo>();
            for r in repos(3) { cx.insert(data, r.id, r); }
            column().size_full().child(div().h(px(300.0)).child(Table::new(data)
                .column(|c| c.text(Text::untranslated("Name"), |_, r: &Repo| Text::data(r.name.clone()))))).into()
        });
        let name = header(&app, "Name");
        assert!(!name.focusable, "an inert heading is no tab stop");
        assert_eq!(name.width_of(), 160.0);
        let cell = app.bounds("repo-01");
        assert!(cell.x - name.bounds.x < 16.0, "leading: {cell:?} in {:?}", name.bounds);
        app.click(Role::ColumnHeader.labeled("Name"));
        assert_eq!(nodes(&app, Role::Cell).len(), 3);
        let texts: Vec<_> = app.texts().into_iter().filter(|t| t.starts_with("repo-")).collect();
        assert_eq!(texts, ["repo-01", "repo-02", "repo-03"], "a click on it sorts nothing");
    }

    trait Width { fn width_of(&self) -> f32; }
    impl Width for A11yNode { fn width_of(&self) -> f32 { self.bounds.width } }

    /// The sorted column reverses; another starts ascending. (craft_ui
    /// goes on from descending to unsorted, where GPUI-Kit goes back to
    /// ascending.)
    #[test]
    fn the_sort_toggle_reverses_one_column_and_starts_the_others_ascending() {
        let mut app = table(opts(3), Log::default());
        assert!(app.text(Ids::Log).starts_with("Some((0, Ascending))"));
        app.click(Role::ColumnHeader.labeled("Name"));
        assert!(app.text(Ids::Log).starts_with("Some((0, Descending))"));
        app.click(Role::ColumnHeader.labeled("Stars"));
        assert!(app.text(Ids::Log).starts_with("Some((1, Ascending))"));
        app.click(Role::ColumnHeader.labeled("Stars"));
        assert!(app.text(Ids::Log).starts_with("Some((1, Descending))"));
        app.click(Role::ColumnHeader.labeled("Name"));
        assert!(app.text(Ids::Log).starts_with("Some((0, Ascending))"), "from another column's sort, ascending");
    }

    /// No checkboxes unless the app keeps the checked rows; then one per
    /// row and one for all.
    #[test]
    fn the_selection_column_appears_only_when_a_handler_asks_for_it() {
        let plain = table(opts(3), Log::default());
        assert!(nodes(&plain, Role::Checkbox).is_empty());
        let selectable = table(Options { checked: Some(vec![]), ..opts(3) }, Log::default());
        let boxes: Vec<_> = nodes(&selectable, Role::Checkbox).into_iter().map(|n| n.name).collect();
        assert_eq!(boxes, ["Select all rows", "Select row", "Select row", "Select row"]);
    }

    /// None checked, some, all: unchecked, mixed, checked. An empty table's
    /// is unchecked.
    #[test]
    fn the_header_checkbox_has_three_states() {
        let state = |checked: Vec<u32>, rows: u32| {
            let app = table(Options { rows, checked: Some(checked), ..opts(rows) }, Log::default());
            (named(&app, "Select all rows").checked, painted(&app, IconName::Minus))
        };
        assert_eq!(state(vec![], 3), (Some(false), false));
        assert_eq!(state(vec![1], 3).1, true, "some: mixed");
        assert_eq!(state(vec![1, 2, 3], 3), (Some(true), false));
        assert_eq!(state(vec![], 0), (Some(false), false));
    }

    /// Every cell starts where its heading does and is as wide.
    fn lined_up(app: &Harness) {
        let headers: Vec<_> = nodes(app, Role::ColumnHeader).into_iter().map(|n| n.bounds).collect();
        let rows: Vec<_> = nodes(app, Role::Row).into_iter().skip(1).collect();
        assert!(!rows.is_empty());
        for (r, row) in rows.iter().enumerate() {
            let cells: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::Cell && n.parent == Some(row.id)).map(|n| n.bounds).collect();
            assert_eq!(cells.len(), headers.len(), "row {r}");
            for (c, (cell, head)) in cells.iter().zip(&headers).enumerate() {
                assert_eq!(cell.x, head.x, "row {r} column {c} does not start where its header does");
                assert_eq!(cell.width, head.width, "row {r} column {c} is not as wide as its header");
            }
        }
    }

    #[test]
    fn every_column_lines_up_in_the_header_and_in_every_row() {
        lined_up(&table(Options { checked: Some(vec![]), ..opts(5) }, Log::default()));
    }

    #[test]
    fn the_columns_still_line_up_when_the_body_scrolls() {
        let mut app = table(Options { rows: 40, checked: Some(vec![]), sortable: true, height: 200.0 }, Log::default());
        let first = app.bounds("repo-03").y;
        app.scroll("repo-03", 300.0);
        assert!(!app.exists("repo-01") || app.bounds("repo-03").y < first, "the body did not scroll");
        lined_up(&app);
    }

    /// A short table holds its header still above a body that scrolls
    /// within the rest of its height.
    #[test]
    fn max_h_caps_the_body_and_leaves_the_header_above_it() {
        let capped = 200.0;
        let app = table(Options { rows: 40, checked: None, sortable: true, height: capped }, Log::default());
        let head = nodes(&app, Role::Row)[0].bounds;
        let body = app.accessibility().into_iter().find(|n| n.scroll.is_some() && n.role != Role::Table && n.bounds.y >= head.y).expect("a scrolling body").bounds;
        assert!(head.y + head.height <= body.y, "the header overlaps the body it is supposed to sit above");
        assert!(body.height <= capped, "the body is {} tall", body.height);
        assert!(40.0 * 40.0 > capped, "the rows do not fit, so this is a scrolled body");
        let table = node(&app, Role::Table).bounds;
        assert!(table.height <= capped);
    }

    #[test]
    fn the_empty_message_stands_in_for_the_rows() {
        let app = table(opts(0), Log::default());
        assert!(app.exists("No rows"));
        assert!(nodes(&app, Role::Cell).is_empty(), "there are no rows, so nothing should have drawn a cell");
    }

    /// The sorted column's heading reverses its sort, the other's starts
    /// ascending.
    #[test]
    fn clicking_a_sortable_header_asks_for_a_sort() {
        let mut app = table(opts(3), Log::default());
        app.click(Role::ColumnHeader.labeled("Name"));
        let after_name = app.text(Ids::Log);
        app.click(Role::ColumnHeader.labeled("Stars"));
        assert_eq!([after_name.split(' ').next().unwrap(), app.text(Ids::Log).split(' ').next().unwrap()], ["Some((0,", "Some((1,"]);
        assert!(after_name.contains("Descending") && app.text(Ids::Log).contains("Ascending"));
    }

    /// A column that never asked to sort does nothing on a click; a
    /// sortable one in the same table does.
    #[test]
    fn a_header_with_nothing_to_ask_is_inert() {
        let mut app = Harness::rx(600.0, 400.0, |cx| {
            let sort = cx.input(None::<(usize, SortOrder)>);
            let data = cx.keyed::<u32, Repo>();
            for r in repos(3) { cx.insert(data, r.id, r); }
            column().size_full()
                .child(div().h(px(300.0)).child(Table::new(data).sort(sort)
                    .column(|c| c.text(Text::untranslated("Name"), |_, r: &Repo| Text::data(r.name.clone())).sort_by_key(|r: &Repo| r.name.clone()))
                    .column(|c| c.text(Text::untranslated("Stars"), |_, r: &Repo| Text::data(r.stars.to_string())))))
                .child(text(move |cx| Text::data(format!("{:?}", cx[sort]))).id(Ids::Log))
                .into()
        });
        app.click(Role::ColumnHeader.labeled("Stars"));
        assert_eq!(app.text(Ids::Log), "None", "an unsortable header asked for a sort");
        app.click(Role::ColumnHeader.labeled("Name"));
        assert_eq!(app.text(Ids::Log), "Some((0, Ascending))");
    }

    #[test]
    fn clicking_a_row_checkbox_asks_for_that_row() {
        let mut app = table(Options { checked: Some(vec![2]), ..opts(3) }, Log::default());
        let rows: Vec<_> = nodes(&app, Role::Checkbox).into_iter().filter(|n| n.name == "Select row").collect();
        app.click(center(rows[0].bounds));
        // The core keeps a `Vec` selection in key order.
        assert!(app.text(Ids::Log).ends_with("[1, 2]"), "{}", app.text(Ids::Log));
        app.click(center(rows[1].bounds));
        assert!(app.text(Ids::Log).ends_with("[1]"), "{}", app.text(Ids::Log));
    }

    /// From none and from some, the heading's checkbox checks all; from
    /// all, none.
    #[test]
    fn the_header_checkbox_asks_for_all_or_none_from_each_of_its_states() {
        for (checked, expected) in [(vec![], "[1, 2, 3]"), (vec![1], "[1, 2, 3]"), (vec![1, 2, 3], "[]")] {
            let mut app = table(Options { checked: Some(checked.clone()), ..opts(3) }, Log::default());
            app.click(center(named(&app, "Select all rows").bounds));
            let log = app.text(Ids::Log);
            let mut got: Vec<u32> = log.rsplit_once('[').unwrap().1.trim_end_matches(']').split(", ").filter(|s| !s.is_empty()).map(|s| s.parse().unwrap()).collect();
            got.sort();
            assert_eq!(format!("{got:?}"), expected, "with {checked:?} checked");
        }
    }

    /// A checkbox's click checks without clicking the row; a click on the
    /// row is heard and, with a row already checked, toggles it as React
    /// Aria's toggle selection does.
    #[test]
    fn a_checkbox_click_selects_without_activating_the_row() {
        let log = Log::default();
        let mut app = table(Options { checked: Some(vec![]), ..opts(3) }, log.clone());
        let first = nodes(&app, Role::Checkbox).into_iter().find(|n| n.name == "Select row").unwrap();
        app.click(center(first.bounds));
        assert!(app.text(Ids::Log).ends_with("[1]"));
        assert!(log.borrow().is_empty(), "the checkbox activated the row");
        app.click("repo-02");
        assert_eq!(*log.borrow(), ["open 2"]);
        assert!(app.text(Ids::Log).ends_with("[1, 2]"), "while some are checked, a row click toggles");
    }
}

mod calendar {
    //! GPUI-Kit's `calendar`: a month of days the keyboard walks.
    use super::*;
    use craft_ui::intl::Weekday;

    fn day(y: i32, m: u8, d: u8) -> Date { Date::new(y, m, d).unwrap() }

    /// A Sunday-first calendar opened on `today`, Sundays ruled out when
    /// `no_sundays`, its value shown under `Ids::Value`.
    fn calendar(today: Date, no_sundays: bool) -> Harness {
        Harness::rx(400.0, 500.0, move |cx| {
            let value = cx.input(None::<Date>);
            let mut c = Calendar::new(value).today(today).first_day_of_week(Weekday::Sunday);
            if no_sundays { c = c.disabled_dates(|d| d.weekday() == 6); }
            column().child(c)
                .child(text(move |cx| Text::data(format!("{:?}", cx[value].map(|d| (d.year(), d.month(), d.day()))))).id(Ids::Value))
                .into()
        })
    }

    fn focused(app: &Harness) -> String { app.accessibility().into_iter().find(|n| n.focused).map(|n| n.name).unwrap_or_default() }

    fn day_button(app: &Harness, name: &str) -> A11yNode {
        nodes(app, Role::Button).into_iter().find(|button| button.name == name)
            .unwrap_or_else(|| panic!("no day button named {name}"))
    }

    fn day_cell(app: &Harness, button: &A11yNode) -> A11yNode {
        nodes(app, Role::GridCell).into_iter().find(|cell| Some(cell.id) == button.parent)
            .unwrap_or_else(|| panic!("no grid cell for {}", button.name))
    }

    /// The grid takes focus on the day it opened on.
    fn focus(app: &mut Harness, name: &str) {
        app.focus(Role::Button.labeled(name));
        assert_eq!(focused(app), name);
    }

    /// Paging a month from January 31 lands on February 28 and shows
    /// February. (craft_ui reports no month change to the app; the month
    /// shown is what the test can see.)
    #[test]
    fn paging_from_the_thirty_first_clamps_and_changes_the_month_once() {
        let mut app = calendar(day(2026, 1, 31), false);
        focus(&mut app, "Today, Saturday, January 31, 2026");
        app.press(Key::PageDown);
        assert_eq!(focused(&app), "Saturday, February 28, 2026");
        assert!(app.exists("February 2026") && !app.exists("January 2026"));
    }

    /// The picked day is selected and not focused; the day the keys moved
    /// to is focused, and it is the only one.
    #[test]
    fn a_day_cell_announces_a_grid_cell_with_the_two_states_on_the_right_days() {
        let mut app = calendar(day(2026, 8, 20), false);
        app.click(Role::Button.labeled("Wednesday, August 12, 2026"));
        app.press(Key::Down);
        let chosen = day_button(&app, "Wednesday, August 12, 2026");
        assert_eq!(day_cell(&app, &chosen).selected, Some(true));
        assert!(!chosen.focused);
        let cursor = day_button(&app, "Wednesday, August 19, 2026");
        assert!(cursor.focused);
        assert_eq!(day_cell(&app, &cursor).selected, Some(false));
        let claims = app.accessibility().into_iter().filter(|n| n.focused).count();
        assert_eq!(claims, 1);
        let tab_stops = app.accessibility().into_iter().filter(|n| n.name.ends_with(", 2026") && n.name.contains("August") && n.focusable && !n.skip_tab).count();
        assert_eq!(tab_stops, 1, "one day is the grid's tab stop");
    }

    #[test]
    fn the_bound_actions_move_the_focused_day_and_select_it() {
        // Thursday 2026-08-20, in a Sunday-first grid.
        let mut app = calendar(day(2026, 8, 20), false);
        focus(&mut app, "Today, Thursday, August 20, 2026");
        app.press(Key::Right);
        assert_eq!(focused(&app), "Friday, August 21, 2026");
        app.press(Key::Left);
        app.press(Key::Left);
        assert_eq!(focused(&app), "Wednesday, August 19, 2026");
        app.press(Key::Down);
        assert_eq!(focused(&app), "Wednesday, August 26, 2026");
        app.press(Key::Up);
        app.press(Key::Up);
        assert_eq!(focused(&app), "Wednesday, August 12, 2026");
        // The ends of that week, Sunday-first: the 9th and the 15th.
        app.press(Key::Home);
        assert_eq!(focused(&app), "Sunday, August 9, 2026");
        app.press(Key::End);
        assert_eq!(focused(&app), "Saturday, August 15, 2026");
        assert_eq!(app.text(Ids::Value), "None", "moving does not choose");
        app.press(Key::Enter);
        assert_eq!(app.text(Ids::Value), "Some((2026, 8, 15))");
        app.press(Key::Right);
        app.press(Key::Space);
        assert_eq!(app.text(Ids::Value), "Some((2026, 8, 16))");
        assert!(app.exists("August 2026"), "none of that left August");
    }

    #[test]
    fn pagedown_from_the_thirty_first_clamps_and_brings_the_month_into_view() {
        let mut app = calendar(day(2026, 1, 31), false);
        focus(&mut app, "Today, Saturday, January 31, 2026");
        app.press(Key::PageDown);
        assert_eq!(focused(&app), "Saturday, February 28, 2026", "February clamps");
        assert!(app.exists("February 2026"));
        // Shift pages by a year.
        app.press_with(Key::PageDown, Modifiers { shift: true, ..Default::default() });
        assert_eq!(focused(&app), "Sunday, February 28, 2027");
        assert!(app.exists("February 2027"));
        app.press(Key::PageUp);
        assert_eq!(focused(&app), "Thursday, January 28, 2027");
        assert!(app.exists("January 2027"));
    }

    #[test]
    fn a_disabled_day_cannot_be_chosen() {
        let mut app = calendar(day(2026, 8, 20), true);
        assert!(day_cell(&app, &day_button(&app, "Sunday, August 16, 2026")).disabled);
        app.click(Role::Button.labeled("Sunday, August 16, 2026"));
        assert_eq!(app.text(Ids::Value), "None");
        app.click(Role::Button.labeled("Monday, August 17, 2026"));
        assert_eq!(app.text(Ids::Value), "Some((2026, 8, 17))");
    }
}

