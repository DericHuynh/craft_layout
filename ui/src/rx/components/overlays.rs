//! Overlays: popovers, dialogs, sheets, hover cards, alert dialogs, toasts.

#[allow(unused_imports)]
#[allow(unused_imports)]
use super::{Control, Disable};
use super::*;
#[allow(unused_imports)]
use crate::rx::{IntoView, Sub};
use crate::rx::{Input};

/// A trigger that opens content anchored next to it in the overlay layer,
/// after the kit's `Popover`. The content is built in its own scope while
/// open; it closes on a press outside it or Escape. Pass `open` to open it
/// from elsewhere.
pub struct Popover<'b> {
    metadata: crate::rx::Metadata,
    trigger: Option<View<'b>>,
    content: Option<Box<dyn for<'c> Fn(&mut crate::rx::Sub<'c, 'b>) -> View<'c> + 'b>>,
    placement: crate::graph::Placement,
    /// The space between it and its trigger.
    offset: f32,
    open: super::Binding<'b, bool>,
    /// It holds a dialog: named, focus goes in, Dismiss buttons at its ends.
    dialog: bool,
    /// Its name, over its trigger's words.
    label: Option<crate::rx::Text>,
    labelled_by: Option<Input<'b, Option<crate::view::ElementRef>>>,
    /// Its Dismiss buttons' name, or the element naming them.
    dismiss_label: Option<crate::rx::Text>,
    dismiss_labelled_by: Option<crate::name::NameId>,
    restore_callback: Option<crate::focus::RestoreCallback>,
    outside_press: Option<OutsidePress<'b>>,
    isolate_accessibility: bool,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

type OutsidePress<'b> = Box<dyn Fn(&Ctx<'b>, Option<crate::view::ElementRef>) -> bool + 'b>;

impl Styled for Popover<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Popover<'b> {
    /// A popover with no trigger or content yet, below its trigger's start
    /// edge.
    pub fn new() -> Self { Popover { metadata: Default::default(), trigger: None, content: None, placement: crate::graph::Placement::BottomStart, offset: 4.0, open: super::Binding::own(false), dialog: false, label: None, labelled_by: None, dismiss_label: None, dismiss_labelled_by: None, restore_callback: None, outside_press: None, isolate_accessibility: false, id: None, style: StyleRefinement::default() } }
    /// It holds a dialog (React Aria's `Popover` with a `Dialog`): a dialog
    /// named by its trigger's words (or [`label`](Self::label)); focus goes
    /// into it as it opens and back to the trigger as it closes; a hidden
    /// Dismiss button at its start and end closes it for screen-reader
    /// users.
    pub fn dialog(mut self) -> Self { self.dialog = true; self }
    /// Only expose this popover to assistive technology while focus is inside it.
    /// A popover that is also a dialog starts with focus on the dialog.
    pub fn isolate_accessibility(mut self) -> Self { self.isolate_accessibility = true; self }
    /// Choose where focus goes when this popover's dialog closes.
    pub fn restore_focus_with(mut self, choose: impl Fn(crate::focus::RestoreContext) -> crate::focus::Restore + 'static) -> Self {
        self.restore_callback = Some(Rc::new(choose));
        self
    }
    /// Decide whether a primary press outside the popover dismisses it.
    /// Receives the hit element, or `None` when nothing was hit.
    pub fn should_close_on_outside_press(mut self, should_close: impl Fn(&Ctx<'b>, Option<crate::view::ElementRef>) -> bool + 'b) -> Self {
        self.outside_press = Some(Box::new(should_close));
        self
    }
    /// Its name, in place of its trigger's words.
    pub fn label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.label = Some(text.into()); self }
    /// Its dialog is named by the referenced visible heading.
    pub fn labelled_by_ref(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.labelled_by = Some(target);
        self
    }
    /// Its Dismiss buttons' name (the kit's "Dismiss" by default).
    pub fn dismiss_label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.dismiss_label = Some(text.into()); self }
    /// Its Dismiss buttons named first by the words of the element with id
    /// `key`, then by their own name.
    pub fn dismiss_labelled_by(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.dismiss_labelled_by = Some(crate::name::intern(&key)); self }
    /// What opens it when pressed.
    pub fn trigger(mut self, trigger: impl crate::rx::IntoView<'b>) -> Self { self.trigger = Some(trigger.into_view()); self }
    /// What it shows while open, built in its own scope.
    pub fn content(mut self, content: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>) -> View<'c> + 'b) -> Self { self.content = Some(Box::new(content)); self }
    /// Like [`content`](Self::content), returning an element directly.
    pub fn content_element(self, build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> Element<'c> + 'b) -> Self {
        self.content(move |cx| build(cx).into_view())
    }
    /// Where it sits against its trigger (below, start-aligned by default).
    pub fn placement(mut self, placement: crate::graph::Placement) -> Self { self.placement = placement; self }
    /// How far it sits from its trigger (4 pixels by default).
    pub fn offset(mut self, offset: crate::style::Px) -> Self { self.offset = offset.0; self }
    /// Whether it is open, in a cell the app also writes.
    pub fn open(self, open: impl super::IntoBinding<'b, bool>) -> Self { super::Changes::with_value(self, open) }
}

impl Default for Popover<'_> {
    fn default() -> Self { Self::new() }
}

accessible!(Popover, metadata);

impl<'b> crate::rx::Component<'b> for Popover<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Popover { metadata, trigger, content, placement, offset, open, dialog, label, labelled_by, dismiss_label, dismiss_labelled_by, restore_callback, outside_press, isolate_accessibility, id, style } = self;
        let (label, dismiss_label) = (cx.alloc(label), cx.alloc(dismiss_label.unwrap_or_else(|| crate::strings::KitMessage::Dismiss.into())));
        let open = cx.place(open);
        // The press that closed it from outside: ending on the trigger,
        // it does not open it again.
        let dismissed_by = cx.input(None::<u64>);
        let (anchor, target) = (cx.node_ref(), cx.node_ref());
        let content = cx.alloc(content);
        let should_close = &*cx.alloc(outside_press);
        let surface = kit::<crate::looks::Surface>(&crate::looks::SurfaceKind::Popover);
        let style = cx.alloc(style);
        let mut root = div().node_ref(anchor).on(crate::rx::Click, move |cx, _| {
            let press = crate::events::current_press();
            if press.is_some() && cx[dismissed_by] == press { return; }
            // The trigger owns this click even though the wrapper
            // receives it. Disabled and pending buttons still bubble.
            if !cx[open] && let Some(anchor) = cx[anchor] {
                let (controls, _) = anchor.focus_stops();
                if !controls.is_empty() && controls.iter().all(|(_, enabled)| !enabled) { return; }
            }
            let now = !cx[open];
            cx[open] = now;
        });
        if dialog { root = root.lend_to_control().aria_haspopup(crate::a11y::Popup::Dialog).expanded(move |cx| cx[open]).aria_controls(target); }
        if let Some(trigger) = trigger { root = root.child(trigger); }
        root = root.child(crate::rx::show(move |cx| cx[open]).then(move |crate::rx::Row { cx, .. }| {
            let mut panel = div().look(&surface).p_3().place(crate::rx::At::anchored(anchor, placement).gap(crate::style::px(offset))).closes_on_scroll();
            panel.overlay_part().dismiss = Some(Box::new(move |cx, cause| {
                if let (crate::events::DismissCause::OutsidePress(hit), Some(should_close)) = (cause, should_close)
                    && !should_close(crate::rx::outer(cx), hit) { return; }
                cx[dismissed_by] = crate::events::current_press();
                cx[open] = false;
            }));
            if isolate_accessibility { panel = panel.isolate_overlay_accessibility(crate::a11y::OverlayAccessibility::Panel); }
            panel.style.refine(style);
            // A hidden button that closes it, for screen-reader users.
            let dismiss = move || {
                let mut b = div().role(Role::Button).visually_hidden().aria_label(dismiss_label.clone())
                    .not_focusable("Screen-reader dismissal action. Escape dismisses the popover from the keyboard.")
                    .on(crate::rx::Click, move |cx, _| cx[open] = false);
                if let Some(by) = dismiss_labelled_by { b.semantics_part().declared.labelled_by = Some(by); }
                b
            };
            if dialog {
                panel = panel.role(Role::Dialog).node_ref(target.within()).focus_scope().child(dismiss());
                if isolate_accessibility { panel = panel.focusable().tab_stop(|_| false).auto_focus(); }
                if let Some(label) = label { panel = panel.aria_label(label.clone()); }
                if let Some(target) = labelled_by {
                    panel = panel.aria_labelled_by_ref(target.within());
                } else if label.is_none() {
                    panel = panel.named_by_anchor();
                }
                panel.overlay_part().restore_callback = restore_callback.clone();
            }
            if let Some(content) = content { panel = panel.child(content(cx)); }
            if dialog { panel = panel.child(dismiss()); }
            crate::rx::portal(metadata.apply(panel))
        }));
        root.id = id;
        root
    }
}

