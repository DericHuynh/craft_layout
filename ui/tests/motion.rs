//! Enter and exit (phase C), ported from GPUI-Kit's dialog entrance tests
//! (gpui-component 0.9.1, `dialog/dialog.rs`): presence keeps a closing
//! dialog mounted while its entrance plays backwards, inert, and reduced
//! motion or a zero duration shows and removes it in one frame.

use craft_ui::components::DialogEntrance;
use craft_ui::rx::components::{AlertDialog, Button, Dialog, DropdownMenu};
use craft_ui::rx::components::TextInput;
use craft_ui::motion::Motion;
use craft_ui::prelude::*;
use std::rc::Rc;
use craft_ui::theme::Theme;
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Dialog,
    State,
    LowerState,
    Value,
    Lower,
    Beneath,
    Custom,
    Field,
}
impl Names<kind::Id> for Ids {}

const ENTRANCES: [DialogEntrance; 4] = [DialogEntrance::SlideDown, DialogEntrance::Fade, DialogEntrance::FadeSlide, DialogEntrance::None];

/// The dialog's resting top: `Dialog`'s default offset.
const REST: f32 = 96.0;

fn motion_on() {
    env::set(env::ReducedMotion, false);
    env::set(env::Theme, Theme::light().into());
    settle();
}

fn reduced() {
    env::set(env::ReducedMotion, true);
    env::set(env::Theme, Theme::light().into());
    settle();
}

/// A page with a target beneath the dialog's backdrop and a closed dialog:
/// the test opens and closes it (`set`), reads whether it is open
/// (`is_open`, which Escape and the backdrop change too) and counts the
/// presses that reached the target.
struct Page {
    open: HostCell<(u32, bool)>,
    beneath: Rc<Cell<u32>>,
    app: Harness,
}

impl Page {
    fn set(&self, on: bool) {
        let (n, _) = self.open.peek();
        self.open.set((n + 1, on));
    }
    fn is_open(&self) -> bool { self.app.text(Ids::State) == "true" }
}

fn page(dialog: impl for<'b> FnOnce(Input<'b, bool>) -> View<'b> + 'static) -> Page {
    let open = HostCell::new((0u32, false));
    let beneath = Rc::new(Cell::new(0));
    let (host, count) = (open.clone(), beneath.clone());
    let app = Harness::rx(1000.0, 800.0, move |cx| {
        let cell = cx.input(false);
        cx.effect(move |cx| host.get(cx), move |cx, (_, on)| cx[cell] = on);
        column()
            .child(column().id(Ids::Beneath).w(px(800.0)).h(px(80.0)).role(Role::Button)
                .aria_label(Text::untranslated("Underlay")).focusable()
                .on(Click, move |_, _| count.set(count.get() + 1)))
            .child(text(move |cx| Text::data(format!("{}", cx[cell]))).id(Ids::State))
            .child(dialog(cell))
            .into()
    });
    Page { open, beneath, app }
}

#[view]
fn dialog<'b>(open: Input<'b, bool>, entrance: DialogEntrance) {
    Dialog::new(open).id(Ids::Dialog).title(Text::untranslated("Entrance")).entrance(entrance).content(|_| column().child(Text::untranslated("body")).into())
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
        {
            let mut p = page(move |open| dialog(open, entrance));
            p.set(true);
            p.app.advance(0.0);
            assert_eq!(top(&p.app), REST, "{entrance:?}");
        }
    }
    motion_on();
}

#[test]
fn no_entrance_displays_immediately_and_keeps_keyboard_dismissal() {
    motion_on();
    {
        let mut p = page(|open| dialog(open, DialogEntrance::None));
        p.set(true);
        p.app.advance(0.0);
        assert_eq!(top(&p.app), REST);
        p.app.press(Key::Escape);
        p.app.advance(0.0);
        assert!(!p.is_open());
        assert!(!p.app.exists(Ids::Dialog), "no exit to play");
    }
}

