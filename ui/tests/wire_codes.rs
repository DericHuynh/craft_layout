//! The web host's wire codes come from the Rust enums: this reads
//! the input host and headless decoder tables and checks them against `Key::wire_code`,
//! `PaintOp::wire_code` and `PathCommand::wire_code`. Each Rust side is an
//! exhaustive match (here, on the `exhaustive` views), so a new variant is a
//! compile error until it has a code, and a code the JavaScript disagrees
//! with fails this test.

use craft_ui::events::{CHAR_KEY, Key};
use craft_ui::exhaustive;
use craft_ui::render::{PaintOp, PathCommand};
use craft_ui::web::op;
use std::collections::BTreeMap;

const INPUT: &str = include_str!("../web/craft-canvas.js");
const PAINT: &str = include_str!("../web/craft-headless.js");

/// `NAME = 1, OTHER = 2` and `Name: 1,` pairs in `text`.
fn numbers(text: &str, separator: char) -> BTreeMap<String, u32> {
    let mut out = BTreeMap::new();
    for part in text.split(',') {
        let Some((name, value)) = part.split_once(separator) else { continue };
        let name = name.trim().trim_matches('\'').to_string();
        if let Ok(value) = value.trim().trim_end_matches(';').parse() {
            out.insert(name, value);
        }
    }
    out
}

/// The text between `start` and the next `end`, after `start`.
fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = text.find(start).unwrap_or_else(|| panic!("no {start:?} in the web host or decoder")) + start.len();
    let to = text[from..].find(end).unwrap() + from;
    &text[from..to]
}

/// The JavaScript's name for each key the browser reports by name.
fn browser_name(key: &Key) -> Option<String> {
    Some(match key.into_exhaustive() {
        exhaustive::Key::Enter => "Enter".into(),
        exhaustive::Key::Escape => "Escape".into(),
        exhaustive::Key::Tab => "Tab".into(),
        exhaustive::Key::Backspace => "Backspace".into(),
        exhaustive::Key::Delete => "Delete".into(),
        exhaustive::Key::Space => " ".into(),
        exhaustive::Key::Left => "ArrowLeft".into(),
        exhaustive::Key::Right => "ArrowRight".into(),
        exhaustive::Key::Up => "ArrowUp".into(),
        exhaustive::Key::Down => "ArrowDown".into(),
        exhaustive::Key::Home => "Home".into(),
        exhaustive::Key::End => "End".into(),
        exhaustive::Key::PageUp => "PageUp".into(),
        exhaustive::Key::PageDown => "PageDown".into(),
        exhaustive::Key::ContextMenu => "ContextMenu".into(),
        exhaustive::Key::F(n) => format!("F{n}"),
        // Characters are sent as `CHAR_KEY | code point`.
        exhaustive::Key::Char(_) => return None,
    })
}

#[test]
fn key_codes_match_the_canvas_host() {
    let js = INPUT;
    let named = numbers(between(js, "const NAMED_KEYS = {", "};"), ':');
    let f_base: u32 = between(js, "NAMED_KEYS[`F${n}`] = ", " + n").trim().parse().unwrap();
    let char_key = u32::from_str_radix(&between(js, "const CHAR_KEY = 0x", ";").replace('_', ""), 16).unwrap();
    assert_eq!(char_key, CHAR_KEY);
    let mut keys = vec![Key::Enter, Key::Escape, Key::Tab, Key::Backspace, Key::Delete, Key::Space, Key::Left, Key::Right, Key::Up, Key::Down, Key::Home, Key::End, Key::PageUp, Key::PageDown, Key::ContextMenu, Key::Char('q'), Key::Char('é')];
    keys.extend((1..=24).map(Key::F));
    for key in keys {
        let code = key.wire_code();
        assert_eq!(Key::from_wire(code), Some(key), "{key:?} round-trips");
        match browser_name(&key) {
            Some(name) if name.starts_with('F') && name.len() > 1 => assert_eq!(code, f_base + name[1..].parse::<u32>().unwrap(), "{name}"),
            Some(name) => assert_eq!(named.get(&name), Some(&code), "the JavaScript sends {name:?} as Rust reads it"),
            None => assert_eq!(code & CHAR_KEY, CHAR_KEY),
        }
    }
    assert_eq!(named.len(), 15, "every named key in the JavaScript is one Rust knows: {named:?}");
}