type Footer<'b> = Box<dyn for<'c> Fn(&mut Sub<'c, 'b>, super::Bound<'b, bool>) -> View<'c> + 'b>;
pub(super) type Part<'b> = Box<dyn for<'c> Fn(&mut crate::rx::Sub<'c, 'b>) -> View<'c> + 'b>;

/// A modal dialog over a backdrop, after the kit's `Dialog`: open while its
/// cell is; a title, description, content and footer built in the panel's
/// scope while open; it closes by its close button, the backdrop, or Escape,
/// and keeps focus inside while open. Its entrance runs in reverse at close,
/// while reduced motion shows and removes the panel immediately.
pub struct Dialog<'b> {
    pub(super) metadata: crate::rx::Metadata,
    open: super::Binding<'b, bool>,
    title: Option<crate::rx::Text>,
    /// The name assistive technology reads; else the title.
    name: Option<crate::rx::Text>,
    description: Option<crate::rx::Text>,
    description_ref: Option<Input<'b, Option<crate::view::ElementRef>>>,
    content: Option<Part<'b>>,
    footer: Option<Footer<'b>>,
    width: f32,
    /// A sheet's edge and size; a dialog without.
    sheet: Option<(crate::components::Edge, f32)>,
    /// How it comes in and goes out.
    entrance: crate::components::DialogEntrance,
    /// A dialog's distance from the window top; `None`: centered.
    top: Option<f32>,
    /// `Dialog`, or `AlertDialog` for a question.
    role: Role,
    /// The close button in the corner.
    close_button: bool,
    /// Escape closes it.
    keyboard: bool,
    backdrop_closes: bool,
    outside_press: Option<OutsidePress<'b>>,
    /// Asked before any close, with why; `false` keeps it open.
    on_close_request: Option<Rc<dyn Fn(&mut Ui<'b>, crate::components::CloseReason) -> bool + 'b>>,
    /// Run by an Enter nothing focused inside used (`Submit`).
    on_submit: Option<Rc<dyn Fn(&mut Ui<'b>) + 'b>>,
    restore_focus: Option<Input<'b, Option<crate::view::ElementRef>>>,
    restore_callback: Option<crate::focus::RestoreCallback>,
    focus_title: bool,
    initial_focus: Option<crate::name::NameId>,
    pub(super) id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Dialog<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Dialog<'b> {
    /// A dialog shown while `open` holds, 480 px wide, near the window's top.
    pub fn new(open: impl super::IntoBinding<'b, bool>) -> Self {
        Dialog { metadata: Default::default(), open: open.into_binding(), title: None, name: None, description: None, description_ref: None, content: None, footer: None, sheet: None, entrance: Default::default(), top: Some(96.0), width: 480.0, role: Role::Dialog, close_button: true, keyboard: true, backdrop_closes: true, outside_press: None, on_close_request: None, on_submit: None, restore_focus: None, restore_callback: None, focus_title: false, initial_focus: None, id: None, style: StyleRefinement::default() }
    }
    /// The heading at its top, which also names it for assistive technology.
    pub fn title(mut self, text: impl Into<crate::rx::Text>) -> Self { self.title = Some(text.into()); self }
    /// Uses the mounted element as the dialog's accessible description.
    pub fn described_by(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self { self.description_ref = Some(target); self }
    /// Its body, built in its own scope while open.
    pub fn content(mut self, f: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>) -> View<'c> + 'b) -> Self { self.content = Some(Box::new(f)); self }
    /// Like [`content`](Self::content), returning an element directly.
    pub fn content_element(self, build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> Element<'c> + 'b) -> Self {
        self.content(move |cx| build(cx).into_view())
    }
    /// Its buttons, in a row at the end of its bottom, built while open.
    pub fn footer(self, f: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>) -> View<'c> + 'b) -> Self {
        self.footer_with_open(move |cx, _| f(cx))
    }
    // Built-in footer actions must use the mounted binding, including any
    // observer added to the returned dialog.
    pub(super) fn footer_with_open(mut self, f: impl for<'c> Fn(&mut Sub<'c, 'b>, super::Bound<'b, bool>) -> View<'c> + 'b) -> Self {
        self.footer = Some(Box::new(f));
        self
    }
    /// Like [`footer`](Self::footer), returning an element directly.
    pub fn footer_element(self, build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> Element<'c> + 'b) -> Self {
        self.footer(move |cx| build(cx).into_view())
    }
    /// Its width (480 px by default).
    pub fn width(mut self, width: crate::style::Px) -> Self { self.width = width.0; self }
    /// How it comes in and goes out ([`DialogEntrance::SlideDown`] by
    /// default), played backwards on the way out; none under reduced
    /// motion.
    ///
    /// [`DialogEntrance::SlideDown`]: crate::components::DialogEntrance::SlideDown
    pub fn entrance(mut self, entrance: crate::components::DialogEntrance) -> Self { self.entrance = entrance; self }
    /// In the window's middle, instead of near its top.
    pub fn centered(mut self) -> Self { self.top = None; self }
    /// Show the corner close button (default), or omit it when the content
    /// provides its own close action. Escape remains available independently.
    pub fn close_button(mut self, show: bool) -> Self { self.close_button = show; self }
    /// No close button, and Escape does not close it.
    pub fn not_closable(self) -> Self { self.close_button(false).keyboard(false) }
    /// Whether Escape closes it (it does by default).
    pub fn keyboard(mut self, on: bool) -> Self { self.keyboard = on; self }
    /// Asked before it closes by the close button, Escape or the backdrop,
    /// with which; returning `false` keeps it open.
    pub fn on_close_request(mut self, f: impl Fn(&mut Ui<'b>, crate::components::CloseReason) -> bool + 'b) -> Self { self.on_close_request = Some(Rc::new(f)); self }
    /// Its default action: Enter in a field inside it that has no submit
    /// of its own runs `f` (a button still takes Enter itself), as a form's
    /// submit. The footer's primary button usually runs the same.
    pub fn on_submit(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_submit = Some(Rc::new(f)); self }
    /// Prefer the named child inside this dialog on each opening. A child
    /// explicitly requesting autofocus still takes precedence.
    pub fn initial_focus(mut self, target: impl crate::name::Names<crate::name::kind::Id>) -> Self {
        self.initial_focus = Some(crate::name::intern(&target));
        self.focus_title = false;
        self
    }
    /// Restore the default behavior of returning focus to the opener.
    pub fn restore_focus(mut self) -> Self {
        self.restore_focus = None;
        self.restore_callback = None;
        self
    }
    /// Return focus to this mounted node instead of the opener, if possible.
    pub fn restore_focus_to(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self { self.restore_focus = Some(target); self }
    /// Choose where focus goes when this dialog closes.
    pub fn restore_focus_with(mut self, choose: impl Fn(crate::focus::RestoreContext) -> crate::focus::Restore + 'static) -> Self {
        self.restore_callback = Some(Rc::new(choose));
        self
    }
    /// Put initial focus on the dialog so assistive technology reads its title.
    /// A child that explicitly requests initial focus takes precedence.
    pub fn focus_title(mut self) -> Self { self.focus_title = true; self.initial_focus = None; self }
    /// A press on the backdrop does not close it.
    pub fn backdrop_keeps_open(mut self) -> Self { self.backdrop_closes = false; self }
    /// Decide whether a click on the backdrop closes the dialog.
    /// The callback receives the backdrop element.
    pub fn should_close_on_outside_press(mut self, should_close: impl Fn(&Ctx<'b>, Option<crate::view::ElementRef>) -> bool + 'b) -> Self {
        self.outside_press = Some(Box::new(should_close));
        self
    }
}

accessible!(Dialog, metadata);

impl<'b> crate::rx::Component<'b> for Dialog<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Dialog { metadata, open, title, name, description, description_ref, content, footer, width, sheet, entrance, top, role, close_button, keyboard, backdrop_closes, outside_press, on_close_request, on_submit, restore_focus, restore_callback, focus_title, initial_focus, id, style } = self;
        let open = cx.place(open);
        use crate::components::CloseReason;
        // Every close goes through here, in the dialog's own scope.
        let this = cx.this();
        let request: &'b dyn Fn(&mut Ui<'b>, CloseReason) = cx.alloc(move |cx: &mut Ui<'b>, reason: CloseReason| {
            let close = on_close_request.as_ref().is_none_or(|f| f(cx, reason));
            if close { cx[open] = false; }
        });
        let close = crate::rx::callback_with(move |cx, reason: CloseReason| { crate::rx::enter(cx, this, move |cx| request(cx, reason)); });
        // The default action, in the dialog's own scope as a close is.
        let submit: Option<&'b dyn Fn(&mut Ui<'b>)> = match on_submit { Some(f) => Some(&**cx.alloc(f)), None => None };
        use crate::components::DialogEntrance;
        // A sheet slides from its edge; a dialog as its entrance says.
        let motion = if sheet.is_some() && entrance != DialogEntrance::None { crate::motion::Motion::Dialog } else { entrance.motion() };
        let (title, description, content, footer, style) = (cx.alloc(title), cx.alloc(description), cx.alloc(content), cx.alloc(footer), cx.alloc(style));
        let should_close = &*cx.alloc(outside_press);
        let surface = cx.alloc(kit::<crate::looks::Surface>(&if sheet.is_some() { crate::looks::SurfaceKind::Sheet } else { crate::looks::SurfaceKind::Dialog }));
        crate::rx::show(move |cx| cx[open]).presence(motion).then(move |crate::rx::Row { cx, presence: shown, .. }| {
            let mut header = div().gap_1p5();
            let default_description = if description.is_some() && description_ref.is_none() { Some(cx.node_ref()) } else { None };
            if close_button { header = header.pr_6(); }
            if let Some(t) = title { header = header.child(div().text_lg().font_semibold().line_height(crate::style::px(24.0)).child(t.element())); }
            if let Some(d) = description {
                let mut text = div().role(Role::Text).text_sm().text_color(crate::theme::colors().muted_foreground).child(d.element());
                if let Some(source) = default_description { text = text.node_ref(source); }
                header = header.child(text);
            }
            use crate::components::Edge;
            let mut panel = div().role(role).gap_4().p_6().look(surface);
            if focus_title { panel = panel.focusable().tab_stop(|_| false).auto_focus(); }
            if let Some((edge, _)) = sheet {
                panel = panel.bind(move |handlers, cx| {
                    let ready = Rc::new(core::cell::Cell::new(false));
                    let change = ready.clone();
                    cx.effect(move |cx| shown.progress(cx) == 1.0 && !shown.leaving(cx), move |_, shown| change.set(shown));
                    let dismiss = cx.handler(move |cx, _: &()| close(cx.nested(), CloseReason::Swipe));
                    handlers.sheet_swipe = Some(Box::new(crate::events::SheetSwipe { edge, ready,
                        dismiss: Box::new(move || crate::rx::element::call(dismiss, &())),
                    }));
                });
            }
            if let Some(submit) = submit { panel = panel.on(crate::rx::Submit, move |cx, _| { crate::rx::enter(cx, this, move |cx| submit(cx)); }); }
            panel = match sheet {
                None => panel.w(crate::style::px(width)).max_w(crate::style::relative(0.92)).max_h(crate::style::relative(0.9)),
                Some((Edge::Left | Edge::Right, size)) => panel.w(crate::style::px(size)),
                Some((_, size)) => panel.h(crate::style::px(size)),
            };
            // No title and no description: no header taking space.
            if title.is_some() || description.is_some() { panel = panel.child(header); }
            if let Some(t) = name.as_ref().or(title.as_ref()) { panel = panel.aria_label(t.clone()); }
            // Its description is what assistive technology reads after
            // the name (`aria-describedby`): an alert dialog's detail.
            if let Some(d) = description { panel = panel.aria_description(d.clone()); }
            if let Some(source) = description_ref.map(|source| source.within()).or(default_description) {
                panel = panel.aria_described_by_ref(source);
            }
            panel = metadata.apply(panel);
            // A sheet's header precedes its scrolling body in reading and Tab
            // order. The close button stays at the end for ordinary dialogs.
            let mut dismiss = close_button.then(|| {
                let close = div().part(crate::name::Part::Close).role(Role::Button).aria_label(crate::strings::KitMessage::Close).focusable().cursor_pointer()
                    .look(&kit::<crate::looks::Button>(&crate::looks::ButtonOptions { variant: ButtonVariant::Ghost, outline: false, size: Size::Medium, compact: true, icon_only: true }))
                    .child(crate::rx::icon(crate::components::IconName::Close))
                    .on(crate::rx::Click, move |cx, _| close(cx.nested(), CloseReason::CloseButton));
                // Centered on the title's line (24 px tall, at the top of the
                // padding box), near the corner.
                close.place(crate::rx::At::overlay(|at| at.top(crate::style::px(12.0)).center_anchor(crate::style::Axes::Y).right(crate::style::px(-8.0))))
            });
            if sheet.is_some() {
                if let Some(button) = dismiss.take() { panel = panel.child(button); }
            }
            if let Some(content) = content {
                // A sheet's body takes the height between header and
                // footer, and scrolls what does not fit (a long menu
                // on a phone); a dialog's is its content's.
                let body = div().text_sm().child(content(cx));
                panel = if sheet.is_some() { panel.child(body.min_h_0().flex_1().scroll_y()) } else { panel.child(body) };
            }
            if let Some(footer) = footer { panel = panel.child(crate::rx::row().items_center().justify_end().gap_2().child(footer(cx, open))); }
            if let Some(button) = dismiss { panel = panel.child(button); }
            panel.style.refine(style);
            panel.id = id;
            // The entrance, played backwards on the way out: a fade, and
            // a slide as a translation (paint only, not laid out again).
            let distance = crate::theme::theme().motion.distance_short;
            panel = panel.style_with(move |cx, mut s| {
                let progress = shown.progress(cx);
                if entrance == DialogEntrance::None || progress == 1.0 { return s; }
                let away = 1.0 - progress;
                let (x, y) = match (sheet, top) {
                    (None, Some(top)) => (0.0, match entrance { DialogEntrance::SlideDown => -top * away, DialogEntrance::FadeSlide => -distance.min(top) * away, _ => 0.0 }),
                    (None, None) => (0.0, 0.0),
                    (Some((Edge::Left, size)), _) => (-size * away, 0.0),
                    (Some((Edge::Right, size)), _) => (size * away, 0.0),
                    (Some((Edge::Top, size)), _) => (0.0, -size * away),
                    (Some((Edge::Bottom, size)), _) => (0.0, size * away),
                };
                s.opacity = Some(s.opacity.unwrap_or(1.0) * progress);
                if x != 0.0 || y != 0.0 {
                    let translation = &mut s.rare.get_or_insert_with(Default::default).translate;
                    if x != 0.0 { translation[0] = Some(translation[0].unwrap_or(0.0) + x); }
                    if y != 0.0 { translation[1] = Some(translation[1].unwrap_or(0.0) + y); }
                }
                s
            });
            let backdrop_ref = cx.node_ref();
            let backdrop = div().node_ref(backdrop_ref).bg(crate::style::rgb(0x000000).with_alpha(128.0 / 255.0)).style_with(move |cx, s| s.opacity(shown.progress(cx)))
                .on(crate::rx::Click, move |cx, _| {
                    if backdrop_closes && !crate::events::overlay_handled_press()
                        && should_close.as_ref().is_none_or(|test| test(crate::rx::outer(cx), cx[backdrop_ref]))
                    {
                        close(cx.nested(), CloseReason::Backdrop);
                    }
                });
            let mut layer = div().modal().size_full()
                // Leaving: no input, focus or reading.
                .inert(move |cx| shown.leaving(cx))
                .on(crate::rx::Dismiss, move |cx, _| if keyboard { close(cx.nested(), CloseReason::Escape) })
                .child(backdrop.place(crate::rx::At::overlay(|at| at.inset_0())))
                .child(panel.place(crate::rx::At::overlay(move |at| match sheet {
                    None => match top {
                        Some(top) => at.left(crate::style::relative(0.5)).translate_center_x().top(crate::style::px(top)),
                        None => at.left(crate::style::relative(0.5)).translate_center_x().top(crate::style::relative(0.5)).translate_center_y(),
                    },
                    Some((Edge::Left, _)) => at.left(crate::style::px(0.0)).top(crate::style::px(0.0)).bottom(crate::style::px(0.0)),
                    Some((Edge::Right, _)) => at.right(crate::style::px(0.0)).top(crate::style::px(0.0)).bottom(crate::style::px(0.0)),
                    Some((Edge::Top, _)) => at.top(crate::style::px(0.0)).left(crate::style::px(0.0)).right(crate::style::px(0.0)),
                    Some((Edge::Bottom, _)) => at.bottom(crate::style::px(0.0)).left(crate::style::px(0.0)).right(crate::style::px(0.0)),
                })));
            if let Some(target) = restore_focus { layer = layer.restore_focus_to(target.within()); }
            layer.overlay_part().initial_focus = initial_focus;
            layer.overlay_part().restore_callback = restore_callback.clone();
            crate::rx::portal(layer)
        })
    }
}

