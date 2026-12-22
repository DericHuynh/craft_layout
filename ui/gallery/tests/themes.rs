//! Themes, scoped: the storybook's UI and the components each take their
//! own theme from a picker; the designer's theme applies to either or both;
//! every preset keeps every text legible on every page.

use craft_ui::web::WebApp;
use craft_ui_gallery::{Preset, Scope, ThemeIds, app as gallery};

fn step(app: &mut WebApp, now: &mut f64, ms: f64) {
    app.harness().advance(ms);
    *now += ms;
    app.frame(*now);
}

fn pick(app: &mut WebApp, now: &mut f64, scope: Scope, preset: Preset) {
    app.harness().click(match scope { Scope::Ui => ThemeIds::UiTheme, Scope::Components => ThemeIds::ComponentTheme });
    step(app, now, 300.0);
    app.harness().click(ThemeIds::Pick(scope, preset));
    step(app, now, 300.0);
}

/// The background behind the first text run `text`.
fn behind(app: &mut WebApp, text: &str) -> craft_ui::style::Rgba {
    app.harness().text_contrasts().into_iter().find(|c| c.text == text).unwrap_or_else(|| panic!("no text {text:?}")).background
}

fn dark(c: craft_ui::style::Rgba) -> bool { c.luminance() < 0.2 }

#[test]
fn the_ui_and_the_components_take_their_own_themes() {
    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    app.check_frames();
    let mut now = 0.0;
    app.frame(now);
    assert!(dark(behind(&mut app, "Examples")) && dark(behind(&mut app, "Tiles reflow with their container's width, values ease to new targets, and the chart redraws from a memo.")), "both open dark");
    pick(&mut app, &mut now, Scope::Components, Preset::Light);
    assert!(dark(behind(&mut app, "Examples")), "the storybook stays dark");
    assert!(!dark(behind(&mut app, "Tiles reflow with their container's width, values ease to new targets, and the chart redraws from a memo.")), "the page is light");
    pick(&mut app, &mut now, Scope::Ui, Preset::Light);
    pick(&mut app, &mut now, Scope::Components, Preset::Midnight);
    assert!(!dark(behind(&mut app, "Examples")), "the storybook is light");
    assert!(dark(behind(&mut app, "Tiles reflow with their container's width, values ease to new targets, and the chart redraws from a memo.")), "the page is Midnight");
}

#[test]
fn the_designers_theme_applies_to_both() {
    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    app.check_frames();
    let mut now = 0.0;
    app.frame(now);
    app.harness().click(ThemeIds::UiTheme);
    step(&mut app, &mut now, 300.0);
    app.harness().click(ThemeIds::DesignerLink);
    step(&mut app, &mut now, 300.0);
    assert!(app.harness().exists(ThemeIds::Preview), "the designer is open");
    app.harness().click(ThemeIds::Accent(0xe11d48));
    app.harness().click(craft_ui::a11y::Role::Tab.named(craft_ui_gallery::ThemeMsg::Light));
    step(&mut app, &mut now, 300.0);
    assert!(app.harness().text_inks().iter().any(|(t, _)| t == "#E11D48"), "the palette shows the accent as primary");
    assert!(!dark(behind(&mut app, "Create account")), "the preview is in the light base");
    assert!(dark(behind(&mut app, "Examples")), "the storybook keeps its theme until applied");
    app.harness().click(ThemeIds::UseBoth);
    step(&mut app, &mut now, 300.0);
    assert!(!dark(behind(&mut app, "Examples")), "applied to the storybook");
    app.harness().click(ThemeIds::ComponentTheme);
    step(&mut app, &mut now, 300.0);
    assert!(app.harness().text_inks().iter().any(|(t, _)| t == "Custom"), "the pickers name it");
}

#[test]
fn every_preset_keeps_every_text_legible() {
    let mut problems = Vec::new();
    let mut app = WebApp::rx(1280.0, 1100.0, gallery);
    let mut now = 0.0;
    app.frame(now);
    for preset in Preset::ALL {
        pick(&mut app, &mut now, Scope::Ui, preset);
        pick(&mut app, &mut now, Scope::Components, preset);
        for page in craft_ui_gallery::Page::ALL {
            app.harness().click(page);
            step(&mut app, &mut now, 600.0);
            for c in app.harness().text_contrasts() {
                if !c.meets_aa() {
                    problems.push(format!("{preset:?} {page:?}: {:?} is {} on {} ({:.2})", c.text, c.color.hex(), c.background.hex(), c.ratio));
                }
            }
        }
    }
    problems.sort();
    problems.dedup();
    assert!(problems.is_empty(), "{} texts below WCAG AA:\n{}", problems.len(), problems.join("\n"));
}


