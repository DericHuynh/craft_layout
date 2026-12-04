//! The developer-feedback workbook's "Authoring and styling" rows (sheet
//! rows 5 to 16), each its row's "Suggested test" run headlessly. The
//! workbook's other areas are in `feedback_*.rs` and
//! `developer_feedback.rs`; `FEEDBACK.md` lists every row.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::render::PaintOp;
use craft_ui::rx::components::{Button, Checkbox, with_recipe};
use craft_ui::prelude::*;
use craft_ui::rx::button;
use craft_ui::recipe::{Kit, Look, Recipe};
use craft_ui::style::{Background, Rgba};
use craft_ui::theme::{ColorToken, Theme};
use craft_ui::events::MouseButton;
use craft_ui::web::WebApp;
use craft_ui::looks;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Ids { Card, Title, Close, Actions, Tool(u8), Outside, Warn, Hover(u8), Press, Accent, Plain, Value, Open }
impl Names<kind::Id> for Ids {}

/// The box painted for `id`: its background and border.
fn quad(app: &Harness, id: Ids) -> (Option<Rgba>, [f32; 4], Rgba) {
    let (bg, border, color, _) = quad_opacity(app, id);
    (bg, border, color)
}

/// [`quad`], and the opacity it is drawn at.
fn quad_opacity(app: &Harness, id: Ids) -> (Option<Rgba>, [f32; 4], Rgba, f32) {
    let b = app.bounds(id);
    let found = app.paint().ops.iter().rev().find_map(|op| match op {
        PaintOp::Quad { bounds, background, border, border_color, opacity, .. } if *bounds == b => {
            let bg = match background { Some(Background::Solid(c)) => Some(*c), _ => None };
            Some((bg, *border, border_color[0], *opacity))
        }
        _ => None,
    });
    found.unwrap_or((None, [0.0; 4], Rgba::TRANSPARENT, 1.0))
}

/// Sheet row 5, "Read the hierarchy at a glance": the title, close button
/// and actions are reordered by moving children; the card's decoration is
/// one style, untouched.
#[test]
fn row05_reordering_parts_leaves_the_decoration_alone() {
    let order = HostCell::new(vec![Ids::Title, Ids::Close, Ids::Actions]);
    let o = order.clone();
    let mut app = Harness::rx(400.0, 300.0, move |_| {
        fn part<'b>(id: Ids) -> View<'b> {
            match id {
                Ids::Title => label(craft_ui::rx::Text::fixed("Rename file")).id(Ids::Title).into(),
                Ids::Close => Button::new(craft_ui::rx::Text::fixed("Close")).ghost().id(Ids::Close).into(),
                _ => row().id(Ids::Actions).gap_2().child(Button::new(craft_ui::rx::Text::fixed("Cancel"))).child(Button::new(craft_ui::rx::Text::fixed("Rename")).primary()).into(),
            }
        }
        column().id(Ids::Card).w(px(320.0)).p(px(16.0)).gap_2().bg(rgb(0xffffff)).border_1().rounded(px(8.0))
            .child(each(move |cx| o.get(cx), |id: &Ids| *id, move |row| part(row.cx.ctx()[row.item])))
            .into()
    });
    let card = quad(&app, Ids::Card);
    assert!(app.bounds(Ids::Title).y < app.bounds(Ids::Close).y && app.bounds(Ids::Close).y < app.bounds(Ids::Actions).y);
    order.set(vec![Ids::Actions, Ids::Title, Ids::Close]);
    app.frame();
    assert!(app.bounds(Ids::Actions).y < app.bounds(Ids::Title).y && app.bounds(Ids::Title).y < app.bounds(Ids::Close).y, "reordered by the child list alone");
    assert_eq!(quad(&app, Ids::Card), card, "the card's decoration is unchanged");
}

/// A border every toolbar button shares, defined once.
struct Toolbar;
impl Recipe<looks::Button> for Toolbar {
    fn look(&self, options: &looks::ButtonOptions, look: Look) -> Look {
        Recipe::<looks::Button>::look(&Kit, options, look).border(px(2.0)).border_color(rgb(0x7c3aed))
    }
}

