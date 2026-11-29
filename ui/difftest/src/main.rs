//! `craft_ui_difftest SEED STEPS` prints one line per step: the action, then
//! the observable state once time has run long enough for any transition
//! to finish. Two builds that behave the same print the same lines.
//!
//! Observable state: the accessibility tree (role, name, states, focus,
//! depth, bounds rounded to a pixel) and a digest of the painted scene.
//! Element ids are left out: they say how elements were made, not what
//! the user sees.

use craft_ui::a11y::A11yNode;
use craft_ui::events::{Key, Modifiers};
use craft_ui::prelude::*;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// A small deterministic generator (SplitMix64).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

const SETTLE_MS: f64 = 1500.0;
const WIDTH: f32 = 1280.0;
const HEIGHT: f32 = 820.0;

fn center(node: &A11yNode) -> (f32, f32) {
    (node.bounds.x + node.bounds.width / 2.0, node.bounds.y + node.bounds.height / 2.0)
}

/// Whether a point is in the window.
fn inside((x, y): (f32, f32)) -> bool {
    x >= 0.0 && y >= 0.0 && x < WIDTH && y < HEIGHT
}

fn state(app: &Harness) -> String {
    let tree = app.accessibility();
    let mut out = String::new();
    for node in &tree {
        // Depth from the parent chain.
        let mut depth = 0;
        let mut parent = node.parent;
        while let Some(id) = parent {
            depth += 1;
            parent = tree.iter().find(|n| n.id == id).and_then(|n| n.parent);
        }
        let b = node.bounds;
        out.push_str(&format!(
            "{}{:?} {:?} desc={:?} f={}{} skip={} c={:?} s={:?} e={:?} d={} v={:?} vt={:?} href={:?} @{},{},{},{}\n",
            " ".repeat(depth),
            node.role,
            node.name,
            node.description,
            node.focusable as u8,
            if node.focused { "*" } else { "" },
            node.skip_tab as u8,
            node.checked,
            node.selected,
            node.expanded,
            node.disabled as u8,
            node.value,
            node.value_text,
            node.href,
            b.x.round(),
            b.y.round(),
            b.width.round(),
            b.height.round(),
        ));
    }
    let mut hasher = DefaultHasher::new();
    format!("{:?}", app.paint()).hash(&mut hasher);
    out.push_str(&format!("paint {:016x}\n", hasher.finish()));
    out
}

/// One random action, described.
fn act(app: &mut Harness, rng: &mut Rng) -> String {
    let tree = app.accessibility();
    let visible: Vec<&A11yNode> = tree.iter().filter(|n| n.bounds.width > 0.0 && n.bounds.height > 0.0 && inside(center(n))).collect();
    let interactive: Vec<&A11yNode> = visible.iter().copied().filter(|n| n.focusable).collect();
    let shift = Modifiers { shift: true, ..Modifiers::default() };
    match rng.below(100) {
        0..=39 if !interactive.is_empty() => {
            let node = interactive[rng.below(interactive.len())];
            app.click(center(node));
            format!("click {:?} {:?}", node.role, node.name)
        }
        40..=44 if !visible.is_empty() => {
            let node = visible[rng.below(visible.len())];
            app.click(center(node));
            format!("click-any {:?} {:?}", node.role, node.name)
        }
        45..=69 => {
            let keys = [Key::Tab, Key::Tab, Key::Enter, Key::Space, Key::Escape, Key::Up, Key::Down, Key::Left, Key::Right, Key::Home, Key::End];
            let key = keys[rng.below(keys.len())].clone();
            if key == Key::Tab && rng.below(4) == 0 {
                app.press_with(Key::Tab, shift);
                "key shift-Tab".to_string()
            } else {
                app.press(key.clone());
                format!("key {key:?}")
            }
        }
        70..=74 => {
            let text = ["ab", "Hello", " ", "x1"][rng.below(4)];
            app.type_text(text);
            app.press(Key::Backspace);
            format!("type {text:?} + Backspace")
        }
        75..=79 => {
            let point = ((rng.below(WIDTH as usize)) as f32, (rng.below(HEIGHT as usize)) as f32);
            app.right_click(point);
            format!("right-click {point:?}")
        }
        80..=84 if !visible.is_empty() => {
            let node = visible[rng.below(visible.len())];
            app.hover(center(node));
            format!("hover {:?} {:?}", node.role, node.name)
        }
        85..=89 => {
            let point = ((rng.below(WIDTH as usize)) as f32, (rng.below(HEIGHT as usize)) as f32);
            let dy = [-300.0, 300.0, 900.0][rng.below(3)];
            app.scroll(point, dy);
            format!("scroll {point:?} {dy}")
        }
        90..=94 => {
            let point = ((rng.below(WIDTH as usize)) as f32, (rng.below(HEIGHT as usize)) as f32);
            app.click(point);
            format!("click-point {point:?}")
        }
        _ => {
            // A sidebar page, so every page is visited often.
            let pages = ["#nav-dashboard", "#nav-tasks", "#nav-controls", "#nav-data", "#nav-overlays", "#nav-lists"];
            let page = pages[rng.below(pages.len())];
            if app.exists(page) {
                app.click(page);
            }
            format!("page {page}")
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let seed: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(1);
    let steps: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(200);
    let mut app = Harness::new(WIDTH, HEIGHT, craft_ui_gallery::gallery);
    let mut rng = Rng(seed);
    app.advance(SETTLE_MS);
    print!("step 0 start\n{}", state(&app));
    for step in 1..=steps {
        eprintln!("-- step {step}");
        let action = act(&mut app, &mut rng);
        app.advance(SETTLE_MS);
        print!("step {step} {action}\n{}", state(&app));
    }
}
