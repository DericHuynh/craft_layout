//! GPUI-Kit's tests of the loading indicator (`elements/loading_indicator.rs`),
//! the theme's control scale and extensions (`theme/control.rs`,
//! `theme/mod.rs`) and keymap files (`keymap/mod.rs`), ported to craft_ui's
//! [`Spinner`], [`Theme`] and [`keymap::KeymapFile`].

use craft_ui::app::Wakeup;
use craft_ui::components::Size;
use craft_ui::keymap::{self, Action, KeymapFile, KeymapSection};
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::*};
use craft_ui::shortcut;
use craft_ui::style::Rgba;
use craft_ui::theme::{ColorToken, ControlScale, Theme, ThemeExtension};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Fast, Slow, Button, Fixed }
impl Names<kind::Id> for Ids {}

// ------------------------------------------------------- loading indicator

const STEPPED: [SpinnerVariant; 3] = [SpinnerVariant::Braille, SpinnerVariant::BrailleCounter, SpinnerVariant::Ellipsis];

fn spinners(variants: &'static [SpinnerVariant]) -> Harness {
    Harness::rx(300.0, 100.0, move |_| {
        let mut row = rx::row();
        for &variant in variants { row = row.child(Spinner::new().variant(variant)); }
        row.into()
    })
}

/// What a spinner shows: its text, or its drawing.
fn shown(app: &Harness, id: Ids) -> String { format!("{} {:?}", app.try_text(id).unwrap_or_default(), app.paint_of(id).ops) }

/// The window wakes at the next frame boundary, not at every display frame.
#[test]
fn indicators_do_not_request_a_frame_per_display_frame() {
    let mut app = spinners(&STEPPED);
    app.frame();
    for at in [100.0, 125.0, 200.0, 250.0, 300.0, 375.0] {
        assert_eq!(app.next_wakeup(), Wakeup::At(at), "an indicator asked for another frame before {at}");
        let now = craft_ui::tasks::now();
        app.advance(at - now);
        app.frame();
    }
}

/// None of the text frames needs a glyph beyond ASCII; braille is drawn.
#[test]
fn no_variant_bets_on_a_font_having_a_glyph() {
    for variant in STEPPED {
        for frame in variant.frames() {
            if let SpinnerFrame::Text(text) = frame { assert!(text.is_ascii(), "{variant:?} types {text:?}"); }
        }
    }
    assert!(matches!(SpinnerVariant::Braille.frames()[0], SpinnerFrame::Dots { .. }), "braille is drawn");
    // And a braille spinner in a window types no text at all.
    let app = spinners(&[SpinnerVariant::Braille]);
    assert!(app.texts().iter().all(|t| t.is_ascii()), "{:?}", app.texts());
}

/// A blank frame reads as a dropped frame.
#[test]
fn no_frame_is_empty() {
    for variant in STEPPED {
        assert!(!variant.frames().is_empty(), "{variant:?}");
        for frame in variant.frames() {
            match *frame {
                SpinnerFrame::Text(text) => assert!(!text.trim().is_empty(), "{variant:?} has a blank frame"),
                SpinnerFrame::Dots { cols, rows, mask } => {
                    assert_ne!(mask, 0, "{variant:?} has a frame with no lit dots");
                    assert!(u32::from(mask) < 1 << (cols * rows), "{variant:?} lights a cell outside its {cols}x{rows} grid");
                }
            }
        }
    }
}

#[test]
fn braille_bytes_map_to_the_cells_braille_names() {
    assert_eq!(braille(0b0000_0001), 1 << 0, "dot 1 is the top left");
    assert_eq!(braille(0b0000_1000), 1 << 1, "dot 4 is the top right");
    assert_eq!(braille(0b0100_0000), 1 << 6, "dot 7 is the bottom left");
    assert_eq!(braille(0b1000_0000), 1 << 7, "dot 8 is the bottom right");
    assert_eq!(braille(0xFF), 0b1111_1111);
    assert_eq!(braille(0x00), 0);
}

#[test]
fn the_braille_spinner_walks_one_dark_dot_around_the_ring() {
    let frames = SpinnerVariant::Braille.frames();
    assert_eq!(frames.len(), 8);
    let mut dark = Vec::new();
    for frame in frames {
        let SpinnerFrame::Dots { mask, .. } = *frame else { panic!("the braille spinner is drawn, not typed") };
        assert_eq!(mask.count_ones(), 7, "a frame lights {} dots, not seven", mask.count_ones());
        dark.push(!mask & 0xFF);
    }
    dark.sort_unstable();
    dark.dedup();
    assert_eq!(dark.len(), 8, "two frames leave the same dot dark");
}

