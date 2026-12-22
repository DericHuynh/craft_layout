//! Typed model props, automatic field reads and two-way mappings.
#![deny(elided_lifetimes_in_paths)]
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use std::{cell::Cell, rc::Rc};

#[models]
mod state {
    use super::*;

    #[derive(Model, ModelDefault)]
    pub struct Panel {
        #[initial(272.0)]
        pub width: f32,
        pub disabled: bool,
        pub busy: bool,
    }

    #[derive(Model, Default)]
    pub struct App {
        pub panel: Panel,
        pub showing: bool,
    }

    impl Panel {
        fn ordinary(&self) -> bool {
            self.width > 0.
        }
    }

    #[computed]
    impl Panel {
        pub fn badge(&self) -> String {
            format!("[{}]", self.caption())
        }
        fn caption(&self) -> String {
            if Self::enabled(self) {
                self.width.to_string()
            } else {
                "locked".into()
            }
        }
        pub fn has_width(&self) -> bool {
            self.ordinary()
        }
        pub fn title(&self) -> Text {
            Text::data(format!("Width {}", self.width))
        }
        pub fn enabled(&self) -> bool {
            !(self.disabled || self.busy)
        }
    }
}

use state::{App, Panel};

#[name(Id)]
enum Ids {
    Resize,
    Toggle,
    Reset,
    Output,
    Clear,
    Disable,
    Busy,
}

// Accept a root Panel and an App.panel. No user-written lifetime or root
// type required, even when the parent created the model in a wider scope.
#[view]
fn panel(panel: Bind<Panel>) {
    column().child(text(panel.title()).id(Ids::Output)).child(
        Button::new(Text::untranslated("Resize"))
            .id(Ids::Resize)
            .disabled(panel.disabled.or(panel.busy))
            .on_click(move |cx| cx[panel.width] += 1.0),
    )
}

#[test]
fn bound_models_automatically_narrow_and_preserve_state_across_remounts() {
    let mut app = Harness::rx(480., 320., |cx| {
        let state = cx.model(App::default());
        column()
            .child(
                Button::new(Text::untranslated("Toggle"))
                    .id(Ids::Toggle)
                    .on_click(move |cx| cx[state.showing] = !cx[state.showing]),
            )
            .child(show(state.showing.read()).then(move |_| panel(state.panel)))
            .into()
    });
    app.click(Ids::Toggle);
    assert_eq!(app.text(Ids::Output), "Width 272");
    app.click(Ids::Resize).click(Ids::Toggle);
    assert!(!app.exists(Ids::Output));
    app.click(Ids::Toggle);
    assert_eq!(app.text(Ids::Output), "Width 273");
    let mut standalone = Harness::rx(480., 320., |cx| panel(cx.model(Panel::default())));
    standalone.click(Ids::Resize);
    assert_eq!(standalone.text(Ids::Output), "Width 273");
}

#[test]
fn computed_reads_track_only_fields_actually_read() {
    let owned = Panel::default();
    assert!(owned.enabled());
    let _ = owned.title();
    let calls = Rc::new(Cell::new(0));
    let seen = calls.clone();
    let mut app = Harness::rx(480., 320., move |cx| {
        let state = cx.model(owned);
        let title = state.title();
        let enabled = state.enabled();
        let both = state.disabled.and(state.busy);
        column()
            .child(text(move |cx| {
                seen.set(seen.get() + 1);
                title(cx)
            }))
            .child(
                text(move |cx| Text::data(format!("{} {}", enabled(cx), both(cx)))).id(Ids::Output),
            )
            .child(
                Button::new(Text::untranslated("Toggle"))
                    .id(Ids::Toggle)
                    .on_click(move |cx| cx[state.busy] = !cx[state.busy]),
            )
            .child(
                Button::new(Text::untranslated("Resize"))
                    .id(Ids::Resize)
                    .on_click(move |cx| cx[state.width] += 10.0),
            )
            .into()
    });
    let initial = calls.get();
    assert!(initial > 0);
    assert_eq!(app.text(Ids::Output), "true false");
    app.click(Ids::Toggle);
    assert_eq!(app.text(Ids::Output), "false false");
    assert_eq!(calls.get(), initial);
    app.click(Ids::Resize);
    assert!(calls.get() > initial);
    assert!(app.exists("Width 282"));
}

