//! Text input, selection, clipboard and input-method composition, through
//! the host API a browser drives.

use craft_ui::a11y::Role;
use craft_ui::prelude::*;
use craft_ui::rx::components::{TextInput, selectable_text};
use craft_ui::web::WebApp;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Name,
    Value,
}

impl Names<kind::Id> for Ids {}


/// A field over a cell starting at `initial`, the cell shown beside it
/// (read with [`value`]), and `outside` writing it from the host when set.
fn field(initial: &str, outside: HostCell<Option<String>>) -> WebApp {
    let initial = String::from(initial);
    WebApp::rx(400.0, 200.0, move |cx| {
        let value = cx.input(initial);
        cx.effect(move |cx| outside.get(cx), move |cx, set| if let Some(text) = set { cx[value] = text; });
        column().p_4()
            .child(TextInput::new(value).id(Ids::Name).placeholder(Text::untranslated("Your name")))
            .child(text(move |cx| Text::data(format!("[{}]", cx[value]))).id(Ids::Value))
            .into()
    })
}

/// The field's value now.
fn value(web: &mut WebApp) -> String {
    let shown = web.harness().text(Ids::Value);
    String::from(&shown[1..shown.len() - 1])
}

fn ctrl() -> Modifiers {
    Modifiers { control: true, ..Modifiers::default() }
}

fn shift() -> Modifiers {
    Modifiers { shift: true, ..Modifiers::default() }
}

#[test]
fn typing_editing_and_moving_the_caret() {
    {
    let outside = HostCell::new(None::<String>);
    let mut web = field("", outside.clone());
    web.frame(0.0);
    web.harness().click(Ids::Name);
    for c in "héllo".chars() {
        web.key_down(Key::Char(c), Modifiers::default());
    }
    assert_eq!(value(&mut web), "héllo");
    web.key_down(Key::Backspace, Modifiers::default());
    assert_eq!(value(&mut web), "héll");
    web.key_down(Key::Home, Modifiers::default());
    web.key_down(Key::Delete, Modifiers::default());
    assert_eq!(value(&mut web), "éll", "Delete at the start removes a whole character");
    web.key_down(Key::Right, Modifiers::default());
    web.key_down(Key::Char('X'), Modifiers::default());
    assert_eq!(value(&mut web), "éXll");
    web.key_down(Key::End, Modifiers::default());
    web.key_down(Key::Space, Modifiers::default());
    web.key_down(Key::Char('w'), Modifiers::default());
    assert_eq!(value(&mut web), "éXll w");
    }
}

#[test]
fn selection_copy_cut_and_paste() {
    {
    let outside = HostCell::new(None::<String>);
    let mut web = field("hello world", outside.clone());
    web.frame(0.0);
    web.harness().click(Ids::Name);
    web.key_down(Key::End, Modifiers::default());
    for _ in 0..5 {
        web.key_down(Key::Left, shift());
    }
    assert_eq!(web.copy_text().as_deref(), Some("world"));
    assert_eq!(web.cut_text().as_deref(), Some("world"));
    assert_eq!(value(&mut web), "hello ");
    web.paste("there");
    assert_eq!(value(&mut web), "hello there");
    web.key_down(Key::Char('a'), ctrl());
    assert_eq!(web.copy_text().as_deref(), Some("hello there"));
    web.key_down(Key::Char('Z'), Modifiers::default());
    assert_eq!(value(&mut web), "Z", "typing replaces the selection");
    }
}

#[test]
fn input_method_composition_shows_then_commits() {
    {
    let outside = HostCell::new(None::<String>);
    let mut web = field("a", outside.clone());
    web.frame(0.0);
    web.harness().click(Ids::Name);
    web.key_down(Key::End, Modifiers::default());
    let before = web.ime_rect().expect("a focused field has a caret");
    web.compose("にほ");
    assert_eq!(value(&mut web), "a", "composition is not yet text");
    assert!(web.harness().exists("aにほ"), "the composition shows at the caret");
    let during = web.ime_rect().unwrap();
    assert!(during.x > before.x, "the candidate window follows the composition");
    web.commit("日本");
    assert_eq!(value(&mut web), "a日本");
    assert!(!web.harness().exists("aにほ"));
    }
}

