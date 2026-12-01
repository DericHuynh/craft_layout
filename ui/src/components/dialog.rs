//! Modal overlays, after GPUI-Kit's `Dialog`, `AlertDialog` and `Sheet`:
//! a backdrop over the window and a panel on it. While one is open, focus
//! is inside it and Tab cycles through it; when it closes, focus goes back
//! to what had it.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::name::Part;
use super::common::identified_component;
use super::button::Button;
use crate::name::IdSpec;
use super::common::styled_component;
use super::icon::IconName;
use crate::a11y::Role;
use crate::reactive::Scope;
use crate::style::{StyleRefinement, Styled, StyledExt, px, rgba};
use crate::theme::colors;
use crate::model::{Bound, IntoModel, Model};
use crate::motion::Motion;
use crate::view::{FluentBuilder, InteractiveElement, IntoText, IntoView, ParentElement, Text, TextSource, View, portal, presence, scoped, text};
use alloc::boxed::Box;

crate::open_enum! {
/// Why a modal is asked to close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason in close_reason_views {
    /// Escape.
    Escape,
    /// A press on the backdrop.
    Backdrop,
    /// The close button in the corner.
    CloseButton,
    /// Cancel or OK, in an alert dialog.
    Action,
}
}

type Content<'a> = Box<dyn for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a>;
type CloseRequest<'a> = Box<dyn Fn(CloseReason) -> bool + 'a>;

crate::open_enum! {
/// How a dialog comes in and goes out, as GPUI-Kit's `DialogEntrance`.
/// Closing plays it backwards; reduced motion shows every one at rest, and
/// [`DialogEntrance::None`] opens and closes in a single frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DialogEntrance in dialog_entrance_views {
    /// Slide down from the window top while fading in.
    #[default]
    SlideDown,
    /// Fade in at the final position.
    Fade,
    /// Fade in while settling from just above the final position (the
    /// theme's short motion distance).
    FadeSlide,
    /// Show at once.
    None,
}
}

impl DialogEntrance {
    /// The duration token it moves over.
    fn motion(self) -> Motion {
        match self {
            DialogEntrance::SlideDown => Motion::Dialog,
            DialogEntrance::Fade | DialogEntrance::FadeSlide => Motion::Normal,
            DialogEntrance::None => Motion::Instant,
        }
    }
}

/// What every modal has.
struct Modal<'a> {
    id: Option<IdSpec>,
    entrance: DialogEntrance,
    /// Taken when it mounts (see `modal_view`).
    open: Option<Model<'a, bool>>,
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
    /// `None`: "OK" in the active strings.
    ok_text: Option<Text<'a>>,
    /// The outer `None`: "Cancel" in the active strings; the inner: no
    /// cancel button.
    cancel_text: Option<Option<Text<'a>>>,
    danger: bool,
    on_ok: Option<Box<dyn Fn() -> bool + 'a>>,
    on_cancel: Option<Box<dyn Fn() + 'a>>,
}

impl<'a> Modal<'a> {
    fn new(open: Model<'a, bool>) -> Self {
        Self { id: None, entrance: DialogEntrance::default(), open: Some(open), title: None, description: None, content: None, footer: None, closable: true, overlay_closable: true, on_close_request: None, alert: None }
    }

    /// Cancel and OK, for an alert dialog.
    fn alert_buttons<'b>(&'b self, actions: &'b AlertActions<'a>, open: &'b Bound<'b, bool>) -> View<'b> {
        row().items_center()
            .gap_2()
            .when(!matches!(actions.cancel_text, Some(None)), |row| {
                let cancel = match &actions.cancel_text {
                    Some(Some(text)) => crate::view::TextSource::fixed(&**text),
                    _ => crate::view::msg(crate::strings::KitMessage::Cancel),
                };
                row.child(Button::new().part(Part::Cancel).outline().label(cancel).on_click(move |_| {
                    if let Some(on_cancel) = &actions.on_cancel {
                        on_cancel();
                    }
                    open.set(false);
                }))
            })
            .child({
                let ok = Button::new().part(Part::Ok).label(match &actions.ok_text {
                    Some(text) => crate::view::TextSource::fixed(&**text),
                    None => crate::view::msg(crate::strings::KitMessage::Ok),
                }).on_click(move |_| {
                    if actions.on_ok.as_ref().is_none_or(|on_ok| on_ok()) {
                        open.set(false);
                    }
                });
                if actions.danger { ok.danger() } else { ok.primary() }
            })
            .into_view()
    }

    /// Ask to close: the request handler may refuse.
    fn request_close(&self, open: &Bound<'_, bool>, reason: CloseReason) {
        let allowed = match reason {
            CloseReason::Backdrop if !self.overlay_closable => false,
            CloseReason::Escape | CloseReason::CloseButton if !self.closable => false,
            _ => true,
        };
        if allowed && self.on_close_request.as_ref().is_none_or(|request| request(reason)) {
            // An alert's Escape is its Cancel.
            if reason == CloseReason::Escape
                && let Some(on_cancel) = self.alert.as_ref().and_then(|alert| alert.on_cancel.as_ref())
            {
                on_cancel();
            }
            open.set(false);
        }
    }
}