/// A window's notifications, a feature store: a cell of the shown ones,
/// newest last. Make it once (`Toasts::new(cx)`), show it with
/// [`toaster`], and push from any handler given it. Each toast hides
/// itself after its `autohide` with a task in its own row's scope, so a
/// toast closed early cancels its timer; the timer waits while the pointer
/// is over the toaster.
pub struct Toasts<'b> {
    list: Input<'b, Vec<(u64, crate::components::Notification)>>,
    next: Input<'b, u64>,
    paused: Input<'b, bool>,
    focused: Input<'b, bool>,
    /// Region and previous focus for notification focus restoration.
    region: Input<'b, Option<crate::view::ElementRef>>,
    return_to: Input<'b, Option<crate::view::ElementRef>>,
    pending_focus: Input<'b, bool>,
    label: crate::rx::Text,
    /// The ones on their way out: shown, fading, then removed.
    leaving: Input<'b, Vec<u64>>,
    /// How many show at once.
    limit: usize,
    newest_first: bool,
}

impl<'b> Toasts<'b> {
    /// A window's toasts, none shown yet, at most five at once.
    pub fn new(cx: &mut Ui<'b>) -> &'b Toasts<'b> {
        Self::with_limit(cx, 5, crate::strings::KitMessage::Notifications)
    }
    /// Create a notification queue with the given visible capacity and landmark name.
    /// Waiting toasts are FIFO; their timers start when they become visible.
    pub fn with_limit(cx: &mut Ui<'b>, limit: usize, label: impl Into<crate::rx::Text>) -> &'b Toasts<'b> {
        Self::queue(cx, limit, label.into(), false)
    }
    /// Show newer notifications ahead of older ones. A toast that returns to
    /// view gets a fresh timeout.
    pub fn with_newest_first(cx: &mut Ui<'b>, limit: usize, label: impl Into<crate::rx::Text>) -> &'b Toasts<'b> {
        Self::queue(cx, limit, label.into(), true)
    }
    fn queue(cx: &mut Ui<'b>, limit: usize, label: crate::rx::Text, newest_first: bool) -> &'b Toasts<'b> {
        assert!(limit > 0, "a toast queue must be able to show at least one item");
        let list = cx.input(Vec::new());
        let next = cx.input(0u64);
        let paused = cx.input(false);
        let focused = cx.input(false);
        let region = cx.node_ref();
        let return_to = cx.node_ref();
        let pending_focus = cx.input(false);
        let leaving = cx.input(Vec::new());
        // SAFETY: its label is `'static`, the rest handles.
        unsafe { cx.alloc_state(Toasts { list, next, paused, focused, region, return_to, pending_focus, label, leaving, limit, newest_first }) }
    }
    /// Show `notification`, replacing one with the same id. Its key.
    pub fn push<'c>(&self, cx: &mut Ctx<'c>, notification: crate::components::Notification) -> u64 where 'b: 'c {
        if let Some(id) = notification.id
            && let Some(at) = cx[self.list].iter().position(|(_, n)| n.id == Some(id))
        {
            let key = cx[self.list][at].0;
            // Replace in place, preserving queue position. The visible
            // row observes the new notification and restarts its timer.
            cx[self.list][at].1 = notification;
            return key;
        }
        cx[self.next] += 1;
        let key = cx[self.next];
        if self.newest_first {
            if cx[self.list].len() >= self.limit && let Some(region) = cx[self.region] {
                let hidden_has_focus = crate::graph::with(|g| {
                    let Some(focused) = g.focus.focused else { return false };
                    g.exposed_in_order(region.0, |_, data| is_toast(data)).last()
                        .is_some_and(|&last| g.contains(last, focused))
                }).unwrap_or(false);
                if hidden_has_focus {
                    cx[self.pending_focus] = true;
                    region.focus();
                }
            }
            cx[self.list].insert(0, (key, notification));
        } else { cx[self.list].push((key, notification)); }
        key
    }
    /// Closes the toast `key`: it fades out, then goes.
    pub fn dismiss<'c>(&self, cx: &mut Ctx<'c>, key: u64) where 'b: 'c {
        let Some(at) = cx[self.list].iter().position(|(k, _)| *k == key) else { return; };
        if at >= self.limit {
            // Not mounted, hence no exit task to remove it.
            cx[self.list].remove(at);
        } else if !cx[self.leaving].contains(&key) { cx[self.leaving].push(key); }
    }
    /// Closes every toast: they fade out, then go.
    pub fn clear<'c>(&self, cx: &mut Ctx<'c>) where 'b: 'c {
        let keys: Vec<u64> = cx[self.list].iter().map(|(k, _)| *k).collect();
        for key in keys { self.dismiss(cx, key); }
    }
    /// Closes the toast pushed with `.id(key)`, if one shows.
    pub fn dismiss_named(&self, cx: &mut Ctx<'b>, key: impl crate::name::Names<crate::name::kind::Notification>) {
        let crate::components::ToastId::Named(id) = crate::components::ToastId::named(key) else { return };
        let found: Vec<u64> = cx[self.list].iter().filter(|(_, n)| n.id == Some(id)).map(|(k, _)| *k).collect();
        for k in found { self.dismiss(cx, k); }
    }
    /// How many are mounted, counting those on their way out.
    pub fn len(&self, cx: &Ctx<'b>) -> usize { cx[self.list].len() }
    /// Whether no toast is mounted.
    pub fn is_empty(&self, cx: &Ctx<'b>) -> bool { self.len(cx) == 0 }
}

fn is_toast(node: &crate::graph::Node) -> bool {
    node.extra().and_then(|x| x.semantics.as_deref()).is_some_and(|s| s.role == Some(Role::AlertDialog))
}

/// Which corner or edge of the window toasts show at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastPosition {
    /// The top-left corner, newest at the top.
    TopLeft,
    /// The middle of the top edge, newest at the top.
    TopCenter,
    /// The top-right corner, newest at the top.
    TopRight,
    /// The bottom-left corner, newest at the bottom.
    BottomLeft,
    /// The middle of the bottom edge, newest at the bottom.
    BottomCenter,
    /// The bottom-right corner, newest at the bottom (the default).
    #[default]
    BottomRight,
}