/// Update flashes are scoped too: the storybook's UI, the components, both
/// or neither. A shuffle repaints the dashboard (a component) only; typing
/// in the search repaints the sidebar (the storybook's UI) only. Every
/// frame passes the frame checker, whose flash premise follows the scopes.
#[test]
fn update_flashes_follow_their_scope() {
    use craft_ui::a11y::Role;
    use craft_ui_gallery::ShellMsg;
    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    app.check_frames();
    let mut now = 0.0;
    app.frame(now);
    // The sidebar is 272 px wide; the page is right of it. Whether any
    // flash lies in the page, and in the sidebar.
    // (Not counting `Track`: a flash already shown following its element.)
    let sides = |updates: &[craft_ui::debug::Update]| {
        let new: Vec<_> = updates.iter().filter(|u| u.kind != craft_ui::debug::UpdateKind::Track).collect();
        (new.iter().any(|u| u.rect.x0 >= 272), new.iter().any(|u| u.rect.x1 <= 272))
    };
    for (scope, ui, components) in [(ShellMsg::FlashUi, true, false), (ShellMsg::FlashComponents, false, true), (ShellMsg::FlashBoth, true, true), (ShellMsg::FlashOff, false, false)] {
        app.harness().click("#Ids::Flash");
        step(&mut app, &mut now, 300.0);
        app.harness().click(Role::Option.named(scope.clone()));
        step(&mut app, &mut now, 300.0);
        craft_ui::debug::take_updates();
        // The page: a shuffle.
        app.harness().click("Shuffle data");
        for _ in 0..10 { step(&mut app, &mut now, 50.0); }
        let (page, sidebar) = sides(&craft_ui::debug::take_updates());
        assert_eq!(page, components, "{scope:?}: the page's repaints flash");
        assert!(!sidebar, "{scope:?}: the sidebar did not change");
        // The sidebar: once the page has settled and the focus left it
        // (the button's ring goes), the search narrows the explorer, then
        // clears.
        app.harness().click("#Ids::Search");
        for _ in 0..10 { step(&mut app, &mut now, 400.0); }
        craft_ui::debug::take_updates();
        app.type_text("slid");
        for _ in 0..4 { step(&mut app, &mut now, 50.0); }
        let (page, sidebar) = sides(&craft_ui::debug::take_updates());
        assert_eq!(sidebar, ui, "{scope:?}: the sidebar's repaints flash");
        assert!(!page, "{scope:?}: the page did not change");
        for _ in 0..4 { app.key_down(craft_ui::prelude::Key::Backspace, Default::default()); }
        for _ in 0..4 { step(&mut app, &mut now, 50.0); }
    }
}

/// The storybook and the components in different themes: every page and
/// every story still reads, each part on its own theme's surface.
#[test]
fn mixed_themes_keep_every_text_legible() {
    let mut problems = Vec::new();
    let mut app = WebApp::rx(1280.0, 1100.0, gallery);
    let mut now = 0.0;
    app.frame(now);
    for (ui, components) in [(Preset::Light, Preset::Dark), (Preset::Dark, Preset::Light), (Preset::Rose, Preset::Midnight)] {
        pick(&mut app, &mut now, Scope::Ui, ui);
        pick(&mut app, &mut now, Scope::Components, components);
        let mut check = |app: &mut WebApp, at: String| for c in app.harness().text_contrasts() {
            if !c.meets_aa() {
                problems.push(format!("{ui:?}/{components:?} {at}: {:?} is {} on {} ({:.2})", c.text, c.color.hex(), c.background.hex(), c.ratio));
            }
        };
        for page in craft_ui_gallery::Page::ALL {
            app.harness().click(page);
            step(&mut app, &mut now, 600.0);
            check(&mut app, format!("{page:?}"));
        }
        for &story in craft_ui_gallery::Story::ALL {
            app.harness().click(story);
            step(&mut app, &mut now, 400.0);
            check(&mut app, format!("{story:?}"));
        }
    }
    problems.sort();
    problems.dedup();
    assert!(problems.is_empty(), "{} texts below WCAG AA:\n{}", problems.len(), problems.join("\n"));
}

/// A story's canvas is in the components' theme; its controls and code,
/// the storybook's.
#[test]
fn a_storys_canvas_takes_the_components_theme() {
    use craft_ui::render::PaintOp;
    use craft_ui::style::Background;
    use craft_ui::theme::ColorToken;

    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    app.check_frames();
    let mut now = 0.0;
    app.frame(now);
    app.harness().click(craft_ui_gallery::Story::Button);
    step(&mut app, &mut now, 300.0);

    // The label belongs to the shell. Sample the actual painted surface
    // under the button's counter, which belongs to the component scope.
    let preview = |app: &mut WebApp| {
        let harness = app.harness();
        let (x, y) = harness.bounds("#Ids::Value").center();
        let background = harness.paint().ops.into_iter().rev().find_map(|op| match op {
            PaintOp::Quad { bounds, background: Some(Background::Solid(color)), .. } if bounds.contains(x, y) => Some(color),
            _ => None,
        }).expect("a painted background under the counter");
        assert_eq!(background, harness.theme_at("#Ids::Value").color(ColorToken::Background));
        background
    };
    let shell = behind(&mut app, "Canvas");
    assert!(dark(shell) && dark(preview(&mut app)));
    pick(&mut app, &mut now, Scope::Components, Preset::Light);
    let light = preview(&mut app);
    assert!(!dark(light), "the component canvas turned light");
    assert_eq!(behind(&mut app, "Canvas"), shell, "the frame stays in the storybook theme");
    assert!(dark(behind(&mut app, "Examples")), "the storybook stays dark");
    pick(&mut app, &mut now, Scope::Ui, Preset::Light);
    assert!(!dark(behind(&mut app, "Canvas")), "the frame follows the storybook");
    assert_eq!(preview(&mut app), light, "changing the shell preserves the preview");
    pick(&mut app, &mut now, Scope::Components, Preset::Midnight);
    assert!(dark(preview(&mut app)), "the component canvas is dark again");
    assert!(!dark(behind(&mut app, "Canvas")), "the frame stays light");
}

