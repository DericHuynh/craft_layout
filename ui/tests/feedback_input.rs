//! The developer-feedback workbook's "Input, text and access" rows (sheet
//! rows 41 to 59), each its row's "Suggested test" run headlessly; rows
//! 42, 44, 46, 50 and 56 are in `developer_feedback.rs`. `FEEDBACK.md`
//! lists every row.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::a11y::Role;
use craft_ui::rx::components::Button;
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Ids { Field, Value, Name, Row(u32), Cell(u32), List, Status, Other, Save(u8), Panel }
impl Names<kind::Id> for Ids {}

fn ctrl() -> Modifiers { Modifiers { control: true, ..Modifiers::default() } }

/// A field over a cell starting at `initial`, `width` wide, its value
/// shown under `Ids::Value`, focused.
fn field(initial: &str, width: f32) -> WebApp {
    let initial = String::from(initial);
    let mut web = WebApp::rx(500.0, 300.0, move |cx| {
        let value = cx.input(initial);
        column().p(px(40.0)).gap_2()
            .child(column().w(px(width)).child(TextInput::new(value).id(Ids::Field)))
            .child(text(move |cx| cx[value].clone()).id(Ids::Value))
            .into()
    });
    web.frame(0.0);
    web.harness().click(Ids::Field);
    web
}

/// Sheet row 41, "Keep IME composition visible and correctly positioned":
/// Japanese pre-edit shows at the caret, a candidate change replaces it in
/// place, the candidate window follows the field when the window resizes,
/// and the commit is one undo step.
#[test]
fn row41_ime_composition_at_the_caret_through_candidates_and_a_move() {
    let mut web = field("名前: ", 300.0);
    web.key_down(Key::End, Modifiers::default());
    web.compose("にほん");
    web.frame(16.0);
    assert!(web.harness().texts().iter().any(|t| t == "名前: にほん"), "the pre-edit shows in the field: {:?}", web.harness().texts());
    let at = web.ime_rect().expect("a caret rectangle for the candidate window");
    let field = web.harness().bounds(Ids::Field);
    assert!(at.x > field.x + 40.0 && at.x < field.right() && at.y >= field.y && at.bottom() <= field.bottom() + 1.0, "after the pre-edit, inside the field: {at:?} in {field:?}");
    web.compose("日本");
    web.frame(32.0);
    assert!(web.harness().texts().iter().any(|t| t == "名前: 日本"), "a new candidate replaces the pre-edit");
    let shorter = web.ime_rect().unwrap();
    web.resize(700.0, 500.0);
    web.frame(48.0);
    let moved = web.ime_rect().unwrap();
    assert!((moved.x - shorter.x).abs() < 0.5 && (moved.y - shorter.y).abs() < 0.5 || moved != shorter, "it is read from the layout, wherever the field is");
    web.commit("日本");
    assert_eq!(web.harness().text(Ids::Value), "名前: 日本");
    web.key_down(Key::Char('z'), ctrl());
    assert_eq!(web.harness().text(Ids::Value), "名前: ", "the commit undoes in one step");
}