#[test]
fn closing_plays_the_entrance_backwards_before_the_dialog_unmounts() {
    motion_on();
    let duration = Motion::Dialog.ms();
    {
        let mut p = page(|open| dialog(open, DialogEntrance::SlideDown));
        p.set(true);
        p.app.advance(duration);
        assert_eq!(top(&p.app), REST);
        p.set(false);
        p.app.advance(0.0);
        // The exit starts from rest; the dialog is closed, though it paints.
        assert!(p.app.exists(Ids::Dialog));
        assert_eq!(top(&p.app), REST);
        p.app.advance(duration / 2.0);
        let halfway = top(&p.app);
        assert!(halfway > 0.0 && halfway < REST, "the closing dialog should slide back up: {halfway}");
        p.app.advance(duration / 2.0 + 1.0);
        assert!(!p.app.exists(Ids::Dialog), "once the exit finishes it unmounts");
    }
}

#[test]
fn reduced_motion_closes_in_a_single_frame() {
    reduced();
    {
        let mut p = page(|open| dialog(open, DialogEntrance::SlideDown));
        p.set(true);
        p.app.advance(0.0);
        p.set(false);
        p.app.advance(0.0);
        assert!(!p.app.exists(Ids::Dialog));
    }
    motion_on();
}

#[test]
fn zero_theme_duration_shows_and_closes_fade_entrances_immediately() {
    for entrance in [DialogEntrance::Fade, DialogEntrance::FadeSlide] {
        env::set(env::ReducedMotion, false);
        let mut theme = Theme::light();
        theme.motion.normal = 0.0;
        env::set(env::Theme, theme.into());
        settle();
        {
            let mut p = page(move |open| dialog(open, entrance));
            p.set(true);
            p.app.advance(0.0);
            assert_eq!(top(&p.app), REST, "{entrance:?} shows at rest");
            p.set(false);
            p.app.advance(0.0);
            assert!(!p.app.exists(Ids::Dialog), "{entrance:?} closes at once");
        }
    }
    motion_on();
}

/// Opening again while it leaves turns it around from where it is: it stays
/// mounted, takes input again and ends at rest.
#[test]
fn reopening_during_the_exit_keeps_the_dialog() {
    motion_on();
    let duration = Motion::Dialog.ms();
    {
        let mut p = page(|open| dialog(open, DialogEntrance::SlideDown));
        p.app.focus(Ids::Beneath);
        p.set(true);
        p.app.advance(duration);
        p.set(false);
        p.app.advance(duration / 2.0);
        let leaving = top(&p.app);
        assert!(p.app.is_focused(Ids::Beneath), "the exit returns focus immediately");
        p.set(true);
        p.app.advance(0.0);
        assert!((top(&p.app) - leaving).abs() < 0.5, "no jump on reopening");
        let close = Role::Button.labeled("Close");
        assert!(p.app.is_focused(close), "the reopened modal takes focus again");
        assert!(!p.app.exists(Role::Button.labeled("Underlay")), "the body is hidden again");
        p.app.press(Key::Tab);
        assert!(p.app.is_focused(close), "Tab stays inside the reopened modal");
        p.app.advance(duration + 1.0);
        assert!(p.app.exists(Ids::Dialog));
        assert_eq!(top(&p.app), REST);
        assert!(p.app.exists(Role::Dialog.labeled("Entrance")), "exposed again: no longer inert");
        p.app.press(Key::Escape);
        assert!(p.app.is_focused(Ids::Beneath), "the reopened modal restores focus again");
    }
}