/// Where a modal's panel sits.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Seat {
    /// Centered across, near the top.
    Dialog { width: f32, top: Option<f32> },
    /// Against an edge, full length.
    Sheet(Edge, f32),
}

crate::open_enum! {
/// Which edge a sheet comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Edge in edge_views {
    Left,
    #[default]
    Right,
    Top,
    Bottom,
}
}

/// The backdrop and panel, in the overlay layer while `open`.
fn modal_view<'a>(modal: Modal<'a>, role: Role, seat: Seat, style: StyleRefinement) -> View<'a> {
    scoped(move |cx| {
        let mut modal = modal;
        let open: &Bound<'_, bool> = cx.alloc(modal.open.take().unwrap_or_else(|| Model::local(false)).mount(cx));
        let modal = cx.alloc(modal);
        let style = cx.alloc(style);
        let entrance = modal.entrance;
        // A sheet slides from its edge; a dialog as its entrance says.
        let motion = match seat {
            Seat::Sheet(..) if entrance != DialogEntrance::None => Motion::Dialog,
            _ => entrance.motion(),
        };
        presence(
            move || open.get(),
            motion,
            move |inner, shown| {
                let inner = inner.nest(cx);
                // How far it still has to travel: 1 out, 0 in.
                let away = move || 1.0 - shown.progress();
                let distance = crate::theme::theme().motion.distance_short;
                let header = column()
                    .gap_1p5()
                    .when(modal.closable, |header| header.pr_6())
                    .when_some(modal.title.as_ref(), |header, title| header.child(text(title.borrow()).text_lg().font_semibold().line_height(px(24.0))))
                    .when_some(modal.description.as_ref(), |header, description| header.child(text(description.borrow()).text_sm().text_color(colors().muted_foreground)));
                let panel = column()
                    .id_spec(modal.id)
                    .role(role)
                    // Named by its title.
                    .when_some(modal.title.as_ref().and_then(TextSource::as_fixed), |panel, title| panel.aria_label(title))
                    .gap_4()
                    .p_6()
                    .look(&crate::recipe::ambient_look::<crate::looks::Surface>(&match seat {
                        Seat::Dialog { .. } => crate::looks::SurfaceKind::Dialog,
                        Seat::Sheet(..) => crate::looks::SurfaceKind::Sheet,
                    }))
                    .map(|panel| match seat {
                        Seat::Dialog { width, .. } => panel.w(px(width)).max_w(crate::style::relative(0.92)).max_h(crate::style::relative(0.9)),
                        Seat::Sheet(Edge::Left | Edge::Right, size) => panel.w(px(size)),
                        Seat::Sheet(Edge::Top | Edge::Bottom, size) => panel.h(px(size)),
                    })
                    .child(header)
                    .when_some(modal.content.as_ref(), |panel, content| {
                        // A sheet's body takes the height between header and
                        // footer; a dialog's is its content's.
                        let body = column().text_sm().child(content(inner));
                        if matches!(seat, Seat::Sheet(..)) { panel.item(body.min_h_0(), |it| it.flex_1()) } else { panel.child(body) }
                    })
                    .when_some(modal.footer.as_ref(), |panel, footer| panel.child(row().items_center().justify_end().gap_2().child(footer(inner))))
                    .when_some(modal.alert.as_ref(), |panel, actions| panel.child(row().items_center().justify_end().child(modal.alert_buttons(actions, open))))
                    .when(modal.closable, |panel| {
                        panel.overlay(
                            column()
                                .child(Button::new().part(Part::Close).ghost().compact().icon(IconName::Close).tooltip(crate::view::msg(crate::strings::KitMessage::Close)).on_click(move |_| modal.request_close(open, CloseReason::CloseButton))), |at| at.top(px(12.0)).right(px(12.0)))
                    })
                    .refine_style(style)
                    // The entrance, played backwards on the way out.
                    .reactive(move |s| if entrance == DialogEntrance::None { s } else { s.opacity(1.0 - away()) });
                portal(
                    column()
                        .modal()
                        // Leaving: no input, focus or reading, and focus goes
                        // back to the opener at once.
                        .inert(move || shown.leaving())
                        .size_full()
                        .on_dismiss(move || modal.request_close(open, CloseReason::Escape))
                        .overlay(column().bg(rgba(0x0000_0080)).reactive(move |s| s.opacity(shown.progress())).on_click(move |_| modal.request_close(open, CloseReason::Backdrop)), |at| at.inset_0())
                        // The panel's seat: centered (or at its top), or against an edge.
                        .overlay(panel, |at| match seat {
                            Seat::Dialog { top, .. } => at
                                .left(crate::style::relative(0.5))
                                .translate_center_x()
                                .when_some(top, |at, top| at.top(px(top)))
                                .when(top.is_none(), |at| at.top(crate::style::relative(0.5)).translate_center_y()),
                            Seat::Sheet(Edge::Left, _) => at.top_0().bottom_0().left_0(),
                            Seat::Sheet(Edge::Right, _) => at.top_0().bottom_0().right_0(),
                            Seat::Sheet(Edge::Top, _) => at.left_0().right_0().top_0(),
                            Seat::Sheet(Edge::Bottom, _) => at.left_0().right_0().bottom_0(),
                        }
                        // The entrance moves the panel from its seat: a dialog
                        // placed at a top from above it (a centered one only
                        // fades), a sheet from beyond its edge.
                        .reactive(move |at| {
                            let away = away();
                            match seat {
                                Seat::Dialog { top: Some(top), .. } => match entrance {
                                    // From the window top down to its place.
                                    DialogEntrance::SlideDown => at.top(px(top * (1.0 - away))),
                                    DialogEntrance::FadeSlide => at.top(px(top - distance.min(top) * away)),
                                    _ => at,
                                },
                                Seat::Dialog { top: None, .. } => at,
                                Seat::Sheet(edge, size) if entrance != DialogEntrance::None => match edge {
                                    Edge::Left => at.left(px(-size * away)),
                                    Edge::Right => at.right(px(-size * away)),
                                    Edge::Top => at.top(px(-size * away)),
                                    Edge::Bottom => at.bottom(px(-size * away)),
                                },
                                Seat::Sheet(..) => at,
                            }
                        })),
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

            /// How it comes in and goes out; [`DialogEntrance::SlideDown`]
            /// by default.
            pub fn entrance(mut self, entrance: DialogEntrance) -> Self {
                self.modal.entrance = entrance;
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
        identified_component!($ty<'_> => modal.id);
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
    /// A dialog shown while `open`: a signal it closes, a store field,
    /// `controlled(…)` (it asks to close), or read-only.
    pub fn new(open: impl IntoModel<'a, bool>) -> Self {
        Self { modal: Modal::new(open.into_model()), width: 480.0, top: Some(96.0), style: StyleRefinement::default() }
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
/// and OK, and no closing by the backdrop. Escape cancels it, as WAI-ARIA's
/// alert dialog pattern and Radix's do: it runs `on_cancel` and closes, as
/// the Cancel button does (`keyboard(false)` turns that off).
pub struct AlertDialog<'a> {
    modal: Modal<'a>,
    ok_text: Option<Text<'a>>,
    cancel_text: Option<Option<Text<'a>>>,
    danger: bool,
    on_ok: Option<Box<dyn Fn() -> bool + 'a>>,
    on_cancel: Option<Box<dyn Fn() + 'a>>,
    style: StyleRefinement,
}

modal_builders!(AlertDialog);

impl<'a> AlertDialog<'a> {
    pub fn new(open: impl IntoModel<'a, bool>) -> Self {
        let mut modal = Modal::new(open.into_model());
        modal.overlay_closable = false;
        Self { modal, ok_text: None, cancel_text: None, danger: false, on_ok: None, on_cancel: None, style: StyleRefinement::default() }
    }

    pub fn ok_text(mut self, text: impl Into<Text<'a>>) -> Self {
        self.ok_text = Some(text.into());
        self
    }

    /// The cancel button's text; `None` for no cancel button.
    pub fn cancel_text(mut self, text: Option<Text<'a>>) -> Self {
        self.cancel_text = Some(text);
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
    edge: Edge,
    size: f32,
    style: StyleRefinement,
}

modal_builders!(Sheet);

impl<'a> Sheet<'a> {
    pub fn new(open: impl IntoModel<'a, bool>) -> Self {
        Self { modal: Modal::new(open.into_model()), edge: Edge::Right, size: 380.0, style: StyleRefinement::default() }
    }

    pub fn edge(mut self, edge: Edge) -> Self {
        self.edge = edge;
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
        modal_view(self.modal, Role::Dialog, Seat::Sheet(self.edge, self.size), self.style)
    }
}