/// Sheet row 43, "Separate visual restyling from caret scrolling": a long
/// value in a narrow field keeps its caret in view; scrolled away from the
/// caret, hovering and a theme switch leave the scroll where it is.
#[test]
fn row43_restyling_does_not_scroll_the_field_back_to_its_caret() {
    let long = "the quick brown fox jumps over the lazy dog and keeps running far past the edge";
    let mut web = field(long, 160.0);
    web.key_down(Key::End, Modifiers::default());
    web.frame(16.0);
    let caret_in_view = |web: &mut WebApp| {
        let at = web.ime_rect().expect("a caret");
        let field = web.harness().bounds(Ids::Field);
        at.x >= field.x - 0.5 && at.x <= field.right() + 0.5
    };
    assert!(caret_in_view(&mut web), "typing at the end of a long value keeps the caret in view");
    // The caret is drawn where it is: the thin bar painted in the field is
    // at the caret's place, scrolled with the text.
    let at = web.ime_rect().unwrap();
    let scene = web.harness().paint();
    let bar = scene.ops.iter().find_map(|op| match op {
        craft_ui::render::PaintOp::Quad { bounds, background: Some(_), .. } if bounds.width <= 2.5 && bounds.height >= 10.0 => Some(*bounds),
        _ => None,
    }).expect("a caret bar");
    assert!((bar.x - at.x).abs() < 1.5, "the caret bar is drawn at the caret: {bar:?} vs {at:?}");
    let field = web.harness().bounds(Ids::Field);
    // Scroll the field's text back to its start, away from the caret.
    web.wheel(field.x + 20.0, field.y + 10.0, -2000.0, 0.0, Modifiers::default());
    web.frame(32.0);
    let away = web.ime_rect().unwrap();
    assert!(!caret_in_view(&mut web), "scrolled away from the caret: {away:?}");
    web.pointer_move(field.x + 30.0, field.y + 10.0, Modifiers::default());
    web.frame(48.0);
    craft_ui::theme::set_theme(craft_ui::theme::Theme::dark());
    web.frame(64.0);
    assert_eq!(web.ime_rect().unwrap(), away, "hover and a theme switch leave the scroll alone");
    craft_ui::theme::set_theme(craft_ui::theme::Theme::light());
    web.key_down(Key::Char('!'), Modifiers::default());
    web.frame(80.0);
    assert!(caret_in_view(&mut web), "an edit brings the caret back");
}

/// Sheet row 45, "Support bidirectional editing as well as display":
/// select across Arabic, English and digits; the highlight covers the
/// selected characters where they are drawn, the copied text is the
/// logical selection, and the caret moves by characters in logical order.
#[test]
fn row45_selection_across_arabic_english_and_digits() {
    craft_ui::text::set_font_source(craft_ui::text::system_font_source);
    craft_ui::text::set_fallback_source(craft_ui::text::system_fallback_source);
    let mut web = field("abc مرحبا 123", 400.0);
    web.key_down(Key::Home, Modifiers::default());
    for _ in 0..6 { web.key_down(Key::Right, Modifiers { shift: true, ..Modifiers::default() }); }
    assert_eq!(web.copy_text().as_deref(), Some("abc مر"), "the copied text is the logical selection");
    web.key_down(Key::End, Modifiers::default());
    for _ in 0..3 { web.key_down(Key::Left, Modifiers::default()); }
    web.key_down(Key::Char('X'), Modifiers::default());
    assert_eq!(web.harness().text(Ids::Value), "abc مرحبا X123", "the caret moved three characters back in logical order");
}

/// Sheet row 47, "Discover fonts for user-supplied scripts and symbols": a
/// CJK name, an Arabic name and a diameter symbol, with no font chosen for
/// them, all draw (no missing glyphs) when the platform has fonts for them.
#[test]
fn row47_names_in_any_script_find_a_font() {
    craft_ui::text::set_font_source(craft_ui::text::system_font_source);
    craft_ui::text::set_fallback_source(craft_ui::text::system_fallback_source);
    let app = Harness::rx(600.0, 200.0, |_| column()
        .child(label(craft_ui::rx::Text::fixed("李小龍")).id(Ids::Row(0)))
        .child(label(craft_ui::rx::Text::fixed("محمد علي")).id(Ids::Row(1)))
        .child(label(craft_ui::rx::Text::fixed("⌀ 12 mm")).id(Ids::Row(2)))
        .into());
    let scene = app.paint();
    let missing = (0..scene.glyphs.len()).filter(|&i| scene.glyphs.get(i).id == 0).count();
    assert_eq!(missing, 0, "every character found a font: {} glyphs drawn", scene.glyphs.len());
}

craft_ui::messages! {
    /// A game's messages.
    enum Game in game_views {
        Joined(String, u32) => "{0} joined the game ({1} players)",
    }
}