#[test]
fn a_reopened_dialog_retains_its_configured_restoration() {
    use craft_ui::focus::Restore;
    motion_on();
    let duration = Motion::Dialog.ms();
    let open = HostCell::new(false);
    let calls = Rc::new(Cell::new(0));
    let heard = calls.clone();
    let host = open.clone();
    let mut app = Harness::rx(1000.0, 800.0, move |cx| {
        let target = cx.node_ref();
        let showing = cx.input(false);
        cx.effect(move |cx| host.get(cx), move |cx, on| cx[showing] = on);
        column()
            .child(Button::new(Text::untranslated("Trigger")).id(Ids::Beneath))
            .child(Button::new(Text::untranslated("Alternate")).id(Ids::Custom).node_ref(target))
            .child(Dialog::new(showing).id(Ids::Dialog).title(Text::untranslated("Entrance"))
                .restore_focus_to(target).restore_focus_with(move |context| {
                    assert!(context.default_target.is_some(), "the configured destination still resolves");
                    heard.set(heard.get() + 1);
                    Restore::Default
                }))
            .into()
    });
    app.focus(Ids::Beneath);
    open.set(true);
    app.advance(duration);
    for close in 1..=2 {
        open.set(false);
        app.advance(duration / 2.0);
        assert!(app.is_focused(Ids::Custom));
        assert_eq!(calls.get(), close, "the callback runs once for each close");
        if close == 1 {
            app.focus(Ids::Beneath);
            open.set(true);
            app.advance(duration);
            assert!(app.is_focused(Role::Button.labeled("Close")));
        }
    }
    app.advance(duration);
    assert_eq!(calls.get(), 2, "physical removal does not restore a third time");
}

#[test]
fn switching_to_reduced_motion_finishes_a_dialog_in_flight() {
    motion_on();
    let duration = Motion::Dialog.ms();
    let mut p = page(|open| dialog(open, DialogEntrance::SlideDown));
    p.set(true);
    p.app.advance(duration / 3.0);
    assert!(top(&p.app) < REST, "the entrance is still moving");
    reduced();
    p.app.advance(0.0);
    assert_eq!(top(&p.app), REST);
    assert_eq!(opacity(&p.app), 1.0);

    motion_on();
    p.set(false);
    p.app.advance(duration / 3.0);
    assert!(p.app.exists(Ids::Dialog), "the exit is still moving");
    reduced();
    p.app.advance(0.0);
    assert!(!p.app.exists(Ids::Dialog), "the exit should be removed without more frames");
    motion_on();
}

#[test]
fn a_dialog_entrance_keeps_the_app_opacity_and_translation() {
    motion_on();
    let duration = Motion::Dialog.ms();
    let mut p = page(|open| Dialog::new(open).id(Ids::Dialog).title(Text::untranslated("Entrance"))
        .opacity(0.6).translate_y(18.0).into());
    p.set(true);
    p.app.advance(0.0);
    assert_eq!(top(&p.app), 18.0, "the slide is added to the app's translation");
    p.app.advance(duration / 2.0);
    assert!(top(&p.app) > 18.0 && top(&p.app) < REST + 18.0);
    assert!(opacity(&p.app) > 0.0 && opacity(&p.app) < 0.6, "fade is relative to the app's opacity");
    p.app.advance(duration);
    assert_eq!(top(&p.app), REST + 18.0, "only the animation's offset clears");
    assert_eq!(opacity(&p.app), 0.6, "only the animation's opacity clears");
}

/// Closing the top of two dialogs leaves the lower one mounted and active.
#[test]
fn closing_the_top_dialog_leaves_the_one_below_mounted() {
    motion_on();
    let duration = Motion::Dialog.ms();
    {
        // The lower dialog's open state, shown, and a host cell to open it.
        let lower = HostCell::new(false);
        let host = lower.clone();
        let mut p = page(move |open| {
            column()
                .child(view(move |cx| {
                    let cell = cx.input(false);
                    cx.effect(move |cx| host.get(cx), move |cx, on| cx[cell] = on);
                    column().child(text(move |cx| Text::data(format!("{}", cx[cell]))).id(Ids::LowerState)).child(Dialog::new(cell).id(Ids::Lower).title(Text::untranslated("First")))
                }))
                .child(dialog(open, DialogEntrance::SlideDown))
                .into()
        });
        lower.set(true);
        p.set(true);
        p.app.advance(duration);
        p.set(false);
        p.app.advance(0.0);
        assert!(p.app.exists(Ids::Lower), "the lower dialog stays");
        assert!(p.app.exists(Ids::Dialog), "the closing dialog still paints its exit");
        p.app.press(Key::Escape);
        p.app.advance(0.0);
        assert_eq!(p.app.text(Ids::LowerState), "false", "Escape reaches the lower dialog: the leaving one is no longer dismissed");
        p.app.advance(duration + 1.0);
        assert!(!p.app.exists(Ids::Dialog));
    }
}