#[test]
fn the_braille_counter_counts() {
    let frames = SpinnerVariant::BrailleCounter.frames();
    assert_eq!(frames.len(), 255);
    for (index, frame) in frames.iter().enumerate() {
        assert_eq!(*frame, SpinnerFrame::Dots { cols: 2, rows: 4, mask: braille(index as u8 + 1) });
    }
}

/// A fast spinner (125ms frames) and a slow one (300ms): the window wakes at
/// the union of their boundaries, and each wakeup changes only the spinner
/// whose frame ended.
#[test]
fn a_tick_wakes_only_the_views_whose_glyph_changed() {
    let mut app = Harness::rx(300.0, 100.0, |_| rx::row()
        .child(rx::div().id(Ids::Fast).child(Spinner::new().variant(SpinnerVariant::Braille)))
        .child(rx::div().id(Ids::Slow).child(Spinner::new().variant(SpinnerVariant::Ellipsis)))
        .into());
    app.frame();
    let mut seen = (shown(&app, Ids::Fast), shown(&app, Ids::Slow));
    for (at, fast, slow) in [(125.0, true, false), (250.0, true, false), (300.0, false, true), (375.0, true, false)] {
        assert_eq!(app.next_wakeup(), Wakeup::At(at));
        let now = craft_ui::tasks::now();
        app.advance(at - now);
        app.frame();
        let now = (shown(&app, Ids::Fast), shown(&app, Ids::Slow));
        assert_eq!((now.0 != seen.0, now.1 != seen.1), (fast, slow), "at {at}ms");
        seen = now;
    }
}

/// A spinner taken away stops its timer with it: the window, with nothing
/// else to do, goes idle rather than waking once more for a frame no one
/// shows (`tasks::sleep` dropped removes its timer).
#[test]
fn a_stopped_spinner_does_not_wake_the_window_again() {
    let mut app = Harness::rx(300.0, 100.0, |cx| {
        let spinning = cx.input(true);
        rx::column()
            .child(rx::div().id(Ids::Button).size_8().on(Click, move |cx, _| cx[spinning] = false))
            .child(rx::show(move |cx| cx[spinning]).then(|_| Spinner::new().variant(SpinnerVariant::Ellipsis).into()))
            .into()
    });
    app.frame();
    assert_eq!(app.next_wakeup(), Wakeup::At(300.0), "spinning, it asks for its next frame");
    app.click(Ids::Button);
    app.frame();
    assert_eq!(app.next_wakeup(), Wakeup::Idle, "stopped, nothing is left to wake for");
}

// ------------------------------------------------------------------- theme

#[test]
fn every_dimension_grows_with_the_rung() {
    let theme = Theme::light();
    for (smaller, larger) in [(Size::XSmall, Size::Small), (Size::Small, Size::Medium), (Size::Medium, Size::Large)] {
        let (a, b) = (theme.control(smaller), theme.control(larger));
        for (name, a, b) in [("height", a.height, b.height), ("padding_x", a.padding_x, b.padding_x), ("gap", a.gap, b.gap), ("radius", a.radius, b.radius),
            ("text_size", a.text_size, b.text_size), ("line_height", a.line_height, b.line_height), ("indicator", a.indicator, b.indicator), ("icon", a.icon, b.icon)] {
            assert!(a < b, "{name}: {smaller:?} {a} is not smaller than {larger:?} {b}");
        }
        assert!(a.line_height + 2.0 <= a.height, "{smaller:?}: the line box and its border do not fit");
    }
}

#[derive(Clone, Debug, PartialEq)]
struct DiffColors { added: Rgba, removed: Rgba }

