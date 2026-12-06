//! Phase E (`STYLING.md` §4.2): one test per condition, the declaration
//! and resolution order, the inspector's layers, and the builder's size.
//! Each style switches a height, which the layout reports.

use craft_ui::condition::{AnyContainer, ContainerQueries, Pref};
use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    A,
    B,
    Parent,
}
impl Names<kind::Id> for Ids {}

fn height(app: &Harness, id: Ids) -> f32 {
    app.bounds(id).height
}

#[test]
fn a_kit_state_set_on_the_element() {
    let checked = HostCell::new(false);
    let c = checked.clone();
    let app = Harness::rx(200.0, 200.0, move |_| column().id(Ids::A).w(px(10.0)).h(px(10.0)).checked(move |cx| c.get(cx)).when(State::Checked, |s| s.h(px(30.0))).into());
    assert_eq!(height(&app, Ids::A), 10.0);
    checked.set(true);
    assert_eq!(height(&app, Ids::A), 30.0);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Drop {
    Over,
}
impl Names<kind::State> for Drop {}

#[test]
fn an_apps_own_state() {
    let over = HostCell::new(false);
    let o = over.clone();
    let app = Harness::rx(200.0, 200.0, move |_| column().id(Ids::A).h(px(10.0)).state(Drop::Over, move |cx| o.get(cx)).when(Drop::Over, |s| s.h(px(40.0))).into());
    assert_eq!(height(&app, Ids::A), 10.0);
    over.set(true);
    assert_eq!(height(&app, Ids::A), 40.0);
    over.set(false);
    assert_eq!(height(&app, Ids::A), 10.0);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Card {
    Row,
}
impl Names<kind::Group> for Card {}

#[test]
fn a_groups_state() {
    let mut app = Harness::rx(300.0, 200.0, |_| {
        column().group(Card::Row).w(px(200.0)).h(px(100.0)).child(column().id(Ids::A).h(px(10.0)).when(State::group(Card::Row, State::Hover), |s| s.h(px(50.0)))).into()
    });
    assert_eq!(height(&app, Ids::A), 10.0);
    app.hover((150.0, 80.0));
    assert_eq!(height(&app, Ids::A), 50.0, "hovering the group, not the element");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Field {
    Email,
}
impl Names<kind::Peer> for Field {}

#[test]
fn a_peers_state() {
    let invalid = HostCell::new(false);
    let i = invalid.clone();
    let app = Harness::rx(200.0, 200.0, move |_| {
        column()
            .child(column().peer(Field::Email).h(px(10.0)).state(State::Invalid, move |cx| i.get(cx)))
            .child(column().id(Ids::A).h(px(10.0)).when(State::peer(Field::Email, State::Invalid), |s| s.h(px(25.0))))
            .into()
    });
    assert_eq!(height(&app, Ids::A), 10.0);
    invalid.set(true);
    assert_eq!(height(&app, Ids::A), 25.0, "a later sibling follows its peer");
}

#[test]
fn has_follows_any_descendant() {
    let (invalid, shown) = (HostCell::new(false), HostCell::new(true));
    let (i, sh) = (invalid.clone(), shown.clone());
    let app = Harness::rx(200.0, 200.0, move |_| {
        column()
            .id(Ids::Parent)
            .min_h(px(10.0))
            .when(State::has(State::Invalid), |s| s.min_h(px(60.0)))
            .child(column().child(show(move |cx| sh.get(cx)).then(move |_| { let i = i.clone(); column().h(px(5.0)).state(State::Invalid, move |cx| i.get(cx)).into() })))
            .into()
    });
    assert_eq!(height(&app, Ids::Parent), 10.0);
    invalid.set(true);
    assert_eq!(height(&app, Ids::Parent), 60.0, "a grandchild became invalid");
    shown.set(false);
    assert_eq!(height(&app, Ids::Parent), 10.0, "and stops counting once removed");
}

#[test]
fn a_kit_preference_set_by_the_host() {
    env::set(env::ReducedMotion, false);
    let app = Harness::rx(200.0, 200.0, |_| column().id(Ids::A).h(px(10.0)).when(env::Pref(Pref::ReducedMotion), |s| s.h(px(20.0))).into());
    assert_eq!(height(&app, Ids::A), 10.0);
    env::set(env::ReducedMotion, true);
    assert_eq!(height(&app, Ids::A), 20.0);
    env::set(env::Pref(Pref::ReducedMotion), false);
    assert_eq!(height(&app, Ids::A), 10.0);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Density {
    Comfortable,
    Compact,
}
impl Names<kind::Pref> for Density {}

#[test]
fn an_apps_preference_switches_a_style() {
    env::set(env::Pref(Density::Comfortable), true);
    env::set(env::Pref(Density::Compact), false);
    let app = Harness::rx(200.0, 200.0, |_| column().id(Ids::A).h(px(40.0)).when(env::Pref(Density::Compact), |s| s.h(px(28.0))).into());
    assert_eq!(height(&app, Ids::A), 40.0);
    env::set(env::Pref(Density::Compact), true);
    env::set(env::Pref(Density::Comfortable), false);
    assert_eq!(height(&app, Ids::A), 28.0);
    env::set(env::Pref(Density::Comfortable), true);
    env::set(env::Pref(Density::Compact), false);
    assert_eq!(height(&app, Ids::A), 40.0);
}

/// A subtree's own preference (a preview pane in compact density): its
/// conditions and readers follow it, given as a value or a rule; the rest
/// of the window keeps the window's.
#[test]
fn a_subtree_has_its_own_preference() {
    use craft_ui::rx::components::Button;
    env::set(env::Pref(Density::Compact), false);
    fn row<'b>(id: Ids) -> Element<'b> { column().id(id).h(px(40.0)).when(env::Pref(Density::Compact), |s| s.h(px(28.0))) }
    let mut app = Harness::rx(200.0, 300.0, |cx| {
        let compact = cx.input(true);
        column()
            .child(row(Ids::A))
            .child(env::provide(env::Pref(Density::Compact), true, |_| row(Ids::B)))
            .child(env::provide_rule(env::Pref(Density::Compact), move |cx| cx[compact], |_| column()
                .child(text(|cx| Text::data(if env::get(cx, env::Pref(Density::Compact)) { "compact" } else { "roomy" })))
                .child(row(Ids::Parent))
                ))
            .child(Button::new(Text::data("Toggle")).on_click(move |cx| cx[compact] = !cx[compact]))
            .into()
    });
    assert_eq!(height(&app, Ids::A), 40.0, "outside: the window's");
    assert_eq!(height(&app, Ids::B), 28.0, "inside: the subtree's");
    assert_eq!(height(&app, Ids::Parent), 28.0);
    assert!(app.exists("compact"));
    app.click("Toggle");
    assert!(app.exists("roomy"), "a rule's value follows it");
    assert_eq!(height(&app, Ids::Parent), 40.0, "and so do its conditions");
    env::set(env::Pref(Density::Compact), true);
    assert_eq!(height(&app, Ids::A), 28.0);
    assert_eq!(height(&app, Ids::Parent), 40.0, "the subtree's own value wins over the window's");
    env::set(env::Pref(Density::Compact), false);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Pane {
    Sidebar,
}
impl Names<kind::Container> for Pane {}

#[test]
fn a_named_containers_size() {
    let width = HostCell::new(200.0f32);
    let w = width.clone();
    let mut app = Harness::rx(600.0, 200.0, move |_| {
        column()
            .container(Pane::Sidebar)
            .style_with(move |cx, s| s.w(px(w.get(cx))))
            .child(column().child(column().id(Ids::A).h(px(10.0)).when(Pane::Sidebar.width_below(240.0), |s| s.h(px(35.0)))))
            .into()
    });
    app.advance(16.0);
    assert_eq!(height(&app, Ids::A), 35.0, "the sidebar is narrower than 240");
    width.set(300.0);
    app.advance(16.0);
    assert_eq!(height(&app, Ids::A), 10.0);
}

#[test]
fn the_nearest_container_of_any_name() {
    let mut app = Harness::rx(600.0, 200.0, |_| {
        column().w(px(500.0)).container(Pane::Sidebar).child(column().id(Ids::A).h(px(10.0)).when(AnyContainer.width_at_least(400.0), |s| s.h(px(45.0)))).into()
    });
    app.advance(16.0);
    assert_eq!(height(&app, Ids::A), 45.0);
}

#[test]
fn later_conditions_win_and_conditions_win_over_reactive() {
    let over = HostCell::new(true);
    let o = over.clone();
    let app = Harness::rx(200.0, 200.0, move |_| {
        column()
            .id(Ids::A)
            .h(px(10.0))
            .style_with(|_, s| s.h(px(15.0)))
            .state(Drop::Over, move |cx| o.get(cx))
            .when(Drop::Over, |s| s.h(px(20.0)))
            .when(env::Pref(Pref::Print), |s| s.h(px(99.0)))
            .when(State::Checked, |s| s.h(px(99.0)))
            .into()
    });
    assert_eq!(height(&app, Ids::A), 20.0, "a condition refines the reactive style");
    over.set(false);
    assert_eq!(height(&app, Ids::A), 15.0, "the reactive style refines the base");
    drop(app);
    let app2 = Harness::rx(200.0, 200.0, |_| column().id(Ids::B).h(px(10.0)).state(Drop::Over, |_| true).when(Drop::Over, |s| s.h(px(20.0))).when(State::group(Card::Row, State::Hover), |s| s).when(Drop::Over, |s| s.w(px(5.0))).into());
    assert_eq!(app2.bounds(Ids::B).width, 5.0, "the same condition again merges into its first entry");
    env::set(env::Pref(Pref::Print), false);
}

#[test]
fn the_inspector_lists_each_layer_and_what_it_sets() {
    // Recorded by default only in debug builds: on here in every build.
    craft_ui::debug::set_record_layers(true);
    let app = Harness::rx(200.0, 200.0, |_| column().id(Ids::A).h(px(10.0)).bg(rgb(0xff0000)).when(State::Hover, |s| s.bg(rgb(0x00ff00))).when(env::Pref(Pref::Dark), |s| s.opacity(0.5)).into());
    let report = app.inspect(Ids::A);
    let layers = report.lines().find(|line| line.contains("layers")).unwrap_or_else(|| panic!("{report}"));
    // The element's own style is named by where it was written.
    let inline = format!("inline at {}:", file!());
    assert!(layers.contains(&inline) && layers.contains("{height, bg}") && layers.contains("when Hover {bg}") && layers.contains("when pref Pref::Dark {opacity}"), "{layers}");
}

#[test]
fn the_builder_did_not_grow() {
    // The old builder (`Div`) was 1176 bytes after phase E; the element
    // that replaced it boxes its state styles.
    let size = core::mem::size_of::<craft_ui::rx::Element<'static>>();
    assert!(size <= 1024, "rx::Element is {size} bytes");
}

fn opacity_of(app: &Harness, id: Ids) -> f32 {
    let report = app.inspect(id);
    let line = report.lines().find(|line| line.contains("style display")).unwrap_or_default();
    line.rsplit("opacity ").next().and_then(|v| v.trim().parse().ok()).unwrap_or(f32::NAN)
}

#[test]
fn layout_facts_wrap_lines_and_overflow() {
    use craft_ui::condition::Fact;
    {
        let width = HostCell::new(200.0f32);
        let w = width.clone();
        let mut app = Harness::rx(400.0, 200.0, move |_| {
            let item = || column().w(px(80.0)).h(px(20.0));
            row()
                .id(Ids::Parent)
                .h(px(30.0))
                .flex_wrap()
                .style_with(move |cx, s| s.w(px(w.get(cx))))
                .when(Fact::Overflowing(false), |s| s.opacity(0.25))
                .child(item().id(Ids::A).when(Fact::LastInLine, |s| s.opacity(0.75)))
                .child(item())
                .child(item().id(Ids::B).when(Fact::Wrapped, |s| s.opacity(0.5)).when(Fact::Line(1), |s| s.w(px(70.0))))
                .into()
        });
        app.advance(16.0);
        // 200 wide: two per line, so the third wraps onto line 1.
        assert_eq!(opacity_of(&app, Ids::A), 1.0, "first of two on line 0, not last");
        assert_eq!(opacity_of(&app, Ids::B), 0.5, "wrapped");
        assert_eq!(app.bounds(Ids::B).width, 70.0, "on line 1");
        assert_eq!(opacity_of(&app, Ids::Parent), 0.25, "40 high of items in a 30-high box overflow downward");
        width.set(300.0);
        app.advance(16.0);
        assert_eq!(opacity_of(&app, Ids::B), 1.0, "all on one line: not wrapped");
        assert_eq!(opacity_of(&app, Ids::Parent), 1.0, "and nothing overflows");
        width.set(90.0);
        app.advance(16.0);
        assert_eq!(opacity_of(&app, Ids::A), 0.75, "one per line: the first is last on its line");
    }
}

#[test]
fn min_max_and_clamp_sizes() {
    {
        let width = HostCell::new(400.0f32);
        let w = width.clone();
        let app = Harness::rx(1000.0, 200.0, move |_| {
            column()
                .style_with(move |cx, s| s.w(px(w.get(cx))))
                .child(column().id(Ids::A).h(px(10.0)).w_clamp(px(120.0), relative(0.5), px(300.0)))
                .child(column().id(Ids::B).h(px(10.0)).w_min_of(relative(1.0), px(250.0)))
                .child(column().id(Ids::Parent).h(px(10.0)).w_max_of(relative(0.25), px(80.0)))
                .into()
        });
        let widths = |app: &Harness| [app.bounds(Ids::A).width, app.bounds(Ids::B).width, app.bounds(Ids::Parent).width];
        assert_eq!(widths(&app), [200.0, 250.0, 100.0], "half; the smaller; the larger");
        width.set(200.0);
        assert_eq!(widths(&app), [120.0, 200.0, 80.0], "held at the floor; the parent is the smaller now; the floor wins");
        width.set(900.0);
        assert_eq!(widths(&app)[0], 300.0, "held at the ceiling");
    }
}

/// A container query that feeds back into its container (`FRAMEWORK.md`
/// §13.3): the container fits its child, which is wide while the container
/// is narrow and narrow while it is wide. Without size containment the read
/// is delayed: the condition reads the container's last layout, and each
/// layout output is written once a frame, so the loop takes one step per
/// frame and never hangs a frame.
#[test]
fn a_container_query_that_feeds_back_takes_one_step_a_frame() {
    let mut app = Harness::rx(600.0, 200.0, |_| {
        row().child(column().w_fit().container(Pane::Sidebar)
            .child(column().id(Ids::A).h(px(10.0)).w(px(50.0)).when(Pane::Sidebar.width_below(100.0), |s| s.w(px(150.0)))))
            .into()
    });
    // Each read settles a frame (`Harness::bounds`): the child is wide (its
    // container read narrow), then narrow (it read wide), and so on, one
    // step a frame. Before 2026-12-02 the condition stuck after its first
    // step: a second pass's layout moved the container while the condition
    // waited, and the next frame no longer saw it stale. Which width comes
    // first depends on whether the frame the view was built in took a
    // step: since the layout became a family (`rx::layout`) the condition
    // is known when the view is built, which is the first step.
    let widths: Vec<f32> = (0..6).map(|_| app.bounds(Ids::A).width).collect();
    assert!(widths.iter().all(|w| *w == 50.0 || *w == 150.0), "{widths:?}");
    assert!(widths.windows(2).all(|w| w[0] != w[1]), "one step a frame: {widths:?}");
}