/// Where `toasts` show: the window's bottom-right corner, newest at the
/// bottom, above dialogs.
#[crate::view]
pub fn toaster<'b>(toasts: &'b Toasts<'b>) { toaster_at(toasts, ToastPosition::BottomRight) }

/// Where `toasts` show: at `position` in the window, newest nearest the
/// window's edge, above dialogs. Only queues with visible notifications
/// participate in landmark navigation. Give concurrent queues distinct labels.
#[crate::view]
pub fn toaster_at<'b>(toasts: &'b Toasts<'b>, position: ToastPosition) {
    use crate::view::arrange::{ItemBuilder, OverlayItem};
    let limit = toasts.limit;
    crate::rx::view(move |cx| {
    // Where it is mounted, out of the flow: its toasts' actions run from
    // here up, as a menu's from its trigger.
    let home = cx.node_ref();
    let rows = crate::rx::for_each(move |cx| { let list = &cx[toasts.list]; list.iter().take(limit).map(|(k, n)| (*k, n.clone())).collect::<Vec<_>>() }).key(|(key, _): &(u64, crate::components::Notification)| *key).row(move |row| toast(row.cx, toasts, row.item, home));
    let mut root = div().part(crate::name::Part::Toaster).node_ref(toasts.region)
        .role(Role::Region).aria_label(toasts.label.clone()).focusable().tab_stop(|_| false)
        .aria_top_layer()
        .z_order(100).gap_2().style_with(move |cx, style| {
            // Keep the portal mounted for the next push, but don't expose
            // an empty, focusable landmark alongside an active queue.
            if toasts.is_empty(cx) { return style.hidden(); }
            crate::rx::env::track(cx, crate::rx::env::Env::Window);
            let available = (crate::graph::window_size().x - 32.0).max(0.0);
            style.w(crate::style::px(available.min(356.0)))
        })
        .on(crate::rx::Hover, move |cx, &over| cx[toasts.paused] = over)
        .on(crate::rx::FocusWithin, move |cx, &within| {
            cx[toasts.focused] = within;
            if within {
                cx[toasts.return_to] = crate::graph::with(|g| g.focus.previous.map(crate::view::ElementRef)).flatten();
            } else { cx[toasts.pending_focus] = false; }
        }).child(rows);
    let edge = crate::style::px(16.0);
    use ToastPosition as P;
    let at = OverlayItem::out_of_flow();
    let at = match position { P::TopLeft | P::TopCenter | P::TopRight => at.top(edge), _ => at.bottom(edge) };
    let at = match position {
        P::TopLeft | P::BottomLeft => at.left(edge),
        P::TopRight | P::BottomRight => at.right(edge),
        P::TopCenter | P::BottomCenter => at.left(crate::style::relative(0.5)).translate_center_x(),
    };
    // At the top, the newest is nearest the top.
    if matches!(position, P::TopLeft | P::TopCenter | P::TopRight) { root = root.flex_col_reverse(); }
    root.style.refine(&at.into_spec().base);
    div().node_ref(home).place(crate::rx::At::overlay(|at| at)).child(crate::rx::portal(root))
    })
}