impl ThemeExtension for DiffColors {
    fn derive(theme: &Theme) -> Self {
        DiffColors { added: theme.color(ColorToken::Success).with_alpha(0.18), removed: theme.color(ColorToken::Danger).with_alpha(0.18) }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Series(Rgba);

impl ThemeExtension for Series {
    fn derive(theme: &Theme) -> Self { Series(theme.color(ColorToken::Primary)) }
}

#[test]
fn an_unset_extension_derives_from_the_theme() {
    let (dark, light) = (Theme::dark(), Theme::light());
    assert_eq!(dark.extension::<DiffColors>(), DiffColors {
        added: dark.color(ColorToken::Success).with_alpha(0.18),
        removed: dark.color(ColorToken::Danger).with_alpha(0.18),
    });
    assert_ne!(dark.extension::<DiffColors>(), light.extension::<DiffColors>());
    assert!(!dark.has_extension::<DiffColors>());
}

#[test]
fn an_explicit_extension_wins_over_derivation() {
    let loud = DiffColors { added: Rgba::BLACK, removed: Rgba::WHITE };
    let theme = Theme::dark().with_extension(loud.clone());
    assert!(theme.has_extension::<DiffColors>());
    assert_eq!(theme.extension::<DiffColors>(), loud);
    assert_ne!(theme, Theme::dark(), "a theme with an extension is another theme");
}

#[test]
fn extensions_are_keyed_by_type() {
    let cyan = craft_ui::style::rgb(0x00ffff);
    let theme = Theme::dark().with_extension(Series(cyan));
    assert_eq!(theme.extension::<Series>(), Series(cyan));
    assert!(!theme.has_extension::<DiffColors>());
    assert_eq!(theme.extension::<DiffColors>(), DiffColors::derive(&theme), "setting one extension must not disturb another");
}

#[test]
fn extensions_survive_a_clone() {
    let theme = Theme::dark().with_extension(DiffColors { added: Rgba::BLACK, removed: Rgba::WHITE });
    let copy = theme.clone();
    assert_eq!(copy.extension::<DiffColors>(), theme.extension::<DiffColors>());
    assert_eq!(copy, theme);
}

/// A theme's control scale is what controls are built at: one change
/// resizes every control under it, and only the size changed.
#[test]
fn a_theme_can_rescale_every_control_at_once() {
    assert_eq!(Theme::light().control(Size::Medium).height, ControlScale::default().medium.height);
    let tall = Theme::light().with_control(Size::Medium, |m| m.height = 48.0);
    assert_eq!(tall.control(Size::Medium).height, 48.0);
    assert_eq!(tall.control(Size::Small).height, ControlScale::default().small.height, "the other sizes are untouched");
    let app = Harness::rx(400.0, 200.0, move |_| {
        let tall = tall.clone();
        rx::column().items_start()
            .child(env::provide(env::Theme, tall.into(), |_| rx::div().flex_none().id(Ids::Button).child(Button::new(Text::untranslated("Tall")))))
            .into()
    });
    assert_eq!(app.bounds(Ids::Button).height, 48.0);
}

/// A button's gap and corners are its size's (`ControlMetrics::gap`,
/// `radius`), not one fixed value: 6 and 6 at the default size, as before.
#[test]
fn a_buttons_gap_and_corners_are_its_sizes() {
    for size in [Size::XSmall, Size::Small, Size::Medium, Size::Large] {
        let app = Harness::rx(400.0, 200.0, move |_| rx::column().items_start()
            .child(Button::new(Text::untranslated("Save")).icon(craft_ui::components::IconName::Check).with_size(size).id(Ids::Button))
            .into());
        let style = app.computed_style(Ids::Button);
        assert_eq!(style.radius, [size.radius(); 4], "{size:?}");
        assert_eq!(style.gap, [size.gap(); 2], "{size:?}");
    }
    assert_eq!((Size::Medium.gap(), Size::Medium.radius()), (6.0, 6.0), "the default size paints as it did");
}

/// A control built before the window's theme changes its control scale
/// takes the new metrics (its look is made again where its style is
/// computed), and what the app set on it still wins.
#[test]
fn controls_follow_a_control_scale_switched_after_they_are_built() {
    let mut app = Harness::rx(400.0, 200.0, move |_| rx::column().items_start()
        .child(Button::new(Text::untranslated("Roomy")).id(Ids::Button))
        .child(Button::new(Text::untranslated("Fixed")).h(px(30.0)).id(Ids::Fixed))
        .into());
    assert_eq!(app.bounds(Ids::Button).height, 32.0);
    let roomy = Theme::light().with_control(Size::Medium, |m| { m.height = 44.0; m.radius = 10.0; m.gap = 9.0 });
    env::set(env::Theme, roomy.into());
    app.advance(16.0);
    assert_eq!(app.bounds(Ids::Button).height, 44.0, "the new height");
    let style = app.computed_style(Ids::Button);
    assert_eq!((style.radius, style.gap), ([10.0; 4], [9.0; 2]), "and corners and gap");
    assert_eq!(app.bounds(Ids::Fixed).height, 30.0, "the app's own height stays");
    assert_eq!(app.computed_style(Ids::Fixed).radius, [10.0; 4], "under it, the new corners");
    env::set(env::Theme, Theme::light().into());
    app.advance(16.0);
    assert_eq!(app.bounds(Ids::Button).height, 32.0, "and back");
}

// ------------------------------------------------------------------ keymap

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Edit { Save, Undo }
impl Action for Edit {}

#[test]
fn test_parse_simple_keymap() {
    let file = KeymapFile::from_json(r#"{
        "context": "Editor",
        "bindings": {
            "cmd-s": "Save",
            "cmd-z": "Undo"
        }
    }"#).unwrap();
    let keymap = &file.keymaps()[0];
    assert_eq!(keymap.context.as_deref(), Some("Editor"));
    assert_eq!(keymap.bindings.len(), 2);
    assert_eq!(keymap.get("cmd-s"), Some("Save"));
    assert_eq!(keymap.get("cmd-z"), Some("Undo"));
}

#[test]
fn test_parse_multiple_keymaps() {
    let file = KeymapFile::from_json(r#"[
        { "bindings": { "cmd-s": "Save", "cmd-z": "Undo" } },
        { "context": "Menu", "bindings": { "enter": "Select", "escape": "Cancel" } }
    ]"#).unwrap();
    assert_eq!(file.keymaps().len(), 2);
    assert_eq!(file.keymaps()[0].context, None);
    assert_eq!(file.keymaps()[1].context.as_deref(), Some("Menu"));
    assert!(KeymapFile::from_json(r#"{ "bindings": ["cmd-s"] }"#).is_err(), "bindings are an object");
}

/// A collection loaded from several files lists its bindings; loading it
/// binds them by the actions' registered names, and a press runs them.
#[test]
fn test_keymap_collection() {
    let mut collection = KeymapFile::new();
    collection.load_json(r#"{ "bindings": { "mod-s": "Save" } }"#).unwrap();
    collection.load_json(r#"{ "context": "Menu", "bindings": { "enter": "Select" } }"#).unwrap();
    assert_eq!(collection.keymaps().len(), 2);
    assert_eq!(collection.keymaps()[0].context, None);
    assert_eq!(collection.keymaps()[1].context.as_deref(), Some("Menu"));
    let specs = collection.bindings();
    assert_eq!(specs.len(), 2);
    assert_eq!(specs[0].keystrokes, "mod-s");
    assert_eq!(specs[0].action_name, "Save");
    assert_eq!(specs[0].context, None);
    assert_eq!(specs[1].context.as_deref(), Some("Menu"));

    let app = Harness::rx(200.0, 100.0, |_| rx::column().into());
    keymap::reset();
    assert_eq!(keymap::load(&collection), Err(keymap::KeymapFileError::UnknownAction("Save".into())), "an unnamed action");
    assert_eq!(keymap::shortcut_for(Edit::Save), None, "and nothing was bound");
    keymap::register("Save", Edit::Save);
    keymap::load(&collection).unwrap();
    assert_eq!(keymap::shortcut_for(Edit::Save), Some(shortcut!("mod-s")));
    keymap::reset();
    drop(app);
}

#[test]
fn test_serialize_keymap() {
    let keymap = KeymapSection::with_context("Editor", [("cmd-s", "Save"), ("cmd-z", "Undo")]);
    let mut file = KeymapFile::new();
    file.add(keymap.clone());
    let parsed = KeymapFile::from_json(&file.to_json()).unwrap();
    assert_eq!(parsed.keymaps()[0].context, keymap.context);
    assert_eq!(parsed.keymaps()[0].bindings, keymap.bindings);

    // The keymap itself saves to a file that loads back to the same bindings.
    let app = Harness::rx(200.0, 100.0, |_| rx::column().into());
    keymap::reset();
    keymap::register("Save", Edit::Save);
    keymap::register("Undo", Edit::Undo);
    keymap::bind(shortcut!("mod-shift-s"), Edit::Save);
    keymap::bind(shortcut!("mod-z"), Edit::Undo);
    let saved = KeymapFile::from_json(&keymap::save().to_json()).unwrap();
    assert!(saved.bindings().iter().any(|b| b.keystrokes == "mod-shift-s" && b.action_name == "Save"), "{saved:?}");
    assert!(saved.bindings().iter().any(|b| b.keystrokes == "escape" && b.action_name == "Dismiss"), "the kit's actions have names too");
    keymap::reset();
    keymap::unbind(shortcut!("escape"));
    keymap::load(&saved).unwrap();
    assert_eq!(keymap::shortcut_for(Edit::Save), Some(shortcut!("mod-shift-s")));
    assert_eq!(keymap::shortcut_for(Edit::Undo), Some(shortcut!("mod-z")));
    assert_eq!(keymap::shortcut_for(keymap::KitAction::Dismiss), Some(shortcut!("escape")));
    keymap::reset();
    drop(app);
}