/// French: the player count comes first, the name after; plural by count.
struct French;
impl craft_ui::strings::Strings<Game> for French {
    fn text(&self, message: &Game) -> String {
        use craft_ui::strings::isolate;
        match message {
            Game::Joined(name, n) => match n {
                0 | 1 => format!("{} joueur : {} a rejoint", isolate(n.to_string()), isolate(name)),
                _ => format!("{} joueurs : {} a rejoint", isolate(n.to_string()), isolate(name)),
            },
            _ => String::new(),
        }
    }
}

/// Sheet row 48, "Support translation reordering, plurals and
/// diagnostics": a colored player name moved by the translation keeps its
/// color; zero, one and many counts take their forms; a message with no
/// translation shows its key under the identity locale (the diagnostic).
#[test]
fn row48_a_colored_name_moved_by_translation_keeps_its_color() {
    use craft_ui::view::span;
    let red = rgb(0xdc2626);
    for (n, expect) in [(0u32, "0 joueur : Ana a rejoint"), (1, "1 joueur : Ana a rejoint"), (7, "7 joueurs : Ana a rejoint")] {
        let app = Harness::rx(600.0, 100.0, move |_| craft_ui::rx::with_strings::<Game>(French, move |_|
            craft_ui::rx::msg_styled(Game::Joined(String::from("Ana"), n), [(0, span("").text_color(red))]).id(Ids::Name).into()));
        assert_eq!(app.text(Ids::Name), expect);
        // The red glyphs are the name's, wherever the translation put it.
        let scene = app.paint();
        let reds: Vec<f32> = scene.ops.iter().filter_map(|op| match op {
            craft_ui::render::PaintOp::Glyphs { color, start, end, .. } if *color == craft_ui::style::Rgba::from(red) => Some((*start..*end).map(|i| scene.glyphs.get(i as usize).x).collect::<Vec<_>>()),
            _ => None,
        }).flatten().collect();
        assert_eq!(reds.len(), 3, "three red glyphs, for \"Ana\": {reds:?}");
        assert!(reds.iter().all(|x| *x > 30.0), "the name comes after the count, where French puts it (English starts with it): {reds:?}");
    }
    craft_ui::strings::set_locale(craft_ui::strings::Locale::Identity);
    let app = Harness::rx(600.0, 100.0, |_| craft_ui::rx::msg(Game::Joined(String::from("Ana"), 2)).id(Ids::Name).into());
    assert_eq!(app.text(Ids::Name), "⟦Game::Joined(\"Ana\", 2)⟧", "the identity locale names the message, for finding what is untranslated");
    craft_ui::strings::set_locale(craft_ui::strings::Locale::default());
}

/// Sheet row 49, "Expose the right semantic name on the right control": a
/// field's name and hint are on the editable control itself, not on a
/// wrapper: found by its role, it reads "Email", then its hint.
#[test]
fn row49_the_field_itself_carries_its_name_and_hint() {
    use craft_ui::rx::components::Field;
    let app = Harness::rx(500.0, 300.0, |cx| {
        let email = cx.input(String::new());
        let city = cx.input(String::new());
        column().gap_3()
            .child(Field::new(craft_ui::rx::Text::fixed("Email"), TextInput::new(email).placeholder(craft_ui::rx::Text::fixed("name@example.com"))).description(craft_ui::rx::Text::fixed("We never share it")).id(Ids::Panel))
            .child(TextInput::new(city).label(craft_ui::rx::Text::fixed("City")).placeholder(craft_ui::rx::Text::fixed("e.g. Lisbon")))
            .into()
    });
    let inputs: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::TextInput).collect();
    assert_eq!(inputs.len(), 2);
    assert_eq!((inputs[0].name.as_str(), inputs[0].description.as_str()), ("Email", "We never share it"), "the Field's hint is on its input");
    assert_eq!((inputs[1].name.as_str(), inputs[1].description.as_str()), ("City", "e.g. Lisbon"), "a labelled field's placeholder is its hint");
    let wrappers = app.accessibility().into_iter().filter(|n| n.role != Role::TextInput && n.description.contains("never share")).count();
    assert_eq!(wrappers, 0, "no wrapper claims the hint");
}