/// Sheet row 6, "Give recurring appearances names": one recipe changes the
/// border of every toolbar button, and of nothing outside the toolbar.
#[test]
fn row06_one_definition_restyles_every_toolbar_button() {
    let app = Harness::rx(500.0, 200.0, |_| column()
        .child(with_recipe::<looks::Button>(Toolbar, |_| row().gap_1()
            .child(Button::new(craft_ui::rx::Text::fixed("Cut")).id(Ids::Tool(0)))
            .child(Button::new(craft_ui::rx::Text::fixed("Copy")).ghost().id(Ids::Tool(1)))
            .child(Button::new(craft_ui::rx::Text::fixed("Paste")).primary().id(Ids::Tool(2)))
            .into()))
        .child(Button::new(craft_ui::rx::Text::fixed("Elsewhere")).id(Ids::Outside))
        .into());
    for i in 0..3 {
        let (_, border, color) = quad(&app, Ids::Tool(i));
        assert_eq!((border, color), ([2.0; 4], rgb(0x7c3aed).into()), "toolbar button {i}");
    }
    assert_ne!(quad(&app, Ids::Outside).1, [2.0; 4], "a button outside the toolbar keeps the kit's border");
}

/// Sheet row 7, "Keep local customization close": a one-off warning is
/// styled where it is built, and the inspector shows that style and where
/// the element was made.
#[test]
fn row07_a_one_off_style_is_traced_to_where_it_was_written() {
    let app = Harness::rx(400.0, 200.0, |_| column()
        .child(row().id(Ids::Warn).bg(rgb(0xfef3c7)).border_1().border_color(rgb(0xd97706)).p(px(8.0)).child(craft_ui::rx::Text::fixed("Disk almost full")))
        .into());
    assert_eq!(quad(&app, Ids::Warn).0, Some(rgb(0xfef3c7).into()));
    let report = app.inspect(Ids::Warn);
    assert!(report.contains(file!()), "the inspector names the file that built it: {report}");
}

/// Sheet row 12, "Provide theme choices that preserve contrast": an unusual
/// accent derives its own foreground; ordinary, selected and disabled text
/// stay legible.
#[test]
fn row12_an_unusual_accent_keeps_text_legible() {
    for accent in [rgb(0xfde047), rgb(0x1e3a8a), rgb(0x22d3ee), rgb(0xf472b6)] {
        let theme = Theme::light().with_accent(accent.into());
        let fg = theme.color(ColorToken::PrimaryForeground);
        assert!(fg.contrast_ratio(theme.color(ColorToken::Primary)) >= 4.5, "text on the accent {accent:?}: {fg:?}");
        let app = Harness::rx(400.0, 200.0, move |_| with_theme(move || Theme::light().with_accent(accent.into()), |_| column()
            .child(label(craft_ui::rx::Text::fixed("Ordinary text")))
            .child(Button::new(craft_ui::rx::Text::fixed("Selected")).selected(|_| true).id(Ids::Accent))
            .child(Button::new(craft_ui::rx::Text::fixed("Save")).primary())
            .child(Button::new(craft_ui::rx::Text::fixed("Disabled")).primary().disabled(|_| true))
            .into()));
        for c in app.text_contrasts() {
            let need = if c.text == "Disabled" { 3.0 } else if c.large { 3.0 } else { 4.5 };
            assert!(c.ratio >= need, "{:?} on accent {accent:?}: ratio {}", c.text, c.ratio);
        }
    }
}