/// A leaving dialog releases input: a press its backdrop used to swallow now
/// reaches the application beneath it.
#[test]
fn closing_dialog_does_not_block_input_beneath_it() {
    motion_on();
    let duration = Motion::Dialog.ms();
    {
        let mut p = page(|open| Dialog::new(open).id(Ids::Dialog).title(Text::untranslated("Closing")).backdrop_keeps_open().into());
        p.set(true);
        p.app.advance(duration);
        let point = (100.0, 40.0);
        p.app.click(point);
        assert_eq!(p.beneath.get(), 0, "an open dialog blocks the application");
        p.set(false);
        p.app.advance(0.0);
        assert!(p.app.exists(Ids::Dialog));
        p.app.click(point);
        assert_eq!(p.beneath.get(), 1, "the closing dialog let the press through");
    }
}

#[test]
fn alert_dialog_uses_the_same_entrance() {
    let mut rests = Vec::new();
    for entrance in ENTRANCES {
        motion_on();
        {
            let mut p = page(move |open| AlertDialog::new(open).id(Ids::Dialog).title(Text::untranslated("Alert")).entrance(entrance).into());
            p.set(true);
            p.app.advance(0.0);
            assert!(opacity(&p.app) < 1.0 || entrance == DialogEntrance::None, "{entrance:?} enters");
            p.app.advance(Motion::Dialog.ms());
            assert_eq!(opacity(&p.app), 1.0, "{entrance:?}");
            rests.push(top(&p.app));
        }
    }
    assert!(rests.windows(2).all(|pair| pair[0] == pair[1]), "every entrance ends at the same rest: {rests:?}");
}

#[test]
fn closing_fades_the_dialog_surface() {
    motion_on();
    let duration = Motion::Normal.ms();
    {
        let mut p = page(|open| dialog(open, DialogEntrance::Fade));
        p.set(true);
        p.app.advance(duration);
        p.set(false);
        p.app.advance(0.0);
        assert_eq!(opacity(&p.app), 1.0, "the exit starts fully visible");
        p.app.advance(duration / 2.0);
        let alpha = opacity(&p.app);
        assert!(alpha > 0.0 && alpha < 1.0, "the closing surface fades: {alpha}");
    }
}

#[test]
fn closing_during_entrance_reverses_from_the_current_sample() {
    for entrance in [DialogEntrance::SlideDown, DialogEntrance::Fade, DialogEntrance::FadeSlide] {
        motion_on();
        {
            let mut p = page(move |open| dialog(open, entrance));
            p.set(true);
            p.app.advance(0.0);
            p.app.advance(40.0);
            let (before, alpha) = (top(&p.app), opacity(&p.app));
            assert!(alpha > 0.0 && alpha < 1.0, "{entrance:?} mid-entrance: {alpha}");
            p.set(false);
            p.app.advance(0.0);
            assert!((top(&p.app) - before).abs() < 0.01, "{entrance:?} jumped on close");
            assert!((opacity(&p.app) - alpha).abs() < 0.001);
            p.app.advance(20.0);
            assert!(opacity(&p.app) < alpha, "{entrance:?} fades back out");
            assert!(top(&p.app) <= before);
        }
    }
}

