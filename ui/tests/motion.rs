//! Enter and exit (phase C), ported from GPUI-Kit's dialog entrance tests
//! (gpui-component 0.9.1, `dialog/dialog.rs`): presence keeps a closing
//! dialog mounted while its entrance plays backwards, inert, and reduced
//! motion or a zero duration shows and removes it in one frame.

use craft_ui::components::{AlertDialog, Button, Dialog, DialogEntrance, DropdownMenu, MenuItem, TextInput};
use craft_ui::motion::{self, Motion};
use craft_ui::prelude::*;
use craft_ui::theme::{Theme, set_theme};
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Dialog,
    Lower,
    Beneath,
    Custom,
    Field,
}
impl IdKey for Ids {}

const ENTRANCES: [DialogEntrance; 4] = [DialogEntrance::SlideDown, DialogEntrance::Fade, DialogEntrance::FadeSlide, DialogEntrance::None];

/// The dialog's resting top: `Dialog`'s default offset.
const REST: f32 = 96.0;

fn motion_on() {
    motion::set_reduced_motion(false);
    set_theme(Theme::light());
    flush();
}

fn reduced() {
    motion::set_reduced_motion(true);
    set_theme(Theme::light());
    flush();
}

/// A page with a target beneath the dialog's backdrop and a closed dialog;
/// returns the open signal, the count of presses that reached the target,
/// and the harness.
fn page<'a>(cx: Cx<'a>, dialog: impl FnOnce(&'a Signal<bool>) -> View<'a>) -> (&'a Signal<bool>, &'a Cell<u32>, Harness) {
    let open = cx.signal(false);
    let beneath = cx.alloc(Cell::new(0));
    let view = column()
        .child(column().id(Ids::Beneath).w(px(800.0)).h(px(80.0)).on_click(move |_| beneath.set(beneath.get() + 1)))
        .child(dialog(open))
        .into_view();
    (open, beneath, Harness::mount(cx, 1000.0, 800.0, view))
}

fn dialog<'a>(open: &'a Signal<bool>, entrance: DialogEntrance) -> View<'a> {
    Dialog::new(open).id(Ids::Dialog).title("Entrance").entrance(entrance).content(|_| column().child("body").into_view()).into_view()
}

fn top(app: &Harness) -> f32 {
    app.bounds(Ids::Dialog).y
}

fn opacity(app: &Harness) -> f32 {
    // The panel itself is the first element the inspector lists.
    let report = app.inspect(Ids::Dialog);
    let line = report.lines().find(|line| line.contains("style display")).unwrap_or("");
    line.rsplit("opacity ").next().and_then(|value| value.trim().parse().ok()).unwrap_or(f32::NAN)
}

#[test]
fn reduced_motion_displays_every_entrance_at_rest() {
    for entrance in ENTRANCES {
        reduced();
        let (_root, ()) = root(|cx| {
            let (open, _, mut app) = page(cx, |open| dialog(open, entrance));
            open.set(true);
            app.advance(0.0);
            assert_eq!(top(&app), REST, "{entrance:?}");
        });
    }
    motion_on();
}

#[test]
fn no_entrance_displays_immediately_and_keeps_keyboard_dismissal() {
    motion_on();
    let (_root, ()) = root(|cx| {
        let (open, _, mut app) = page(cx, |open| dialog(open, DialogEntrance::None));
        open.set(true);
        app.advance(0.0);
        assert_eq!(top(&app), REST);
        app.press(Key::Escape);
        app.advance(0.0);
        assert!(!open.get());
        assert!(!app.exists(Ids::Dialog), "no exit to play");
    });
}

#[test]
fn closing_plays_the_entrance_backwards_before_the_dialog_unmounts() {
    motion_on();
    let duration = Motion::Dialog.ms();
    let (_root, ()) = root(|cx| {
        let (open, _, mut app) = page(cx, |open| dialog(open, DialogEntrance::SlideDown));
        open.set(true);
        app.advance(duration);
        assert_eq!(top(&app), REST);
        open.set(false);
        app.advance(0.0);
        // The exit starts from rest; the dialog is closed, though it paints.
        assert!(app.exists(Ids::Dialog));
        assert_eq!(top(&app), REST);
        app.advance(duration / 2.0);
        let halfway = top(&app);
        assert!(halfway > 0.0 && halfway < REST, "the closing dialog should slide back up: {halfway}");
        app.advance(duration / 2.0 + 1.0);
        assert!(!app.exists(Ids::Dialog), "once the exit finishes it unmounts");
    });
}

