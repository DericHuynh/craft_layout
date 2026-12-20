use super::{IntoView, View, div};
use crate::style::{StyleRefinement, Styled};
use crate::a11y::Role;
use crate::components::IconName;
use crate::platform::{WindowControls, WindowOp};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::vec::Vec;

/// Its height.
const HEIGHT: f32 = 34.0;
/// Two presses at most this far apart (ms) are a double press.
const DOUBLE: f64 = 500.0;

/// A window's title bar.
///
/// A window's own title bar, after the kit's `TitleBar`: for a window
/// without the system's frame. Dragging it moves the window and a double
/// press maximizes or restores it; its minimize, maximize (restore while
/// maximized) and close buttons are drawn where the system draws none
/// (`platform::window_controls`), and on macOS it leaves room at its start
/// for the system's. What it holds (a title, tabs, a search) sits between.
///
/// The window does what it is asked through the host
/// (`platform::window`); close asks the app's close hooks first.
pub struct TitleBar<'b> {
    metadata: crate::rx::Metadata,
    children: Vec<View<'b>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for TitleBar<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> TitleBar<'b> {
    /// An empty title bar.
    pub fn new() -> Self { TitleBar { metadata: Default::default(), children: Vec::new(), id: None, style: StyleRefinement::default() } }
    /// Something in it: a title, tabs, a search field.
    pub fn child(mut self, view: impl IntoView<'b>) -> Self { self.children.push(view.into_view()); self }
}

impl Default for TitleBar<'_> {
    fn default() -> Self { TitleBar::new() }
}

accessible!(TitleBar, metadata);

impl<'b> crate::rx::Component<'b> for TitleBar<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let TitleBar { metadata, children, id, style } = self;
        let root = {
            let colors = crate::theme::colors();
            let controls = crate::platform::window_controls();
            let last_press = cx.input(f64::NEG_INFINITY);
            let mut root = crate::rx::row().items_center().h(crate::style::px(HEIGHT)).bg(colors.title_bar)
                .border_b_1().border_color(crate::style::Sides::ALL, colors.title_bar_border)
                // A press on the bar itself, not on what it holds: a double
                // press maximizes, a single one starts moving the window.
                .on(crate::rx::MouseDown(crate::events::MouseButton::Left), move |cx, _| {
                    let now = crate::tasks::now();
                    if now - cx[last_press] <= DOUBLE {
                        cx[last_press] = f64::NEG_INFINITY;
                        crate::platform::window(WindowOp::ToggleMaximize);
                    } else {
                        cx[last_press] = now;
                        crate::platform::window(WindowOp::Move);
                    }
                });
            root = match controls {
                WindowControls::System { inset } => root.pl(crate::style::px(inset)),
                _ => root.pl_3(),
            };
            let mut middle = crate::rx::row().items_center().gap_2().min_w_0();
            for child in children {
                // What it holds takes its own presses: they neither move nor
                // maximize the window.
                middle = middle.child(div().on(crate::rx::MouseDown(crate::events::MouseButton::Left), |_, event| event.stop_propagation()).child(child));
            }
            root = root.child(middle.flex_1());
            if controls == WindowControls::Drawn {
                let maximized = move |cx: &super::Ctx<'b>| crate::env::get(cx, crate::env::Maximized);
                root = root
                    .child(control(WindowOp::Minimize, IconName::Minimize, crate::strings::KitMessage::Minimize))
                    .child(crate::rx::show(maximized)
                        .then(|_| control(WindowOp::ToggleMaximize, IconName::Copy, crate::strings::KitMessage::Restore).into())
                        .otherwise(|_| control(WindowOp::ToggleMaximize, IconName::Square, crate::strings::KitMessage::Maximize).into()))
                    .child(control(WindowOp::Close, IconName::Close, crate::strings::KitMessage::CloseWindow));
            }
            root.id = id;
            metadata.apply(root)
        };
        super::restyle(root.into(), style)
    }
}

/// A window button: what it does, its icon, its name. Close turns red
/// under the pointer, as the system's does.
fn control<'c>(op: WindowOp, icon: IconName, name: crate::strings::KitMessage) -> crate::rx::Element<'c> {
    let colors = crate::theme::colors();
    let (hover_bg, hover_fg) = if op == WindowOp::Close { (crate::style::Color::from(crate::style::rgb(0xe81123)), crate::style::Color::from(crate::style::rgb(0xffffff))) } else { (colors.secondary_hover, colors.foreground) };
    crate::rx::row().items_center().justify_center().w(crate::style::px(46.0)).h(crate::style::px(HEIGHT))
        .role(Role::Button).aria_label(name).focusable().cursor_pointer()
        .text_color(colors.muted_foreground)
        .when(crate::a11y::State::Hover, move |s| s.bg(hover_bg).text_color(hover_fg))
        // Its press is its own: it does not move the window.
        .on(crate::rx::MouseDown(crate::events::MouseButton::Left), |_, event| event.stop_propagation())
        .on(crate::rx::Click, move |_, _| crate::platform::window(op))
        .child(crate::rx::icon(icon))
}


controls! {
    { TitleBar => id: id }
}
