//! Isolate the process-wide reload notification from the ordinary scene tests.
#![cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]

use craft_flat::declare::{Arrange, Axis, ChildrenLayout, LayoutParams, Lu, Size, TextContent, Xy};
use craft_scene::{El, Grammar, Lent, ROOT, Scene};
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

// Stand in for changes to the grammar's code without mutating any scene input.
struct Theme {
    ink: AtomicI32,
    advance: AtomicI32,
}

impl Grammar for Theme {
    type Style = bool;
    type Content = i32;
    type Inherited = i32;

    fn step(&self, parent: &i32, override_ink: &bool) -> i32 {
        if *override_ink {
            self.ink.load(Relaxed)
        } else {
            *parent
        }
    }

    fn params<'a>(&self, _: &'a bool, content: Option<&i32>, _: &'a i32) -> Lent<'a> {
        let mut params = LayoutParams::DEFAULT;
        params.rules.size = Xy::new(Size::FitContent, Size::FitContent);
        if content.is_some() {
            params.measure.text = TextContent::Fixed;
        } else {
            params.layout.arrangement = ChildrenLayout::Sequence {
                axis: Axis::Y,
                arrange: Arrange::Start,
                spacing: Lu::ZERO,
                lines: None,
            };
        }
        params.into()
    }

    fn measure(&self, letters: &i32, _: &i32, _: Option<Lu>) -> Xy<Lu> {
        Xy::new(Lu::px(*letters * self.advance.load(Relaxed)), Lu::px(12))
    }
}

fn fixture(ink: i32, advance: i32) -> (Scene<Theme>, El, El) {
    let grammar = Theme {
        ink: ink.into(),
        advance: advance.into(),
    };
    let mut scene = Scene::new(grammar, false, 0, Xy::new(Lu::px(320), Lu::px(200)));
    let panel = scene.add(ROOT, true, None);
    let text = scene.add(panel, false, Some(4));
    (scene, panel, text)
}

#[test]
fn patch_reaches_descendants_and_remeasures_even_when_styles_compare_equal() {
    let (mut scene, panel, text) = fixture(1, 5);
    scene.rects().track();
    let before = scene.local_bounds_of(text).unwrap();
    assert_eq!(scene.style_of(text), Some(&1));
    scene.take_resolved_changes();
    scene.rects().take_befores();

    // A style-only read must see a change below an unchanged root.
    scene.grammar().ink.store(2, Relaxed);
    craft_planes::hot::request_reload();
    assert_eq!(scene.style_of(text), Some(&2));
    assert_eq!(scene.take_resolved_changes(), [panel, text]);
    assert_eq!(scene.local_bounds_of(text), Some(before));
    scene.rects().take_befores();

    // A different intrinsic size with the very same style and content.
    let runs = scene.layout_runs();
    scene.grammar().advance.store(8, Relaxed);
    craft_planes::hot::request_reload();
    assert!(scene.take_resolved_changes().is_empty());
    let (mut fresh, _, other) = fixture(2, 8);
    assert_eq!(scene.bounds_of(text), fresh.bounds_of(other));
    assert_ne!(scene.local_bounds_of(text), Some(before));
    assert!(
        scene
            .rects()
            .take_befores()
            .contains(&(text.index(), Some(before)))
    );
    assert_eq!(
        scene.layout_runs(),
        runs + 1,
        "one layout per patch, including repeat reads"
    );
}
