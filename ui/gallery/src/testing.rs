//! What a story's tests (`tests/cases/`) are written with: each test opens
//! its story on a desktop and on a phone, and plays its steps there
//! ([`play`]). `cargo test` runs them as they are; the gallery runs the
//! same functions in the page (`build.rs` copies them), recording each step
//! to show it.

use alloc::vec;
use alloc::vec::Vec;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::script::Script;
use craft_ui::trace;

use crate::stories;
use crate::themes::{FlashScope, Themes};

pub use craft_ui::script::{Check as C, Side, Step};
pub use craft_ui::theme::ColorToken;
pub use crate::stories::Story;

/// The window sizes every story test runs at: a desktop's and a phone's.
pub const SIZES: [(&str, f32, f32); 2] = [("Desktop", 1280.0, 844.0), ("Phone", 390.0, 844.0)];

/// A step that acts: an input in the harness's text form (`click:#Arg::Size`,
/// `key:Down`, `type:hi`), and what it does in words.
pub fn s(input: &'static str, say: &'static str) -> Step { Step::new(input, say) }

/// A step that only looks.
pub fn see(say: &'static str) -> Step { Step::see(say) }

/// Opens the code, checks that it says each of `says`, and goes back to
/// the controls: the end of a test that changed an argument.
pub fn code_says(says: &[&'static str]) -> Vec<Step> {
    let mut open = s("click:#Ids::CodeTab", "Open the code");
    for say in says { open = open.check(C::contains("#Ids::CodeBlock", say)); }
    vec![open, s("click:#Ids::ControlsTab", "Back to the controls").check(C::selected("#Ids::ControlsTab"))]
}

/// The story `story` as its page shows it, alone in a window: its stage,
/// controls and code, in the storybook's themes.
pub fn story_page(story: Story) -> impl for<'b> FnOnce(&mut rx::Ui<'b>) -> rx::View<'b> {
    move |cx| {
        let themes = Themes::new(cx, FlashScope::Off);
        let narrow = cx.window_below(crate::app::NARROW);
        themes.ui(move |cx| crate::app::content_shell(stories::view(cx, story, narrow, themes)))
    }
}

/// An alternate configuration that has no corresponding story control.
/// Keep the gallery's real stage, typography and themed viewport around
/// the supplied example without introducing controls of its own.
pub fn fixture_page(
    story: Story,
    fixture: impl for<'b> FnOnce(&mut rx::Ui<'b>) -> rx::View<'b> + 'static,
) -> impl for<'b> FnOnce(&mut rx::Ui<'b>) -> rx::View<'b> {
    move |cx| {
        let themes = Themes::new(cx, FlashScope::Off);
        let narrow = cx.window_below(crate::app::NARROW);
        themes.ui(move |cx| {
            let preview = stories::preview(story, narrow, themes, fixture(cx), None);
            crate::app::content_shell(preview)
        })
    }
}

/// Opens `story` at each of [`SIZES`] and plays `steps` there, each size a
/// section of the recording. A step that fails ends the test: in `cargo
/// test` it panics with the step and what was found; recorded (in the
/// gallery) the failed check is the test's outcome.
pub fn play(story: Story, steps: Vec<Step>) { play_sized(story, |_| steps.clone()) }

/// [`play`] with steps that depend on the window: `steps(wide)` for each
/// of [`SIZES`], `wide` when the storybook lays it out as a desktop's
/// (a sidebar open, not a drawer).
pub fn play_sized(story: Story, steps: impl Fn(bool) -> Vec<Step>) {
    for (name, width, height) in SIZES {
        trace::section(0, name);
        let script = Script::new(story.name(), steps(width >= crate::app::NARROW));
        let mut harness = Harness::rx(width, height, story_page(story));
        if let Err(why) = harness.play(&script) {
            if trace::recording() { return }
            panic!("{name} ({width} px): {why}");
        }
    }
}
