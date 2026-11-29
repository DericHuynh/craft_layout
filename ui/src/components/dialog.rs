//! Modal overlays, after GPUI-Kit's `Dialog`, `AlertDialog` and `Sheet`:
//! a backdrop over the window and a panel on it. While one is open, focus
//! is inside it and Tab cycles through it; when it closes, focus goes back
//! to what had it.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::button::Button;
use super::common::styled_component;
use super::icon::IconName;
use crate::a11y::Role;
use crate::reactive::{Scope, Signal};
use crate::style::{StyleRefinement, Styled, StyledExt, px, rgba};
use crate::theme::colors;
use crate::view::{FluentBuilder, InteractiveElement, IntoText, IntoView, ParentElement, Text, TextSource, View, div, h_flex, portal, scoped, show, text, v_flex};
use alloc::boxed::Box;

/// Why a modal is asked to close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason {
    /// Escape.
    Escape,
    /// A press on the backdrop.
    Backdrop,
    /// The close button in the corner.
    CloseButton,
    /// Cancel or OK, in an alert dialog.
    Action,
}

type Content<'a> = Box<dyn for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a>;
type CloseRequest<'a> = Box<dyn Fn(CloseReason) -> bool + 'a>;

/// What every modal has.
struct Modal<'a> {
    id: Text<'a>,
    open: &'a Signal<bool>,
    title: Option<TextSource<'a>>,
    description: Option<TextSource<'a>>,
    content: Option<Content<'a>>,
    footer: Option<Content<'a>>,
    closable: bool,
    overlay_closable: bool,
    on_close_request: Option<CloseRequest<'a>>,
    alert: Option<AlertActions<'a>>,
}

/// An alert dialog's buttons.
struct AlertActions<'a> {
    ok_text: Text<'a>,
    cancel_text: Option<Text<'a>>,
    danger: bool,
    on_ok: Option<Box<dyn Fn() -> bool + 'a>>,
    on_cancel: Option<Box<dyn Fn() + 'a>>,
}

impl<'a> Modal<'a> {
    fn new(id: Text<'a>, open: &'a Signal<bool>) -> Self {
        Self { id, open, title: None, description: None, content: None, footer: None, closable: true, overlay_closable: true, on_close_request: None, alert: None }
    }

    /// Cancel and OK, for an alert dialog.
    fn alert_buttons<'b>(&'b self, actions: &'b AlertActions<'a>) -> View<'b> {
        let (id, open) = (&*self.id, self.open);
        h_flex()
            .gap_2()
            .when_some(actions.cancel_text.as_deref(), |row, cancel| {
                row.child(Button::new(alloc::format!("{id}-cancel")).outline().label(cancel).on_click(move |_| {
                    if let Some(on_cancel) = &actions.on_cancel {
                        on_cancel();
                    }
                    open.set(false);
                }))
            })
            .child({
                let ok = Button::new(alloc::format!("{id}-ok")).label(&*actions.ok_text).on_click(move |_| {
                    if actions.on_ok.as_ref().is_none_or(|on_ok| on_ok()) {
                        open.set(false);
                    }
                });
                if actions.danger { ok.danger() } else { ok.primary() }
            })
            .into_view()
    }

    /// Ask to close: the request handler may refuse.
    fn request_close(&self, reason: CloseReason) {
        let allowed = match reason {
            CloseReason::Backdrop if !self.overlay_closable => false,
            CloseReason::Escape | CloseReason::CloseButton if !self.closable => false,
            _ => true,
        };
        if allowed && self.on_close_request.as_ref().is_none_or(|request| request(reason)) {
            self.open.set(false);
        }
    }
}

/// Where a modal's panel sits.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Seat {
    /// Centered across, near the top.
    Dialog { width: f32, top: Option<f32> },
    /// Against an edge, full length.
    Sheet(Placement, f32),
}

/// Which edge a sheet comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Placement {
    Left,
    #[default]
    Right,
    Top,
    Bottom,
}