#[test]
fn a_press_places_the_caret_and_a_drag_selects() {
    {
    let outside = HostCell::new(None::<String>);
    let mut web = field("abcdefghij", outside.clone());
    web.frame(0.0);
    let text = web.harness().bounds("abcdefghij");
    // Where the glyphs end: the caret's place at End.
    web.harness().click(Ids::Name);
    web.key_down(Key::End, Modifiers::default());
    let end = web.ime_rect().unwrap().x;
    let y = text.y + text.height / 2.0;
    let (x0, x1) = (text.x + 0.5, text.x + (end - text.x) / 2.0);
    web.pointer_down(x0, y, MouseButton::Left, Modifiers::default());
    web.pointer_move(x1, y, Modifiers::default());
    web.pointer_up(x1, y, MouseButton::Left, Modifiers::default());
    let copied = web.copy_text().unwrap_or_default();
    assert!(copied.len() >= 4 && copied.len() <= 6 && "abcdefghij".starts_with(&copied), "dragged over half: {copied:?}");
    }
}

#[test]
fn the_field_is_a_named_textbox() {
    {
    let outside = HostCell::new(None::<String>);
    let mut web = field("", outside.clone());
    web.frame(0.0);
    let tree = web.harness().accessibility();
    assert!(tree.iter().any(|n| n.role == Role::TextInput && n.name == "Your name" && n.focusable), "{tree:#?}");
    }
}

#[test]
fn static_text_selects_and_copies() {
    let mut web = WebApp::rx(400.0, 200.0, |_| column().p_4().child(selectable_text(Text::untranslated("Read me, then copy me."))).into());
    web.frame(0.0);
    let text = web.harness().bounds("Read me, then copy me.");
    let y = text.y + text.height / 2.0;
    web.pointer_down(text.x + 0.5, y, MouseButton::Left, Modifiers::default());
    web.pointer_move(text.x + text.width - 0.5, y, Modifiers::default());
    web.pointer_up(text.x + text.width - 0.5, y, MouseButton::Left, Modifiers::default());
    assert_eq!(web.copy_text().as_deref(), Some("Read me, then copy me."));
    web.paste("ignored");
    assert!(web.harness().exists("Read me, then copy me."), "selectable text is read-only");
}

/// The caret is drawn where the text system places it: at the end of the
/// typed text, inside the field's padding.
#[test]
fn the_caret_is_drawn_at_the_caret() {
    {
    let outside = HostCell::new(None::<String>);
    let mut web = field("", outside.clone());
        web.frame(0.0);
        web.harness().click(Ids::Name);
        web.harness().type_text("Infra");
        let caret = web.ime_rect().expect("a focused field has a caret");
        let drawn = format!("{:?}", web.harness().paint().ops);
        let at = format!("x: {:?}, y: {:?}, width: 1.0", caret.x, caret.y);
        assert!(drawn.contains(&at), "no 1px caret drawn at {caret:?}");
    }
}

/// A value replaced from outside (a form clearing its field on submit)
/// moves the caret with it: the caret never points past the text, and
/// typing continues from where the caret shows.
#[test]
fn clearing_the_value_from_outside_resets_the_caret() {
    {
    let outside = HostCell::new(None::<String>);
    let mut web = field("", outside.clone());
        web.frame(0.0);
        web.harness().click(Ids::Name);
        let empty = web.ime_rect().expect("a caret").x;
        web.harness().type_text("Ship it");
        assert!(web.ime_rect().unwrap().x > empty);
        outside.set(Some(String::new()));
        settle();
        assert_eq!(web.ime_rect().unwrap().x, empty, "the caret is back at the start of the empty field");
        web.harness().type_text("ab");
        assert_eq!(value(&mut web), "ab");
        web.key_down(Key::Char('c'), Modifiers::default());
        assert_eq!(value(&mut web), "abc", "typing continues at the caret");
        let drawn = format!("{:?}", web.harness().paint().ops);
        let caret = web.ime_rect().unwrap();
        assert!(caret.x > empty && drawn.contains(&format!("x: {:?}, y: {:?}, width: 1.0", caret.x, caret.y)), "the caret is drawn after the text");
    }
}

