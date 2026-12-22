//! Exercise the shell and sizing helpers with real layout, hydration, input
//! and the framework's frame checker. Breakpoints refer to window width,
//! even when the styled item sits in a much smaller panel.
use craft_ui::a11y::Role;
use craft_ui::prelude::*;
use craft_ui::rx::components::{AppShell, Button, ScrollArea, Split, TextInput};
use craft_ui::web::WebApp;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Part {
    Header,
    Sidebar,
    Content,
    Inspector,
    Footer,
    Draft,
    Secondary,
    First,
    Last,
}

impl Names<kind::Id> for Part {}

#[test]
fn viewport_queries_apply_on_mount_and_revert_at_the_exact_breakpoint() {
    let mut app = Harness::rx(390., 650., |cx| {
        let narrow = cx.window_below(700);
        column()
            .width(200.)
            .child(text(move |cx| Text::data(cx[narrow].to_string())))
            .child(
                Button::new(Text::untranslated("Go"))
                    .id(Part::First)
                    .width(150.)
                    .mobile(|s| s.width(60.))
                    .tablet(|s| s.width(90.))
                    .desktop(|s| s.width(120.)),
            )
            .child(
                div()
                    .id(Part::Last)
                    .height(30.)
                    .below(500, |s| s.height(40.)),
            )
            .into()
    });

    assert!(app.exists("true"));
    assert_eq!(app.bounds(Part::First).width, 60.);
    assert_eq!(app.bounds(Part::Last).height, 40.);
    for (width, expected) in [(500., 60.), (700., 90.), (1024., 120.), (699., 60.)] {
        app.resize(width, 650.);
        assert_eq!(app.bounds(Part::First).width, expected);
        assert_eq!(app.bounds(Part::Last).height, 30.);
        assert!(app.exists(if width < 700. { "true" } else { "false" }));
    }
}

#[test]
fn app_shell_keeps_content_state_and_chrome_within_the_window() {
    let mut web = WebApp::rx(1280., 800., |_| {
        AppShell::new()
            .header(div().id(Part::Header).fixed(52.).mobile_only())
            .sidebar(div().id(Part::Sidebar).width(272.).mobile(|s| s.width(56.)))
            .content(
                ScrollArea::new(
                    column()
                        .child(TextInput::new(String::new()).id(Part::Draft))
                        .child(div().height(1500.)),
                )
                .id(Part::Content),
            )
            .inspector(div().id(Part::Inspector).width(28.))
            .footer(div().id(Part::Footer).fixed(24.))
            .into()
    });
    web.check_frames();
    web.frame(0.);
    let h = web.harness();
    assert_eq!(h.bounds(Part::Content), Bounds::new(272., 0., 980., 776.));
    assert_eq!(h.bounds(Part::Footer).y, 776.);
    h.click(Part::Draft).type_text("unchanged");
    h.resize(390., 600.);
    web.frame(16.);
    let h = web.harness();
    assert_eq!(h.bounds(Part::Header).height, 52.);
    assert_eq!(h.bounds(Part::Content), Bounds::new(56., 52., 306., 524.));
    assert_eq!(h.bounds(Part::Inspector).x, 362.);
    assert_eq!(h.bounds(Part::Footer).y, 576.);
    assert!(h.exists("unchanged"));
    h.resize(1280., 800.);
    web.frame(32.);
    assert_eq!(
        web.harness().bounds(Part::Content),
        Bounds::new(272., 0., 980., 776.)
    );
    assert!(web.harness().exists("unchanged"));
}

#[test]
fn shell_provides_control_defaults_and_a_live_theme_across_slots() {
    use craft_ui::{components::Size, env, intl::Language};

    let mut app = Harness::rx(640., 480., |cx| {
        let dark = cx.input(false);
        AppShell::new()
            .compact(true)
            .dark(dark)
            .locale(Language::parse("es").unwrap())
            .header(
                Button::new(Text::untranslated("Toggle"))
                    .id(Part::Header)
                    .on_click(move |cx| cx[dark] = !cx[dark]),
            )
            .content(
                column()
                    .child(TextInput::new(String::new()).id(Part::Draft))
                    .child(
                        text(|cx| {
                            assert_eq!(env::get(cx, env::ControlSize), Some(Size::Small));
                            Text::data(env::get(cx, env::Region).tag())
                        })
                        .id(Part::Content),
                    ),
            )
            .footer(
                text(|cx| Text::data(env::get(cx, env::Theme).dark.to_string())).id(Part::Footer),
            )
            .into()
    });
    assert_eq!(app.text(Part::Content), "es");
    assert_eq!(app.text(Part::Footer), "false");
    app.click(Part::Draft).type_text("saved");
    app.click(Part::Header);
    assert_eq!(app.text(Part::Footer), "true");
    assert!(app.exists("saved"));
}