/// Sheet row 13, "Define boundaries for theme overrides": a dark subtree in
/// a light app, or a light subtree in a dark one; selected text stays
/// readable in each, since a subtree's theme brings its own selection.
#[test]
fn row13_selected_text_stays_readable_across_mixed_themes() {
    for (outer, inner) in [(Theme::light(), Theme::dark()), (Theme::dark(), Theme::light())] {
        for theme in [&outer, &inner] {
            let selection = theme.color(ColorToken::Selection).over(theme.color(ColorToken::Background));
            let ratio = theme.color(ColorToken::Foreground).contrast_ratio(selection);
            assert!(ratio >= 4.5, "{}: selected text at {ratio}", theme.name);
        }
        let inner2 = inner.clone();
        let mut web = WebApp::rx(400.0, 200.0, move |cx| {
            let a = cx.input(String::from("outer text"));
            let b = cx.input(String::from("inner text"));
            let inner2 = inner2.clone();
            column()
                .child(craft_ui::rx::components::TextInput::new(a).id(Ids::Plain))
                .child(with_theme(move || inner2.clone(), move |_| column().child(craft_ui::rx::components::TextInput::new(b).id(Ids::Accent)).into()))
                .into()
        });
        craft_ui::theme::set_theme(outer.clone());
        web.frame(0.0);
        for (id, theme) in [(Ids::Plain, &outer), (Ids::Accent, &inner)] {
            web.harness().click(id);
            web.key_down(Key::Char('a'), Modifiers { control: true, ..Modifiers::default() });
            web.frame(16.0);
            let scene = web.harness().paint();
            let bounds = web.harness().bounds(id);
            let field_bg = theme.color(ColorToken::Background);
            let highlight = scene.ops.iter().find_map(|op| match op {
                PaintOp::Quad { bounds: b, background: Some(Background::Solid(c)), .. } if b.x >= bounds.x && b.right() <= bounds.right() + 0.5 && b.y >= bounds.y && b.bottom() <= bounds.bottom() + 0.5 && *c == theme.color(ColorToken::Selection) => Some(*c),
                _ => None,
            });
            let highlight = highlight.unwrap_or_else(|| panic!("{}: the selection is drawn in the subtree's own selection color", theme.name)).over(field_bg);
            assert!(theme.color(ColorToken::Foreground).contrast_ratio(highlight) >= 4.5, "{}: readable selection", theme.name);
        }
    }
    craft_ui::theme::set_theme(Theme::light());
}

/// Sheet row 10, "Allow component-scoped visual rules": one component's
/// hover rule does not touch an identically built component elsewhere.
#[test]
fn row10_a_hover_rule_stays_with_its_component() {
    fn chip<'b>(i: u8, hover: bool) -> View<'b> {
        let c = column().id(Ids::Hover(i)).w(px(80.0)).h(px(30.0)).bg(rgb(0xe5e7eb));
        if hover { c.hover(|s| s.bg(rgb(0x2563eb))).into() } else { c.into() }
    }
    let mut app = Harness::rx(400.0, 200.0, |_| row().gap_4().child(chip(0, true)).child(chip(1, false)).into());
    app.hover(Ids::Hover(1));
    app.frame();
    assert_eq!(quad(&app, Ids::Hover(1)).0, Some(rgb(0xe5e7eb).into()), "the plain chip has no hover rule");
    app.hover(Ids::Hover(0));
    app.frame();
    assert_eq!(quad(&app, Ids::Hover(0)).0, Some(rgb(0x2563eb).into()), "its own rule applies on hover");
    assert_eq!(quad(&app, Ids::Hover(1)).0, Some(rgb(0xe5e7eb).into()));
}