/// A field as [`field`] makes, shaped by `shape` (several lines,
/// read-only).
fn shaped(initial: &str, shape: fn(TextInput<'_>) -> TextInput<'_>) -> WebApp {
    let initial = String::from(initial);
    WebApp::rx(400.0, 300.0, move |cx| {
        let value = cx.input(initial);
        column().p_4()
            .child(shape(TextInput::new(value).id(Ids::Name)))
            .child(text(move |cx| Text::data(format!("[{}]", cx[value]))).id(Ids::Value))
            .into()
    })
}

/// The platform's text input reads the whole text and the selection, in
/// UTF-16 code units (an emoji is two, a Hebrew letter one), with the
/// composition the field shows; the version moves only when any of it does.
#[test]
fn the_platform_sees_the_text_and_selection_in_utf16_units() {
    let mut web = field("héllo 👋 שלום", HostCell::new(None));
    web.frame(0.0);
    assert!(web.text_input_state().is_none(), "no field has focus");
    web.harness().click(Ids::Name);
    web.key_down(Key::End, Modifiers::default());
    let s = web.text_input_state().expect("a focused field");
    assert_eq!(s.text, "héllo 👋 שלום");
    // h é l l o ␠ = 6, 👋 = 2, ␠ = 1, שלום = 4.
    assert_eq!(s.selection, (13, 13));
    assert_eq!(s.composition, None);
    assert!(s.editable && !s.multiline);
    let field = web.harness().bounds(Ids::Name);
    assert_eq!(s.control_rect, field, "the field's box");
    let caret = web.ime_rect().unwrap();
    assert_eq!((s.selection_rect.x, s.selection_rect.y, s.selection_rect.height), (caret.x, caret.y, caret.height), "nothing selected: the caret's box");
    assert_eq!(web.text_input_state().unwrap().version, s.version, "nothing changed");
    for _ in 0..5 { web.key_down(Key::Left, shift()); }
    let s2 = web.text_input_state().unwrap();
    assert_eq!(s2.selection, (13, 8), "the selection runs back over the space and the Hebrew word");
    let word = web.char_rects(8, 13);
    let (left, right) = (word.iter().map(|r| r.x).fold(f32::MAX, f32::min), word.iter().map(|r| r.x + r.width).fold(f32::MIN, f32::max));
    assert!((s2.selection_rect.x - left).abs() < 1.5 && (s2.selection_rect.x + s2.selection_rect.width - right).abs() < 1.5, "the selection's box spans its characters: {:?} over {left}..{right}", s2.selection_rect);
    assert_ne!(s2.version, s.version);
    web.key_down(Key::Left, shift());
    assert_eq!(web.text_input_state().unwrap().selection.1, 6, "the emoji is one step, two units");
    web.key_down(Key::End, Modifiers::default());
    web.compose("にほ");
    let s3 = web.text_input_state().unwrap();
    assert_eq!(s3.text, "héllo 👋 שלוםにほ", "the composition, as the field shows it");
    assert_eq!(s3.selection, (15, 15));
    assert_eq!(s3.composition, Some((13, 15)), "the composition, apart from the text");
}

/// Each character's box runs from the caret's place before it to the place
/// after it; one beyond the basic plane gives the same box for both of its
/// units; a line break is a narrow box at its line's end.
#[test]
fn character_boxes_sit_where_the_caret_goes() {
    let mut web = field("ab👋c", HostCell::new(None));
    web.frame(0.0);
    web.harness().click(Ids::Name);
    let rects = web.char_rects(0, 5);
    assert_eq!(rects.len(), 5, "a box per code unit");
    // Where the caret goes before each character (by UTF-16 position).
    let mut carets = Vec::new();
    for at in [0, 1, 2, 4, 5] {
        assert!(web.select_text(at, at));
        carets.push(web.ime_rect().unwrap());
    }
    for (i, unit) in [0, 1, 2, 4].into_iter().enumerate() {
        let (rect, before, after) = (rects[unit], carets[i], carets[i + 1]);
        assert_eq!((rect.x, rect.y, rect.height), (before.x, before.y, before.height), "box {unit} starts at the caret before it");
        assert!((rect.x + rect.width - after.x).abs() < 0.01, "box {unit} ends at the caret after it");
        assert!(rect.width > 0.0);
    }
    assert_eq!(rects[2], rects[3], "the emoji's two units share its box");
    assert_eq!(web.char_rects(1, 2), vec![rects[1]], "a range from the middle");
    assert!(web.char_rects(5, 9).is_empty(), "nothing past the end");

    let mut web = shaped("ab\ncd", |t| t.multiline(3));
    web.frame(0.0);
    web.harness().click(Ids::Name);
    let rects = web.char_rects(0, 5);
    assert_eq!(rects.len(), 5);
    assert!(rects[2].width <= 2.0 && rects[2].x >= rects[1].x + rects[1].width - 0.01, "the line break: narrow, at the first line's end");
    assert!(rects[3].y > rects[0].y && (rects[3].x - rects[0].x).abs() < 0.01, "the second line starts below the first");
    assert_eq!(rects[0].height, rects[3].height);
}

/// The platform's replacement is one edit to undo; a composition rewritten
/// in place from one start is one step; the selection goes where it says.
#[test]
fn replacing_text_is_an_edit_with_history() {
    let mut web = field("hello world", HostCell::new(None));
    web.frame(0.0);
    web.harness().click(Ids::Name);
    assert!(web.replace_text(6, 11, "there", None));
    assert_eq!(value(&mut web), "hello there");
    assert_eq!(web.text_input_state().unwrap().selection.1, 11, "the caret after the new text");
    // A composition growing in place: one step.
    for (end, text) in [(11, " k"), (13, " ka"), (14, " kan")] { assert!(web.replace_text(11, end, text, None)); }
    assert_eq!(value(&mut web), "hello there kan");
    web.key_down(Key::Char('z'), ctrl());
    assert_eq!(value(&mut web), "hello there", "the composition undoes as one");
    web.key_down(Key::Char('z'), ctrl());
    assert_eq!(value(&mut web), "hello world");
    web.key_down(Key::Char('z'), ctrl());
    assert_eq!(value(&mut web), "hello world", "nothing more to undo");
    web.key_down(Key::Char('z'), Modifiers { control: true, shift: true, ..Modifiers::default() });
    assert_eq!(value(&mut web), "hello there", "and redo");
    // The selection the platform asks for, in the new text's units.
    assert!(web.replace_text(0, 5, "👋", Some((0, 2))));
    assert_eq!(web.copy_text().as_deref(), Some("👋"));
    // A one-line field takes line breaks as spaces.
    assert!(web.replace_text(0, 2, "a\nb", None));
    assert_eq!(value(&mut web), "a b there");
    assert_eq!(web.text_input_state().unwrap().selection.1, 3, "after the flattened text");

    let mut web = shaped("fixed", |t| t.read_only());
    web.frame(0.0);
    web.harness().click(Ids::Name);
    assert!(!web.replace_text(0, 5, "x", None), "read-only refuses");
    assert_eq!(value(&mut web), "fixed");
    assert!(!web.text_input_state().unwrap().editable);
    assert!(web.select_text(0, 3), "but selects");
    assert_eq!(web.copy_text().as_deref(), Some("fix"));

    let mut web = shaped("line", |t| t.multiline(3));
    web.frame(0.0);
    web.harness().click(Ids::Name);
    assert!(web.replace_text(4, 4, "\nnext", None));
    assert_eq!(value(&mut web), "line\nnext", "several lines keep the break");
}

/// The platform's selection (a handle dragged) becomes the field's, both
/// ways round; a position inside an emoji goes to its start.
#[test]
fn selecting_from_the_platform() {
    let mut web = field("hi 👋 there", HostCell::new(None));
    web.frame(0.0);
    assert!(!web.select_text(0, 1), "no field has focus");
    web.harness().click(Ids::Name);
    assert!(web.select_text(0, 2));
    assert_eq!(web.copy_text().as_deref(), Some("hi"));
    assert!(web.select_text(11, 6), "backwards");
    assert_eq!(web.copy_text().as_deref(), Some("there"));
    assert_eq!(web.text_input_state().unwrap().selection, (11, 6));
    assert!(web.select_text(3, 4), "into the emoji's second unit");
    assert_eq!(web.copy_text(), None, "goes to its start: nothing selected");
    web.key_down(Key::Char('X'), Modifiers::default());
    assert_eq!(value(&mut web), "hi X👋 there");
}

/// The platform's edits are input like any other: they have a text form
/// that records and replays, and a refused one says so.
#[test]
fn platform_edits_are_input() {
    use craft_ui::input::{Host, Input};
    let mut web = field("hello", HostCell::new(None));
    web.frame(0.0);
    web.harness().click(Ids::Name);
    for line in ["replace:0,5:1,3:a:b:c", "replace:5,5:-:!", "select:0,2"] {
        let input = Input::parse(line).unwrap();
        assert_eq!(input.to_string(), line, "the text form round-trips");
        web.harness().send(input).unwrap();
    }
    assert_eq!(value(&mut web), "a:b:c!");
    assert_eq!(web.copy_text().as_deref(), Some("a:"));
    assert!(Input::parse("replace:1:x").is_err());
    let mut web = shaped("fixed", |t| t.read_only());
    web.frame(0.0);
    web.harness().click(Ids::Name);
    assert!(web.harness().send(Input::parse("replace:0,1:-:x").unwrap()).is_err(), "read-only refuses");
}

/// Sends `line`, an input's text form, to the app.
fn send(web: &mut WebApp, line: &str) {
    use craft_ui::input::{Host, Input};
    web.harness().send(Input::parse(line).unwrap()).unwrap_or_else(|e| panic!("{line}: {e}"));
}

/// A finger's long press selects the word under it; handles show at the
/// selection's ends, below its first and last lines, and a bar of actions
/// above it. A mouse's press puts them away.
#[test]
fn a_long_press_selects_a_word_with_touch_handles() {
    let mut web = field("hello world", HostCell::new(None));
    web.frame(0.0);
    let text = web.harness().bounds("hello world");
    send(&mut web, &format!("long-press:{},{}", text.x + 2.0, text.y + text.height / 2.0));
    assert_eq!(web.copy_text().as_deref(), Some("hello"), "the word under the finger");
    assert!(web.harness().exists("@Selection start") && web.harness().exists("@Selection end"));
    assert!(web.harness().exists("@Text actions"), "the bar of actions shows");
    for action in ["@Cut", "@Copy", "@Paste", "@Select all"] { assert!(web.harness().exists(action), "{action} is offered"); }
    // The handles hang from the caret's place at each end.
    let ends = web.char_rects(0, 5);
    let (start, end) = (web.harness().bounds("@Selection start"), web.harness().bounds("@Selection end"));
    assert!((start.x + start.width - ends[0].x).abs() < 1.0 && (start.y - (ends[0].y + ends[0].height)).abs() < 1.0, "the start's handle ends at the start: {start:?} {:?}", ends[0]);
    assert!((end.x - (ends[4].x + ends[4].width)).abs() < 1.0 && (end.y - (ends[4].y + ends[4].height)).abs() < 1.0, "the end's handle starts at the end: {end:?} {:?}", ends[4]);
    let bar = web.harness().bounds("@Text actions");
    assert!(bar.y + bar.height <= ends[0].y || bar.y >= end.y + end.height, "the bar is clear of the selection: {bar:?}");
    // The field keeps focus: typing replaces the selection.
    web.harness().click(Ids::Name);
    assert!(!web.harness().exists("@Selection start"), "a mouse's press puts the handles away");
}

/// Near the window's top the bar shows below the selection.
#[test]
fn the_touch_bar_flips_below_near_the_top() {
    let mut web = WebApp::rx(400.0, 200.0, |cx| {
        let value = cx.input(String::from("hello world"));
        TextInput::new(value).id(Ids::Name).into()
    });
    web.frame(0.0);
    let text = web.harness().bounds("hello world");
    send(&mut web, &format!("long-press:{},{}", text.x + 2.0, text.y + text.height / 2.0));
    let (bar, end) = (web.harness().bounds("@Text actions"), web.harness().bounds("@Selection end"));
    assert!(bar.y >= end.y + end.height, "below the handles: {bar:?} {end:?}");
}

/// A handle dragged moves its end of the selection; the bar comes back when
/// it is let go. The bar's actions copy, cut, ask the host to paste and
/// select all.
#[test]
fn touch_handles_drag_and_the_bar_acts() {
    let mut web = field("hello world", HostCell::new(None));
    web.frame(0.0);
    let text = web.harness().bounds("hello world");
    send(&mut web, &format!("long-press:{},{}", text.x + 2.0, text.y + text.height / 2.0));
    let rects = web.char_rects(0, 11);
    // The end's handle, over to the end of "world".
    let dx = rects[10].x + rects[10].width - rects[4].x - rects[4].width;
    send(&mut web, &format!("touch-drag:@Selection end:{dx},0"));
    assert_eq!(web.copy_text().as_deref(), Some("hello world"));
    assert!(web.harness().exists("@Text actions"), "the bar is back once the handle is let go");
    // The start's handle, past "hello ".
    let dx = rects[6].x - rects[0].x;
    send(&mut web, &format!("touch-drag:@Selection start:{dx},0"));
    assert_eq!(web.copy_text().as_deref(), Some("world"));
    let _ = craft_ui::platform::take_clipboard_requests();
    send(&mut web, "tap:@Copy");
    assert_eq!(craft_ui::platform::take_clipboard_requests(), vec![String::from("world")], "Copy puts it on the clipboard");
    assert!(!web.harness().exists("@Text actions"), "and puts the bar away");
    assert_eq!(value(&mut web), "hello world");
    send(&mut web, &format!("long-press:{},{}", text.x + 2.0, text.y + text.height / 2.0));
    send(&mut web, "tap:@Cut");
    assert_eq!(value(&mut web), " world", "Cut takes it out");
    assert_eq!(craft_ui::platform::take_clipboard_requests(), vec![String::from("hello")]);
    send(&mut web, &format!("long-press:{},{}", text.x + 20.0, text.y + text.height / 2.0));
    send(&mut web, "tap:@Select all");
    assert_eq!(web.copy_text().as_deref(), Some(" world"));
    assert!(!craft_ui::platform::take_paste_request());
    send(&mut web, "tap:@Paste");
    assert!(craft_ui::platform::take_paste_request(), "Paste asks the host for the clipboard");
    web.paste("again");
    assert_eq!(value(&mut web), "again");
}

/// Where the platform draws its own handles (a browser's edit context),
/// the field draws none; a mouse never shows them.
#[test]
fn no_touch_handles_for_the_system_or_a_mouse() {
    let mut web = field("hello world", HostCell::new(None));
    web.frame(0.0);
    let text = web.harness().bounds("hello world");
    let y = text.y + text.height / 2.0;
    web.pointer_down(text.x + 2.0, y, MouseButton::Left, Modifiers::default());
    web.pointer_move(text.x + 30.0, y, Modifiers::default());
    web.pointer_up(text.x + 30.0, y, MouseButton::Left, Modifiers::default());
    assert!(web.copy_text().is_some() && !web.harness().exists("@Selection start"), "a mouse's selection has no handles");
    craft_ui::env::set(craft_ui::env::SystemTextHandles, true);
    send(&mut web, &format!("long-press:{},{y}", text.x + 2.0));
    assert_eq!(web.copy_text().as_deref(), Some("hello"), "the long press still selects");
    assert!(!web.harness().exists("@Selection start") && !web.harness().exists("@Text actions"), "the system draws the handles");
    craft_ui::env::set(craft_ui::env::SystemTextHandles, false);
}

/// A tap puts the caret and selects nothing; moving a finger without a long
/// press does not select.
#[test]
fn a_tap_and_a_finger_drag_select_nothing() {
    let mut web = field("hello world", HostCell::new(None));
    web.frame(0.0);
    let text = web.harness().bounds("hello world");
    let y = text.y + text.height / 2.0;
    send(&mut web, &format!("tap:{},{y}", text.x + 2.0));
    assert_eq!(web.copy_text(), None);
    // (Not so soon that it would be a double tap, which selects a word.)
    send(&mut web, "wait:600");
    send(&mut web, &format!("touch-drag:{},{y}:40,0", text.x + 2.0));
    assert_eq!(web.copy_text(), None, "a finger's drag is not a selection");
    assert!(!web.harness().exists("@Selection start"));
}

/// What an input method composes is underlined: a composition shown apart
/// from the text plainly, marks from the platform as they say (a thick
/// line, a thin one), until the next edit.
#[test]
fn compositions_are_underlined() {
    let mut web = field("ab", HostCell::new(None));
    web.frame(0.0);
    web.harness().click(Ids::Name);
    web.key_down(Key::End, Modifiers::default());
    let underline_at = |web: &mut WebApp, x: f32, y: f32, h: f32| {
        let drawn = format!("{:?}", web.harness().paint().ops);
        drawn.contains(&format!("x: {:?}, y: {:?}", x, y)) && drawn.contains(&format!("height: {h:?}"))
    };
    web.compose("にほ");
    let r = web.char_rects(2, 4);
    assert!(underline_at(&mut web, r[0].x + 1.0, r[0].y + r[0].height - 1.0, 1.0), "the composition is underlined");
    web.commit("日本");
    assert!(!underline_at(&mut web, r[0].x + 1.0, r[0].y + r[0].height - 1.0, 1.0), "the committed text is not");
    // Marks the platform gives, over text composed in place.
    assert!(web.replace_text(4, 4, "かな", None));
    send(&mut web, "marks:4,5,solid,thick;5,6,dashed");
    let r = web.char_rects(4, 6);
    assert!(underline_at(&mut web, r[0].x + 1.0, r[0].y + r[0].height - 2.0, 2.0), "a thick line under the first");
    assert_eq!(web.text_input_state().unwrap().composition, Some((4, 6)));
    web.key_down(Key::Char('x'), Modifiers::default());
    assert!(!underline_at(&mut web, r[0].x + 1.0, r[0].y + r[0].height - 2.0, 2.0), "an edit ends the marks");
    for line in ["marks:4,5,solid,thick;5,6,dashed", "marks:", "tap:#Ids::Name", "long-press:3,4", "touch-drag:@Selection end:12.5,0"] {
        assert_eq!(craft_ui::input::Input::parse(line).unwrap().to_string(), line, "the text form round-trips");
    }
}

/// The platform's keyboard hears what the field takes: text gets its help,
/// code and numbers none, and what the app says goes.
#[test]
fn the_keyboard_follows_the_field() {
    use craft_ui::editing::{Autocapitalize, EnterAction, InputKind};
    let state = |shape: fn(TextInput<'_>) -> TextInput<'_>| {
        let mut web = shaped("x", shape);
        web.frame(0.0);
        web.harness().click(Ids::Name);
        web.text_input_state().unwrap()
    };
    let text = state(|t| t);
    assert_eq!((text.input_kind, text.enter_action, text.autocapitalize, text.autocorrect, text.spellcheck), (InputKind::Text, None, None, true, true));
    let code = state(|t| t.code());
    assert_eq!((code.autocapitalize, code.autocorrect, code.spellcheck), (Some(Autocapitalize::None), false, false));
    let email = state(|t| t.input_kind(InputKind::Email).enter_action(EnterAction::Send));
    assert_eq!((email.input_kind, email.enter_action, email.autocorrect, email.spellcheck), (InputKind::Email, Some(EnterAction::Send), false, false));
    let words = state(|t| t.autocapitalize(Some(Autocapitalize::Words)).spellcheck(false));
    assert_eq!((words.autocapitalize, words.spellcheck, words.autocorrect), (Some(Autocapitalize::Words), false, true));
}

#[test]
fn a_scroll_from_a_field_does_not_focus_it_but_a_tap_does() {
    let mut web = WebApp::rx(400.0, 240.0, |cx| {
        let value = cx.input(String::from("starting value"));
        column().size_full().overflow_y_scroll()
            .child(TextInput::new(value).id(Ids::Name))
            .child(div().h(px(700.0)).flex_shrink_0()).into()
    });
    web.frame(0.0);
    let field = web.harness().bounds(Ids::Name);
    let (x, y) = field.center();
    web.touch(1, x, y, 0.0);
    assert!(web.ime_rect().is_none(), "the finger is still down");
    web.touch(0, x, y - 30.0, 50.0);
    web.touch(2, x, y - 30.0, 150.0);
    assert_eq!(web.harness().bounds(Ids::Name).y, field.y - 30.0);
    assert!(web.ime_rect().is_none(), "a pan does not open the keyboard");

    web.wheel(x, 90.0, 0.0, -30.0, Modifiers::default());
    web.touch(1, x, y, 200.0);
    web.touch(2, x, y, 235.0);
    assert!(web.ime_rect().is_some());

    let selection = web.text_input_state().unwrap().selection;
    let start = field.x + 12.0;
    web.touch(1, start, y, 300.0);
    web.touch(0, start, y - 30.0, 350.0);
    web.touch(2, start, y - 30.0, 450.0);
    assert_eq!(web.text_input_state().unwrap().selection, selection, "scrolling a focused field preserves its caret");
}

#[test]
fn holding_selectable_emoji_keeps_the_app_handles_and_copies_without_a_keyboard() {
    let mut web = WebApp::rx(400.0, 200.0, |_| {
        column().p_6().child(selectable_text(Text::data("🧑‍💻"))).into()
    });
    web.frame(0.0);
    // The platform handles belong to an active editing context. Read-only
    // text continues to use the framework's selection controls.
    craft_ui::env::set(craft_ui::env::SystemTextHandles, true);
    send(&mut web, "long-press:🧑‍💻");
    assert_eq!(web.copy_text().as_deref(), Some("🧑‍💻"));
    assert!(web.ime_rect().is_none());
    assert!(web.harness().exists("@Selection start") && web.harness().exists("@Selection end"));
    assert!(!web.harness().exists("@Cut") && !web.harness().exists("@Paste"));
    let _ = craft_ui::platform::take_clipboard_requests();
    send(&mut web, "tap:@Copy");
    assert_eq!(craft_ui::platform::take_clipboard_requests(), vec![String::from("🧑‍💻")]);
    craft_ui::env::set(craft_ui::env::SystemTextHandles, false);
}

#[test]
fn numeric_controls_report_their_keyboards_through_platform_edits() {
    use craft_ui::editing::InputKind;
    use craft_ui::rx::components::{DateField, HourCycle, NumberInput, OtpInput, TimeField};

    let mut web = WebApp::rx(400.0, 380.0, |cx| {
        let date = cx.input(None);
        let time = cx.input(None);
        let code = cx.input(String::new());
        let number = cx.input(0.0);
        column().p_4().gap_3()
            .child(DateField::<craft_ui::intl::Date>::new(date))
            .child(TimeField::new(time).hour_cycle(HourCycle::H12))
            .child(OtpInput::new(code))
            .child(NumberInput::new(number).label(Text::untranslated("Amount")))
            .into()
    });
    web.frame(0.0);

    send(&mut web, "tap:@Month");
    assert_eq!(web.text_input_state().unwrap().input_kind, InputKind::Numeric);
    assert!(web.replace_text(0, 0, "12", None));
    assert!(web.harness().accessibility().iter().any(|node| node.name == "Day" && node.focused));
    assert_eq!(web.text_input_state().unwrap().input_kind, InputKind::Numeric);
    send(&mut web, "tap:@Month");
    assert_eq!(web.text_input_state().unwrap().text, "12");
    assert!(web.replace_text(0, 2, "", None), "a mobile keyboard can delete a digit");
    assert_eq!(web.text_input_state().unwrap().text, "1");

    send(&mut web, "tap:@Hour");
    assert_eq!(web.text_input_state().unwrap().input_kind, InputKind::Numeric);
    assert!(web.replace_text(0, 0, "12", None));
    assert!(web.replace_text(0, 0, "34", None));
    assert!(web.harness().accessibility().iter().any(|node| node.name == "AM or PM" && node.focused));
    assert_eq!(web.text_input_state().unwrap().input_kind, InputKind::Text);
    assert!(web.replace_text(0, 0, "p", None));
    assert!(web.harness().accessibility().iter().any(|node| node.name == "AM or PM" && node.value_text.as_deref() == Some("PM")));

    send(&mut web, "tap:@One-time code");
    assert_eq!(web.text_input_state().unwrap().input_kind, InputKind::Numeric);
    send(&mut web, "tap:@Amount");
    assert_eq!(web.text_input_state().unwrap().input_kind, InputKind::Number);
}

#[test]
fn the_web_host_opens_the_right_keyboard_on_touch() {
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/web_keyboard.mjs");
    match std::process::Command::new("node").arg(script).output() {
        Ok(output) => assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => eprintln!("skipping the web host check: Node.js is unavailable"),
        Err(error) => panic!("could not run the web host check: {error}"),
    }
}