#[test]
fn sizes_follow_the_parent_axis_and_leave_the_cross_axis_alone() {
    for vertical in [false, true] {
        let app = Harness::rx(600., 600., move |_| {
            let root = if vertical { column() } else { row() };
            root.fill()
                .child(div().id(Part::First).fixed(100.).constrain(120.0..=160.0))
                .child(div().id(Part::Secondary).fill_remaining())
                .child(div().id(Part::Last).weight(2.))
                .into()
        });
        for (part, extent) in [
            (Part::First, 120.),
            (Part::Secondary, 160.),
            (Part::Last, 320.),
        ] {
            let b = app.bounds(part);
            let (main, cross) = if vertical {
                (b.height, b.width)
            } else {
                (b.width, b.height)
            };
            assert_eq!(
                (main, cross),
                (extent, 600.),
                "vertical={vertical} {part:?}"
            );
        }
    }
}

#[test]
fn split_takes_styled_views_and_keeps_its_model_and_constraints_in_sync() {
    for vertical in [false, true] {
        let mut app = Harness::rx(801., 801., move |cx| {
            let sizes = cx.input(Vec::<f32>::new());
            let left = div().id(Part::First);
            let (split, left) = if vertical {
                (
                    Split::vertical(),
                    left.height(272.).min_height(240.).max_height(300.),
                )
            } else {
                (
                    Split::horizontal(),
                    left.width(272.).min_width(240.).max_width(300.),
                )
            };
            split
                .sizes(sizes)
                .panel(left)
                .panel(div().id(Part::Last).child(text(move |cx| {
                    Text::data(cx[sizes].first().copied().unwrap_or_default().to_string())
                })))
                .into()
        });
        let extent = |h: &Harness, part| {
            let b = h.bounds(part);
            if vertical { b.height } else { b.width }
        };
        assert_eq!(extent(&app, Part::First), 272.);
        let handle = app
            .accessibility()
            .into_iter()
            .find(|n| n.role == Role::Separator)
            .unwrap();
        app.click(handle.bounds.center()).press(Key::End);
        assert_eq!(extent(&app, Part::First), 300.);
        assert_eq!(extent(&app, Part::Last), 500.);
        assert!(app.exists("300"));
        app.press(Key::Home);
        assert_eq!(extent(&app, Part::First), 240.);
        assert_eq!(extent(&app, Part::Last), 560.);
        assert!(app.exists("240"));
    }
}

#[test]
fn window_and_state_terms_stay_live_in_a_fixed_size_parent() {
    use craft_ui::condition::Condition;
    let invalid = HostCell::new(false);
    let checked = HostCell::new(false);
    let child_state = invalid.clone();
    let parent_state = checked.clone();
    let mut app = Harness::rx(900., 400., move |_| {
        let narrow = Condition::window_below(700.);
        let highlighted = State::has(State::Invalid) | State::Checked;
        column()
            .width(200.)
            .height(100.)
            .child(
                column()
                    .id(Part::First)
                    .height(20.)
                    .checked(move |cx| parent_state.get(cx))
                    .when(narrow & highlighted, |s| s.height(40.))
                    .child(div().state(State::Invalid, move |cx| child_state.get(cx))),
            )
            .into()
    });
    invalid.set(true);
    assert_eq!(app.bounds(Part::First).height, 20.);
    app.resize(699., 400.);
    assert_eq!(app.bounds(Part::First).height, 40.);
    invalid.set(false);
    assert_eq!(app.bounds(Part::First).height, 20.);
    checked.set(true);
    assert_eq!(app.bounds(Part::First).height, 40.);
    app.resize(700., 400.);
    assert_eq!(app.bounds(Part::First).height, 20.);
}