#[test]
fn paint_op_codes_match_the_canvas_host() {
    let js = PAINT;
    let ops = numbers(between(js, "const DAMAGE = 1,", "\n").trim_end_matches(';'), '=');
    let ops = { let mut ops = ops; ops.insert("DAMAGE".into(), between(js, "const DAMAGE = ", ",").trim().parse().unwrap()); ops };
    assert_eq!(ops.get("DAMAGE"), Some(&op::DAMAGE));
    let sample = |op: &PaintOp| match op.as_exhaustive() {
        exhaustive::PaintOpRef::Shift { .. } => "SHIFT",
        exhaustive::PaintOpRef::Quad { .. } => "QUAD",
        exhaustive::PaintOpRef::Glyphs { .. } => "GLYPHS",
        exhaustive::PaintOpRef::Path { .. } => "PATH",
        exhaustive::PaintOpRef::Icon { .. } => "ICON",
        exhaustive::PaintOpRef::Image { .. } => "IMAGE",
        exhaustive::PaintOpRef::PushClip { .. } => "PUSH_CLIP",
        exhaustive::PaintOpRef::PushLayer { .. } => "PUSH_LAYER",
        exhaustive::PaintOpRef::PushTransform { .. } => "PUSH_TRANSFORM",
        exhaustive::PaintOpRef::PopClip => "POP_CLIP",
    };
    let bounds = craft_ui::view::Bounds::new(0.0, 0.0, 1.0, 1.0);
    let black = craft_ui::style::rgb(0);
    let all = [
        PaintOp::Quad { bounds, background: None, border: [0.0; 4], border_color: [black; 4], dashed: false, radius: [0.0; 4], corners: 2.0, shadows: Vec::new(), opacity: 1.0 },
        PaintOp::Glyphs { font: Default::default(), size: 1.0, color: black, skew: 0.0, opacity: 1.0, start: 0, end: 0 },
        PaintOp::Path { bounds, view: (1.0, 1.0), commands: Vec::new(), fill: None, stroke: None, opacity: 1.0 },
        PaintOp::Icon { bounds, data: "", color: black, stroke_width: 1.0, fill: false, opacity: 1.0 },
        PaintOp::Image { bounds, image: 0, opacity: 1.0 },
        PaintOp::PushClip { bounds, radius: [0.0; 4], corners: 2.0 },
        PaintOp::PushLayer { opacity: 0.5 },
        PaintOp::PushTransform { matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] },
        PaintOp::PopClip,
        PaintOp::Shift { x: 3, y: -2 },
    ];
    for op in &all {
        let name = sample(op);
        assert_eq!(ops.get(name), Some(&op.wire_code()), "{name}");
    }
    assert_eq!(ops.len(), all.len() + 1, "{ops:?}");
}

#[test]
fn path_command_codes_match_the_canvas_host() {
    let js = PAINT;
    // The decoder's `case N: path.moveTo(…)` lines name each code's command.
    let canvas_call = |code: u32| between(js, &format!("case {code}: path."), "(").to_string();
    for (command, call) in [
        (PathCommand::MoveTo(0.0, 0.0), "moveTo"),
        (PathCommand::LineTo(0.0, 0.0), "lineTo"),
        (PathCommand::QuadTo(0.0, 0.0, 0.0, 0.0), "quadraticCurveTo"),
        (PathCommand::CubicTo(0.0, 0.0, 0.0, 0.0, 0.0, 0.0), "bezierCurveTo"),
    ] {
        assert_eq!(canvas_call(command.wire_code()), call, "{command:?}");
    }
    let svg = |code: u32| between(js, &format!("case {code}: d += "), ";").to_string();
    assert!(svg(PathCommand::Close.wire_code()).contains('Z'), "Close draws `Z`");
    assert!(js.contains(&format!("case {}:", PathCommand::ArcTo(0.0, 0.0, false, false, 0.0, 0.0).wire_code())));
}
