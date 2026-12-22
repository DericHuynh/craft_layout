//! Element events as values (`ui/docs/design/REDESIGN.md` 3.4): `.on(Click, |cx, e| ..)`.
//! Each event says what its handler is given, so the closure's arguments
//! need no annotations. A keymap action is an event itself
//! (`.on(EditAction::Duplicate, |cx, _| ..)`), and an app's own events
//! ([`AppEvent`]) bubble from where they are emitted (`Ui::emit`) to the
//! elements listening for them (`.on(listen::<RemoveRow>(), ..)`).

use super::{Element, Ui};
use crate::events::{ClickEvent, DragEvent, DropEvent, KeyEvent, MouseButton, PointerEvent, WheelEvent};

/// Something an element hears: an input event, a keymap action, or an
/// app's event. `.on(event, |cx, payload| ..)` runs the handler with the
/// event's payload.
pub trait On<'b>: Sized {
    /// What the handler is given.
    type Payload: ?Sized;
    #[doc(hidden)]
    fn attach(self, element: Element<'b>, f: impl Fn(&mut Ui<'b>, &Self::Payload) + 'b) -> Element<'b>;
}

/// A click, or an activation from the keyboard: where, which modifiers,
/// `stop_propagation`.
#[derive(Clone, Copy, Debug)]
pub struct Click;
/// A press of a mouse button on it.
#[derive(Clone, Copy, Debug)]
pub struct MouseDown(pub MouseButton);
/// A release of a mouse button on it.
#[derive(Clone, Copy, Debug)]
pub struct MouseUp(pub MouseButton);
/// The pointer moving over it.
#[derive(Clone, Copy, Debug)]
pub struct MouseMove;
/// A drag that starts on it: its start (a left press here), each move
/// while the button is held, wherever the pointer goes, and its end. The
/// press is not passed on, so an element around this one with a drag of
/// its own does not start one too. Once the pointer has moved more than a
/// few pixels the press is a drag and its release is no click, on this
/// element or under it; a press that barely moves still clicks.
#[derive(Clone, Copy, Debug)]
pub struct Drag;
/// A press on this element or a descendant was cancelled, e.g. by
/// Escape during a drag, touch panning or the host losing capture.
/// Use alongside `Drag` to discard transient UI without committing a drop.
#[derive(Clone, Copy, Debug)]
pub struct DragCancel;
/// The pointer coming over it (`true`) or leaving it.
#[derive(Clone, Copy, Debug)]
pub struct Hover;
/// The wheel turned over it.
#[derive(Clone, Copy, Debug)]
pub struct Wheel;
/// A key going down while it, or something in it, has focus.
#[derive(Clone, Copy, Debug)]
pub struct KeyDown;
/// Text typed while it has focus.
#[derive(Clone, Copy, Debug)]
pub struct Typed;
/// It taking focus (`true`) or losing it.
#[derive(Clone, Copy, Debug)]
pub struct Focus;
/// Focus coming inside it (`true`: it or a descendant took focus) or
/// leaving it.
#[derive(Clone, Copy, Debug)]
pub struct FocusWithin;
/// Something dropped on it: a drag from the app, or files from the
/// desktop.
#[derive(Clone, Copy, Debug)]
pub struct Dropped;
/// A press outside it or Escape, while it is an overlay (its dismissal).
#[derive(Clone, Copy, Debug)]
pub struct Dismiss;
/// Enter that nothing focused inside it used (a field without its own
/// submit, not a button, which Enter clicks): its default action, as a
/// form's submit. The nearest one from the focused element up runs.
#[derive(Clone, Copy, Debug)]
pub struct Submit;

macro_rules! input_event {
    ($ty:ty, $payload:ty, |$h:ident, $cx:ident, $id:ident| $push:expr) => {
        impl<'b> On<'b> for $ty {
            type Payload = $payload;
            fn attach(self, element: Element<'b>, f: impl Fn(&mut Ui<'b>, &$payload) + 'b) -> Element<'b> {
                element.bind(move |$h, $cx| { let $id = $cx.handler(move |cx, e: &$payload| f(cx, e)); $push })
            }
        }
    };
}