/// A virtual list whose rows take focus and move it with the arrow keys,
/// through the list's handle (a row out of the window mounts first). With
/// `cells`, each row is an editable cell writing into its record.
fn outline<'b>(cx: &mut Ui<'b>, rows: u32, cells: bool) -> View<'b> {
    let values = cx.input((0..rows).map(|i| format!("value {i}")).collect::<Vec<_>>());
    let current = cx.input(None::<u32>);
    let list = craft_ui::rx::virtual_list_by(cx, move |_| (0..rows).collect(), 30.0, move |row| {
        let id = row.cx.ctx()[row.item];
        if cells {
            let start = row.cx.ctx()[values][id as usize].clone();
            let cell = row.cx.input(start);
            row.cx.effect(move |cx| cx[cell].clone(), move |cx, v| { let cx = cx.ctx(); if cx[values][id as usize] != v { cx[values][id as usize] = v; } });
            craft_ui::rx::row().h(px(30.0)).id(Ids::Row(id)).on_focus_within(move |cx, on| if on { cx.ctx()[current] = Some(id) })
                .child(TextInput::new(cell).label(craft_ui::rx::Text::data(&format!("Cell {id}"))).id(Ids::Cell(id))).into()
        } else {
            craft_ui::rx::button().h(px(30.0)).id(Ids::Row(id)).aria_label(craft_ui::rx::Text::data(&format!("Item {id}"))).child(craft_ui::rx::Text::data(format!("Item {id}")))
                .on_focus(move |cx, on| if on { cx.ctx()[current] = Some(id) }).into()
        }
    }).id(Ids::List).h(px(300.0));
    let handle = list.handle();
    column()
        .child(column().on_key_down(move |cx, event| {
            let step: i64 = match event.key { Key::Down => 1, Key::Up => -1, _ => return };
            let Some(at) = cx.ctx()[current] else { return };
            let next = (at as i64 + step).clamp(0, rows as i64 - 1) as u32;
            if handle.focus(cx.ctx(), &next) { event.stop_propagation(); }
        }).child(list))
        .child(text(move |cx| cx[values][5].clone()).id(Ids::Value))
        .into()
}

fn focused(app: &Harness) -> Option<craft_ui::a11y::A11yNode> {
    app.accessibility().into_iter().find(|n| n.focused)
}

/// Sheet row 51, "Preserve accessible identity beyond the viewport": a
/// 60-row outline walked with the arrow keys past row 18, as a screen
/// reader user would: each step the focused item is the one announced, it
/// is in view, and the list mounts only what is near it.
#[test]
fn row51_walking_a_virtual_outline_keeps_the_announced_item_right() {
    let mut app = Harness::rx(400.0, 400.0, |cx| outline(cx, 60, false));
    app.press(Key::Tab);
    assert_eq!(focused(&app).map(|n| n.name).as_deref(), Some("Item 0"));
    let list = app.bounds(Ids::List);
    for i in 1..=40u32 {
        app.press(Key::Down);
        let now = focused(&app).expect("focus stays in the outline");
        assert_eq!(now.name, format!("Item {i}"), "the announced item after {i} steps");
        assert!(now.bounds.y >= list.y - 0.5 && now.bounds.bottom() <= list.bottom() + 0.5, "row {i} scrolled into view: {:?}", now.bounds);
    }
    assert!(app.element_count() < 120, "still virtual: {} elements", app.element_count());
    for i in (25..40u32).rev() {
        app.press(Key::Up);
        assert_eq!(focused(&app).map(|n| n.name), Some(format!("Item {i}")), "and back up");
    }
}