#[test]
fn reduced_motion_closes_in_a_single_frame() {
    reduced();
    let (_root, ()) = root(|cx| {
        let (open, _, mut app) = page(cx, |open| dialog(open, DialogEntrance::SlideDown));
        open.set(true);
        app.advance(0.0);
        open.set(false);
        app.advance(0.0);
        assert!(!app.exists(Ids::Dialog));
    });
    motion_on();
}

#[test]
fn zero_theme_duration_shows_and_closes_fade_entrances_immediately() {
    for entrance in [DialogEntrance::Fade, DialogEntrance::FadeSlide] {
        motion::set_reduced_motion(false);
        let mut theme = Theme::light();
        theme.motion.normal = 0.0;
        set_theme(theme);
        flush();
        let (_root, ()) = root(|cx| {
            let (open, _, mut app) = page(cx, |open| dialog(open, entrance));
            open.set(true);
            app.advance(0.0);
            assert_eq!(top(&app), REST, "{entrance:?} shows at rest");
            open.set(false);
            app.advance(0.0);
            assert!(!app.exists(Ids::Dialog), "{entrance:?} closes at once");
        });
    }
    motion_on();
}

/// Opening again while it leaves turns it around from where it is: it stays
/// mounted, takes input again and ends at rest.
#[test]
fn reopening_during_the_exit_keeps_the_dialog() {
    motion_on();
    let duration = Motion::Dialog.ms();
    let (_root, ()) = root(|cx| {
        let (open, _, mut app) = page(cx, |open| dialog(open, DialogEntrance::SlideDown));
        open.set(true);
        app.advance(duration);
        open.set(false);
        app.advance(duration / 2.0);
        let leaving = top(&app);
        open.set(true);
        app.advance(0.0);
        assert!((top(&app) - leaving).abs() < 0.5, "no jump on reopening");
        app.advance(duration + 1.0);
        assert!(app.exists(Ids::Dialog));
        assert_eq!(top(&app), REST);
        assert!(app.exists(Role::Dialog.labeled("Entrance")), "exposed again: no longer inert");
    });
}

/// Closing the top of two dialogs leaves the lower one mounted and active.
#[test]
fn closing_the_top_dialog_leaves_the_one_below_mounted() {
    motion_on();
    let duration = Motion::Dialog.ms();
    let (_root, ()) = root(|cx| {
        let lower = cx.signal(false);
        let (open, _, mut app) = page(cx, |open| {
            column()
                .child(Dialog::new(lower).id(Ids::Lower).title("First").into_view())
                .child(dialog(open, DialogEntrance::SlideDown))
                .into_view()
        });
        lower.set(true);
        open.set(true);
        app.advance(duration);
        open.set(false);
        app.advance(0.0);
        assert!(app.exists(Ids::Lower), "the lower dialog stays");
        assert!(app.exists(Ids::Dialog), "the closing dialog still paints its exit");
        app.press(Key::Escape);
        app.advance(0.0);
        assert!(!lower.get(), "Escape reaches the lower dialog: the leaving one is no longer dismissed");
        app.advance(duration + 1.0);
        assert!(!app.exists(Ids::Dialog));
    });
}

/// A leaving dialog releases input: a press its backdrop used to swallow now
/// reaches the application beneath it.
#[test]
fn closing_dialog_does_not_block_input_beneath_it() {
    motion_on();
    let duration = Motion::Dialog.ms();
    let (_root, ()) = root(|cx| {
        let (open, beneath, mut app) = page(cx, |open| Dialog::new(open).id(Ids::Dialog).title("Closing").overlay_closable(false).into_view());
        open.set(true);
        app.advance(duration);
        let point = (100.0, 40.0);
        app.click(point);
        assert_eq!(beneath.get(), 0, "an open dialog blocks the application");
        open.set(false);
        app.advance(0.0);
        assert!(app.exists(Ids::Dialog));
        app.click(point);
        assert_eq!(beneath.get(), 1, "the closing dialog let the press through");
    });
}