#[crate::view]
fn toast<'c, 'b: 'c>(cx: &mut crate::rx::Sub<'c, 'b>, toasts: &'b Toasts<'b>, item: Input<'c, (u64, crate::components::Notification)>, home: Input<'b, Option<crate::view::ElementRef>>) {
    use crate::components::{AlertVariant, IconName};
    use crate::motion::Motion;
    let (key, n) = cx[item].clone();
    let row = cx.node_ref();
    // If a previous focused toast left and this is the first queued item,
    // transfer focus when the new row mounts.
    cx.on_settled(move |cx| {
        if cx[toasts.pending_focus] && cx[toasts.region].is_some_and(|r| r.is_focused())
            && let Some(el) = cx[row] {
            cx[toasts.pending_focus] = false;
            el.focus();
        }
    });
    // Fades in, and out once dismissed; then it goes.
    let gone = cx.derive(move |cx| cx[toasts.leaving].contains(&key));
    let shown = cx.animated_from(Some(0.0), move |cx| if cx[gone] { 0.0 } else { 1.0 }, |to| if to > 0.0 { Motion::ToastEnter.ms() } else { Motion::ToastExit.ms() });
    let on_dismiss = n.on_dismiss;
    cx.effect(move |cx| cx[gone], move |cx, gone| if gone {
        let restoration = crate::graph::with(|g| {
            let (row, focused) = (cx[row]?.0, g.focus.focused?);
            if !g.contains(row, focused) { return None; }
            let keyboard = g.data(focused).is_some_and(|data| data.state & crate::graph::FOCUS_VISIBLE != 0);
            let other = cx[toasts.region].filter(|_| keyboard).and_then(|region| {
                g.exposed_in_order(region.0, |el, data| el != row && is_toast(data)).into_iter().next()
            });
            Some((keyboard, other))
        }).flatten();
        if let Some((keyboard, other)) = restoration {
            let waiting = keyboard && other.is_none() && cx[toasts.list].iter().any(|(k, _)| *k != key && !cx[toasts.leaving].contains(k));
            let region = cx[toasts.region].filter(|_| waiting);
            let back = cx[toasts.return_to].filter(|r| r.exposed_to_focus());
            cx[toasts.pending_focus] = region.is_some();
            let target = other.or(region.map(|r| r.0)).or(back.map(|r| r.0));
            crate::events::focus_with(target, keyboard);
        }
        if let Some(name) = on_dismiss { crate::rx::queue_action_from(name, cx[home]); }
    });
    cx.effect(move |cx| cx[gone] && cx[shown] == 0.0, move |cx, landed| if landed {
        cx[toasts.list].retain(|(k, _)| *k != key);
        cx[toasts.leaving].retain(|k| *k != key);
    });
    // Count only time while the toast is visible and neither hovered nor
    // focused. Invalidation of the generation cancels an older deadline.
    let timer = cx.alloc(core::cell::Cell::new((0u64, 0.0f64, None::<f64>)));
    let previous = cx.alloc(core::cell::RefCell::new(None::<crate::components::Notification>));
    cx.effect(move |cx| (cx[item].1.clone(), cx[toasts.paused] || cx[toasts.focused], cx[gone]), move |cx, (notification, paused, gone)| {
        let (generation, remaining, since) = timer.get();
        let generation = generation + 1;
        let restarted = previous.borrow().as_ref() != Some(&notification);
        *previous.borrow_mut() = Some(notification.clone());
        let remaining = if restarted { notification.autohide.map(|ms| ms + Motion::ToastEnter.ms()).unwrap_or(f64::INFINITY) }
            else { remaining - since.map_or(0.0, |at| (crate::tasks::now() - at).max(0.0)) };
        let remaining = remaining.max(0.0);
        if paused || gone || !remaining.is_finite() { timer.set((generation, remaining, None)); return; }
        timer.set((generation, remaining, Some(crate::tasks::now())));
        cx.task(crate::tasks::sleep(remaining), move |cx, ()| {
            if timer.get().0 == generation { toasts.dismiss(cx, key); }
        });
    });
    let colors = crate::theme::colors();
    let (color, kind_icon) = match n.kind {
        AlertVariant::Neutral => (colors.muted_foreground, IconName::Info),
        AlertVariant::Info => (colors.info, IconName::Info),
        AlertVariant::Success => (colors.success, IconName::CircleCheck),
        AlertVariant::Warning => (colors.warning, IconName::TriangleAlert),
        AlertVariant::Error => (colors.danger, IconName::CircleX),
    };
    let mut body = div().gap_1().text_sm();
    if let Some(title) = &n.title { body = body.child(div().font_semibold().child(title.element())); }
    body = body.child(div().text_color(colors.muted_foreground).child(n.message.element()));
    // Named by its id if it has one, else by its key.
    let part = match n.id { Some(id) => crate::components::ToastId::Named(id), None => crate::components::ToastId::Auto(key) };
    crate::rx::row().part(part).items_start().gap_3().p_4().node_ref(row).role(Role::AlertDialog).live()
        .focusable().tab_stop(|_| false)
        .aria_label_with(move |cx| cx[item].1.title.clone().unwrap_or_else(|| cx[item].1.message.clone()))
        .aria_description_with(move |cx| if cx[item].1.title.is_some() { cx[item].1.message.clone() } else { crate::rx::Text::default() })
        .inert(move |cx| cx[gone])
        .style_with(move |cx, s| s.opacity(cx[shown]))
        .look(&kit::<crate::looks::Surface>(&crate::looks::SurfaceKind::Toast))
        .child(match n.icon.unwrap_or(Some(kind_icon)) {
            Some(icon) => div().role(Role::Presentation).pt_0p5().text_color(color).child(crate::rx::icon(icon)),
            None => div(),
        })
        .child(body.flex_1())
        .child(match n.action.clone() {
            Some((label, name)) => Button::new(label).outline().compact().on_click(move |cx| { crate::rx::queue_action_from(name, cx[home]); toasts.dismiss(cx, key) }).into(),
            None => View::empty(),
        })
        .child(Button::new(crate::strings::KitMessage::Close).part(crate::name::Part::Close).ghost().compact().on_click(move |cx| toasts.dismiss(cx, key)))
}