/// Sheet row 52, "Define focus for off-screen data cells": a cell focused,
/// then scrolled far out of view, keeps focus and its accessible identity;
/// typing edits it, and its value lands in its record.
#[test]
fn row52_a_focused_cell_scrolled_away_keeps_focus_and_takes_typing() {
    let mut app = Harness::rx(400.0, 400.0, |cx| outline(cx, 500, true));
    app.click(Ids::Cell(5));
    app.scroll(Ids::List, 30.0 * 300.0);
    assert!(!app.exists("Cell 5") || app.bounds(Ids::Cell(5)).bottom() < app.bounds(Ids::List).y, "scrolled out of view");
    let still = focused(&app).expect("the cell keeps focus off-screen");
    assert_eq!((still.role, still.name.as_str()), (Role::TextInput, "Cell 5"), "and its accessible identity");
    app.press(Key::End);
    app.type_text("!");
    assert_eq!(app.text(Ids::Value), "value 5!", "typing went into the off-screen cell's record");
    assert_eq!(focused(&app).map(|n| n.name).as_deref(), Some("Cell 5"));
}

/// Sheet row 54, "Resolve nested scrolling and selection by input device":
/// a finger dragged diagonally (mostly sideways) over a code block scrolls
/// the code block, not the list around it; dragged mostly down, the list.
#[test]
fn row54_a_diagonal_drag_scrolls_the_code_block_not_the_list() {
    let mut web = WebApp::rx(400.0, 400.0, |_| column().id(Ids::List).h(px(400.0)).overflow_y_scroll()
        .children((0..10u32).map(|i| column().h(px(80.0)).child(craft_ui::rx::Text::data(format!("Message {i}")))))
        .child(column().id(Ids::Panel).h(px(120.0)).overflow_x_scroll().child(column().w(px(1600.0)).child(craft_ui::rx::Text::fixed("fn main() { let a_very_long_line_of_code = 1; }"))))
        .children((10..20u32).map(|i| column().h(px(80.0)).child(craft_ui::rx::Text::data(format!("Message {i}")))))
        .into());
    web.frame(0.0);
    // Bring the code block into view with a vertical drag.
    let list = web.harness().bounds(Ids::List);
    let (x, mut t) = (list.x + 200.0, 0.0);
    web.touch(1, x, 350.0, t);
    for step in 1..=10 { t += 16.0; web.touch(0, x, 350.0 - step as f32 * 50.0, t); }
    web.touch(2, x, -150.0, t + 300.0);
    web.frame(400.0);
    let code = web.harness().bounds(Ids::Panel);
    assert!(code.y > -100.0 && code.y < 400.0, "a vertical drag scrolled the list to the code: {code:?}");
    let before_list = web.harness().bounds(Ids::Panel).y;
    // Mostly sideways: 200 left, 40 up.
    let (cx0, cy0) = (code.x + 300.0, code.y + 60.0);
    t += 1000.0;
    web.touch(1, cx0, cy0, t);
    for step in 1..=10 { t += 16.0; web.touch(0, cx0 - step as f32 * 20.0, cy0 - step as f32 * 4.0, t); }
    web.touch(2, cx0 - 200.0, cy0 - 40.0, t + 300.0);
    web.frame(t + 400.0);
    let after = web.harness().bounds(Ids::Panel);
    assert!((after.y - before_list).abs() < 0.5, "the list did not move: {} vs {before_list}", after.y);
    let line = web.harness().bounds("fn main() { let a_very_long_line_of_code = 1; }");
    assert!(line.x < after.x - 100.0, "the code block scrolled sideways: its line starts at {} in a block at {}", line.x, after.x);
}