/// The backdrop and panel, in the overlay layer while `open`.
fn modal_view<'a>(modal: Modal<'a>, role: Role, seat: Seat, style: StyleRefinement) -> View<'a> {
    scoped(move |cx| {
        let modal = cx.alloc(modal);
        let style = cx.alloc(style);
        show(
            move || modal.open.get(),
            move |inner| {
                let inner = inner.nest(cx);
                let header = v_flex()
                    .gap_1p5()
                    .when(modal.closable, |header| header.pr_6())
                    .when_some(modal.title.as_ref(), |header, title| header.child(text(title.borrow()).text_lg().font_semibold().line_height(px(24.0))))
                    .when_some(modal.description.as_ref(), |header, description| header.child(text(description.borrow()).text_sm().text_color(colors().muted_foreground)));
                let panel = v_flex()
                    .id(&*modal.id)
                    .role(role)
                    // Named by its title.
                    .when_some(modal.title.as_ref().and_then(TextSource::as_fixed), |panel, title| panel.aria_label(title))
                    .absolute()
                    .gap_4()
                    .p_6()
                    .bg(colors().background)
                    .text_color(colors().foreground)
                    .border_1()
                    .border_color(colors().border)
                    .shadow_lg()
                    .map(|panel| match seat {
                        Seat::Dialog { width, top } => panel
                            .rounded_lg()
                            .w(px(width))
                            .max_w(crate::style::relative(0.92))
                            .max_h(crate::style::relative(0.9))
                            .left(crate::style::relative(0.5))
                            .ml(px(-width / 2.0))
                            .when_some(top, |panel, top| panel.top(px(top)))
                            .when(top.is_none(), |panel| panel.top(crate::style::relative(0.5)).translate_center_y())
                            .translate_center_x(),
                        Seat::Sheet(edge, size) => match edge {
                            Placement::Left => panel.top_0().bottom_0().left_0().w(px(size)),
                            Placement::Right => panel.top_0().bottom_0().right_0().w(px(size)),
                            Placement::Top => panel.left_0().right_0().top_0().h(px(size)),
                            Placement::Bottom => panel.left_0().right_0().bottom_0().h(px(size)),
                        },
                    })
                    .child(header)
                    .when_some(modal.content.as_ref(), |panel, content| {
                        // A sheet's body takes the height between header and
                        // footer; a dialog's is its content's.
                        let body = div().text_sm().child(content(inner));
                        panel.child(if matches!(seat, Seat::Sheet(..)) { body.flex_1().min_h_0() } else { body })
                    })
                    .when_some(modal.footer.as_ref(), |panel, footer| panel.child(h_flex().justify_end().gap_2().child(footer(inner))))
                    .when_some(modal.alert.as_ref(), |panel, actions| panel.child(h_flex().justify_end().child(modal.alert_buttons(actions))))
                    .when(modal.closable, |panel| {
                        panel.child(
                            div()
                                .absolute()
                                .top(px(12.0))
                                .right(px(12.0))
                                .child(Button::new(alloc::format!("{}-close", modal.id)).ghost().compact().icon(IconName::Close).tooltip("Close").on_click(move |_| modal.request_close(CloseReason::CloseButton))),
                        )
                    })
                    .refine_style(style);
                portal(
                    div()
                        .modal()
                        .absolute()
                        .inset_0()
                        .on_dismiss(move || modal.request_close(CloseReason::Escape))
                        .child(div().absolute().inset_0().bg(rgba(0x0000_0080)).on_click(move |_| modal.request_close(CloseReason::Backdrop)))
                        .child(panel),
                )
                .into_view()
            },
        )
        .into_view()
    })
}

macro_rules! modal_builders {
    ($ty:ident) => {
        impl<'a> $ty<'a> {
            pub fn title(mut self, title: impl IntoText<'a>) -> Self {
                self.modal.title = Some(title.into_text());
                self
            }

            pub fn description(mut self, description: impl IntoText<'a>) -> Self {
                self.modal.description = Some(description.into_text());
                self
            }

            /// The body, made each time it opens.
            pub fn content(mut self, content: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) -> Self {
                self.modal.content = Some(Box::new(content));
                self
            }

            /// Called when the user asks to close it (Escape, the backdrop,
            /// the close button); it closes if this returns true.
            pub fn on_close_request(mut self, request: impl Fn(CloseReason) -> bool + 'a) -> Self {
                self.modal.on_close_request = Some(Box::new(request));
                self
            }

            /// Whether a press on the backdrop closes it.
            pub fn overlay_closable(mut self, closable: bool) -> Self {
                self.modal.overlay_closable = closable;
                self
            }
        }

        styled_component!($ty<'_>);
    };
}

/// A dialog, as GPUI-Kit's `Dialog`: shown while `open` is true.
pub struct Dialog<'a> {
    modal: Modal<'a>,
    width: f32,
    top: Option<f32>,
    style: StyleRefinement,
}