/// A panel that slides in from an edge of the window, after the kit's
/// `Sheet`: a [`Dialog`] seated on an edge, its body taking the height.
/// A touch swipe towards that edge requests closure once the sheet is
/// shown. If content takes the gesture as a scroll, the sheet stays open.
pub struct Sheet<'b>(Dialog<'b>);

/// Styles the sheet's panel (its dialog's card).
impl Styled for Sheet<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { self.0.style_mut() }
}

impl<'b> Sheet<'b> {
    /// A sheet shown while `open` holds: 380 px wide, on the window's right
    /// edge.
    pub fn new(open: impl super::IntoBinding<'b, bool>) -> Self {
        let mut d = Dialog::new(open);
        d.sheet = Some((crate::components::Edge::Right, 380.0));
        Sheet(d)
    }
    /// The window edge it slides in from (the right by default).
    pub fn edge(mut self, edge: crate::components::Edge) -> Self { if let Some(s) = &mut self.0.sheet { s.0 = edge } self }
    /// Prefer a control inside the opening sheet by its ID.
    pub fn initial_focus(self, target: impl crate::name::Names<crate::name::kind::Id>) -> Self { Sheet(self.0.initial_focus(target)) }
    /// Return focus to this mounted node instead of the opener.
    pub fn restore_focus_to(self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self { Sheet(self.0.restore_focus_to(target)) }
    /// Choose where focus goes when this sheet closes.
    pub fn restore_focus_with(self, choose: impl Fn(crate::focus::RestoreContext) -> crate::focus::Restore + 'static) -> Self { Sheet(self.0.restore_focus_with(choose)) }
    /// Its width, or its height on the top or bottom edge (380 px by default).
    pub fn size(mut self, size: crate::style::Px) -> Self { if let Some(s) = &mut self.0.sheet { s.1 = size.0 } self }
    /// The heading at its top, which also names it for assistive technology.
    pub fn title(self, text: impl Into<crate::rx::Text>) -> Self { Sheet(self.0.title(text)) }
    /// Its body, built in its own scope while open.
    pub fn content(self, f: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>) -> View<'c> + 'b) -> Self { Sheet(self.0.content(f)) }
    /// Like [`content`](Self::content), returning an element directly.
    pub fn content_element(self, build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> Element<'c> + 'b) -> Self {
        self.content(move |cx| build(cx).into_view())
    }
    /// Its buttons, in a row at the end of its bottom, built while open.
    pub fn footer(self, f: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>) -> View<'c> + 'b) -> Self { Sheet(self.0.footer(f)) }
    /// Like [`footer`](Self::footer), returning an element directly.
    pub fn footer_element(self, build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> Element<'c> + 'b) -> Self {
        self.footer(move |cx| build(cx).into_view())
    }
    /// See [`Dialog::on_close_request`].
    pub fn on_close_request(self, f: impl Fn(&mut Ui<'b>, crate::components::CloseReason) -> bool + 'b) -> Self { Sheet(self.0.on_close_request(f)) }
    /// Its default action ([`Dialog::on_submit`]).
    pub fn on_submit(self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { Sheet(self.0.on_submit(f)) }
    /// A press on the backdrop does not close it.
    pub fn backdrop_keeps_open(self) -> Self { Sheet(self.0.backdrop_keeps_open()) }
}

accessible!(Sheet, 0.metadata);

impl<'b> crate::rx::Component<'b> for Sheet<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        crate::rx::Component::view(self.0, cx)
    }
}