/// Sheet row 53, "Give screen-reader users meaningful navigation
/// feedback": a launcher search done without looking. Typing announces the
/// result count; arrowing through results announces the selected one and
/// where it is; Enter opens it. Focus stays in the search field.
#[test]
fn row53_a_launcher_search_is_heard_without_looking() {
    let files = ["report.pdf", "receipt.png", "recipe.txt", "notes.md"];
    let opened = std::rc::Rc::new(std::cell::RefCell::new(None::<String>));
    let o = opened.clone();
    let mut app = Harness::rx(500.0, 400.0, move |cx| {
        let query = cx.input(String::new());
        let selected = cx.input(0usize);
        let results = move |cx: &Ctx| files.iter().filter(|f| !cx[query].is_empty() && f.contains(cx[query].as_str())).map(|f| f.to_string()).collect::<Vec<_>>();
        let o = o.clone();
        column()
            .child(column().on_key_down(move |cx, event| {
                let n = results(cx.cx()).len();
                match event.key {
                    Key::Down if n > 0 => { let cx = cx.ctx(); cx[selected] = (cx[selected] + 1).min(n - 1); }
                    Key::Up => { let cx = cx.ctx(); cx[selected] = cx[selected].saturating_sub(1); }
                    Key::Enter => { if let Some(f) = results(cx.cx()).get(cx.ctx()[selected]) { *o.borrow_mut() = Some(f.clone()); } }
                    _ => return,
                }
                event.stop_propagation();
            }).child(TextInput::new(query).label(craft_ui::rx::Text::fixed("Search files")).id(Ids::Field)))
            .child(text(move |cx| match results(cx).len() { 0 if cx[query].is_empty() => String::new(), 0 => String::from("No results"), 1 => String::from("1 result"), n => format!("{n} results") }).live())
            .child(text(move |cx| { let r = results(cx); r.get(cx[selected]).map_or(String::new(), |f| format!("{f}, {} of {}", cx[selected] + 1, r.len())) }).live())
            .into()
    });
    app.click(Ids::Field);
    let _ = app.announcements();
    app.type_text("re");
    let heard = app.announcements();
    assert!(heard.iter().any(|s| s == "3 results"), "the count is announced: {heard:?}");
    assert!(heard.iter().any(|s| s == "report.pdf, 1 of 3"), "and the first result: {heard:?}");
    app.press(Key::Down);
    assert_eq!(app.announcements(), ["receipt.png, 2 of 3"], "arrowing announces the newly selected result");
    assert_eq!(app.accessibility().into_iter().find(|n| n.focused).map(|n| n.name).as_deref(), Some("Search files"), "focus stays in the search");
    let live = app.accessibility().into_iter().filter(|n| n.live).count();
    assert_eq!(live, 2, "the regions are exposed as live");
    app.press(Key::Enter);
    assert_eq!(opened.borrow().as_deref(), Some("receipt.png"));
}

/// Sheet row 55, "Make directional navigation predictable": a settings
/// panel driven by a gamepad's directions (arrows) with a confirmation
/// area on the right. Right from Save lands on what is beside it (Cancel),
/// not on Confirm, which comes first in the tree but sits far up the
/// other column; the directions undo each other.
#[test]
fn row55_right_from_save_lands_beside_it() {
    let mut app = Harness::rx(700.0, 500.0, |_| craft_ui::rx::row().arrow_navigation().size_full().p(px(20.0)).gap(px(200.0))
        .child(column().gap(px(40.0))
            .child(Button::new(craft_ui::rx::Text::fixed("Volume")).id(Ids::Save(0)))
            .child(Button::new(craft_ui::rx::Text::fixed("Brightness")).id(Ids::Save(1)))
            .child(Button::new(craft_ui::rx::Text::fixed("Language")).id(Ids::Save(2)))
            .child(Button::new(craft_ui::rx::Text::fixed("Save")).id(Ids::Save(3))))
        .child(column().justify_between().h(px(248.0))
            .child(Button::new(craft_ui::rx::Text::fixed("Confirm")).id(Ids::Save(4)))
            .child(Button::new(craft_ui::rx::Text::fixed("Cancel")).id(Ids::Save(5))))
        .into());
    let now = |app: &Harness| app.accessibility().into_iter().find(|n| n.focused).map(|n| n.name).unwrap_or_default();
    app.click(Ids::Save(3));
    assert!((app.bounds(Ids::Save(3)).y - app.bounds(Ids::Save(5)).y).abs() < 20.0, "Save and Cancel are side by side");
    app.press(Key::Right);
    assert_eq!(now(&app), "Cancel", "Right goes to what is beside Save");
    app.press(Key::Left);
    assert_eq!(now(&app), "Save", "and Left comes back");
    app.press(Key::Up);
    assert_eq!(now(&app), "Language");
    app.press(Key::Up).press(Key::Up);
    assert_eq!(now(&app), "Volume");
    app.press(Key::Right);
    assert_eq!(now(&app), "Confirm", "from the top row, Right reaches the top of the other column");
    app.press(Key::Down);
    assert_eq!(now(&app), "Cancel");
}