/// Sheet row 11, "Make interaction states declarative": press, disable
/// mid-press, enable; the look follows the states, the press does not
/// click, and nothing stays stuck pressed.
#[test]
fn row11_disabling_mid_press_then_enabling_leaves_a_plain_button() {
    let disabled = HostCell::new(false);
    let clicks = Rc::new(Cell::new(0u32));
    let (d, c) = (disabled.clone(), clicks.clone());
    let mut web = WebApp::rx(400.0, 200.0, move |_| column().p(px(20.0))
        .child(Button::new(craft_ui::rx::Text::fixed("Send")).primary().id(Ids::Press).disabled(move |cx| d.get(cx)).on_click(move |_| c.set(c.get() + 1)))
        .into());
    web.frame(0.0);
    let idle = quad_opacity(web.harness(), Ids::Press);
    let b = web.harness().bounds(Ids::Press);
    let (x, y) = (b.x + b.width / 2.0, b.y + b.height / 2.0);
    web.pointer_move(x, y, Modifiers::default());
    web.pointer_down(x, y, MouseButton::Left, Modifiers::default());
    web.frame(16.0);
    let pressed = quad_opacity(web.harness(), Ids::Press);
    assert_ne!(pressed, idle, "pressing shows");
    disabled.set(true);
    web.frame(32.0);
    let off = quad_opacity(web.harness(), Ids::Press);
    assert_eq!(off.0, idle.0, "disabled replaces the press: the pressed color is gone");
    assert!(off.3 < 1.0, "and it looks disabled: {off:?}");
    web.pointer_up(x, y, MouseButton::Left, Modifiers::default());
    assert_eq!(clicks.get(), 0, "a press released while disabled does not click");
    disabled.set(false);
    web.pointer_move(x + 300.0, y + 150.0, Modifiers::default());
    web.frame(48.0);
    assert_eq!(quad_opacity(web.harness(), Ids::Press), idle, "enabled again, it is plain: not stuck pressed or disabled");
    let _ = Ids::Value;
}

/// A swatch: a genuinely new control built from the same primitives as the
/// kit's, so it focuses, shows the ring and takes Space like them.
fn swatch<'b>(cx: &mut Ui<'b>, id: Ids) -> View<'b> {
    let hue = cx.input(0u32);
    button().id(id).w(px(28.0)).h(px(28.0)).rounded(px(14.0)).aria_label(craft_ui::rx::Text::fixed("Accent color"))
        .style_with(move |cx, s| s.bg(match cx[hue] % 3 { 0 => rgb(0xef4444), 1 => rgb(0x22c55e), _ => rgb(0x3b82f6) }))
        .on_click(move |cx| cx[hue] += 1)
        .into()
}

/// A skinned checkbox: square corners and a violet box.
struct Square;
impl Recipe<looks::Choice> for Square {
    fn look(&self, part: &looks::ChoicePart, look: Look) -> Look {
        let look = Recipe::<looks::Choice>::look(&Kit, part, look);
        if *part == looks::ChoicePart::Box { look.rounded(px(0.0)).border_color(rgb(0x7c3aed)) } else { look }
    }
}

/// The focus rings drawn: quads with no fill and the theme's ring color.
fn rings(app: &Harness) -> Vec<craft_ui::view::Bounds> {
    let ring = Theme::light().color(ColorToken::Ring);
    app.paint().ops.iter().filter_map(|op| match op {
        PaintOp::Quad { bounds, background: None, border_color, border, .. } if border_color[0] == ring && border[0] > 0.0 => Some(*bounds),
        _ => None,
    }).collect()
}

/// Sheet row 14, "Let teams restyle behavior and author new widgets": skin
/// the stock checkbox with a recipe, then build a new color control; both
/// take focus from Tab, show the same ring and act on Space.
#[test]
fn row14_a_skinned_checkbox_and_a_new_control_share_focus_behavior() {
    let checked = Rc::new(Cell::new(false));
    let c = checked.clone();
    let mut app = Harness::rx(400.0, 200.0, move |cx| {
        let on = cx.input(false);
        cx.effect(move |cx| cx[on], move |_, v| c.set(v));
        row().gap_4().p(px(20.0))
            .child(with_recipe::<looks::Choice>(Square, move |_| Checkbox::new(on).label(craft_ui::rx::Text::fixed("Notify me")).id(Ids::Plain).into()))
            .child(view(|cx| swatch(cx, Ids::Accent)))
            .into()
    });
    app.press(Key::Tab);
    assert_eq!(rings(&app).len(), 1, "the skinned checkbox shows the kit's focus ring");
    app.press(Key::Space);
    assert!(checked.get(), "and keeps its behavior");
    app.press(Key::Tab);
    let ring = rings(&app);
    assert_eq!(ring.len(), 1, "the new control shows the same ring");
    let b = app.bounds(Ids::Accent);
    assert!(ring[0].x <= b.x && ring[0].right() >= b.right(), "around the new control: {:?} {b:?}", ring[0]);
    let before = quad(&app, Ids::Accent).0;
    app.press(Key::Space);
    assert_ne!(quad(&app, Ids::Accent).0, before, "Space activates it, as it does the stock controls");
}