/// A card under a trigger, after React Aria's `PreviewTrigger` (the kit's
/// `HoverCard`): shown a moment after the pointer enters the trigger or
/// the keyboard focuses it, or on a long press (which moves focus into
/// it); it stays while the pointer is over the trigger or the card, or
/// focus is in either, and goes when none holds it, on Escape or a press
/// outside (focus back to the trigger, which does not open it again until
/// it is left), or when a scroll moves the trigger. Non-modal: Tab goes from
/// the trigger into it and on out of it to what follows the trigger. It is
/// a dialog named by its trigger's words. The content is built in its own
/// scope while shown.
pub struct HoverCard<'b> {
    metadata: crate::rx::Metadata,
    trigger: Element<'b>,
    content: Part<'b>,
    placement: crate::graph::Placement,
    open: super::Binding<'b, bool>,
    disabled: Option<super::Prop<'b, bool>>,
    label: Option<crate::rx::Text>,
    labelled_by: Option<crate::name::NameId>,
    delay: Option<f64>,
    style: StyleRefinement,
}

impl Styled for HoverCard<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> HoverCard<'b> {
    /// A hover card that shows `content` for `trigger`.
    pub fn new(trigger: Element<'b>, content: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>) -> View<'c> + 'b) -> Self {
        HoverCard { metadata: Default::default(), trigger, content: Box::new(content), placement: crate::graph::Placement::BottomStart, open: super::Binding::own(false), disabled: None, label: None, labelled_by: None, delay: None, style: StyleRefinement::default() }
    }
    /// Where the card sits against its trigger (below, start-aligned by
    /// default).
    pub fn placement(mut self, placement: crate::graph::Placement) -> Self { self.placement = placement; self }
    /// Whether the card shows, kept where the app says: written `true`, it
    /// shows until nothing holds it (or the app closes it).
    pub fn open(self, open: impl super::IntoBinding<'b, bool>) -> Self { super::Changes::with_value(self, open) }
    /// It never opens while `f` holds.
    pub fn disabled(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.disabled = Some(super::Prop::Rule(Box::new(f))); self }
    /// The card's name, in place of its trigger's words.
    pub fn label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.label = Some(text.into()); self }
    /// The card named by the words of the element with id `key`, in place
    /// of its trigger's.
    pub fn labelled_by(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.labelled_by = Some(crate::name::intern(&key)); self }
    /// How long the pointer rests (or keyboard focus stays) on the trigger
    /// before the card shows, in milliseconds (the theme's tooltip delay
    /// by default).
    pub fn delay(mut self, ms: f64) -> Self { self.delay = Some(ms); self }
}

accessible!(HoverCard, metadata);

impl<'b> crate::rx::Component<'b> for HoverCard<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let HoverCard { metadata, trigger, content, placement, open, disabled, label, labelled_by, delay, style } = self;
        let (hovered, over_card, focused, within, dismissed) = (cx.input(false), cx.input(false), cx.input(false), cx.input(false), cx.input(false));
        let open = cx.place(open);
        let off = cx.disabled_flag(disabled);
        let (anchor, card, hint) = (cx.node_ref(), cx.node_ref(), cx.node_ref());
        let delay = delay.unwrap_or_else(crate::components::tooltip::tooltip_delay);
        // Each enter or leave starts a new wait: an older one does nothing.
        let wait: &'b core::cell::Cell<u64> = cx.alloc(core::cell::Cell::new(0));
        let wanted = move |cx: &Ctx<'b>| cx[hovered] || cx[over_card] || cx[focused] || cx[within];
        let enter: &'b dyn Fn(&mut Ui<'b>) = cx.alloc(move |cx: &mut Ui<'b>| {
            let run = wait.get() + 1;
            wait.set(run);
            if cx[open] || cx[dismissed] || off.holds(cx) { return; }
            cx.task(crate::tasks::sleep(delay), move |cx, ()| if wait.get() == run && wanted(cx) && !cx[dismissed] && !off.holds(cx) { cx[open] = true });
        });
        let leave: &'b dyn Fn(&mut Ui<'b>) = cx.alloc(move |cx: &mut Ui<'b>| {
            let run = wait.get() + 1;
            wait.set(run);
            cx.on_settled(move |cx| if wait.get() == run && !wanted(cx) { cx[open] = false });
        });
        let trigger = trigger.node_ref(anchor).aria_also_described_by_ref(hint)
            .aria_haspopup(crate::a11y::Popup::Dialog).aria_controls(card)
            .state(State::Expanded, move |cx| cx[open])
            .on(crate::rx::Hover, move |cx, &on| {
                cx[hovered] = on;
                if on { enter(cx) } else { cx[dismissed] = false; leave(cx) }
            })
            // Keyboard focus opens it after the delay, a pointer's does not.
            .on(crate::rx::Focus, move |cx, &on| {
                if on && crate::events::focus_is_visible() { cx[focused] = true; enter(cx) }
                else if !on { cx[focused] = false; cx[dismissed] = false; leave(cx) }
            })
            // A long press (a finger's) opens it at once, focus inside.
            .on_long_press(crate::events::LONG_PRESS_MS, move |cx| {
                if off.holds(cx) { return; }
                cx[open] = true;
                cx.on_settled(move |cx| if let Some(r) = cx[card] && let Some(first) = crate::graph::with(|g| g.first_focusable(r.0)).flatten() { crate::events::focus_with(Some(first), true) });
            });
        let (content, style) = (cx.alloc(content), cx.alloc(style));
        let (label, surface) = (cx.alloc(label), cx.alloc(kit::<crate::looks::Surface>(&crate::looks::SurfaceKind::HoverCard)));
        let this = cx.this();
        let hint = crate::rx::show(move |cx| !off.holds(cx)).then_element(move |_| {
            div().role(Role::Text).aria_only_with_touch().visually_hidden().node_ref(hint.within())
                .child(crate::rx::label(crate::strings::KitMessage::LongPressPreview))
        });
        div().child(trigger).child(hint).child(crate::rx::show(move |cx| cx[open]).then(move |crate::rx::Row { cx, .. }| {
            let mut card_el = div().look(surface).p_4().w_64().node_ref(card).role(Role::Dialog).closes_on_scroll()
                .place(crate::rx::At::anchored(anchor, placement).gap(crate::style::px(6.0)))
                .on(crate::rx::Hover, move |cx, &on| { cx[over_card] = on; if !on { crate::rx::enter(cx, this, |cx| leave(cx)); } })
                .on(crate::rx::FocusWithin, move |cx, &on| { cx[within] = on; if !on { crate::rx::enter(cx, this, |cx| leave(cx)); } })
                // Escape or a press outside: closed until the trigger is left.
                .on(crate::rx::Dismiss, move |cx, _| { cx[dismissed] = true; cx[within] = false; cx[open] = false; })
                .child(content(cx));
            card_el = match (label, labelled_by) {
                (Some(l), _) => card_el.aria_label(l.clone()),
                (None, Some(by)) => { card_el.semantics_part().declared.labelled_by = Some(by); card_el }
                (None, None) => card_el.named_by_anchor(),
            };
            card_el.style.refine(style);
            crate::rx::portal(metadata.apply(card_el))
        }))
    }
}

/// What an alert dialog's OK handler answers: `()` (done: it closes), a
/// `bool` (it closes on `true`), or a `Result` (it closes on `Ok`; on
/// `Err(why)` it stays open and shows why, read out as an alert).
pub trait Outcome {
    /// Closes (`Ok`), or stays open with what to say, if anything.
    fn verdict(self) -> Result<(), Option<crate::rx::Text>>;
}

impl Outcome for () {
    fn verdict(self) -> Result<(), Option<crate::rx::Text>> { Ok(()) }
}

impl Outcome for bool {
    fn verdict(self) -> Result<(), Option<crate::rx::Text>> { if self { Ok(()) } else { Err(None) } }
}