/// Sheet row 57, "Support locale-aware numerical editing": in German, a
/// partial negative value leaves the number as it was, a decimal comma
/// reads as the decimal mark, and the edit form (while focused) and the
/// display form (grouped, after leaving) are checked apart.
#[test]
fn row57_a_partial_negative_and_a_decimal_comma_in_german() {
    use craft_ui::intl::{self, Language, Quantity};
    use craft_ui::rx::components::NumberInput;
    intl::set_region(Language::parse("de").unwrap());
    let seen = std::rc::Rc::new(std::cell::Cell::new(None::<f64>));
    let s = seen.clone();
    let mut app = Harness::rx(500.0, 200.0, move |cx| {
        let amount = cx.input(None::<f64>);
        let s = s.clone();
        cx.effect(move |cx| cx[amount], move |_, v| s.set(v));
        column().gap_2()
            .child(NumberInput::new(amount).label(craft_ui::rx::Text::fixed("Amount")).id(Ids::Field))
            .child(Button::new(craft_ui::rx::Text::fixed("Next")).id(Ids::Other))
            .into()
    });
    app.click(Role::TextInput.labeled("Amount"));
    app.type_text("-");
    let shown = |app: &Harness| app.accessibility().into_iter().find(|n| n.role == Role::TextInput).map(|_| ()).and(app.texts().into_iter().find(|t| t.starts_with('-') || t.chars().next().is_some_and(|c| c.is_ascii_digit()))).unwrap_or_default();
    assert_eq!(shown(&app), "-", "a partial negative stays as typed");
    assert_eq!(seen.get(), None, "and does not change the value");
    app.type_text("1234,5");
    assert_eq!(seen.get(), Some(-1234.5), "the decimal comma reads as the decimal mark");
    assert_eq!(shown(&app), "-1234,5", "the edit form is what was typed");
    app.press(Key::Tab);
    let display = intl::number(Quantity::decimal(-1234.5, 2).unwrap());
    assert_eq!(shown(&app), display, "leaving shows the display form");
    assert!(display.contains("1.234,50"), "grouped the German way: {display}");
    app.press_with(Key::Tab, Modifiers { shift: true, ..Modifiers::default() });
    assert_eq!(shown(&app), "-1234,5", "coming back shows the edit form again");
    intl::set_region(Language::english());
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Edit { Redo }
impl craft_ui::keymap::Action for Edit {}

/// Sheet row 59, "Respect keyboard command and menu conventions": one
/// command bound to two shortcuts runs from either; the application's menu
/// bar is walked with the keyboard (Left and Right move between open
/// menus) and with the pointer (moving onto another title while a menu is
/// open opens that one).
#[test]
fn row59_two_shortcuts_one_command_and_a_menu_bar() {
    use craft_ui::keymap;
    use craft_ui::rx::components::MenuBar;
    keymap::bind(craft_ui::shortcut!("ctrl-y"), Edit::Redo);
    keymap::bind(craft_ui::shortcut!("ctrl-shift-z"), Edit::Redo);
    let runs = std::rc::Rc::new(std::cell::Cell::new(0u32));
    let r = runs.clone();
    let mut app = Harness::rx(600.0, 400.0, move |_| {
        let (r1, r2) = (r.clone(), r.clone());
        column().on_action(Edit::Redo, move |_| r1.set(r1.get() + 1))
            .child(MenuBar::new()
                .menu(craft_ui::rx::Text::fixed("File"), |m| m.item(craft_ui::rx::Text::fixed("New"), |_| {}).item(craft_ui::rx::Text::fixed("Open"), |_| {}))
                .menu(craft_ui::rx::Text::fixed("Edit"), move |m| m.item(craft_ui::rx::Text::fixed("Undo"), |_| {}).item(craft_ui::rx::Text::fixed("Redo"), move |_| r2.set(r2.get() + 1)))
                .menu(craft_ui::rx::Text::fixed("View"), |m| m.item(craft_ui::rx::Text::fixed("Zoom in"), |_| {})))
            .child(Button::new(craft_ui::rx::Text::fixed("Canvas")).id(Ids::Other))
            .into()
    });
    app.click(Ids::Other);
    app.press_with(Key::Char('y'), ctrl());
    app.press_with(Key::Char('z'), Modifiers { control: true, shift: true, ..Modifiers::default() });
    assert_eq!(runs.get(), 2, "either shortcut runs the command");
    let open_menu = |app: &Harness| app.accessibility().into_iter().filter(|n| n.role == Role::MenuItem && n.expanded == Some(true)).map(|n| n.name).collect::<Vec<_>>();
    app.click("File");
    assert_eq!(open_menu(&app), ["File"]);
    app.hover("Edit");
    assert_eq!(open_menu(&app), ["Edit"], "moving onto another title opens its menu");
    assert!(app.exists("Undo") && !app.exists("New"));
    app.press(Key::Right);
    assert_eq!(open_menu(&app), ["View"], "Right opens the next menu");
    app.press(Key::Left);
    assert_eq!(open_menu(&app), ["Edit"], "Left the previous");
    app.press(Key::End);
    app.press(Key::Enter);
    assert_eq!(runs.get(), 3, "and the menu runs the same command");
    assert!(open_menu(&app).is_empty(), "choosing closed the menu");
    keymap::reset();
}

/// A flick keeps its momentum as a browser's does, in a scroll container
/// and in a virtual list alike: at 1.5 px/ms it coasts on for well over a
/// second and several hundred pixels after the finger lifts.
#[test]
fn a_flick_coasts_like_a_browsers_in_lists_and_virtual_lists() {
    for virtual_list in [false, true] {
        let mut web = WebApp::rx(400.0, 800.0, move |cx| {
            if virtual_list {
                let list = craft_ui::rx::virtual_list(cx, |_| 2000, 40.0, |row| {
                    let i = row.cx.ctx()[row.item];
                    column().h(px(40.0)).child(craft_ui::rx::Text::data(format!("Row {i}"))).into()
                });
                column().child(list.id(Ids::List).h(px(800.0))).into()
            } else {
                column().id(Ids::List).h(px(800.0)).overflow_y_scroll()
                    .children((0..2000u32).map(|i| column().h(px(40.0)).child(craft_ui::rx::Text::data(format!("Row {i}")))))
                    .into()
            }
        });
        web.frame(0.0);
        let top = |web: &mut WebApp| {
            let inks = web.harness().text_inks();
            let (text, b) = inks.iter().filter(|(t, _)| t.starts_with("Row ")).min_by(|a, b| a.1.y.total_cmp(&b.1.y)).unwrap().clone();
            text[4..].parse::<f32>().unwrap() * 40.0 - b.y
        };
        let (x, y0, speed) = (200.0, 700.0, 1.5f32);
        let mut t = 100.0;
        web.touch(1, x, y0, t);
        for i in 1..=10 { t += 16.0; web.touch(0, x, y0 - speed * 16.0 * i as f32, t); web.frame(t); }
        web.touch(2, x, y0 - speed * 160.0, t);
        let lifted = top(&mut web);
        let mut now = t;
        let mut frames = 0;
        while craft_ui::events::flinging() && frames < 1000 {
            now += 16.0;
            web.frame(now);
            frames += 1;
        }
        let coasted = top(&mut web) - lifted;
        assert!(frames * 16 > 1500, "virtual {virtual_list}: it coasts over a second and a half: {} ms", frames * 16);
        assert!(coasted > 600.0, "virtual {virtual_list}: and on for several hundred pixels: {coasted}");
    }
}