#[test]
fn alert_dialog_uses_the_same_entrance() {
    let mut rests = Vec::new();
    for entrance in ENTRANCES {
        motion_on();
        let (_root, ()) = root(|cx| {
            let (open, _, mut app) = page(cx, |open| AlertDialog::new(open).id(Ids::Dialog).title("Alert").entrance(entrance).into_view());
            open.set(true);
            app.advance(0.0);
            assert!(opacity(&app) < 1.0 || entrance == DialogEntrance::None, "{entrance:?} enters");
            app.advance(Motion::Dialog.ms());
            assert_eq!(opacity(&app), 1.0, "{entrance:?}");
            rests.push(top(&app));
        });
    }
    assert!(rests.windows(2).all(|pair| pair[0] == pair[1]), "every entrance ends at the same rest: {rests:?}");
}

#[test]
fn closing_fades_the_dialog_surface() {
    motion_on();
    let duration = Motion::Normal.ms();
    let (_root, ()) = root(|cx| {
        let (open, _, mut app) = page(cx, |open| dialog(open, DialogEntrance::Fade));
        open.set(true);
        app.advance(duration);
        open.set(false);
        app.advance(0.0);
        assert_eq!(opacity(&app), 1.0, "the exit starts fully visible");
        app.advance(duration / 2.0);
        let alpha = opacity(&app);
        assert!(alpha > 0.0 && alpha < 1.0, "the closing surface fades: {alpha}");
    });
}

#[test]
fn closing_during_entrance_reverses_from_the_current_sample() {
    for entrance in [DialogEntrance::SlideDown, DialogEntrance::Fade, DialogEntrance::FadeSlide] {
        motion_on();
        let (_root, ()) = root(|cx| {
            let (open, _, mut app) = page(cx, |open| dialog(open, entrance));
            open.set(true);
            app.advance(0.0);
            app.advance(40.0);
            let (before, alpha) = (top(&app), opacity(&app));
            assert!(alpha > 0.0 && alpha < 1.0, "{entrance:?} mid-entrance: {alpha}");
            open.set(false);
            app.advance(0.0);
            assert!((top(&app) - before).abs() < 0.01, "{entrance:?} jumped on close");
            assert!((opacity(&app) - alpha).abs() < 0.001);
            app.advance(20.0);
            assert!(opacity(&app) < alpha, "{entrance:?} fades back out");
            assert!(top(&app) <= before);
        });
    }
}

#[test]
fn exiting_content_rejects_clicks_focus_and_text_input() {
    motion_on();
    let duration = Motion::Dialog.ms();
    let (_root, ()) = root(|cx| {
        let clicks = cx.alloc(Cell::new(0));
        let value = cx.signal(String::new());
        let (open, _, mut app) = page(cx, move |open| {
            Dialog::new(open)
                .id(Ids::Dialog)
                .title("Form")
                .content(move |_| TextInput::new(value).id(Ids::Field).into_view())
                .footer(move |_| Button::new().id(Ids::Custom).label("Custom action").on_click(move |_| clicks.set(clicks.get() + 1)).into_view())
                .into_view()
        });
        open.set(true);
        app.advance(duration);
        app.click(Ids::Custom);
        assert_eq!(clicks.get(), 1);
        app.click(Ids::Field);
        app.type_text("before");
        assert_eq!(value.get(), "before");
        open.set(false);
        app.advance(0.0);
        assert!(app.exists(Ids::Dialog), "still leaving");
        app.click(Ids::Custom);
        assert_eq!(clicks.get(), 1, "a closing footer button ran its callback");
        app.click(Ids::Field);
        app.type_text("after");
        assert_eq!(value.get(), "before", "a closing field took text");
        for shift in [false, true] {
            app.press_with(Key::Tab, Modifiers { shift, ..Modifiers::default() });
            assert!(app.semantics::<NoMessages>().find(|node| node.states.focused && node.id.is_some_and(|id| id.get::<Ids>() == Some(Ids::Field))).is_none(), "Tab reached the closing field");
        }
    });
}

/// Menus fade out too, and let go at once.
#[test]
fn a_menu_fades_out_and_is_inert_while_it_leaves() {
    motion_on();
    let (_root, ()) = root(|cx| {
        let chosen = cx.alloc(Cell::new(0));
        let mut app = Harness::mount(cx, 400.0, 300.0, DropdownMenu::new().trigger(Button::new().label("Open")).menu(move |menu| menu.item(MenuItem::new("One").on_click(move |_| chosen.set(chosen.get() + 1)))).into_view());
        app.click("Open");
        app.advance(Motion::Fast.ms());
        app.press(Key::Escape);
        app.advance(0.0);
        assert!(app.exists("One"), "the menu is still there, fading");
        assert!(!app.exists(Role::MenuItem.labeled("One")), "but no longer exposed");
        app.click("One");
        assert_eq!(chosen.get(), 0, "and takes no clicks");
        app.advance(Motion::Fast.ms() + 1.0);
        assert!(!app.exists("One"));
    });
}