#[test]
fn computed_chains_follow_the_active_branch_of_a_nested_model() {
    let mut owned = App::default();
    owned.panel.disabled = true;
    assert_eq!(owned.panel.badge(), "[locked]");
    assert!(owned.panel.has_width());
    let reads = Rc::new(Cell::new(0));
    let ordinary = Rc::new(Cell::new(0));
    let badge_runs = reads.clone();
    let ordinary_runs = ordinary.clone();
    let mut app = Harness::rx(480., 320., move |cx| {
        let state = cx.model(owned);
        let panel = state.panel;
        let badge = panel.badge();
        let has_width = panel.has_width();
        column()
            .child(
                text(move |cx| {
                    badge_runs.set(badge_runs.get() + 1);
                    Text::data(badge(cx))
                })
                .id(Ids::Output),
            )
            .child(text(move |cx| {
                ordinary_runs.set(ordinary_runs.get() + 1);
                Text::data(has_width(cx).to_string())
            }))
            .child(
                Button::new(Text::untranslated("Resize"))
                    .id(Ids::Resize)
                    .on_click(move |cx| cx[panel.width] += 1.),
            )
            .child(
                Button::new(Text::untranslated("Disable"))
                    .id(Ids::Disable)
                    .on_click(move |cx| cx[panel.disabled] = !cx[panel.disabled]),
            )
            .child(
                Button::new(Text::untranslated("Busy"))
                    .id(Ids::Busy)
                    .on_click(move |cx| cx[panel.busy] = !cx[panel.busy]),
            )
            .child(
                Button::new(Text::untranslated("Toggle"))
                    .id(Ids::Toggle)
                    .on_click(move |cx| cx[state.showing] = !cx[state.showing]),
            )
            .into()
    });
    let initial = (reads.get(), ordinary.get());
    assert!(initial.0 > 0 && initial.1 > 0);
    app.click(Ids::Toggle);
    assert_eq!((reads.get(), ordinary.get()), initial, "sibling field");
    app.click(Ids::Busy).click(Ids::Resize);
    assert_eq!(app.text(Ids::Output), "[locked]");
    assert_eq!(reads.get(), initial.0, "disabled skips busy and width");
    assert!(
        ordinary.get() > initial.1,
        "ordinary methods track the panel"
    );

    app.click(Ids::Disable);
    assert!(
        reads.get() > initial.0,
        "disabled changed, now following busy"
    );
    assert_eq!(app.text(Ids::Output), "[locked]");
    app.click(Ids::Busy);
    assert_eq!(app.text(Ids::Output), "[273]");
    app.click(Ids::Resize);
    assert_eq!(app.text(Ids::Output), "[274]");
    app.click(Ids::Disable);
    let locked = reads.get();
    app.click(Ids::Resize).click(Ids::Busy);
    assert_eq!(reads.get(), locked, "inactive dependencies were removed");
}

#[test]
fn guarded_conversions_call_each_other_without_expanding_recursively() {
    #[derive(Model)]
    struct Width {
        fixed_px: Option<u32>,
        preferred_em: u32,
    }

    // One measure is authoritative in each mode. Only the other converts.
    #[computed]
    impl Width {
        fn pixels(&self) -> u32 {
            self.fixed_px.unwrap_or_else(|| self.ems() * 16)
        }
        fn ems(&self) -> u32 {
            if self.fixed_px.is_some() {
                self.pixels() / 16
            } else {
                self.preferred_em
            }
        }
    }

    let width = Width {
        fixed_px: None,
        preferred_em: 12,
    };
    assert_eq!((width.pixels(), width.ems()), (192, 12));
    let mut app = Harness::rx(320., 240., move |cx| {
        let width = cx.model(width);
        let px = width.pixels();
        let em = width.ems();
        column()
            .child(
                text(move |cx| Text::data(format!("{}px / {}em", px(cx), em(cx)))).id(Ids::Output),
            )
            .child(
                Button::new(Text::untranslated("Resize"))
                    .id(Ids::Resize)
                    .on_click(move |cx| cx[width.fixed_px] = Some(256)),
            )
            .into()
    });
    assert_eq!(app.text(Ids::Output), "192px / 12em");
    app.click(Ids::Resize);
    assert_eq!(app.text(Ids::Output), "256px / 16em");
}

#[test]
fn mapped_edits_and_observation_respect_authoritative_writes() {
    let count = Rc::new(Cell::new(0));
    let seen = count.clone();
    let mut app = Harness::rx(480., 320., move |cx| {
        let state = cx.model(Panel::default());
        let half = cx.place(
            state
                .width
                .map_both(|w| w / 2., |w| w * 2.)
                .observed(move |_, _| seen.set(seen.get() + 1)),
        );
        let visible = cx.place(state.disabled.inverted());
        let selection = cx.place(state.width.optional());
        column()
            .child(
                Button::new(Text::untranslated("Resize"))
                    .id(Ids::Resize)
                    .on_click(move |cx| {
                        cx[half] += 2.;
                        cx[visible] = false;
                    }),
            )
            .child(
                Button::new(Text::untranslated("Clear"))
                    .id(Ids::Clear)
                    .on_click(move |cx| cx[selection] = None),
            )
            .child(
                Button::new(Text::untranslated("Reset"))
                    .id(Ids::Reset)
                    .on_click(move |cx| {
                        cx[state.width] = 260.;
                        cx[state.disabled] = false;
                    }),
            )
            .child(
                text(move |cx| {
                    Text::data(format!(
                        "{} {} {} {:?}",
                        cx[state.width], cx[half], cx[state.disabled], cx[selection]
                    ))
                })
                .id(Ids::Output),
            )
            .into()
    });
    app.click(Ids::Resize);
    assert_eq!(app.text(Ids::Output), "276 138 true Some(276.0)");
    assert_eq!(count.get(), 1);
    app.click(Ids::Clear);
    assert_eq!(app.text(Ids::Output), "276 138 true Some(276.0)");
    app.click(Ids::Reset);
    assert_eq!(app.text(Ids::Output), "260 130 false Some(260.0)");
    assert_eq!(count.get(), 1);
}

#[test]
fn view_does_not_rewrite_an_unrelated_qualified_bind() {
    mod protocol {
        pub struct Bind<T>(pub T);
    }
    #[view]
    fn echo(packet: protocol::Bind<String>) {
        label(Text::data(packet.0))
    }
    let app = Harness::rx(200., 100., |_| echo(protocol::Bind("ok".to_owned())));
    assert!(app.exists("ok"));
}