impl<E: Into<crate::rx::Text>> Outcome for Result<(), E> {
    fn verdict(self) -> Result<(), Option<crate::rx::Text>> { self.map_err(|why| Some(why.into())) }
}

/// A dialog that asks to confirm, after the kit's `AlertDialog`: its title
/// and description, Cancel, and an OK button that runs `on_ok` and closes
/// as its [`Outcome`] says.
pub struct AlertDialog<'b> {
    dialog: Dialog<'b>,
    /// Resolved when it mounts, and shared with `dialog`.
    open: super::Binding<'b, bool>,
    /// The OK button's text; `None`: the kit's message (`KitMessage::Ok`).
    ok: Option<crate::rx::Text>,
    /// The Cancel button's text; `Some(None)`: no Cancel button.
    cancel: Option<Option<crate::rx::Text>>,
    danger: bool,
    on_ok: Option<Rc<dyn Fn(&mut Ui<'b>) -> Result<(), Option<crate::rx::Text>> + 'b>>,
    /// Run when it is cancelled: by Cancel or Escape.
    on_cancel: Option<Rc<dyn Fn(&mut Ui<'b>) + 'b>>,
}

/// Styles the dialog's card.
impl Styled for AlertDialog<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { self.dialog.style_mut() }
}

impl<'b> AlertDialog<'b> {
    /// An alert dialog shown while `open` holds: centered, 420 px wide, with OK
    /// and Cancel.
    pub fn new(open: impl super::IntoBinding<'b, bool>) -> Self {
        let open = open.into_binding();
        // No close button, and the backdrop keeps it: a question is
        // answered. Escape cancels it (WAI-ARIA's alert dialog).
        let mut dialog = Dialog::new(super::Binding::own(false)).backdrop_keeps_open().centered().width(crate::style::px(420.0));
        dialog.close_button = false;
        dialog.role = Role::AlertDialog;
        AlertDialog { dialog, open, ok: None, cancel: None, danger: false, on_ok: None, on_cancel: None }
    }
    /// The question it asks, as its heading.
    pub fn title(mut self, text: impl Into<crate::rx::Text>) -> Self { self.dialog = self.dialog.title(text); self }
    /// Uses the mounted element as the alert dialog's accessible description.
    pub fn described_by(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.dialog = self.dialog.described_by(target);
        self
    }
    /// Adds content before the confirmation controls.
    pub fn content_element(mut self, build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> Element<'c> + 'b) -> Self {
        self.dialog = self.dialog.content_element(build);
        self
    }
    /// The OK button's text, in place of the kit's "OK".
    pub fn ok_text(mut self, text: impl Into<crate::rx::Text>) -> Self { self.ok = Some(text.into()); self }
    /// How it comes in and goes out (see [`Dialog::entrance`]).
    pub fn entrance(mut self, entrance: crate::components::DialogEntrance) -> Self { self.dialog = self.dialog.entrance(entrance); self }
    /// The OK button in the danger color (a deletion).
    pub fn danger(mut self) -> Self { self.danger = true; self }
    /// What OK does, and whether the dialog then closes: `()` closes,
    /// `false` stays, `Err(why)` stays and shows why
    /// (`.on_ok(move |cx| cx.retain(tasks, |_, t| !t.done))`).
    pub fn on_ok<R: Outcome>(mut self, f: impl Fn(&mut Ui<'b>) -> R + 'b) -> Self { self.on_ok = Some(Rc::new(move |cx| f(cx).verdict())); self }
    /// The Cancel button's text (the kit's "Cancel" by default).
    pub fn cancel_text(mut self, text: impl Into<crate::rx::Text>) -> Self { self.cancel = Some(Some(text.into())); self }
    /// No Cancel button: OK is the only answer.
    pub fn no_cancel(mut self) -> Self { self.cancel = Some(None); self }
    /// Run when it is cancelled, by Cancel or Escape.
    pub fn on_cancel(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_cancel = Some(Rc::new(f)); self }
    /// Whether Escape cancels it (it does by default).
    pub fn keyboard(mut self, on: bool) -> Self { self.dialog = self.dialog.keyboard(on); self }
}

accessible!(AlertDialog, dialog.metadata);

impl<'b> crate::rx::Component<'b> for AlertDialog<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        alert_dialog(cx, self)
    }
}

/// An alert dialog as it mounts: its open state resolved once, for the
/// dialog and its buttons.
#[crate::view]
fn alert_dialog<'b>(cx: &mut Ui<'b>, a: AlertDialog<'b>) {
    {
        let AlertDialog { mut dialog, open, ok, cancel, danger, on_ok, on_cancel } = a;
        let open = cx.place(open);
        dialog.open = super::Binding::Place(alloc::boxed::Box::new(open));
        // Why OK last stayed open, until the question is answered or left.
        let refusal = cx.input(None::<crate::rx::Text>);
        let this: Rc<core::cell::Cell<Option<crate::rx::Owner<'b>>>> = Rc::new(core::cell::Cell::new(None));
        let scope = this.clone();
        // Escape cancels, as the Cancel button does.
        let escape_cancels = on_cancel.clone();
        let dialog = dialog.on_close_request(move |cx, reason| {
            if reason == crate::components::CloseReason::Escape && let Some(f) = &escape_cancels { f(cx) }
            cx[refusal] = None;
            true
        });
        let inner = dialog.footer(move |_| {
            let (on_ok, ok) = (on_ok.clone(), ok.clone());
            let (on_cancel, cancel_scope) = (on_cancel.clone(), scope.clone());
            let cancel_button = match &cancel {
                Some(None) => None,
                Some(Some(text)) => Some(Button::new(text.clone())),
                None => Some(Button::new(crate::strings::KitMessage::Cancel)),
            }.map(|b| b.outline().on_click(move |cx| {
                if let (Some(f), Some(s)) = (&on_cancel, cancel_scope.get()) { crate::rx::enter(cx, s, |cx| f(cx)); }
                cx[refusal] = None;
                cx[open] = false;
            }));
            let mut confirm = match &ok { Some(text) => Button::new(text.clone()), None => Button::new(crate::strings::KitMessage::Ok) };
            confirm = if danger { confirm.danger() } else { confirm.primary() };
            let scope = scope.clone();
            let confirm = confirm.on_click(move |cx| {
                let verdict = match (&on_ok, scope.get()) {
                    (Some(f), Some(s)) => crate::rx::enter(cx, s, |cx| f(cx)).unwrap_or(Ok(())),
                    _ => Ok(()),
                };
                match verdict {
                    Ok(()) => { cx[refusal] = None; cx[open] = false; }
                    Err(why) => cx[refusal] = why,
                }
            });
            let mut row = crate::rx::row().items_center().gap_2()
                .child(crate::rx::show(move |cx| cx[refusal].is_some()).then(move |_| {
                    crate::rx::text(move |cx| cx[refusal].clone().unwrap_or_default()).role(Role::Alert)
                        .aria_label_with(move |cx| cx[refusal].clone().unwrap_or_default()).text_sm().text_color(crate::theme::ColorToken::Destructive).flex_1().into()
                }));
            if let Some(cancel) = cancel_button { row = row.child(cancel); }
            row.child(confirm).into()
        });
        crate::rx::view(move |cx| { this.set(Some(cx.this())); inner })
    }
}

controls! {
    { Popover => value(bool): open; id: id }
    { Dialog => value(bool): open; id: id; label: name; description: description }
    { Sheet => value(bool): 0.open; id: 0.id; description: 0.description }
    { AlertDialog => value(bool): open; id: dialog.id; description: dialog.description }
}

controls! { { HoverCard => value(bool): open } }