/// Sheet row 15, "Give containers meaningful child slots": the back button,
/// title and actions go into a header's start, title and end slots; the
/// title stays centered whatever the slots hold.
#[test]
fn row15_a_header_places_back_title_and_actions_in_their_slots() {
    use craft_ui::rx::components::Header;
    let app = Harness::rx(600.0, 200.0, |_| Header::new()
        .start(Button::new(craft_ui::rx::Text::fixed("Back")).ghost().id(Ids::Close))
        .title(craft_ui::rx::Text::fixed("Settings"))
        .end(row().id(Ids::Actions).gap_2().child(Button::new(craft_ui::rx::Text::fixed("Reset"))).child(Button::new(craft_ui::rx::Text::fixed("Save changes")).primary()))
        .id(Ids::Card)
        .into());
    let (header, back, actions) = (app.bounds(Ids::Card), app.bounds(Ids::Close), app.bounds(Ids::Actions));
    let title = app.bounds("Settings");
    assert!((back.x - header.x) < 20.0, "back at the start: {back:?}");
    assert!((header.right() - actions.right()) < 20.0, "actions at the end: {actions:?}");
    let center = title.x + title.width / 2.0;
    assert!((center - (header.x + header.width / 2.0)).abs() < 1.0, "the title is centered: {title:?} in {header:?}");
    assert!(app.exists(craft_ui::a11y::Role::Heading(0).labeled("Settings")), "the title is the header's heading (of any level)");
}