modal_builders!(Dialog);

impl<'a> Dialog<'a> {
    pub fn new(id: impl Into<Text<'a>>, open: &'a Signal<bool>) -> Self {
        Self { modal: Modal::new(id.into(), open), width: 480.0, top: Some(96.0), style: StyleRefinement::default() }
    }

    /// Buttons along the bottom, made each time it opens.
    pub fn footer(mut self, footer: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) -> Self {
        self.modal.footer = Some(Box::new(footer));
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Centered vertically rather than near the top.
    pub fn centered(mut self) -> Self {
        self.top = None;
        self
    }

    /// Whether Escape and the close button close it.
    pub fn closable(mut self, closable: bool) -> Self {
        self.modal.closable = closable;
        self
    }
}

impl<'a> IntoView<'a> for Dialog<'a> {
    fn into_view(self) -> View<'a> {
        modal_view(self.modal, Role::Dialog, Seat::Dialog { width: self.width, top: self.top }, self.style)
    }
}

/// A question that needs an answer, as GPUI-Kit's `AlertDialog`: Cancel
/// and OK, and no closing by the backdrop.
pub struct AlertDialog<'a> {
    modal: Modal<'a>,
    ok_text: Text<'a>,
    cancel_text: Option<Text<'a>>,
    danger: bool,
    on_ok: Option<Box<dyn Fn() -> bool + 'a>>,
    on_cancel: Option<Box<dyn Fn() + 'a>>,
    style: StyleRefinement,
}

modal_builders!(AlertDialog);

impl<'a> AlertDialog<'a> {
    pub fn new(id: impl Into<Text<'a>>, open: &'a Signal<bool>) -> Self {
        let mut modal = Modal::new(id.into(), open);
        modal.overlay_closable = false;
        modal.closable = false;
        Self { modal, ok_text: Text::from("OK"), cancel_text: Some(Text::from("Cancel")), danger: false, on_ok: None, on_cancel: None, style: StyleRefinement::default() }
    }

    pub fn ok_text(mut self, text: impl Into<Text<'a>>) -> Self {
        self.ok_text = text.into();
        self
    }

    /// The cancel button's text; `None` for no cancel button.
    pub fn cancel_text(mut self, text: Option<Text<'a>>) -> Self {
        self.cancel_text = text;
        self
    }

    /// OK does something destructive.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// Called on OK; the dialog closes if it returns true.
    pub fn on_ok(mut self, on_ok: impl Fn() -> bool + 'a) -> Self {
        self.on_ok = Some(Box::new(on_ok));
        self
    }

    pub fn on_cancel(mut self, on_cancel: impl Fn() + 'a) -> Self {
        self.on_cancel = Some(Box::new(on_cancel));
        self
    }

    /// Whether Escape cancels it.
    pub fn keyboard(mut self, escape_cancels: bool) -> Self {
        self.modal.closable = escape_cancels;
        self
    }
}

impl<'a> IntoView<'a> for AlertDialog<'a> {
    fn into_view(self) -> View<'a> {
        let AlertDialog { mut modal, ok_text, cancel_text, danger, on_ok, on_cancel, style } = self;
        modal.alert = Some(AlertActions { ok_text, cancel_text, danger, on_ok, on_cancel });
        modal_view(modal, Role::AlertDialog, Seat::Dialog { width: 420.0, top: None }, style)
    }
}

/// A panel from an edge of the window, as GPUI-Kit's `Sheet`.
pub struct Sheet<'a> {
    modal: Modal<'a>,
    placement: Placement,
    size: f32,
    style: StyleRefinement,
}

modal_builders!(Sheet);

impl<'a> Sheet<'a> {
    pub fn new(id: impl Into<Text<'a>>, open: &'a Signal<bool>) -> Self {
        Self { modal: Modal::new(id.into(), open), placement: Placement::Right, size: 380.0, style: StyleRefinement::default() }
    }

    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// Its width (from the left or right) or height (from the top or
    /// bottom).
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn footer(mut self, footer: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) -> Self {
        self.modal.footer = Some(Box::new(footer));
        self
    }
}

impl<'a> IntoView<'a> for Sheet<'a> {
    fn into_view(self) -> View<'a> {
        modal_view(self.modal, Role::Dialog, Seat::Sheet(self.placement, self.size), self.style)
    }
}