input_event!(Click, ClickEvent, |h, cx, id| h.click.push(alloc::boxed::Box::new(move |e| super::element::call(id, e))));
input_event!(MouseMove, PointerEvent, |h, cx, id| h.mouse_move.push(alloc::boxed::Box::new(move |e| super::element::call(id, e))));
input_event!(Wheel, WheelEvent, |h, cx, id| h.wheel.push(alloc::boxed::Box::new(move |e| super::element::call(id, e))));
input_event!(KeyDown, KeyEvent, |h, cx, id| h.key_down.push(alloc::boxed::Box::new(move |e| super::element::call(id, e))));
input_event!(Submit, (), |h, cx, id| h.submit.push(alloc::boxed::Box::new(move || super::element::call(id, &()))));
input_event!(DragCancel, (), |h, cx, id| h.drag_cancel.push(alloc::boxed::Box::new(move || super::element::call(id, &()))));
input_event!(Dropped, DropEvent, |h, cx, id| h.drop.push(alloc::boxed::Box::new(move |e| super::element::call(id, e))));
input_event!(Hover, bool, |h, cx, id| h.hover.push(alloc::boxed::Box::new(move |on| super::element::call(id, &on))));
input_event!(Focus, bool, |h, cx, id| h.focus.push(alloc::boxed::Box::new(move |on| super::element::call(id, &on))));
input_event!(FocusWithin, bool, |h, cx, id| h.focus_within.push(alloc::boxed::Box::new(move |on| super::element::call(id, &on))));

impl<'b> On<'b> for MouseDown {
    type Payload = PointerEvent;
    fn attach(self, element: Element<'b>, f: impl Fn(&mut Ui<'b>, &PointerEvent) + 'b) -> Element<'b> {
        let button = self.0;
        element.bind(move |h, cx| { let id = cx.handler(move |cx, e: &PointerEvent| f(cx, e)); h.mouse_down.push((button, alloc::boxed::Box::new(move |e| super::element::call(id, e)))) })
    }
}

impl<'b> On<'b> for MouseUp {
    type Payload = PointerEvent;
    fn attach(self, element: Element<'b>, f: impl Fn(&mut Ui<'b>, &PointerEvent) + 'b) -> Element<'b> {
        let button = self.0;
        element.bind(move |h, cx| { let id = cx.handler(move |cx, e: &PointerEvent| f(cx, e)); h.mouse_up.push((button, alloc::boxed::Box::new(move |e| super::element::call(id, e)))) })
    }
}

impl<'b> On<'b> for Typed {
    type Payload = str;
    fn attach(self, element: Element<'b>, f: impl Fn(&mut Ui<'b>, &str) + 'b) -> Element<'b> {
        element.bind(move |h, cx| {
            let id = cx.handler(move |cx, t: &alloc::string::String| f(cx, t));
            h.text.push(alloc::boxed::Box::new(move |t| super::element::call(id, &alloc::string::String::from(t))))
        })
    }
}

impl<'b> On<'b> for Drag {
    type Payload = DragEvent;
    fn attach(self, element: Element<'b>, f: impl Fn(&mut Ui<'b>, &DragEvent) + 'b) -> Element<'b> {
        use crate::events::DragPhase;
        element.bind(move |h, cx| {
            let from: &'b core::cell::Cell<Option<(f32, f32)>> = cx.alloc(core::cell::Cell::new(None));
            let f: &'b dyn Fn(&mut Ui<'b>, &DragEvent) = cx.alloc(f);
            let cancel = cx.handler(move |_, _: &()| from.set(None));
            h.drag_cancel.push(alloc::boxed::Box::new(move || super::element::call(cancel, &())));
            let drag = move |phase, e: &PointerEvent, at: (f32, f32)| DragEvent { phase, delta: (e.position.0 - at.0, e.position.1 - at.1), position: e.position, modifiers: e.modifiers };
            let down = cx.handler(move |cx, e: &PointerEvent| {
                from.set(Some(e.position));
                e.stop_propagation();
                f(cx, &drag(DragPhase::Start, e, e.position));
            });
            let moved = cx.handler(move |cx, e: &PointerEvent| if let Some(at) = from.get() && e.pressed {
                let event = drag(DragPhase::Move, e, at);
                // Moved past the slop, the press is a drag: its release clicks nothing.
                if libm::hypotf(event.delta.0, event.delta.1) > crate::events::DRAG_SLOP { crate::events::press_dragged(); }
                f(cx, &event)
            });
            let up = cx.handler(move |cx, e: &PointerEvent| if let Some(at) = from.take() { f(cx, &drag(DragPhase::End, e, at)) });
            h.mouse_down.push((MouseButton::Left, alloc::boxed::Box::new(move |e| super::element::call(down, e))));
            h.mouse_move.push(alloc::boxed::Box::new(move |e| super::element::call(moved, e)));
            h.mouse_up.push((MouseButton::Left, alloc::boxed::Box::new(move |e| super::element::call(up, e))));
        })
    }
}