#[test]
fn exiting_content_rejects_clicks_focus_and_text_input() {
    motion_on();
    let duration = Motion::Dialog.ms();
    {
        let clicks = Rc::new(Cell::new(0));
        let counted = clicks.clone();
        let mut p = page(move |open| {
            view(move |cx| {
                let value = cx.input(String::new());
                let counted = counted.clone();
                column()
                    .child(text(move |cx| Text::data(cx[value].clone())).id(Ids::Value))
                    .child(Dialog::new(open)
                        .id(Ids::Dialog)
                        .title(Text::untranslated("Form"))
                        .content(move |_| TextInput::new(value).id(Ids::Field).into())
                        .footer(move |_| { let counted = counted.clone(); Button::new(Text::untranslated("Custom action")).id(Ids::Custom).on_click(move |_| counted.set(counted.get() + 1)).into() }))
                    
            })
        });
        p.set(true);
        p.app.advance(duration);
        p.app.click(Ids::Custom);
        assert_eq!(clicks.get(), 1);
        p.app.click(Ids::Field);
        p.app.type_text("before");
        assert_eq!(p.app.text(Ids::Value), "before");
        p.set(false);
        p.app.advance(0.0);
        assert!(p.app.exists(Ids::Dialog), "still leaving");
        p.app.click(Ids::Custom);
        assert_eq!(clicks.get(), 1, "a closing footer button ran its callback");
        p.app.click(Ids::Field);
        p.app.type_text("after");
        assert_eq!(p.app.text(Ids::Value), "before", "a closing field took text");
        for shift in [false, true] {
            p.app.press_with(Key::Tab, Modifiers { shift, ..Modifiers::default() });
            assert!(p.app.semantics::<NoMessages>().find(|node| node.states.focused && node.id.is_some_and(|id| id.get::<Ids>() == Some(Ids::Field))).is_none(), "Tab reached the closing field");
        }
    }
}

/// Menus fade out too, and let go at once.
#[test]
fn a_menu_fades_out_and_is_inert_while_it_leaves() {
    motion_on();
    {
        let chosen = Rc::new(Cell::new(0));
        let counted = chosen.clone();
        let mut app = Harness::rx(400.0, 300.0, move |_| DropdownMenu::new().trigger(Button::new(Text::untranslated("Open"))).menu(move |menu| { let counted = counted.clone(); menu.item(Text::untranslated("One"), move |_| counted.set(counted.get() + 1)) }).into());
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
    }
}

/// A message type with no messages, for reading semantics without labels.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum NoMessages {}

impl Message for NoMessages {
    fn english(&self) -> String {
        match *self {}
    }
}

/// Sheets slide in from each edge and back out.
#[test]
fn a_sheet_slides_from_its_edge() {
    use craft_ui::components::Edge;
    motion_on();
    let duration = Motion::Dialog.ms();
    for (edge, resting, outward) in [(Edge::Left, 0.0, -1.0), (Edge::Right, 620.0, 1.0), (Edge::Top, 0.0, -1.0), (Edge::Bottom, 420.0, 1.0)] {
        let mut p = page(move |open| craft_ui::rx::components::Sheet::new(open).edge(edge).id(Ids::Dialog).title(Text::untranslated("Filters")).into());
        let along = |p: &Page| {
            let bounds = p.app.bounds(Ids::Dialog);
            if matches!(edge, Edge::Left | Edge::Right) { bounds.x } else { bounds.y }
        };
        p.set(true);
        p.app.advance(0.0);
        let start = along(&p);
        p.app.advance(duration / 2.0);
        let middle = along(&p);
        p.app.advance(duration);
        let rest = along(&p);
        assert!((start - middle) * outward > 0.0 && (middle - rest) * outward > 0.0, "{edge:?} enters towards the resting edge: {start} {middle} {rest}");
        assert_eq!(rest, resting, "{edge:?} rests against the named edge");
        p.set(false);
        p.app.advance(duration / 2.0);
        assert!((along(&p) - rest) * outward > 0.0, "{edge:?} leaves towards the outside");
        p.app.advance(duration);
        assert!(!p.app.exists(Ids::Dialog));
    }
}