/// A message type with no messages, for reading semantics without labels.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum NoMessages {}

impl Message for NoMessages {
    fn english(&self) -> String {
        match *self {}
    }
}

/// A sheet slides in from its edge and back out.
#[test]
fn a_sheet_slides_from_its_edge() {
    motion_on();
    let duration = Motion::Dialog.ms();
    let (_root, ()) = root(|cx| {
        let (open, _, mut app) = page(cx, |open| craft_ui::components::Sheet::new(open).id(Ids::Dialog).title("Filters").into_view());
        open.set(true);
        app.advance(0.0);
        let start = app.bounds(Ids::Dialog).x;
        app.advance(duration / 2.0);
        let middle = app.bounds(Ids::Dialog).x;
        app.advance(duration);
        let rest = app.bounds(Ids::Dialog).x;
        assert!(start > middle && middle > rest, "it moves in from the right: {start} {middle} {rest}");
        assert_eq!(rest, 1000.0 - 380.0, "and rests against the edge");
        open.set(false);
        app.advance(duration / 2.0);
        assert!(app.bounds(Ids::Dialog).x > rest, "and moves back out");
        app.advance(duration);
        assert!(!app.exists(Ids::Dialog));
    });
}

/// A translucent element with children paints as one layer: a fading dialog
/// is one surface, with nothing below showing through between its parts.
#[test]
fn a_fading_dialog_is_one_layer() {
    use craft_ui::paint::PaintOp;
    motion_on();
    let (_root, ()) = root(|cx| {
        let (open, _, mut app) = page(cx, |open| dialog(open, DialogEntrance::Fade));
        open.set(true);
        app.advance(0.0);
        app.advance(60.0);
        let ops = app.paint().ops;
        let layers: Vec<f32> = ops.iter().filter_map(|op| if let PaintOp::PushLayer { opacity } = op { Some(*opacity) } else { None }).collect();
        assert!(layers.iter().any(|&a| a > 0.0 && a < 1.0), "the panel paints as a layer mid-fade: {layers:?}");
        let (mut open_groups, mut balanced) = (0i32, true);
        for op in &ops {
            match op {
                PaintOp::PushLayer { .. } | PaintOp::PushClip { .. } => open_groups += 1,
                PaintOp::PopClip => open_groups -= 1,
                _ => {}
            }
            balanced &= open_groups >= 0;
        }
        assert!(balanced && open_groups == 0, "every layer and clip closes");
        assert!(app.svg().contains("<g opacity="), "the SVG export draws the group too");
        app.advance(Motion::Normal.ms());
        assert!(!app.paint().ops.iter().any(|op| matches!(op, PaintOp::PushLayer { .. })), "at rest, opaque: no layer");
    });
}

/// Toasts fade in and out on the motion tokens' durations.
#[test]
fn toasts_fade_in_and_out() {
    use craft_ui::components::{Notification, Toaster};
    motion_on();
    let (_root, ()) = root(|cx| {
        let list = cx.notifications();
        let mut app = Harness::mount(cx, 600.0, 400.0, Toaster::new(list).into_view());
        list.push(Notification::info("Saved").autohide(Some(1000.0)));
        app.advance(0.0);
        let opacity = |app: &Harness| {
            let id = Id::new(Part::Toaster).child(craft_ui::components::ToastId::Auto(1));
            let report = app.inspect(id);
            report.lines().find(|line| line.contains("style display")).and_then(|line| line.rsplit("opacity ").next()).and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(f32::NAN)
        };
        app.advance(Motion::ToastEnter.ms() / 2.0);
        let entering = opacity(&app);
        assert!(entering > 0.0 && entering < 1.0, "half in: {entering}");
        app.advance(Motion::ToastEnter.ms());
        assert_eq!(opacity(&app), 1.0);
        // Present since the entrance ended (half an entrance ago): the rest
        // of its 1000 ms timeout, and it starts leaving.
        app.advance(1000.0 - Motion::ToastEnter.ms() / 2.0);
        app.advance(Motion::ToastExit.ms() / 2.0);
        let leaving = opacity(&app);
        assert!(leaving > 0.0 && leaving < 1.0, "half out: {leaving}");
        app.advance(Motion::ToastExit.ms());
        assert!(!app.exists("Saved"));
    });
}