impl<'b> On<'b> for Dismiss {
    type Payload = ();
    fn attach(self, mut element: Element<'b>, f: impl Fn(&mut Ui<'b>, &()) + 'b) -> Element<'b> {
        element.overlay_part().dismiss = Some(alloc::boxed::Box::new(move |cx, _| f(cx, &())));
        element
    }
}

impl<'b, A: crate::keymap::Action> On<'b> for A {
    /// An action has no payload.
    type Payload = ();
    fn attach(self, element: Element<'b>, f: impl Fn(&mut Ui<'b>, &()) + 'b) -> Element<'b> {
        let name = crate::keymap::action_name(&self);
        element.bind(move |h, cx| { let id = cx.handler(move |cx, (): &()| f(cx, &())); h.actions.push((name, alloc::boxed::Box::new(move || super::element::call(id, &())))) })
    }
}

/// An app's own event: emitted with [`Ui::emit`] where something happens
/// (a row's delete button), heard with `.on(listen::<E>(), ..)` by the
/// elements around it (the list). From inside a portal (a dialog, a menu)
/// it goes to the element that opened the portal, not the layer it draws
/// in.
///
/// ```
/// use craft_ui::prelude::*;
/// #[derive(Clone)]
/// struct RemoveRow(u32);
/// impl AppEvent for RemoveRow {}
/// #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)] enum Ids { Remove }
/// impl Names<kind::Id> for Ids {}
/// let mut app = Harness::rx(300.0, 100.0, |cx| {
///     let rows = cx.input(vec![1u32, 2, 3]);
///     column()
///         .on(listen::<RemoveRow>(), move |cx, e| cx[rows].retain(|&r| r != e.0))
///         .child(div().id(Ids::Remove).size(Axes::BOTH, px(20.0)).on(Click, |cx, _| cx.emit(RemoveRow(2))))
///         .child(text(move |cx| Text::data(format!("{:?}", cx[rows]))))
///         .into()
/// });
/// app.click(Ids::Remove);
/// assert_eq!(app.texts(), ["[1, 3]"]);
/// ```
pub trait AppEvent: Clone + 'static {
    /// Whether it goes on past the first element that listens for it.
    const BUBBLES: bool = false;
}

/// Listening for app event `E` ([`listen`]).
pub struct Listen<E>(core::marker::PhantomData<fn() -> E>);

/// Listening for app event `E`: `.on(listen::<RemoveRow>(), |cx, e| ..)`.
pub const fn listen<E: AppEvent>() -> Listen<E> { Listen(core::marker::PhantomData) }

impl<'b, E: AppEvent> On<'b> for Listen<E> {
    type Payload = E;
    fn attach(self, element: Element<'b>, f: impl Fn(&mut Ui<'b>, &E) + 'b) -> Element<'b> {
        element.bind(move |h, cx| {
            let id = cx.handler(move |cx, e: &E| f(cx, e));
            h.app.push((core::any::TypeId::of::<E>(), alloc::boxed::Box::new(move |e: &dyn core::any::Any| if let Some(e) = e.downcast_ref::<E>() { super::element::call(id, e) })))
        })
    }
}