/// A translucent element with children paints as one layer: a fading dialog
/// is one surface, with nothing below showing through between its parts.
#[test]
fn a_fading_dialog_is_one_layer() {
    use craft_ui::render::PaintOp;
    motion_on();
    {
        let mut p = page(|open| dialog(open, DialogEntrance::Fade));
        p.set(true);
        p.app.advance(0.0);
        p.app.advance(60.0);
        let ops = p.app.paint().ops;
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
        assert!(p.app.svg().contains("<g opacity="), "the SVG export draws the group too");
        p.app.advance(Motion::Normal.ms());
        assert!(!p.app.paint().ops.iter().any(|op| matches!(op, PaintOp::PushLayer { .. })), "at rest, opaque: no layer");
    }
}

/// Toasts fade in and out on the motion tokens' durations.
#[test]
fn toasts_fade_in_and_out() {
    use craft_ui::components::Notification;
    use craft_ui::rx::components::{Toasts, toaster};
    motion_on();
    {
        let push = HostCell::new(0u32);
        let host = push.clone();
        let mut app = Harness::rx(600.0, 400.0, move |cx| {
            let list = Toasts::new(cx);
            cx.effect(move |cx| host.get(cx), move |cx, n| if n > 0 { list.push(cx, Notification::info(Text::untranslated("Saved")).autohide(Some(1000.0))); });
            toaster(list)
        });
        push.set(1);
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
    }
}

#[test]
fn reduced_motion_removes_a_toast_that_is_mid_exit() {
    use craft_ui::components::Notification;
    use craft_ui::rx::components::{Toasts, toaster};
    motion_on();
    let mut app = Harness::rx(600.0, 400.0, |cx| {
        let list = Toasts::new(cx);
        let key = cx.input(None);
        column()
            .child(Button::new(Text::untranslated("Show notice")).on_click(move |cx| {
                cx[key] = Some(list.push(cx, Notification::info(Text::untranslated("Saved")).autohide(None)));
            }))
            .child(Button::new(Text::untranslated("Dismiss notice")).on_click(move |cx| {
                if let Some(key) = cx[key] { list.dismiss(cx, key); }
            }))
            .child(toaster(list))
            .into()
    });
    app.click("Show notice").advance(Motion::ToastEnter.ms());
    app.click("Dismiss notice").advance(Motion::ToastExit.ms() / 2.0);
    assert!(app.exists("Saved"), "the exiting notice still paints");
    reduced();
    app.advance(0.0);
    assert!(!app.exists("Saved"), "completing the fade releases the row immediately");
    motion_on();
}

#[test]
fn tooltip_waits_and_clears_its_description_under_reduced_motion() {
    reduced();
    let delay = Motion::TooltipDelay.ms();
    let mut app = Harness::rx(500.0, 400.0, |_| column().p(px(60.0)).items_start()
        .child(Button::new(Text::untranslated("Save")).id(Ids::Custom).tooltip(Text::untranslated("Save changes")))
        .child(column().w(px(80.0)).h(px(32.0)).id(Ids::Beneath))
        .into());
    let has_tooltip = |app: &Harness| app.accessibility().iter().any(|n| n.role == Role::Tooltip);
    app.hover(Ids::Custom).advance(delay - 1.0);
    assert!(!has_tooltip(&app), "the intentional hover delay remains");
    app.advance(1.0);
    assert!(has_tooltip(&app));
    let description = |app: &Harness| app.accessibility().into_iter().find(|n| n.name == "Save").unwrap().description;
    assert_eq!(description(&app), "Save changes");
    app.hover(Ids::Beneath);
    assert!(!has_tooltip(&app));
    assert_eq!(description(&app), "", "leaving clears the tooltip's description");
    motion_on();
}
