//! GPUI-Kit's element tests (alert, button, control sizes, loading
//! indicator, scroll area, slider), ported: the same names and the same
//! user-visible behavior, driven through craft_ui's headless window. See
//! `tests/gpuikit/elements_a.ledger` for the ones that do not apply here or
//! that craft_ui lacks.

use craft_ui::a11y::{A11yNode, Role};
use craft_ui::app::Wakeup;
use craft_ui::components::{AlertVariant, Size};
use craft_ui::input::{Host, Input};
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::*};
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Save, First, Second, Value, One, Two, Area, Box, Field, Volume }
impl Names<kind::Id> for Ids {}

fn t(s: &'static str) -> Text { Text::untranslated(s) }

fn counter() -> Rc<Cell<u32>> { Rc::new(Cell::new(0)) }

/// The focused node's name, as assistive technology sees it.
fn focused(app: &Harness) -> Option<String> {
    app.accessibility().into_iter().find(|node| node.focused).map(|node| node.name)
}

fn nodes(app: &Harness, role: Role) -> Vec<A11yNode> {
    app.accessibility().into_iter().filter(|node| node.role == role).collect()
}

fn shift() -> Modifiers { Modifiers { shift: true, ..Modifiers::default() } }

// ------------------------------------------------------------------- alert

mod alert {
    use super::*;

    /// Two dismissible alerts: closing one leaves the other, so each is
    /// dismissed under its own identity.
    #[test]
    fn each_alert_dismisses_under_its_own_id() {
        let mut app = Harness::rx(400.0, 300.0, |_| {
            rx::column()
                .child(rx::div().id(Ids::One).child(Alert::new(AlertVariant::Error, t("Save failed")).dismissible()))
                .child(rx::div().id(Ids::Two).child(Alert::new(AlertVariant::Warning, t("Quota almost full")).dismissible()))
                .into()
        });
        assert_eq!(nodes(&app, Role::Alert).len(), 2);
        app.within(Ids::One).click("@Dismiss");
        let alerts = nodes(&app, Role::Alert);
        assert_eq!(alerts.len(), 1, "one dismissed, one left: {alerts:?}");
        assert!(app.within(Ids::Two).exists("Quota almost full"), "the other alert stays");
        assert!(app.within(Ids::Two).exists("@Dismiss"), "with its own close button");
        app.within(Ids::Two).click("@Dismiss");
        assert!(nodes(&app, Role::Alert).is_empty());
    }
}

// ------------------------------------------------------------------ button

mod button {
    use super::*;

    fn save(disabled: bool, clicks: Rc<Cell<u32>>) -> Harness {
        Harness::rx(300.0, 200.0, move |_| {
            rx::column().p_4().child(Button::new(t("Save")).id(Ids::Save).disabled(move |_| disabled).on_click(move |_| clicks.set(clicks.get() + 1))).into()
        })
    }

    fn two(first_disabled: bool) -> Harness {
        Harness::rx(300.0, 200.0, move |_| {
            rx::column().p_4().gap_2()
                .child(Button::new(t("First")).id(Ids::First).disabled(move |_| first_disabled))
                .child(Button::new(t("Second")).id(Ids::Second))
                .into()
        })
    }

    #[test]
    fn a_button_announces_its_label() {
        let app = save(false, counter());
        let buttons = nodes(&app, Role::Button);
        assert_eq!(buttons.len(), 1);
        assert_eq!(buttons[0].role, Role::Button);
        assert_eq!(buttons[0].name, "Save");
    }

    /// The role is on the element carrying the caller's id, not an inner box.
    #[test]
    fn the_role_sits_on_the_element_the_caller_named() {
        let app = save(false, counter());
        let button = &nodes(&app, Role::Button)[0];
        assert_eq!(button.key().as_deref(), Some("Ids::Save"));
        assert_eq!(button.bounds, app.bounds(Ids::Save));
    }

    #[test]
    fn a_disabled_button_offers_no_click_action() {
        let clicks = counter();
        let mut app = save(false, clicks.clone());
        app.click(Ids::Save);
        assert_eq!(clicks.get(), 1, "an enabled button clicks");
        let clicks = counter();
        let mut app = save(true, clicks.clone());
        app.click(Ids::Save);
        assert_eq!(clicks.get(), 0, "a disabled button does not");
        let button = &nodes(&app, Role::Button)[0];
        assert!(button.disabled, "and says so");
        assert_eq!(button.name, "Save", "a disabled button is still announced, just not actionable");
    }

    #[test]
    fn a_button_declares_focus_and_a_disabled_one_declines_it_in_writing() {
        let app = save(false, counter());
        assert!(nodes(&app, Role::Button)[0].focusable);
        let app = save(true, counter());
        let button = &nodes(&app, Role::Button)[0];
        assert!(!button.focusable || button.skip_tab, "a disabled button is not a focus stop: {button:?}");
        assert!(button.disabled, "and the reason is written down: it is disabled");
    }

    #[test]
    fn tab_reaches_a_button() {
        let mut app = save(false, counter());
        assert_eq!(focused(&app), None, "nothing is focused at the start");
        app.press(Key::Tab);
        assert!(app.is_focused(Ids::Save));
    }

    /// A button whose element the caller holds (`node_ref`) is a tab stop
    /// all the same.
    #[test]
    fn tab_reaches_a_button_holding_a_caller_supplied_handle() {
        let held = Rc::new(Cell::new(false));
        let h = held.clone();
        let mut app = Harness::rx(300.0, 200.0, move |cx| {
            let slot = cx.input(None::<craft_ui::view::ElementRef>);
            let h = h.clone();
            cx.effect(move |cx| cx[slot].is_some(), move |_, held| h.set(held));
            rx::column().p_4().child(Button::new(t("Save")).id(Ids::Save).node_ref(slot)).into()
        });
        assert!(held.get(), "the caller holds the button's element");
        app.press(Key::Tab);
        assert!(app.is_focused(Ids::Save), "Tab did not reach the caller's button");
    }

    #[test]
    fn tab_skips_a_disabled_button() {
        let mut app = two(true);
        app.press(Key::Tab);
        assert!(!app.is_focused(Ids::First), "a disabled button is not a tab stop");
        assert!(app.is_focused(Ids::Second));
        let mut app = Harness::rx(300.0, 200.0, |_| rx::column().child(Button::new(t("Save")).id(Ids::Save).disabled(|_| true)).into());
        app.press(Key::Tab);
        assert_eq!(focused(&app), None, "with only a disabled button there is nowhere for focus to go");
    }

    #[test]
    fn tab_walks_from_one_button_to_the_next() {
        let mut app = two(false);
        app.press(Key::Tab);
        let first = focused(&app);
        app.press(Key::Tab);
        let second = focused(&app);
        assert_eq!(first.as_deref(), Some("First"));
        assert_eq!(second.as_deref(), Some("Second"));
        assert_ne!(first, second, "the second Tab did not move focus on");
    }

    #[test]
    fn shift_tab_walks_back() {
        let mut app = two(false);
        app.press(Key::Tab);
        let first = focused(&app);
        app.press(Key::Tab);
        let second = focused(&app);
        assert_ne!(first, second);
        app.press_with(Key::Tab, shift());
        assert_eq!(focused(&app), first, "Shift-Tab did not walk back to the first button");
    }

    #[test]
    fn enter_and_space_activate_a_focused_button() {
        for key in [Key::Enter, Key::Space] {
            let clicks = counter();
            let mut app = save(false, clicks.clone());
            app.press(Key::Tab);
            app.press(key);
            assert_eq!(clicks.get(), 1, "{key:?} did not activate the button");
        }
    }

    /// The button stays the focus target when the view around it is built
    /// again, without the caller holding anything.
    #[test]
    fn focus_survives_a_redraw() {
        let label = HostCell::new(0u32);
        let l = label.clone();
        let mut app = Harness::rx(300.0, 200.0, move |_| {
            let l = l.clone();
            rx::column().p_4()
                .child(Button::new(t("Save")).id(Ids::Save))
                .child(rx::text(move |cx| Text::data(format!("{}", l.get(cx)))).id(Ids::Value))
                .into()
        });
        app.press(Key::Tab);
        let before = focused(&app);
        assert_eq!(before.as_deref(), Some("Save"));
        label.set(1);
        label.set(2);
        assert_eq!(app.text(Ids::Value), "2", "the view was drawn again");
        assert_eq!(focused(&app), before, "the button lost focus across a redraw");
    }

    /// The first Tab moves focus into the window: nothing has to be
    /// focused for it, and no root has to listen.
    #[test]
    fn a_root_that_tracks_a_handle_answers_the_first_tab() {
        let mut app = two(false);
        assert_eq!(focused(&app), None);
        app.press(Key::Tab);
        assert!(focused(&app).is_some(), "Tab did not move focus into the window");
    }
}

// ------------------------------------------------------------ control size

mod control_size {
    use super::*;

    /// A single-line field alone in a column keeps a control's height.
    #[test]
    fn a_single_line_input_is_never_zero_height() {
        let app = Harness::rx(300.0, 200.0, |cx| {
            let text = cx.input(String::new());
            rx::column().child(rx::div().id(Ids::Field).child(TextInput::new(text))).into()
        });
        let height = app.bounds(Ids::Field).height;
        assert!(height > 0.0, "a single-line input collapsed to nothing");
        let app = Harness::rx(300.0, 200.0, |cx| {
            let text = cx.input(String::new());
            env::provide(env::ControlSize, Some(Size::XSmall), move |_| -> View<'_> { rx::column().child(rx::div().id(Ids::Field).child(TextInput::new(text))).into() })
        });
        assert_eq!(app.bounds(Ids::Field).height, Size::XSmall.height(), "and on a sized one");
    }

    /// The switch's track fills less than its box's height on every rung.
    #[test]
    fn a_switch_track_is_shorter_than_its_box() {
        for size in [Size::XSmall, Size::Small, Size::Medium, Size::Large] {
            let app = Harness::rx(300.0, 200.0, move |cx| {
                let on = cx.input(true);
                rx::row().items_start().child(rx::div().id(Ids::Box).child(Switch::new(on).with_size(size))).into()
            });
            let boxed = app.bounds(Ids::Box);
            let track = nodes(&app, Role::Switch)[0].bounds;
            // The drawn track: the widest quad under the switch.
            let painted = app.paint_of(Ids::Box);
            let track_height = painted.ops.iter().filter_map(|op| match op {
                craft_ui::render::PaintOp::Quad { bounds, background: Some(_), .. } if bounds.width > bounds.height => Some(bounds.height),
                _ => None,
            }).fold(0.0f32, f32::max);
            assert!(track_height > 0.0, "{size:?}: no track drawn in {track:?}");
            assert!(track_height < boxed.height, "{size:?}: the {track_height} track is not shorter than its {} box", boxed.height);
        }
    }
}

// ------------------------------------------------------- loading indicator

mod loading_indicator {
    use super::*;

    /// What the window asks for once the frame in hand is drawn.
    fn quiet(app: &mut Harness) -> Wakeup {
        app.frame();
        app.frame();
        app.next_wakeup()
    }

    fn spinner(variant: SpinnerVariant, paused: bool) -> Harness {
        Harness::rx(200.0, 100.0, move |_| rx::column().child(Spinner::new().variant(variant).paused(move |_| paused)).into())
    }

    /// What a spinner shows: its text and its drawing.
    fn shown(app: &Harness) -> (String, Vec<String>) { (format!("{:?}", app.paint().ops), app.texts()) }

    #[test]
    fn the_shared_clock_advances_over_time() {
        let mut app = spinner(SpinnerVariant::Braille, false);
        let before = shown(&app);
        app.advance(300.0);
        assert_ne!(before, shown(&app), "the shared timeline did not move");
    }

    #[test]
    fn a_paused_indicator_subscribes_to_nothing() {
        for variant in [SpinnerVariant::Arc, SpinnerVariant::Dots, SpinnerVariant::Braille, SpinnerVariant::Ellipsis] {
            let mut app = spinner(variant, true);
            assert_eq!(quiet(&mut app), Wakeup::Idle, "{variant:?}: a paused indicator asked for frames");
            let before = (format!("{:?}", app.paint().ops), app.texts());
            app.advance(500.0);
            assert_eq!(before, (format!("{:?}", app.paint().ops), app.texts()), "{variant:?} moved while paused");
        }
    }

    /// Over one cycle the text spinners come back to their first frame:
    /// no time is lost to rounding.
    #[test]
    fn every_variant_divides_its_cycle_evenly() {
        for (variant, cycle) in [(SpinnerVariant::Braille, 1000.0), (SpinnerVariant::BrailleCounter, 25_500.0), (SpinnerVariant::Ellipsis, 1200.0)] {
            let mut app = spinner(variant, false);
            let first = shown(&app);
            for _ in 0..3 {
                app.advance(cycle);
                assert_eq!(first, shown(&app), "{variant:?} drifted off its cycle");
            }
        }
    }

    /// A fast spinner beside a slow one: the slow one keeps turning,
    /// however often the fast one changes.
    #[test]
    fn a_slow_subscriber_is_not_aged_out_by_a_fast_one() {
        let mut app = Harness::rx(200.0, 100.0, |_| rx::column()
            .child(rx::div().id(Ids::One).child(Spinner::new().variant(SpinnerVariant::Braille)))
            .child(rx::div().id(Ids::Two).child(Spinner::new().variant(SpinnerVariant::Ellipsis)))
            .into());
        let mut slow = vec![app.text(Ids::Two)];
        for _ in 0..40 {
            app.advance(80.0);
            let now = app.text(Ids::Two);
            if slow.last() != Some(&now) { slow.push(now); }
        }
        assert!(slow.len() >= 8, "the slow spinner stopped turning: {slow:?}");
    }

    /// A spinner that is no longer shown leaves the window idle.
    #[test]
    fn a_subscriber_that_stops_rendering_expires_and_the_clock_goes_quiet() {
        let shown = HostCell::new(true);
        let s = shown.clone();
        let mut app = Harness::rx(200.0, 100.0, move |_| {
            let s = s.clone();
            rx::column().child(rx::show(move |cx| s.get(cx)).then(|_| Spinner::new().variant(SpinnerVariant::Braille).into())).into()
        });
        // Shown, it wakes the window at its next frame (125ms), no sooner.
        assert_eq!(quiet(&mut app), Wakeup::At(125.0));
        shown.set(false);
        app.advance(200.0);
        assert!(nodes(&app, Role::ProgressBar).is_empty());
        assert_eq!(quiet(&mut app), Wakeup::Idle, "the clock kept ticking");
    }
}

// ------------------------------------------------------------- scroll area

mod scroll_area {
    use super::*;

    /// A 200px area over 1000 by 1000 of content, wheeled 50px down and
    /// 50px right: its offset afterwards.
    fn wheeled(build: fn(ScrollArea<'_>) -> ScrollArea<'_>) -> (f32, f32) {
        let mut app = Harness::rx(400.0, 400.0, move |_| {
            rx::column().child(rx::div().id(Ids::Area).w(px(200.0)).h(px(200.0)).child(build(ScrollArea::new(rx::div().w(px(1000.0)).h(px(1000.0)))))).into()
        });
        let at = app.bounds(Ids::Area).center();
        app.send(Input::Wheel { x: at.0, y: at.1, dx: 50.0, dy: 50.0, modifiers: Modifiers::default() }).unwrap();
        let scrolled: Vec<_> = app.accessibility().into_iter().filter_map(|n| n.scroll).collect();
        assert_eq!(scrolled.len(), 1, "one scroll container: {scrolled:?}");
        scrolled[0]
    }

    #[test]
    fn test_scroll_direction_default() {
        assert_eq!(wheeled(|a| a), (0.0, 50.0), "an area scrolls vertically by default");
    }

    #[test]
    fn test_scroll_area_builder() {
        assert_eq!(wheeled(|a| a.horizontal()), (50.0, 0.0), "horizontal");
        assert_eq!(wheeled(|a| a.both()), (50.0, 50.0), "both");
    }
}

// ------------------------------------------------------------------ slider

mod slider {
    use super::*;

    fn slider(value: f32, disabled: bool, size: Option<Size>) -> Harness {
        Harness::rx(400.0, 100.0, move |cx| {
            let v = cx.input(value);
            let mut s = Slider::new(v).id(Ids::Volume).disabled(move |_| disabled).accessibility_label(t("Volume"));
            if let Some(size) = size { s = s.with_size(size); }
            rx::column()
                .child(rx::div().w(px(200.0)).p_4().child(s))
                .child(rx::text(move |cx| Text::data(format!("{}", cx[v]))).id(Ids::Value))
                .into()
        })
    }

    fn value(app: &Harness) -> f32 { app.text(Ids::Value).parse().unwrap() }

    /// A window point `share` of the way along the track, on its middle.
    fn along(app: &Harness, share: f32) -> (f32, f32) {
        let b = app.bounds(Ids::Volume);
        (b.x + b.width * share, b.y + b.height / 2.0)
    }

    fn down(app: &mut Harness, (x, y): (f32, f32)) {
        app.send(Input::PointerMove { x, y, modifiers: Modifiers::default() }).unwrap();
        app.send(Input::PointerDown { x, y, button: MouseButton::Left, modifiers: Modifiers::default() }).unwrap();
    }

    fn to(app: &mut Harness, (x, y): (f32, f32)) {
        app.send(Input::PointerMove { x, y, modifiers: Modifiers::default() }).unwrap();
    }

    fn up(app: &mut Harness, (x, y): (f32, f32)) {
        app.send(Input::PointerUp { x, y, button: MouseButton::Left, modifiers: Modifiers::default() }).unwrap();
    }

    #[test]
    fn a_press_moves_the_value_and_starts_the_drag() {
        let mut app = slider(50.0, false, None);
        let at = along(&app, 0.75);
        down(&mut app, at);
        assert_eq!(value(&app), 75.0, "a press three quarters along the track lands on 75");
        let next = along(&app, 0.6);
        to(&mut app, next);
        assert_eq!(value(&app), 60.0, "the press started a drag: the value follows the pointer");
        up(&mut app, next);
    }

    #[test]
    fn a_drag_inside_the_track_tracks_the_pointer() {
        let mut app = slider(50.0, false, None);
        let (from, at) = (along(&app, 0.5), along(&app, 0.75));
        down(&mut app, from);
        to(&mut app, at);
        assert_eq!(value(&app), 75.0, "an in-track drag follows the pointer to 75");
        up(&mut app, at);
        assert_eq!(value(&app), 75.0);
    }

    #[test]
    fn a_disabled_slider_ignores_the_pointer() {
        let mut app = slider(50.0, true, None);
        let (from, at) = (along(&app, 0.75), along(&app, 0.9));
        down(&mut app, from);
        to(&mut app, at);
        up(&mut app, at);
        assert_eq!(value(&app), 50.0, "a disabled slider moved");
    }

    #[test]
    fn a_drag_past_the_end_pins_to_the_maximum() {
        let mut app = slider(50.0, false, None);
        let from = along(&app, 0.5);
        let past = (along(&app, 1.0).0 + 300.0, from.1 + 30.0);
        down(&mut app, from);
        to(&mut app, past);
        assert_eq!(value(&app), 100.0, "a drag past the end pins to 100");
        up(&mut app, past);
    }

    #[test]
    fn a_drag_past_the_start_pins_to_the_minimum() {
        let mut app = slider(50.0, false, None);
        let from = along(&app, 0.5);
        let past = (2.0, from.1 + 30.0);
        down(&mut app, from);
        to(&mut app, past);
        assert_eq!(value(&app), 0.0, "a drag past the start pins to 0");
        up(&mut app, past);
    }

    #[test]
    fn a_release_outside_the_track_ends_the_drag() {
        let mut app = slider(50.0, false, None);
        let from = along(&app, 0.5);
        let past = (along(&app, 1.0).0 + 100.0, from.1 + 30.0);
        down(&mut app, from);
        to(&mut app, past);
        up(&mut app, past);
        assert_eq!(value(&app), 100.0);
        let back = along(&app, 0.25);
        to(&mut app, back);
        assert_eq!(value(&app), 100.0, "the slider kept tracking after the release");
    }

    /// A move with no button held (the release went elsewhere) does not
    /// drag.
    #[test]
    fn a_move_with_no_button_held_ends_the_drag() {
        let mut app = slider(50.0, false, None);
        let at = along(&app, 0.25);
        to(&mut app, at);
        assert_eq!(value(&app), 50.0, "a move with no button held moved the slider");
        let at = along(&app, 0.75);
        down(&mut app, at);
        up(&mut app, at);
        let after_release = value(&app);
        let back = along(&app, 0.3);
        to(&mut app, back);
        assert_eq!(value(&app), after_release, "the drag resumed after it had ended");
    }

    /// The pointer maps onto the range the same whatever the thumb's size:
    /// 75 and 25, not the middle, which maps right under any inset.
    #[test]
    fn the_mapping_holds_at_a_non_default_rem_size() {
        for size in [Size::XSmall, Size::Large] {
            let mut app = slider(50.0, false, Some(size));
            let at = along(&app, 0.75);
            down(&mut app, at);
            assert_eq!(value(&app), 75.0, "at {size:?}, a press three quarters along gave {}", value(&app));
            let at = along(&app, 0.25);
            to(&mut app, at);
            assert_eq!(value(&app), 25.0, "at {size:?}, a drag to one quarter along gave {}", value(&app));
            up(&mut app, at);
        }
    }
}
