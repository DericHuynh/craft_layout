//! Handles to mounted elements.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::graph::{self, El};
use crate::paint::Bounds;
use crate::reactive::{RawSignal, Scope, Signal};
use core::cell::Cell;

/// A mounted element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElementRef(pub(crate) El);

impl ElementRef {
    /// Where the element is drawn. Reactive: it updates after each layout.
    pub fn bounds(&self) -> Bounds {
        graph::with(|graph| graph.bounds_signal(self.0)).flatten().and_then(|bounds| bounds.get()).unwrap_or_default()
    }

    /// Give the element focus.
    pub fn focus(&self) {
        crate::events::focus(Some(self.0));
    }

    /// Whether the element has focus. Reactive.
    pub fn is_focused(&self) -> bool {
        graph::with(|graph| graph.state_signal(self.0)).flatten().and_then(|state| state.get()).is_some_and(|state| state & u64::from(graph::FOCUS) != 0)
    }

    /// Whether the pointer is over the element. Reactive.
    pub fn is_hovered(&self) -> bool {
        graph::with(|graph| graph.state_signal(self.0)).flatten().and_then(|state| state.get()).is_some_and(|state| state & u64::from(graph::HOVER) != 0)
    }
}

/// A slot for an element, filled when it mounts: `.node_ref(slot)`, with
/// `let slot = cx.node_ref();`.
pub struct NodeRef {
    signal: Signal<Option<ElementRef>>,
}

impl crate::reactive::Node for NodeRef {
    fn commit(&self) -> bool {
        crate::reactive::Node::commit(&self.signal)
    }
}

impl NodeRef {
    /// The element, once mounted. Reactive.
    pub fn get(&self) -> Option<ElementRef> {
        self.signal.get()
    }

    pub(crate) fn set(&self, el: Option<ElementRef>) {
        self.signal.set(el);
    }
}

/// Reads and sets a scroll container's offset: `.track_scroll(handle)`,
/// with `let handle = cx.scroll_handle();`.
pub struct ScrollHandle {
    /// Written by the graph after each scroll; owned by the runtime and
    /// disposed with the handle's scope.
    offset: RawSignal<(f32, f32)>,
    el: Cell<Option<El>>,
}

impl<'a, 'p> Scope<'a, 'p> {
    /// A slot for an element, filled when it mounts.
    pub fn node_ref(self) -> &'a NodeRef {
        self.signal_as(None, crate::reactive::Equals::partial_eq(), |signal| NodeRef { signal })
    }

    /// A handle to a scroll container's offset.
    pub fn scroll_handle(self) -> &'a ScrollHandle {
        let offset = RawSignal::new((0.0f32, 0.0f32));
        self.on_cleanup(move || offset.dispose());
        self.alloc(ScrollHandle { offset, el: Cell::new(None) })
    }
}

impl ScrollHandle {
    /// The scroll offset. Reactive.
    pub fn offset(&self) -> (f32, f32) {
        self.offset.get().unwrap_or_default()
    }

    /// Scroll to `offset`, clamped to the content.
    pub fn scroll_to(&self, offset: (f32, f32)) {
        if let Some(el) = self.el.get() {
            graph::send(graph::Command::ScrollTo(el, offset));
        }
    }

    /// The viewport and content sizes of the container. Reactive through the
    /// offset; read after layout.
    pub fn extent(&self) -> ((f32, f32), (f32, f32)) {
        let _ = self.offset();
        match self.el.get() {
            Some(el) => graph::with(|graph| {
                let bounds = graph.bounds(el).unwrap_or_default();
                ((bounds.width, bounds.height), graph.content_size(el))
            })
            .unwrap_or_default(),
            None => ((0.0, 0.0), (0.0, 0.0)),
        }
    }

    pub(crate) fn offset_signal(&self) -> RawSignal<(f32, f32)> {
        self.offset
    }

    pub(crate) fn attach(&self, el: El) {
        self.el.set(Some(el));
    }
}