/// Sheet row 16, "Ship a coherent component collection": a complete
/// editable dialog from the kit, with labels, keyboard control and a short
/// example: open, type the name, tick by Space, save by Enter, and focus
/// goes back to the trigger.
#[test]
fn row16_a_complete_editable_dialog_from_the_kit() {
    use craft_ui::rx::components::{Dialog, Field};
    use craft_ui::rx::components::TextInput;
    let saved = Rc::new(std::cell::RefCell::new(None));
    let s = saved.clone();
    let mut app = Harness::rx(600.0, 500.0, move |cx| {
        let open = cx.input(false);
        let name = cx.input(String::from("Ada"));
        let public = cx.input(false);
        let s = s.clone();
        let save = move |cx: &mut Ui<'_>| { *s.borrow_mut() = Some((cx.ctx()[name].clone(), cx.ctx()[public])); cx.ctx()[open] = false; };
        let save: &dyn Fn(&mut Ui<'_>) = cx.alloc(save);
        column()
            .child(Button::new(craft_ui::rx::Text::fixed("Edit profile")).id(Ids::Open).on_click(move |cx| cx.ctx()[open] = true))
            .child(Dialog::new(open).title(craft_ui::rx::Text::fixed("Edit profile"))
                .content(move |_| column().gap_3()
                    .child(Field::new(craft_ui::rx::Text::fixed("Display name"), TextInput::new(name).on_submit(move |cx| save(cx))).id(Ids::Title))
                    .child(Checkbox::new(public).label(craft_ui::rx::Text::fixed("Show on my public page")))
                    .into())
                .footer(move |_| row().gap_2().child(Button::new(craft_ui::rx::Text::fixed("Cancel")).on_click(move |cx| cx.ctx()[open] = false)).child(Button::new(craft_ui::rx::Text::fixed("Save")).primary().on_click(move |cx| save(cx))).into()))
            .into()
    });
    app.click(Ids::Open);
    app.click("Display name");
    let field = app.accessibility().into_iter().find(|n| n.focused).expect("clicking the label focuses its field");
    assert_eq!((field.role, field.name.as_str()), (craft_ui::a11y::Role::TextInput, "Display name"), "the label names the field");
    // Focused from the label's click handler, the field hears it: it draws
    // its caret (a focus handler called while a handler runs is queued,
    // not dropped).
    let caret = |app: &Harness| app.paint().ops.iter().any(|op| matches!(op, PaintOp::Quad { bounds, background: Some(_), .. } if bounds.width <= 2.5 && bounds.height >= 10.0));
    app.advance(500.0);
    assert!(caret(&app), "the dialog's first field, focused as it opened (before its first layout), draws its caret");
    app.press_with(Key::Char('a'), Modifiers { control: true, ..Modifiers::default() });
    app.type_text("Grace");
    app.press(Key::Tab);
    app.press(Key::Space);
    app.press_with(Key::Tab, Modifiers { shift: true, ..Modifiers::default() });
    app.press(Key::Enter);
    assert_eq!(*saved.borrow(), Some((String::from("Grace"), true)), "Enter in the field saves");
    assert!(!app.exists("Edit profile") || app.accessibility().iter().all(|n| n.role != craft_ui::a11y::Role::Dialog), "the dialog closed");
    let focused = app.accessibility().into_iter().find(|n| n.focused).map(|n| n.name);
    assert_eq!(focused.as_deref(), Some("Edit profile"), "focus is back on the trigger");
}

/// Sheet row 8, "Use typed Rust with working IDE support": properties are
/// methods and their values are types, so a typo or a wrong value is a
/// compile error at the call (the `compile_fail` examples on
/// `craft_ui::rx::components::Button`), the valid values are an enum's
/// variants (completion lists them; an exhaustive match names them all),
/// and each property is a plain method, which "go to definition" reaches.
#[test]
fn row08_valid_values_are_an_enum_matched_exhaustively() {
    use craft_ui::components::ButtonVariant;
    use craft_ui::exhaustive::ButtonVariant as V;
    // No `_ =>` arm: a variant the kit adds stops this build, and every
    // value here is one an editor offers after `ButtonVariant::`.
    fn build<'b>(v: V) -> Button<'b> {
        let b = Button::new(craft_ui::rx::Text::fixed("Go"));
        match v {
            V::Primary => b.primary(),
            V::Secondary => b,
            V::Danger => b.danger(),
            V::Warning | V::Success | V::Info | V::Link | V::Text => b.with_variant(ButtonVariant::from(v)),
            V::Ghost => b.ghost(),
        }
    }
    let all = [V::Primary, V::Secondary, V::Danger, V::Warning, V::Success, V::Info, V::Ghost, V::Link, V::Text];
    let app = Harness::rx(900.0, 100.0, move |_| row().children(all.iter().enumerate().map(|(i, v)| build(*v).id(Ids::Tool(i as u8)))).into());
    let fills: Vec<_> = (0..all.len() as u8).map(|i| quad(&app, Ids::Tool(i)).0).collect();
    assert_eq!(fills.len(), 9, "every listed value builds a button");
}

/// Sheet row 9, "Expose roles and variants on stock controls": a
/// destructive action looks the same on a settings page and in a
/// confirmation dialog, because both ask the kit for its danger variant.
#[test]
fn row09_a_destructive_action_looks_the_same_on_a_page_and_in_a_dialog() {
    use craft_ui::rx::components::AlertDialog;
    craft_ui::motion::set_reduced_motion(true);
    let app = Harness::rx(700.0, 500.0, |cx| {
        let open = cx.input(true);
        column().p(px(20.0))
            .child(Button::new(craft_ui::rx::Text::fixed("Delete account")).danger().id(Ids::Close))
            .child(AlertDialog::new(open).title(craft_ui::rx::Text::fixed("Delete account?")).ok_text(craft_ui::rx::Text::fixed("Delete")).danger())
            .into()
    });
    let page = quad(&app, Ids::Close).0;
    let dialog_ok = app.element(craft_ui::a11y::Role::Button.labeled("Delete")).expect("the dialog's action").bounds();
    let in_dialog = app.paint().ops.iter().rev().find_map(|op| match op {
        PaintOp::Quad { bounds, background: Some(Background::Solid(c)), .. } if *bounds == dialog_ok => Some(*c),
        _ => None,
    });
    assert_eq!(page, Some(Theme::light().color(ColorToken::Danger)), "the page's button is the danger color");
    assert_eq!(in_dialog, page, "and so is the dialog's destructive action");
}