#[test]
fn the_catalog_redraws_its_icons_in_the_storybook_theme() {
    use craft_ui::render::PaintOp;
    use craft_ui::style::Background;
    use craft_ui_gallery::Story;

    let mut app = WebApp::rx(1280.0, 1100.0, gallery);
    app.check_frames();
    let mut now = 0.0;
    app.frame(now);
    let story = Story::Checkbox;
    app.harness().click(story);
    step(&mut app, &mut now, 300.0);

    let mark = |app: &mut WebApp| {
        let scene = app.harness().paint_of(story);
        let at = scene.ops.iter().position(|op| matches!(op, PaintOp::Icon { .. })).expect("catalog icon");
        let PaintOp::Icon { data, color, .. } = scene.ops[at] else { unreachable!() };
        let (background, radius) = scene.ops[..at].iter().rev().find_map(|op| match op {
            PaintOp::Quad { background: Some(Background::Solid(background)), radius, .. } => Some((*background, *radius)),
            _ => None,
        }).expect("icon tile");
        assert!(color.contrast_ratio(background) >= 3.0);
        assert!(app.harness().paint().ops.iter().any(|op| matches!(op, PaintOp::Icon { data: heading, bounds, .. }
            if *heading == data && bounds.width > 24.0)), "the story heading uses the same glyph as the catalog");
        (data, color, background, radius)
    };

    let dark = mark(&mut app);
    pick(&mut app, &mut now, Scope::Components, Preset::Light);
    assert_eq!(dark, mark(&mut app));
    let mut drawings = std::collections::BTreeSet::new();
    drawings.insert(dark.0);
    for preset in Preset::ALL {
        pick(&mut app, &mut now, Scope::Ui, preset);
        let (drawing, ink, background, radius) = mark(&mut app);
        drawings.insert(drawing);
        if preset == Preset::Wireframe {
            assert_eq!(radius, [0.0; 4]);
            assert_eq!((ink, background), (craft_ui::style::Rgba::BLACK, craft_ui::style::Rgba::WHITE));
        }
    }
    assert_eq!(drawings.len(), 3, "outline, detailed, and diagram icons each use different paths");
}

#[test]
fn system_appearance_tracks_only_the_scope_that_chose_it() {
    use craft_ui::{condition::Pref, env};
    let mut app = WebApp::rx(1280., 900., gallery);
    let mut now = 0.;
    app.frame(now);
    pick(&mut app, &mut now, Scope::Components, Preset::Ocean);
    app.harness().click(ThemeIds::UiTheme);
    step(&mut app, &mut now, 300.);
    app.harness().click(ThemeIds::System(Scope::Ui));
    for dark_mode in [false, true, false] {
        env::set(env::Pref(Pref::Dark), dark_mode);
        step(&mut app, &mut now, 300.);
        assert_eq!(dark(behind(&mut app, "Examples")), dark_mode);
        let description = "Tiles reflow with their container's width, values ease to new targets, and the chart redraws from a memo.";
        assert!(!dark(behind(&mut app, description)), "the component scope keeps Ocean");
    }
}

/// The live browser defaults to System. Both theme names and their swatches
/// share the narrow sidebar with the button's dropdown indicator.
#[test]
fn both_theme_pickers_keep_the_chevron_inside_the_button() {
    use craft_ui::render::PaintOp;
    let mut app = WebApp::rx(1280., 900., gallery);
    let mut now = 0.;
    app.frame(now);
    for (scope, id) in [(Scope::Components, ThemeIds::ComponentTheme), (Scope::Ui, ThemeIds::UiTheme)] {
        for choice in [ThemeIds::System(scope), ThemeIds::Pick(scope, Preset::Wireframe)] {
            app.harness().click(id);
            step(&mut app, &mut now, 300.);
            app.harness().click(choice);
            step(&mut app, &mut now, 300.);
            let h = app.harness();
            let button = h.bounds(id);
            let chevron = h.paint_of(id).ops.into_iter().find_map(|op| match op {
                PaintOp::Icon { bounds, .. } => Some(bounds),
                _ => None,
            }).expect("theme dropdown indicator");
            assert!(chevron.x >= 0. && chevron.x + chevron.width <= button.width,
                "{choice:?} puts {chevron:?} outside {button:?}");
        }
    }
}
