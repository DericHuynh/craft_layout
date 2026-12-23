//! Drag and drop in collections (`docs/design/COLLECTIONS.md` §8, Phase 6):
//! a listbox's, list's, table's or tree's items dragged to reorder, to
//! move into a folder, or to another collection, by the pointer, by a
//! finger after a long press, or from the keyboard as React Aria drags
//! (Enter starts; Tab, the arrows, Home, End and the page keys go through
//! the drop targets, each an indicator with a name; Enter drops; Escape
//! cancels; each step announced). Files from the desktop dropped on a
//! collection reach the same targets.
//!
//! A collection using [`DragAndDrop`] acts as a zone. It knows its items'
//! order (a [`Flow`]), and its rows ask it, each for its own key, whether
//! it is being dragged and whether a drop target is on, before or after it
//! (`which` and `members`, so a move of the target reruns the rows whose
//! indicator flips and no others). One drag goes on at a time in a window;
//! the zones hear of it through their handlers.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::a11y::{Orientation, Role, State};
use crate::events::{Key, KeyEvent, Modifiers, MouseButton, PointerEvent};
use crate::rx::collection::dnd::{self, DropKey, DropLabel, DropOperation, DropPosition, DropTarget, Flow, Operations};
use crate::rx::{Ctx, Element, HandlerId, Input, Owner, Text, Ui, Which, div};
use crate::strings::KitMessage;
use crate::style::Styled;
use crate::view::ElementRef;
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::any::Any;
use core::cell::{Cell, RefCell};

/// One dragged item with text in one or more named formats.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DragItem {
    formats: BTreeMap<String, String>,
}

impl DragItem {
    /// An item with data in one format, such as `text/plain`.
    pub fn text(format: impl Into<String>, value: impl Into<String>) -> Self {
        Self::default().with_text(format, value)
    }

    /// Adds another representation of the same item.
    pub fn with_text(mut self, format: impl Into<String>, value: impl Into<String>) -> Self {
        self.formats.insert(format.into(), value.into());
        self
    }

    /// This item's formats and the text offered in each.
    pub fn formats(&self) -> impl Iterator<Item = (&str, &str)> {
        self.formats.iter().map(|(format, value)| (format.as_str(), value.as_str()))
    }

    /// Its text in `format`, if offered.
    pub fn get_text(&self, format: &str) -> Option<&str> { self.formats.get(format).map(String::as_str) }
}

/// What a drop brings: typed data per item, any keys from a collection
/// of the same key type, and paths of files from the desktop.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DropItems<K> {
    /// The keys, when they came from a collection keyed as this one.
    pub keys: Vec<K>,
    /// Each item's `text/plain` representation, when provided.
    pub texts: Vec<String>,
    /// All representations of each text item, in the order dragged.
    pub data: Vec<DragItem>,
    /// Paths of files dropped.
    pub files: Vec<String>,
    /// Readable files from the host. Scripted lists of paths grant no read access.
    pub handles: Vec<crate::rx::components::FileHandle>,
}

/// Items of a collection dragged to another place in it (React Aria's
/// `onReorder`): `keys`, in their order, now go where `target` is.
#[derive(Clone, Debug, PartialEq)]
pub struct Reorder<K> {
    /// The keys moved.
    pub keys: Vec<K>,
    /// Before or after an item.
    pub target: DropTarget<K>,
    /// Move, copy or link.
    pub operation: DropOperation,
}

impl<K: Ord + Clone> Reorder<K> {
    /// `order` with the keys moved to the target ([`dnd::reorder`]).
    pub fn apply(&self, order: &[K]) -> Vec<K> { dnd::reorder(order, &self.keys, &self.target) }
}

/// Items dropped between this collection's items from elsewhere (React
/// Aria's `onInsert`).
#[derive(Clone, Debug, PartialEq)]
pub struct Insert<K> {
    /// What was dropped.
    pub items: DropItems<K>,
    /// Before or after an item.
    pub target: DropTarget<K>,
    /// Move, copy or link.
    pub operation: DropOperation,
}

/// Items dropped on an item (React Aria's `onItemDrop`): a folder taking
/// files.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemDrop<K> {
    /// What was dropped.
    pub items: DropItems<K>,
    /// The item dropped on.
    pub key: K,
    /// Whether they came from this collection.
    pub internal: bool,
    /// Move, copy or link.
    pub operation: DropOperation,
}

/// Items dropped on the collection as a whole (React Aria's `onRootDrop`).
#[derive(Clone, Debug, PartialEq)]
pub struct RootDrop<K> {
    /// What was dropped.
    pub items: DropItems<K>,
    /// Whether they came from this collection.
    pub internal: bool,
    /// Move, copy or link.
    pub operation: DropOperation,
}

/// Items of a tree moved within it (React Aria's `onMove`): into a folder
/// (`On`), or before or after an item, under that item's parent.
#[derive(Clone, Debug, PartialEq)]
pub struct Move<K> {
    /// The keys moved, in their order.
    pub keys: Vec<K>,
    /// Where they go.
    pub target: DropTarget<K>,
    /// Move, copy or link.
    pub operation: DropOperation,
}

/// A drag from this collection ended (React Aria's `onDragEnd`): dropped
/// with `operation`, or `Cancel`. A move to another collection takes the
/// keys out of this one.
#[derive(Clone, Debug, PartialEq)]
pub struct DragEnd<K> {
    /// The keys dragged.
    pub keys: Vec<K>,
    /// What the drop did, `Cancel` for none.
    pub operation: DropOperation,
    /// Whether it dropped in this collection.
    pub internal: bool,
}

type Handler<'b, E> = Option<Box<dyn Fn(&mut Ui<'b>, &E) + 'b>>;

/// The operations and payload kinds available to a drop target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropOffer<'a> {
    /// The source's allowed operations, narrowed by the user's modifiers.
    pub operations: Operations,
    /// Whether it carries text.
    pub has_text: bool,
    /// Whether it carries files.
    pub has_files: bool,
    /// MIME types advertised by the files. A platform may withhold them
    /// until drop, in which case the list is empty even with files.
    pub file_types: &'a [String],
}

pub(crate) type DropOperationRule<'b> = Box<dyn Fn(&Ctx<'b>, DropOffer<'_>) -> DropOperation + 'b>;
type ItemPredicate<'b, K> = &'b dyn Fn(&Ctx<'b>, &K) -> bool;
type IndicatorContent<'b, K> = Box<dyn for<'c> Fn(&mut Ui<'c>, &DropTarget<K>) -> crate::rx::View<'c> + 'b>;
/// Builds preview content for a drag, once per gesture. Moving the pointer
/// repositions the portal without rebuilding its children.
pub type PreviewContent<'b, K> = Box<dyn for<'c> Fn(&mut crate::rx::Sub<'c, 'b>, &[K]) -> crate::rx::View<'c> + 'b>;

/// Customize a drag source's floating representation. Receives the actual
/// dragged items (including multiple selection), or the panel id for a dock.
/// The framework supplies placement, outline, shadow and cancellation.
/// The view is decorative. Keep interactive controls in the source.
pub trait DragPreview<'b>: Sized {
    /// Item type supplied to the preview renderer.
    type Item: 'static;

    #[doc(hidden)]
    fn preview_slot(&mut self) -> &mut Option<PreviewContent<'b, Self::Item>>;

    /// Replace the default label with a view. This does not enable dragging.
    fn drag_preview(mut self, render: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>, &[Self::Item]) -> crate::rx::View<'c> + 'b) -> Self {
        *self.preview_slot() = Some(Box::new(render));
        self
    }
}

impl<'b, K: 'static> DragPreview<'b> for DragAndDrop<'b, K> {
    type Item = K;
    fn preview_slot(&mut self) -> &mut Option<PreviewContent<'b, K>> { &mut self.preview_content }
}

/// Preserve the grab point, including a handle far from the start edge.
/// Scale that anchor with the default card when compacting a large row.
pub(crate) fn preview_geometry(
    b: crate::paint::Bounds,
    from: (f32, f32),
    custom: bool,
) -> ((f32, f32), (f32, f32)) {
    let size = (b.width.clamp(72.0, 360.0), b.height.clamp(32.0, 80.0));
    let (x, y) = (from.0 - b.x, from.1 - b.y);
    let offset = if custom { (x, y) }
        else { (x * size.0 / b.width.max(1.0), y * size.1 / b.height.max(1.0)) };
    (size, offset)
}

/// One visual treatment for collection items, dock tabs and raw payloads.
/// An outline consumes no layout space, so custom views keep their origin.
pub(crate) fn preview_layer<'b>(
    point: Input<'b, (f32, f32)>,
    custom: Option<crate::rx::View<'b>>,
    title: Text,
    size: Option<(f32, f32)>,
) -> crate::rx::View<'b> {
    use crate::rx::{At, label};
    use crate::style::px;
    let colors = crate::theme::colors();
    let frame = div()
        .place(At::at_point(point, crate::graph::Placement::BottomStart))
        .pointer_events_none().inert(|_| true)
        .rounded_md().shadow_lg().outline(1.0, colors.primary).outline_offset(-1.0);
    let frame = if let Some(view) = custom {
        frame.child(view)
    } else {
        let mut card = frame.bg(colors.popover).text_color(colors.popover_foreground)
            .px_3().py_1().justify_center().text_sm().font_medium().max_w(px(360.0));
        if let Some((width, height)) = size {
            card = card.w(px(width)).h(px(height));
        }
        card.child(label(title).truncate())
    };
    crate::rx::portal(frame)
}

#[derive(Clone, PartialEq)]
struct Preview<K> {
    keys: Vec<K>,
    title: String,
    size: Option<(f32, f32)>,
}

/// How a collection takes part in drag and drop: which of its items drag,
/// what drops it takes, and what it does with them (React Aria's
/// `useDragAndDrop` options). Give it to a collection with its
/// `.drag_and_drop(..)`, or use the collection's own `.on_reorder(..)`
/// and the rest.
pub struct DragAndDrop<'b, K: 'static> {
    pub(crate) draggable: Option<Box<dyn Fn(&Ctx<'b>, &K) -> bool + 'b>>,
    disabled: Option<Box<dyn Fn(&Ctx<'b>) -> bool + 'b>>,
    pub(crate) drag_items: Option<Box<dyn Fn(&Ctx<'b>, &[K]) -> Vec<DragItem> + 'b>>,
    pub(crate) drags: bool,
    pub(crate) pointer_from_handle: bool,
    /// Whether a tree move may make a leaf into a branch.
    pub(crate) move_onto_item: bool,
    /// The cell role for keyboard drop indicators exposed as sibling rows.
    pub(crate) indicator_cell: Option<Role>,
    indicator_content: Option<IndicatorContent<'b, K>>,
    preview_content: Option<PreviewContent<'b, K>>,
    pub(crate) operations: Operations,
    pub(crate) preferred: Option<DropOperation>,
    pub(crate) drop_operation: Option<DropOperationRule<'b>>,
    pub(crate) accepts_keys: bool,
    pub(crate) accepts_text: bool,
    pub(crate) accepts_files: bool,
    pub(crate) root_droppable: Option<Box<dyn Fn(&Ctx<'b>) -> bool + 'b>>,
    pub(crate) root_name: Option<Text>,
    pub(crate) item_droppable: Option<Box<dyn Fn(&Ctx<'b>, &K) -> bool + 'b>>,
    pub(crate) on_reorder: Handler<'b, Reorder<K>>,
    pub(crate) on_insert: Handler<'b, Insert<K>>,
    pub(crate) on_move: Handler<'b, Move<K>>,
    pub(crate) on_item_drop: Handler<'b, ItemDrop<K>>,
    pub(crate) on_root_drop: Handler<'b, RootDrop<K>>,
    pub(crate) on_drag_start: Handler<'b, Vec<K>>,
    pub(crate) on_drag_end: Handler<'b, DragEnd<K>>,
}

impl<K: 'static> Default for DragAndDrop<'_, K> {
    fn default() -> Self { Self::new() }
}

impl<'b, K: 'static> DragAndDrop<'b, K> {
    /// Nothing drags and nothing drops yet.
    pub fn new() -> Self {
        DragAndDrop {
            draggable: None,
            disabled: None,
            drag_items: None,
            drags: false,
            pointer_from_handle: false,
            move_onto_item: false,
            indicator_cell: None,
            indicator_content: None,
            preview_content: None,
            operations: Operations::ALL,
            preferred: None,
            drop_operation: None,
            accepts_keys: true,
            accepts_text: false,
            accepts_files: false,
            root_droppable: None,
            root_name: None,
            item_droppable: None,
            on_reorder: None,
            on_insert: None,
            on_move: None,
            on_item_drop: None,
            on_root_drop: None,
            on_drag_start: None,
            on_drag_end: None,
        }
    }
    /// Its items drag (every one, or those `f` holds draggable).
    pub fn draggable(mut self, f: impl Fn(&Ctx<'b>, &K) -> bool + 'b) -> Self { self.drags = true; self.draggable = Some(Box::new(f)); self }
    /// Disables this collection's drag sources and drop targets while the rule holds.
    pub fn disabled_when(mut self, rule: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.disabled = Some(Box::new(rule)); self }
    /// Start pointer drags on the row's drag handle rather than across its content.
    pub fn pointer_from_handle(mut self) -> Self { self.pointer_from_handle = true; self }
    /// Supplies the content of each drop indicator while retaining its name,
    /// focus behavior, and keyboard controls.
    pub fn render_drop_indicator(mut self, f: impl for<'c> Fn(&mut Ui<'c>, &DropTarget<K>) -> crate::rx::View<'c> + 'b) -> Self {
        self.indicator_content = Some(Box::new(f));
        self
    }
    /// Renders the dragged keys at the source row's offset from the pointer.
    pub fn render_drag_preview(self, f: impl for<'c> Fn(&mut Ui<'c>, &[K]) -> crate::rx::View<'c> + 'b) -> Self {
        self.drag_preview(move |cx, keys| f(cx, keys))
    }
    /// Builds the dragged data from the carried keys. By default each item
    /// offers its collection label as `text/plain`.
    pub fn drag_items(mut self, f: impl Fn(&Ctx<'b>, &[K]) -> Vec<DragItem> + 'b) -> Self {
        self.drags = true;
        self.drag_items = Some(Box::new(f));
        self
    }
    /// What a drag from it may do where it drops (all by default).
    pub fn allowed_operations(mut self, ops: Operations) -> Self { self.operations = ops; self }
    /// What a drop does when the modifiers held say nothing.
    pub fn preferred_operation(mut self, op: DropOperation) -> Self { self.preferred = Some(op); self }
    /// Chooses an operation from the source's offer. An unavailable operation
    /// or [`Cancel`](DropOperation::Cancel) declines the drop.
    pub fn drop_operation(mut self, f: impl Fn(&Ctx<'b>, DropOffer<'_>) -> DropOperation + 'b) -> Self {
        self.drop_operation = Some(Box::new(f));
        self
    }
    /// Takes text dropped (from another collection keyed otherwise, or
    /// another widget).
    pub fn accept_text(mut self) -> Self { self.accepts_text = true; self }
    /// Takes files dropped from the desktop.
    pub fn accept_files(mut self) -> Self { self.accepts_files = true; self }
    /// Does not take items from other collections keyed as it is.
    pub fn refuse_items(mut self) -> Self { self.accepts_keys = false; self }
    /// Only the items `f` holds take drops on them (React Aria's
    /// `shouldAcceptItemDrop`).
    pub fn item_droppable(mut self, f: impl Fn(&Ctx<'b>, &K) -> bool + 'b) -> Self { self.item_droppable = Some(Box::new(f)); self }
    /// Its items drag to other places in it; `f` puts them there.
    pub fn on_reorder(mut self, f: impl Fn(&mut Ui<'b>, &Reorder<K>) + 'b) -> Self { self.drags = true; self.on_reorder = Some(Box::new(f)); self }
    /// It takes items from elsewhere between its items.
    pub fn on_insert(mut self, f: impl Fn(&mut Ui<'b>, &Insert<K>) + 'b) -> Self { self.on_insert = Some(Box::new(f)); self }
    /// Its items move within it, into folders too (a tree's).
    pub fn on_move(mut self, f: impl Fn(&mut Ui<'b>, &Move<K>) + 'b) -> Self { self.drags = true; self.on_move = Some(Box::new(f)); self }
    /// Its items take drops on them.
    pub fn on_item_drop(mut self, f: impl Fn(&mut Ui<'b>, &ItemDrop<K>) + 'b) -> Self { self.on_item_drop = Some(Box::new(f)); self }
    /// It takes drops as a whole.
    pub fn on_root_drop(mut self, f: impl Fn(&mut Ui<'b>, &RootDrop<K>) + 'b) -> Self { self.on_root_drop = Some(Box::new(f)); self }
    /// Runs as a drag from it starts, with the keys dragged.
    pub fn on_drag_start(mut self, f: impl Fn(&mut Ui<'b>, &Vec<K>) + 'b) -> Self { self.drags = true; self.on_drag_start = Some(Box::new(f)); self }
    /// Its items drag; `f` runs as a drag from it ends.
    pub fn on_drag_end(mut self, f: impl Fn(&mut Ui<'b>, &DragEnd<K>) + 'b) -> Self { self.drags = true; self.on_drag_end = Some(Box::new(f)); self }
    /// Applying a configuration after a component preview keeps that
    /// preview unless the configuration supplies its own renderer.
    pub(crate) fn install(mut self, target: &mut Option<Self>) {
        if self.preview_content.is_none() {
            self.preview_content = target.as_mut().and_then(|old| old.preview_content.take());
        }
        *target = Some(self);
    }
}

/// The builders a collection gets for drag and drop, kept in its field
/// `$field: Option<DragAndDrop<'b, K>>`.
macro_rules! dnd_builders {
    ($field:ident) => {
        /// Takes part in drag and drop as `config` says.
        pub fn drag_and_drop(mut self, config: $crate::rx::drag::DragAndDrop<'b, K>) -> Self { config.install(&mut self.$field); self }
        /// Its items drag to other places in it; `f` puts them there
        /// (React Aria's `onReorder`).
        pub fn on_reorder(mut self, f: impl Fn(&mut $crate::rx::Ui<'b>, &$crate::rx::drag::Reorder<K>) + 'b) -> Self { self.$field = Some(self.$field.take().unwrap_or_default().on_reorder(f)); self }
        /// It takes items from elsewhere between its items (`onInsert`).
        pub fn on_insert(mut self, f: impl Fn(&mut $crate::rx::Ui<'b>, &$crate::rx::drag::Insert<K>) + 'b) -> Self { self.$field = Some(self.$field.take().unwrap_or_default().on_insert(f)); self }
        /// Its items move within it, into folders too (`onMove`).
        pub fn on_move(mut self, f: impl Fn(&mut $crate::rx::Ui<'b>, &$crate::rx::drag::Move<K>) + 'b) -> Self { self.$field = Some(self.$field.take().unwrap_or_default().on_move(f)); self }
        /// Its items take drops on them (`onItemDrop`).
        pub fn on_item_drop(mut self, f: impl Fn(&mut $crate::rx::Ui<'b>, &$crate::rx::drag::ItemDrop<K>) + 'b) -> Self { self.$field = Some(self.$field.take().unwrap_or_default().on_item_drop(f)); self }
        /// It takes drops as a whole (`onRootDrop`).
        pub fn on_root_drop(mut self, f: impl Fn(&mut $crate::rx::Ui<'b>, &$crate::rx::drag::RootDrop<K>) + 'b) -> Self { self.$field = Some(self.$field.take().unwrap_or_default().on_root_drop(f)); self }
        /// Its items drag; `f` runs as a drag from it ends (`onDragEnd`).
        pub fn on_drag_end(mut self, f: impl Fn(&mut $crate::rx::Ui<'b>, &$crate::rx::drag::DragEnd<K>) + 'b) -> Self { self.$field = Some(self.$field.take().unwrap_or_default().on_drag_end(f)); self }
    };
}
pub(crate) use dnd_builders;

/// What a collection tells its zone: its order, its items' names, its
/// focus and selection, and how to move them.
pub(crate) struct Wiring<'b, K: 'static> {
    /// Lends the items' order.
    pub flow: &'b dyn Fn(&Ctx<'b>, &mut dyn FnMut(&dyn Flow<K>)),
    /// An item's name.
    pub text: &'b dyn Fn(&Ctx<'b>, &K) -> String,
    /// The focused item.
    pub focused: &'b dyn Fn(&Ctx<'b>) -> Option<K>,
    /// The selected items, in order.
    pub selected: &'b dyn Fn(&Ctx<'b>) -> Vec<K>,
    /// Whether the collection disables this row.
    pub disabled: &'b dyn Fn(&Ctx<'b>, &K) -> bool,
    /// Focuses an item (and its row, mounted here, as the collection's
    /// focus goes).
    pub focus: &'b dyn Fn(&mut Ui<'b>, &K, Option<ElementRef>),
    /// Selects these items alone.
    pub select: &'b dyn Fn(&mut Ui<'b>, &[K]),
    /// Scrolls an item's row into view (mounting it).
    pub reveal: &'b dyn Fn(&mut Ui<'b>, &K),
    /// Whether an item has an action (Enter runs it; Alt+Enter drags).
    pub acts: &'b dyn Fn(&Ctx<'b>, &K) -> bool,
    /// For an item that holds others: whether it is expanded.
    pub folder: Option<&'b dyn Fn(&Ctx<'b>, &K) -> Option<bool>>,
    /// Expands an item.
    pub expand: Option<&'b dyn Fn(&mut Ui<'b>, &K)>,
    /// Scrolls the collection's viewport by pixels.
    pub scroll_by: Option<&'b dyn Fn(&mut Ui<'b>, f32) -> bool>,
    /// Which way the items run.
    pub orientation: Orientation,
    /// The number of items in each line of a grid, when there is one.
    pub line_len: Option<usize>,
    /// Laid out right to left.
    pub rtl: super::components::Flag<'b>,
    /// Modifiers as a Mac takes them.
    pub mac: bool,
    /// Focus goes back to the collection's own element after a drop (its
    /// items are its active descendants).
    pub focus_root: bool,
    /// The role each drop indicator has (an option in a listbox, a row in
    /// a grid or tree).
    pub role: Role,
    /// How far its content has moved sideways in it, where the collection's
    /// own element scrolls it: the ring around the collection stays.
    pub moved: Option<&'b dyn Fn(&Ctx<'b>) -> f32>,
}

fn assistive_drop_hint(cx: &Ctx<'_>) -> Text {
    Text::from(if coarse_pointer(cx) { KitMessage::DropTouchHint } else { KitMessage::DropClickHint })
}

fn coarse_pointer(cx: &Ctx<'_>) -> bool {
    crate::env::get(cx, crate::env::Pref(crate::condition::Pref::CoarsePointer))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragInput { Pointer, Keyboard, Accessible }

/// What a zone is told by the drag going on.
#[derive(Clone, Debug)]
pub(crate) enum Call {
    /// The pointer is over it at a window point.
    Over(f32, f32),
    /// Offer or deliver files dragged from outside the window.
    ExternalFiles(Rc<ExternalFiles>, Rc<Cell<DropOperation>>),
    /// The pointer left it.
    Leave,
    /// Drop on its target.
    Drop,
    /// Start an assistive-technology drag on a mounted row.
    AccessibleStart(ElementRef),
    /// A screen reader confirmed a native drag from this touch press.
    AssistiveTouchStart(u64, Rc<Cell<bool>>),
    /// Show the eligible destinations as assistive-technology controls.
    AccessibleExplore,
    /// A keyboard drag started in the window.
    KeyboardExplore,
    /// Move to the permanent control for a root drop, or to the source.
    AccessibleFocus { source: bool, element: ElementRef },
    /// A keyboard drag comes to it. The initial target uses its collection's
    /// last focus or selection. Tab and Shift+Tab use the first or last target.
    Arrive { from: u64, forward: Option<bool> },
    /// The drag is over: forget it.
    End,
    /// A drag from it ended: what the drop did.
    Finished,
}

/// Browser file offers carry MIME metadata. A delivery also includes the
/// names made available by the browser.
#[derive(Debug)]
pub(crate) struct ExternalFiles {
    pub point: (f32, f32),
    pub types: Vec<String>,
    pub names: Option<Vec<String>>,
    pub handles: Vec<crate::rx::components::FileHandle>,
    pub operations: Operations,
    pub modifiers: Modifiers,
}

/// The drag going on in a window.
struct Session {
    /// The zone it started in.
    source: u64,
    /// The keys, as a `Vec` of the source's key type.
    keys: Rc<dyn Any>,
    /// The item that started the drag, even when the selection starts elsewhere.
    origin: Box<dyn Any>,
    /// The items as supplied by the source.
    data: Vec<DragItem>,
    /// What it may do where it drops.
    ops: Operations,
    input: DragInput,
    /// The element a screen-reader user activates to cancel.
    origin_element: Option<ElementRef>,
    /// The data row owned by an activated drag grip.
    origin_row: Option<ElementRef>,
    /// The source or drop indicator last focused during an assistive drag.
    accessible_element: Option<ElementRef>,
    /// The zone the pointer (or the keyboard's target) is in.
    over: Option<u64>,
    /// The modifiers held.
    modifiers: Modifiers,
    /// What the drop did, once it has.
    result: DropOperation,
}

/// A zone as the window lists it.
#[derive(Clone)]
struct Entry {
    id: u64,
    call: HandlerId<Call>,
    root: Rc<Cell<Option<ElementRef>>>,
    accessible_sources: Rc<RefCell<Vec<ElementRef>>>,
    accessible_root: Rc<Cell<Option<ElementRef>>>,
    accessible_indicators: Rc<RefCell<Vec<ElementRef>>>,
    accessible_rows: Rc<RefCell<Vec<ElementRef>>>,
    live: Rc<Cell<Option<ElementRef>>>,
}

crate::local::window_local! {
    static SESSION: RefCell<Option<Session>> = RefCell::new(None);
    static EXTERNAL_TARGET: Cell<Option<u64>> = Cell::new(None);
    static ZONES: RefCell<Vec<Entry>> = RefCell::new(Vec::new());
    static NEXT: Cell<u64> = Cell::new(1);
}

/// Whether a drag is going on in the window.
pub fn dragging() -> bool { SESSION.with(|s| s.borrow().is_some()) }

pub(crate) fn accessible_dragging() -> bool {
    SESSION.with(|s| s.borrow().as_ref().is_some_and(|s| s.input == DragInput::Accessible))
}

fn keyboard_dragging() -> bool {
    SESSION.with(|s| s.borrow().as_ref().is_some_and(|s| s.input == DragInput::Keyboard))
}

/// The sources with an activation action and, during an accessible drag,
/// the source, drop controls and live announcements to expose.
pub(crate) fn accessibility_nodes() -> (Vec<crate::graph::El>, Option<Vec<crate::graph::El>>) {
    let origin = SESSION.with(|s| s.borrow().as_ref().filter(|s| s.input == DragInput::Accessible).map(|s| (s.source, s.origin_element, s.origin_row)));
    ZONES.with(|zones| {
        let zones = zones.borrow();
        let sources = zones.iter().flat_map(|entry| entry.accessible_sources.borrow().clone()).map(|node| node.0).collect();
        let exposed = origin.map(|(source, origin, row)| {
            let announcements = zones.iter().filter(|entry| entry.id == source || entry.accessible_root.get().is_some() || !entry.accessible_indicators.borrow().is_empty())
                .filter_map(|entry| entry.live.get());
            origin.into_iter().chain(row.filter(|row| Some(*row) != origin))
                .chain(zones.iter().filter_map(|entry| entry.accessible_root.get()))
                .chain(zones.iter().flat_map(|entry| entry.accessible_indicators.borrow().clone()))
                .chain(zones.iter().flat_map(|entry| entry.accessible_rows.borrow().clone()))
                .chain(announcements).map(|node| node.0).collect()
        });
        (sources, exposed)
    })
}

fn first_accessible_target(entry: &Entry) -> Option<ElementRef> {
    entry.accessible_root.get().filter(ElementRef::exposed_to_focus).or_else(|| {
        entry.accessible_indicators.borrow().iter().copied().find(ElementRef::exposed_to_focus)
    })
}

fn accessible_zone(target: ElementRef, source: bool) -> Option<u64> {
    ZONES.with(|zones| zones.borrow().iter().find(|entry| {
        if source { entry.accessible_sources.borrow().contains(&target) }
        else { entry.accessible_root.get() == Some(target) || entry.accessible_indicators.borrow().contains(&target) }
    }).map(|entry| entry.id))
}

pub(crate) fn activate_accessible(target: crate::graph::El) -> bool {
    let target = ElementRef(target);
    if accessible_dragging() {
        let is_origin = SESSION.with(|s| s.borrow().as_ref().is_some_and(|s| [s.origin_element, s.origin_row].contains(&Some(target))));
        if is_origin {
            finish_session(false);
        } else if target.exposed_to_focus() && let Some(id) = accessible_zone(target, false) {
            send(id, Call::AccessibleFocus { source: false, element: target });
            target.focus();
            finish_session(true);
        }
        return true;
    }
    if !dragging() && target.exposed_to_focus() && let Some(id) = accessible_zone(target, true) {
        send(id, Call::AccessibleStart(target));
        return true;
    }
    false
}

/// A virtual drag limits focus to the source and available drop controls.
pub(crate) fn allow_accessible_focus(target: Option<crate::graph::El>) -> bool {
    let Some((source, origin, row, focused)) = SESSION.with(|s| {
        s.borrow().as_ref().filter(|s| s.input == DragInput::Accessible)
            .map(|s| (s.source, s.origin_element, s.origin_row, s.accessible_element))
    }) else { return true; };
    let Some(target) = target.map(ElementRef).filter(ElementRef::exposed_to_focus) else { return false; };
    let is_origin = Some(target) == origin || Some(target) == row;
    let id = if is_origin { Some(source) } else { accessible_zone(target, false) };
    let Some(id) = id else { return false; };
    if focused != Some(target) { send(id, Call::AccessibleFocus { source: is_origin, element: target }); }
    true
}

fn finish_session(drop: bool) {
    let Some((source, over)) = SESSION.with(|s| s.borrow().as_ref().map(|s| (s.source, s.over))) else { return; };
    if drop && let Some(over) = over { send(over, Call::Drop); }
    send(source, Call::Finished);
    send_all(Call::End);
}

/// Releases a collection's pointer drag when its press is canceled.
pub(crate) fn cancel_pointer_drag() {
    if SESSION.with(|session| session.borrow().as_ref().is_some_and(|drag| drag.input == DragInput::Pointer)) {
        finish_session(false);
    }
}

fn send(id: u64, call: Call) {
    let entry = ZONES.with(|z| z.borrow().iter().find(|e| e.id == id).cloned());
    if let Some(e) = entry { crate::rx::element::call_handler(e.call, &call); }
}

fn send_all(call: Call) {
    let all: Vec<Entry> = ZONES.with(|z| z.borrow().clone());
    for e in all { crate::rx::element::call_handler(e.call, &call); }
}

/// Route an external file drag along the actual hit path, from the
/// innermost zone outwards. Previewing updates the target without dropping.
pub(crate) fn external_files(offer: Option<ExternalFiles>) -> DropOperation {
    let mut over = None;
    let result = Rc::new(Cell::new(DropOperation::Cancel));
    if let Some(offer) = offer && !dragging() {
        crate::app::settle();
        let (x, y) = offer.point;
        let path = crate::graph::with(|graph| graph.hit(x, y).map(|hit| graph.path(hit))).flatten().unwrap_or_default();
        let ids = ZONES.with(|zones| {
            let zones = zones.borrow();
            path.into_iter().filter_map(|node| zones.iter().find(|entry| entry.root.get() == Some(ElementRef(node))).map(|entry| entry.id))
                .collect::<Vec<_>>()
        });
        let offer = Rc::new(offer);
        for id in ids {
            send(id, Call::ExternalFiles(offer.clone(), result.clone()));
            if result.get() != DropOperation::Cancel {
                if offer.names.is_none() { over = Some(id); }
                break;
            }
        }
    }
    let previous = EXTERNAL_TARGET.with(|target| target.replace(over));
    if let Some(previous) = previous && Some(previous) != over { send(previous, Call::Leave); }
    crate::app::settle();
    result.get()
}

/// Try the zones of the held touch, from the pressed row outwards. An
/// action that is still entering selection mode has no armed drag.
pub(crate) fn start_assistive_touch(press: u64) -> bool {
    let path = crate::graph::with(|graph| graph.pointer.pressed.clone()).unwrap_or_default();
    let ids = ZONES.with(|zones| {
        let zones = zones.borrow();
        path.into_iter().filter_map(|node| zones.iter().find(|entry| entry.root.get() == Some(ElementRef(node))).map(|entry| entry.id))
            .collect::<Vec<_>>()
    });
    let started = Rc::new(Cell::new(false));
    for id in ids {
        send(id, Call::AssistiveTouchStart(press, started.clone()));
        if started.get() { return true; }
    }
    false
}

/// The zone at a window point: the smallest whose root holds it.
fn zone_at(x: f32, y: f32) -> Option<u64> {
    let all: Vec<Entry> = ZONES.with(|z| z.borrow().clone());
    all.iter()
        .filter_map(|e| { let b = e.root.get()?.bounds(); (x >= b.x && x < b.x + b.width && y >= b.y && y < b.y + b.height).then_some((e.id, b.width * b.height)) })
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(core::cmp::Ordering::Equal))
        .map(|(id, _)| id)
}

/// The zones in reading order (top to bottom, then left to right): where
/// Tab takes a keyboard drag.
fn zones_in_order() -> Vec<u64> {
    let mut zones = exposed_zones();
    let mut at = 0;
    while at < zones.len() {
        let root = zones[at].1;
        if let Some(last) = (at + 1..zones.len()).rfind(|&index| root != zones[index].1 && root.contains(zones[index].1)) {
            zones[at..=last].rotate_left(1);
        } else {
            at += 1;
        }
    }
    zones.into_iter().map(|(id, _)| id).collect()
}

fn exposed_zones() -> Vec<(u64, ElementRef)> {
    placed_zones().into_iter().filter(|(_, root)| root.exposed_to_focus()).collect()
}

fn initial_zones(source: u64, origin: Option<ElementRef>) -> Vec<u64> {
    let roots = exposed_zones();
    let at = origin.map(|origin| origin.bounds());
    let mut candidates: Vec<_> = roots.iter().filter_map(|&(id, root)| {
        if id == source { return None; }
        let depth = roots.iter().filter(|&&(other, ancestor)| other != id && ancestor.contains(root)).count();
        let ancestor = origin.is_some_and(|origin| root.contains(origin));
        let distance = at.map_or(0.0, |at| {
            let bounds = root.bounds();
            let dx = at.x - bounds.x;
            let dy = at.y - bounds.y;
            dx * dx + dy * dy
        });
        Some((!ancestor, if ancestor { 0.0 } else { distance }, core::cmp::Reverse(depth), id))
    }).collect();
    candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)).then_with(|| a.2.cmp(&b.2)));
    candidates.into_iter().map(|(_, _, _, id)| id).collect()
}

fn placed_zones() -> Vec<(u64, ElementRef)> {
    let all: Vec<Entry> = ZONES.with(|z| z.borrow().clone());
    let mut placed: Vec<_> = all.iter().filter_map(|e| {
        let root = e.root.get()?;
        let bounds = root.bounds();
        Some(((bounds.y, bounds.x, e.id), root))
    }).collect();
    placed.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
    placed.into_iter().map(|((_, _, id), root)| (id, root)).collect()
}

/// A target can become inert or hidden without unmounting. Once layout and
/// state settle, advance an active keyboard drag to the next exposed target.
pub(crate) fn recover_hidden_keyboard_target() -> bool {
    let Some((source, target, input, origin, focused)) = SESSION.with(|s| s.borrow().as_ref().filter(|s| s.input != DragInput::Pointer)
        .and_then(|s| s.over.map(|target| (s.source, target, s.input, s.origin_element, s.accessible_element)))) else { return false; };
    if input == DragInput::Accessible {
        if focused.is_some_and(|el| el.exposed_to_focus()) { return false; }
        let next = ZONES.with(|zones| zones.borrow().iter().find_map(first_accessible_target));
        if let Some(el) = next.or_else(|| origin.filter(ElementRef::exposed_to_focus)) { el.focus(); }
        else { finish_session(false); }
        return true;
    }
    let exposed = ZONES.with(|z| z.borrow().iter().find(|entry| entry.id == target).and_then(|entry| entry.root.get()))
        .is_some_and(|root| root.exposed_to_focus());
    if exposed { return false; }
    let order = placed_zones();
    let after = order.iter().position(|&(id, _)| id == target).map_or(0, |i| i + 1);
    for &(id, root) in order[after..].iter().chain(&order[..after]) {
        if id != source && id != target && root.exposed_to_focus() {
            send(id, Call::Arrive { from: target, forward: Some(true) });
        }
    }
    if source != target && order.iter().any(|&(id, root)| id == source && root.exposed_to_focus()) {
        send(source, Call::Arrive { from: target, forward: Some(true) });
    }
    if SESSION.with(|s| s.borrow().as_ref().is_some_and(|s| s.over == Some(target))) {
        send(source, Call::Finished);
        send_all(Call::End);
    }
    true
}

/// What a drop coming to a zone carries, as its validity asks.
struct Incoming<'a, K> {
    internal: bool,
    keys: Option<Vec<K>>,
    text: bool,
    files: bool,
    file_types: &'a [String],
    operations: Operations,
    modifiers: Modifiers,
}

/// A press on a row that may become a drag.
struct Press<K> {
    key: K,
    from: (f32, f32),
    touch: bool,
    number: Option<u64>,
    started: bool,
}

/// What a row's own content may ask of drag and drop (React Aria's
/// `isDragging` and `isDropTarget` render props), per key: a target moving
/// over the rows runs again only the rules of rows whose answer flips.
pub struct RowStates<'b, K: 'static> {
    zone: Option<&'b Zone<'b, K>>,
    grip: Option<&'b Grip<'b>>,
    key: K,
}

/// What [`RowStates::drag_handle`] asks of a zone whose items drag: kept
/// apart, as it has no context and so may run after the zone has gone.
struct Grip<'b> {
    this: Owner<'b>,
    /// Pointers drag by the handle alone.
    pointer: bool,
    /// Folders open and rows show an indicator: the handle hides at times.
    hides: bool,
}

impl<K: Clone> Clone for RowStates<'_, K> {
    fn clone(&self) -> Self { RowStates { zone: self.zone, grip: self.grip, key: self.key.clone() } }
}

impl<'b, K: Ord + Clone + 'static> RowStates<'b, K> {
    pub(crate) fn new(zone: Option<&'b Zone<'b, K>>, key: K) -> Self {
        RowStates { zone, grip: zone.and_then(|z| z.grip), key }
    }
    pub(crate) fn key(&self) -> &K { &self.key }
    /// Whether the row's item is being dragged.
    pub fn is_dragging<'c>(&self, cx: &Ctx<'c>) -> bool where 'b: 'c { self.zone.is_some_and(|z| z.members.is(cx, &self.key)) }
    /// Whether a drag is over the row's item, to drop on it.
    pub fn is_drop_target<'c>(&self, cx: &Ctx<'c>) -> bool where 'b: 'c { self.zone.is_some_and(|z| z.which.is(cx, &Some(DropTarget::on(self.key.clone())))) }
    /// A grip with its own drag action. Give it a label that describes
    /// what it drags, such as "Drag Cat". Returns no control when dragging
    /// is not configured on the collection.
    pub fn drag_handle<'c>(&self, label: impl Into<Text>) -> Option<Element<'c>> where 'b: 'c {
        let (zone, grip) = (self.zone?, self.grip?);
        let key = self.key.clone();
        let drag = key.clone();
        let label_key = key.clone();
        let label = label.into();
        let mut handle = div().role(Role::Button).focusable().size_6()
            .aria_label_with(move |cx| zone.grip_label(crate::rx::outer(cx), &label_key, &label))
            .items_center().justify_center().aria_description(KitMessage::DragHint)
            .disabled(move |cx| !zone.draggable(crate::rx::outer(cx), &key))
            .child(crate::rx::icon(crate::components::IconName::GripVertical).size_4())
            .on(crate::rx::Click, move |cx, event| {
                event.stop_propagation();
                let origin = event.accessibility_target.map(ElementRef);
                if origin.is_none() && crate::events::current_press().is_some() { return; }
                let drag = drag.clone();
                crate::rx::enter(cx, grip.this, move |cx| if let Some(origin) = origin {
                    zone.start_with_origin(cx, &drag, DragInput::Accessible, Modifiers::default(), Some(origin))
                } else { zone.start(cx, &drag, DragInput::Keyboard, Modifiers::default()) });
            });
        if grip.hides {
            let source = self.key.clone();
            handle = handle.style_with(move |cx, style| if zone.handle_shown(crate::rx::outer(cx), &source) { style } else { style.hidden() });
        }
        let key = self.key.clone();
        handle = handle.on(crate::rx::KeyDown, move |cx, event| {
            if event.key != Key::Enter || event.repeat || event.modifiers != Modifiers::default() { return; }
            let key = key.clone();
            if crate::rx::enter(cx, grip.this, move |cx| zone.start(cx, &key, DragInput::Keyboard, Modifiers::default())).unwrap_or(false) {
                event.stop_propagation();
            }
        });
        Some(if grip.pointer { zone.pointer_source(grip.this, handle, self.key.clone(), None) } else { handle.pointer_events_none() })
    }
}

/// A collection's part in drag and drop: its cells, and what its rows
/// ask.
pub(crate) struct Zone<'b, K: 'static> {
    id: u64,
    cfg: DragAndDrop<'b, K>,
    w: Wiring<'b, K>,
    /// None when nothing drags.
    grip: Option<&'b Grip<'b>>,
    target: Input<'b, Option<DropTarget<K>>>,
    /// Which target, asked per row.
    which: Which<'b, Option<DropTarget<K>>>,
    dragged: Input<'b, BTreeSet<K>>,
    members: craft_planes::Members<K, BTreeSet<K>, crate::rx::Brand<'b>>,
    selection: crate::rx::Derived<'b, Vec<K>>,
    /// The keyboard drag's target is in this zone.
    keyboard: Input<'b, bool>,
    announce: Input<'b, Text>,
    preview: Input<'b, Option<Preview<K>>>,
    preview_offset: Cell<(f32, f32)>,
    point: Input<'b, (f32, f32)>,
    root: Input<'b, Option<ElementRef>>,
    root_cell: Rc<Cell<Option<ElementRef>>>,
    accessible_sources: Rc<RefCell<Vec<ElementRef>>>,
    accessible_root: Rc<Cell<Option<ElementRef>>>,
    accessible_indicators: Rc<RefCell<Vec<ElementRef>>>,
    accessible_rows: Rc<RefCell<Vec<ElementRef>>>,
    indicator_targets: RefCell<Vec<(ElementRef, DropTarget<K>)>>,
    live: Rc<Cell<Option<ElementRef>>>,
    explore: Input<'b, bool>,
    keyboard_explore: Input<'b, bool>,
    live_node: Input<'b, Option<ElementRef>>,
    drop_instructions: Input<'b, Option<ElementRef>>,
    rows: RefCell<BTreeMap<K, ElementRef>>,
    this: Owner<'b>,
    press: RefCell<Option<Press<K>>>,
    /// The folder a drag rests on, and the count of rests, for opening it.
    hover: RefCell<(Option<K>, u64)>,
    /// Last pointer point over the zone while an edge scroll can run.
    scroll_at: Cell<Option<(f32, f32)>>,
    scroll_scheduled: Cell<bool>,
    /// Keys the collection had before a drop from elsewhere: those new
    /// after it are selected and focused.
    before: RefCell<Option<BTreeSet<K>>>,
    waiting: Input<'b, bool>,
    /// Focus to give once the drop has settled.
    refocus: RefCell<Option<K>>,
    settled: Cell<Option<HandlerId<()>>>,
}

/// Makes `cx`'s collection a zone. Its root element goes through
/// [`Zone::wrap`], its rows through [`Zone::row`], and its key handler
/// asks [`Zone::keys`] first.
pub(crate) fn zone<'b, K: Ord + Clone + 'static>(cx: &mut Ui<'b>, cfg: DragAndDrop<'b, K>, w: Wiring<'b, K>) -> &'b Zone<'b, K> {
    let root = cx.node_ref();
    zone_at_node(cx, cfg, w, root)
}

/// Reuses the collection's existing node reference for its drop zone.
pub(crate) fn zone_at_node<'b, K: Ord + Clone + 'static>(
    cx: &mut Ui<'b>,
    cfg: DragAndDrop<'b, K>,
    w: Wiring<'b, K>,
    root: Input<'b, Option<ElementRef>>,
) -> &'b Zone<'b, K> {
    let id = NEXT.with(|n| { let id = n.get(); n.set(id + 1); id });
    let target = cx.input(None::<DropTarget<K>>);
    let which = cx.which(move |cx| cx[target].clone());
    let dragged = cx.input(BTreeSet::<K>::new());
    let members = cx.members(move |cx| cx[dragged].clone());
    let selection = cx.derive(w.selected);
    let (keyboard, announce, preview, point, this, waiting) =
        (cx.input(false), cx.input(Text::default()), cx.input(None), cx.input((0.0f32, 0.0f32)), cx.this(), cx.input(false));
    let explore = cx.input(accessible_dragging());
    let keyboard_explore = cx.input(keyboard_dragging());
    let live_node = cx.node_ref();
    let drop_instructions = cx.node_ref();
    let grip = cfg.drags.then(|| &*cx.0.alloc(Grip { this, pointer: cfg.pointer_from_handle, hides: w.folder.is_some() && cfg.indicator_cell.is_some() }));
    let zone: &'b Zone<'b, K> = cx.alloc(Zone {
        id,
        cfg,
        w,
        grip,
        target,
        which,
        dragged,
        members,
        selection,
        keyboard,
        announce,
        preview,
        preview_offset: Cell::new((0.0, 0.0)),
        point,
        root,
        root_cell: Rc::new(Cell::new(None)),
        accessible_sources: Rc::new(RefCell::new(Vec::new())),
        accessible_root: Rc::new(Cell::new(None)),
        accessible_indicators: Rc::new(RefCell::new(Vec::new())),
        accessible_rows: Rc::new(RefCell::new(Vec::new())),
        indicator_targets: RefCell::new(Vec::new()),
        live: Rc::new(Cell::new(None)),
        explore,
        keyboard_explore,
        live_node,
        drop_instructions,
        rows: RefCell::new(BTreeMap::new()),
        this,
        press: RefCell::new(None),
        hover: RefCell::new((None, 0)),
        scroll_at: Cell::new(None),
        scroll_scheduled: Cell::new(false),
        before: RefCell::new(None),
        waiting,
        refocus: RefCell::new(None),
        settled: Cell::new(None),
    });
    let call = cx.handler(move |cx, call: &Call| zone.on_call(cx, call));
    ZONES.with(|z| z.borrow_mut().push(Entry {
        id, call, root: zone.root_cell.clone(), live: zone.live.clone(),
        accessible_root: zone.accessible_root.clone(), accessible_sources: zone.accessible_sources.clone(),
        accessible_indicators: zone.accessible_indicators.clone(), accessible_rows: zone.accessible_rows.clone(),
    }));
    let settled = cx.handler(move |cx, _: &()| if let Some(k) = zone.refocus.take() {
        let row = zone.rows.borrow().get(&k).copied();
        (zone.w.focus)(cx, &k, row);
        if zone.w.focus_root && let Some(el) = cx[zone.root] { el.focus(); }
    });
    zone.settled.set(Some(settled));
    cx.effect(move |cx| cx[zone.root], move |_, r| zone.root_cell.set(r));
    cx.effect(move |cx| cx[zone.live_node], move |_, node| zone.live.set(node));
    if zone.cfg.disabled.is_some() {
        cx.effect(move |cx| zone.is_disabled(cx), move |cx, disabled| if disabled {
            zone.press.take();
            if SESSION.with(|s| s.borrow().as_ref().is_some_and(|s| s.source == zone.id)) { zone.finish(false); }
            else if cx[zone.target].is_some() { zone.aim(cx, None); }
        });
    }
    // Items new after a drop from elsewhere are selected and focused.
    cx.effect(move |cx| if cx[zone.waiting] { Some(zone.keys_now(cx)) } else { None }, move |cx, keys| {
        let Some(keys) = keys else { return };
        let new: Vec<K> = { let before = zone.before.borrow(); let Some(before) = before.as_ref() else { return }; keys.into_iter().filter(|k| !before.contains(k)).collect() };
        if let Some(first) = new.first() {
            zone.before.replace(None);
            cx[zone.waiting] = false;
            (zone.w.select)(cx, &new);
            let focus = zone.with_flow(cx, |flow| flow.focus_after_insert(first));
            zone.focus_after_settle(focus);
        }
    });
    cx.on_cleanup(move |_| {
        let drag = SESSION.with(|s| s.borrow().as_ref().map(|s| (s.source, s.over, s.input)));
        let order = if drag.is_some_and(|(source, target, input)| source != id && target == Some(id) && input == DragInput::Keyboard) {
            zones_in_order()
        } else { Vec::new() };
        ZONES.with(|z| z.borrow_mut().retain(|e| e.id != id));
        let Some((source, target, input)) = drag else { return; };
        if source == id {
            SESSION.with(|s| { s.borrow_mut().take(); });
            send_all(Call::End);
        } else if target == Some(id) && input == DragInput::Keyboard {
            let after = order.iter().position(|&entry| entry == id).map_or(0, |i| i + 1);
            for &candidate in order[after..].iter().chain(&order[..after]) {
                if candidate != id && candidate != source { send(candidate, Call::Arrive { from: id, forward: Some(true) }); }
            }
            if order.contains(&source) { send(source, Call::Arrive { from: id, forward: Some(true) }); }
        } else if target == Some(id) && input == DragInput::Pointer {
            SESSION.with(|s| { if let Some(s) = s.borrow_mut().as_mut() { s.over = None; } });
        }
    });
    zone
}

impl<'b, K: Ord + Clone + 'static> Zone<'b, K> {
    pub(crate) fn pointer_from_handle(&self) -> bool { self.cfg.pointer_from_handle }

    pub(crate) fn owns_pointer_press(&self) -> bool {
        crate::events::current_press().is_some_and(|number| {
            self.press.borrow().as_ref().is_some_and(|press| press.number == Some(number))
        })
    }

    fn with_flow<R>(&self, cx: &Ctx<'b>, f: impl FnOnce(&dyn Flow<K>) -> R) -> R {
        let mut f = Some(f);
        let mut out = None;
        (self.w.flow)(cx, &mut |flow| if let Some(f) = f.take() { out = Some(f(flow)); });
        out.expect("a collection lends its order")
    }

    /// Every key, in order.
    fn keys_now(&self, cx: &Ctx<'b>) -> Vec<K> {
        self.with_flow(cx, |flow| flow.all_keys())
    }

    fn is_disabled(&self, cx: &Ctx<'b>) -> bool { self.cfg.disabled.as_ref().is_some_and(|rule| rule(cx)) }

    pub(crate) fn draggable(&self, cx: &Ctx<'b>, k: &K) -> bool {
        self.cfg.drags && !self.is_disabled(cx) && !(self.w.disabled)(cx, k) && self.cfg.draggable.as_ref().is_none_or(|f| f(cx, k))
    }

    /// A dragged ancestor already carries the selected descendants in its branch.
    fn drag_roots(&self, cx: &Ctx<'b>, keys: Vec<K>) -> Vec<K> {
        if self.w.folder.is_none() || keys.len() < 2 { return keys; }
        self.with_flow(cx, |flow| {
            let selected: BTreeSet<_> = keys.iter().collect();
            keys.iter().filter(|key| {
                let mut parent = flow.parent(key);
                while let Some(key) = parent {
                    if selected.contains(&key) { return false; }
                    parent = flow.parent(&key);
                }
                true
            }).cloned().collect()
        })
    }

    fn grip_label(&self, cx: &Ctx<'b>, key: &K, label: &Text) -> Text {
        let selection = &cx[self.selection];
        if selection.len() > 1 && selection.contains(key) {
            let count = selection.iter().filter(|key| self.draggable(cx, key)).count();
            if count > 1 { return KitMessage::DragSelectedItems(count).into(); }
        }
        label.clone()
    }

    /// What the drag going on brings here.
    fn incoming(&self) -> Option<Incoming<'_, K>> {
        SESSION.with(|s| {
            let s = s.borrow();
            let s = s.as_ref()?;
            Some(Incoming {
                internal: s.source == self.id,
                keys: s.keys.downcast_ref::<Vec<K>>().cloned(),
                text: s.data.iter().any(|item| !item.formats.is_empty()), files: false, file_types: &[],
                operations: s.ops, modifiers: s.modifiers,
            })
        })
    }

    fn operation(&self, cx: &Ctx<'b>, inc: &Incoming<'_, K>) -> DropOperation {
        if self.is_disabled(cx) { return DropOperation::Cancel; }
        let available = dnd::modifier_operation(inc.modifiers, self.w.mac)
            .map_or(inc.operations, |op| inc.operations.and(Operations::of(&[op])));
        if available == Operations::NONE { return DropOperation::Cancel; }
        let preferred = self.cfg.drop_operation.as_ref().map(|f| f(cx, DropOffer {
            operations: available, has_text: inc.text, has_files: inc.files, file_types: inc.file_types,
        })).or(self.cfg.preferred);
        match preferred {
            Some(op) if available.allows(op) => op,
            Some(_) => DropOperation::Cancel,
            None => available.first(),
        }
    }

    /// Whether `t` takes what comes.
    fn valid(&self, cx: &Ctx<'b>, flow: &dyn Flow<K>, inc: &Incoming<'_, K>, t: &DropTarget<K>) -> bool {
        if self.is_disabled(cx) { return false; }
        let c = &self.cfg;
        if !inc.internal && !((inc.keys.is_some() && c.accepts_keys) || (inc.text && c.accepts_text) || (inc.files && c.accepts_files)) { return false; }
        let dragged = |k: &K| inc.internal && inc.keys.as_ref().is_some_and(|ks| ks.contains(k));
        let inside_dragged = |k: &K| {
            let mut at = flow.parent(k);
            while let Some(p) = at {
                if dragged(&p) { return true; }
                at = flow.parent(&p);
            }
            false
        };
        match t {
            DropTarget::Root => c.on_root_drop.is_some() && c.root_droppable.as_ref().is_none_or(|can_drop| can_drop(cx)),
            DropTarget::Item(k, DropPosition::On) => {
                if dragged(k) || inside_dragged(k) || (self.w.disabled)(cx, k) { return false; }
                if c.item_droppable.as_ref().is_some_and(|f| !f(cx, k)) { return false; }
                c.on_item_drop.is_some() || (inc.internal && c.on_move.is_some() && self.move_onto(cx, k))
            }
            DropTarget::Item(k, _) => {
                if inside_dragged(k) { return false; }
                if !inc.internal { return c.on_insert.is_some(); }
                if c.on_move.is_some() { return true; }
                // A reorder stays among siblings within the same section.
                c.on_reorder.is_some() && inc.keys.as_ref().is_none_or(|keys| keys.iter().all(|source| {
                    flow.same_section(source, k) != Some(false) && flow.parent(source) == flow.parent(k)
                }))
            }
        }
    }

    fn move_onto(&self, cx: &Ctx<'b>, key: &K) -> bool {
        self.cfg.move_onto_item || self.w.folder.is_some_and(|folder| folder(cx, key).is_some())
    }

    /// In a grid, an insertion moves along a line of items.
    fn inserts_horizontally(&self) -> bool {
        (self.w.orientation == Orientation::Horizontal) != self.w.line_len.is_some()
    }

    /// The target under a window point.
    fn target_at(&self, cx: &Ctx<'b>, inc: &Incoming<'_, K>, x: f32, y: f32) -> Option<DropTarget<K>> {
        if self.operation(cx, inc) == DropOperation::Cancel { return None; }
        self.position_at(cx, inc, x, y)
    }

    fn position_at(&self, cx: &Ctx<'b>, inc: &Incoming<'_, K>, x: f32, y: f32) -> Option<DropTarget<K>> {
        let grid = self.w.line_len.is_some();
        let horizontal = self.inserts_horizontally();
        let rtl = horizontal && self.w.rtl.holds(cx);
        let (at, across) = if horizontal { (if rtl { -x } else { x }, y) } else { (y, x) };
        let mut rows: Vec<(K, f32, f32)> = self.rows.borrow().iter().filter_map(|(k, r)| {
            let b = r.bounds();
            let (start, length, cross_start, cross_length) = if horizontal {
                (if rtl { -b.right() } else { b.x }, b.width, b.y, b.height)
            } else {
                (b.y, b.height, b.x, b.width)
            };
            (length > 0.0 && (!grid || (across >= cross_start && across < cross_start + cross_length)))
                .then(|| (k.clone(), start, length))
        }).collect();
        let rows = if grid {
            // Compare only items on the line under the pointer, then use
            // the nearer item if the pointer is between two items.
            let distance = |row: &(K, f32, f32)| (row.1 - at).max(at - row.1 - row.2).max(0.0);
            rows.iter().min_by(|a, b| distance(a).total_cmp(&distance(b)))
                .map_or(&[][..], core::slice::from_ref)
        } else {
            rows.sort_by(|a, b| a.1.total_cmp(&b.1));
            &rows[..]
        };
        self.with_flow(cx, |flow| {
            let valid = |t: &DropTarget<K>| self.valid(cx, flow, inc, t);
            let t = dnd::target_at(rows, at, &valid);
            if valid(&t) { return Some(t); }
            let root = DropTarget::Root;
            valid(&root).then_some(root)
        })
    }

    /// A target's name, as its indicator reads.
    fn label(&self, cx: &Ctx<'b>, t: &DropTarget<K>) -> KitMessage {
        let text = |k: &K| (self.w.text)(cx, k);
        match self.with_flow(cx, |flow| dnd::label(flow, t)) {
            DropLabel::Root => self.cfg.root_name.as_ref().map_or(KitMessage::DropOnCollection, |name| KitMessage::DropOn(name.words())),
            DropLabel::On(k) => KitMessage::DropOn(text(&k)),
            DropLabel::Before(k) => KitMessage::InsertBefore(text(&k)),
            DropLabel::Between(a, b) => KitMessage::InsertBetween(text(&a), text(&b)),
            DropLabel::After(k) => KitMessage::InsertAfter(text(&k)),
        }
    }

    fn say(&self, cx: &mut Ui<'b>, message: KitMessage) {
        let words = Text::from(message);
        // Toggle the zero-width suffix on repeated announcements.
        cx[self.announce] = if &*cx[self.announce] == &*words {
            Text::spans([crate::rx::span(words), crate::rx::span(Text::data("\u{200B}"))])
        } else { words };
    }

    /// Starts a drag of `key` (with the selection, when it is selected).
    fn start(&'b self, cx: &mut Ui<'b>, key: &K, input: DragInput, modifiers: Modifiers) -> bool {
        self.start_with_origin(cx, key, input, modifiers, None)
    }

    fn start_with_origin(&'b self, cx: &mut Ui<'b>, key: &K, input: DragInput, modifiers: Modifiers, grip: Option<ElementRef>) -> bool {
        if SESSION.with(|s| s.borrow().is_some()) || !self.draggable(cx, key) { return false; }
        let selected = &cx[self.selection];
        let keys: Vec<K> = if selected.contains(key) { selected.iter().filter(|k| self.draggable(cx, k)).cloned().collect() } else { alloc::vec![key.clone()] };
        let keys = self.drag_roots(cx, keys);
        let shown = match keys.as_slice() { [only] => (self.w.text)(cx, only), _ => Text::from(KitMessage::DraggedItems(keys.len())).into_words() };
        let data = self.cfg.drag_items.as_ref().map_or_else(
            || keys.iter().map(|k| DragItem::text("text/plain", (self.w.text)(cx, k))).collect(),
            |f| f(cx, &keys),
        );
        let origin_row = self.rows.borrow().get(key).copied();
        let origin_element = grip.or(origin_row);
        SESSION.with(|s| *s.borrow_mut() = Some(Session {
            source: self.id, keys: Rc::new(keys.clone()), origin: Box::new(key.clone()), data,
            ops: self.cfg.operations, input, origin_element, origin_row, accessible_element: origin_element,
            over: None, modifiers, result: DropOperation::Cancel,
        }));
        cx[self.dragged] = keys.iter().cloned().collect();
        if cx[self.waiting] { cx[self.waiting] = false; }
        if let Some(f) = &self.cfg.on_drag_start { f(cx, &keys); }
        if input == DragInput::Accessible {
            self.say(cx, if coarse_pointer(cx) { KitMessage::DragStartedTouch } else { KitMessage::DragStartedAccessible });
            cx[self.keyboard] = true;
            SESSION.with(|s| if let Some(s) = s.borrow_mut().as_mut() { s.over = Some(self.id); });
            send_all(Call::AccessibleExplore);
            if let Some(origin) = origin_element { origin.focus(); }
        } else if input == DragInput::Keyboard {
            self.say(cx, KitMessage::DragStarted);
            SESSION.with(|s| if let Some(s) = s.borrow_mut().as_mut() { s.over = Some(self.id); });
            send_all(Call::KeyboardExplore);
            self.arrive(cx, None);
            if cx[self.target].is_none() {
                let origin = self.rows.borrow().get(key).copied().or(cx[self.root]);
                for id in initial_zones(self.id, origin) {
                    send(id, Call::Arrive { from: self.id, forward: None });
                }
            }
        } else {
            let geometry = origin_row.or(origin_element).zip(self.press.borrow().as_ref())
                .map(|(row, press)| preview_geometry(row.bounds(), press.from, self.cfg.preview_content.is_some()));
            let size = geometry.map(|(size, _)| size);
            self.preview_offset.set(geometry.map_or((0.0, 0.0), |(_, offset)| offset));
            cx[self.preview] = Some(Preview { keys, title: shown, size });
        }
        true
    }

    /// A keyboard drag comes here: to the default target on entry, or
    /// to the first or last target reached using Tab or Shift+Tab.
    fn arrive(&'b self, cx: &mut Ui<'b>, forward: Option<bool>) -> bool {
        let Some(inc) = self.incoming() else { return false };
        let takes = self.operation(cx, &inc) != DropOperation::Cancel;
        let focused = (self.w.focused)(cx);
        let selected = (self.w.selected)(cx);
        let t = takes.then(|| self.with_flow(cx, |flow| {
            let valid = |t: &DropTarget<K>| self.valid(cx, flow, &inc, t);
            match forward {
                None => dnd::default_target(flow, focused.as_ref(), &selected, &valid),
                Some(f) => dnd::next_valid(flow, None, f, &valid, false),
            }
        })).flatten();
        if t.is_none() {
            if !inc.internal { return false; }
            if forward.is_some() {
                if !cx[self.root].is_some_and(|root| root.exposed_to_focus()) { return false; }
                let Some(origin) = SESSION.with(|s| s.borrow().as_ref().and_then(|s| s.origin.downcast_ref::<K>().cloned())) else { return false; };
                if self.rows.borrow().get(&origin).is_some_and(|row| !row.exposed_to_focus()) { return false; }
                self.focus_after_settle(origin);
            }
        }
        cx[self.keyboard] = true;
        self.aim(cx, t);
        true
    }

    fn focus_after_settle(&self, key: K) {
        self.refocus.replace(Some(key));
        if let Some(id) = self.settled.get() { crate::rx::after_settle(id); }
    }

    /// The target is now `t`: its row scrolled into view.
    fn aim(&'b self, cx: &mut Ui<'b>, t: Option<DropTarget<K>>) {
        if let Some(target) = t.as_ref() && let Some(key) = target.key() {
            if self.w.folder.is_some() && target.position() == Some(DropPosition::After) {
                let last = self.with_flow(cx, |flow| dnd::subtree_end(flow, key));
                (self.w.reveal)(cx, &last);
            } else { (self.w.reveal)(cx, key); }
        }
        if cx[self.target] != t { cx[self.target] = t; }
    }

    /// Runs the drop on the current target; what it did.
    fn perform(&'b self, cx: &mut Ui<'b>, items: DropItems<K>, inc: &Incoming<'_, K>) -> DropOperation {
        let Some(t) = cx[self.target].clone() else { return DropOperation::Cancel };
        if !self.with_flow(cx, |flow| self.valid(cx, flow, inc, &t)) { return DropOperation::Cancel; }
        let operation = self.operation(cx, inc);
        if operation != DropOperation::Cancel { self.perform_as(cx, t, items, inc, operation); }
        operation
    }

    fn perform_as(&'b self, cx: &mut Ui<'b>, t: DropTarget<K>, items: DropItems<K>, inc: &Incoming<'_, K>, operation: DropOperation) {
        let c = &self.cfg;
        let internal = inc.internal;
        let keys = items.keys.clone();
        let before = (!internal).then(|| self.keys_now(cx).into_iter().collect());
        match &t {
            DropTarget::Root => if let Some(f) = &c.on_root_drop { f(cx, &RootDrop { items, internal, operation }) },
            DropTarget::Item(k, DropPosition::On) => {
                if internal && self.move_onto(cx, k) && let Some(f) = &c.on_move {
                    f(cx, &Move { keys: keys.clone(), target: t.clone(), operation });
                } else if let Some(f) = &c.on_item_drop {
                    f(cx, &ItemDrop { items, key: k.clone(), internal, operation });
                }
            }
            DropTarget::Item(k, _) => {
                if internal {
                    let reorder_within_section = c.on_reorder.is_some()
                        && self.with_flow(cx, |flow| keys.iter().all(|source| {
                            flow.same_section(source, k) == Some(true) && flow.parent(source) == flow.parent(k)
                        }));
                    if !reorder_within_section && let Some(f) = &c.on_move {
                        f(cx, &Move { keys: keys.clone(), target: t.clone(), operation });
                    } else if let Some(f) = &c.on_reorder {
                        f(cx, &Reorder { keys: keys.clone(), target: t.clone(), operation });
                    }
                } else if let Some(f) = &c.on_insert {
                    f(cx, &Insert { items, target: t.clone(), operation });
                }
            }
        }
        // Focus follows what was dropped: the first item moved here, or
        // the items new from elsewhere once they show.
        if internal {
            if let Some(first) = keys.first() { self.focus_after_settle(first.clone()); }
        } else {
            self.before.replace(before);
            cx[self.waiting] = true;
        }
    }

    fn on_call(&'b self, cx: &mut Ui<'b>, call: &Call) {
        match call {
            Call::Over(x, y) => {
                let Some(inc) = self.incoming() else { return };
                let point = (*x, *y);
                let accepts = self.track_pointer_target(cx, &inc, point);
                self.scroll_at.set(accepts.then_some(point));
                self.schedule_scroll(cx);
            }
            Call::ExternalFiles(offer, result) => {
                let inc = Incoming {
                    internal: false, keys: None, text: false, files: true, file_types: &offer.types,
                    operations: offer.operations, modifiers: offer.modifiers,
                };
                let (x, y) = offer.point;
                let Some(target) = self.position_at(cx, &inc, x, y) else { return; };
                let operation = self.operation(cx, &inc);
                if operation == DropOperation::Cancel { return; }
                result.set(operation);
                if let Some(names) = &offer.names {
                    let items = DropItems { keys: Vec::new(), texts: Vec::new(), data: Vec::new(), files: names.clone(), handles: offer.handles.clone() };
                    self.perform_as(cx, target, items, &inc, operation);
                } else if cx[self.target] != Some(target.clone()) {
                    cx[self.target] = Some(target);
                }
            }
            Call::Leave => {
                self.scroll_at.set(None);
                self.rest(cx, None);
                if cx[self.target].is_some() { cx[self.target] = None; }
                if cx[self.keyboard] { cx[self.keyboard] = false; }
            }
            Call::Drop => {
                let Some(inc) = self.incoming() else { return };
                let Some(data) = SESSION.with(|s| s.borrow().as_ref().map(|s| s.data.clone())) else { return };
                let texts = data.iter().filter_map(|item| item.get_text("text/plain").map(String::from)).collect();
                let items = DropItems { keys: inc.keys.clone().unwrap_or_default(), texts, data, files: Vec::new(), handles: Vec::new() };
                let keyboard = cx[self.keyboard];
                let op = self.perform(cx, items, &inc);
                SESSION.with(|s| if let Some(s) = s.borrow_mut().as_mut() { s.result = op; });
                if keyboard { self.say(cx, if op == DropOperation::Cancel { KitMessage::DropCanceled } else { KitMessage::DropComplete }); }
            }
            Call::AccessibleStart(element) => {
                let key = self.rows.borrow().iter().find(|(_, row)| *row == element).map(|(key, _)| key.clone());
                if let Some(key) = key { self.start(cx, &key, DragInput::Accessible, Modifiers::default()); }
            }
            Call::AssistiveTouchStart(press, started) => {
                let key = self.press.borrow().as_ref().filter(|held| held.touch && held.number == Some(*press))
                    .map(|held| held.key.clone());
                if let Some(key) = key && self.start(cx, &key, DragInput::Accessible, Modifiers::default()) {
                    self.press.replace(None);
                    started.set(true);
                }
            }
            Call::AccessibleExplore => {
                cx[self.explore] = accessible_dragging();
            }
            Call::KeyboardExplore => {
                cx[self.keyboard_explore] = keyboard_dragging();
            }
            Call::AccessibleFocus { source, element } => {
                if !accessible_dragging() { return; }
                let target = if *source { None }
                else if self.accessible_root.get() == Some(*element) && self.can_drop_root(cx) { Some(DropTarget::Root) }
                else {
                    let Some(target) = self.indicator_targets.borrow().iter().find(|(el, _)| el == element).map(|(_, target)| target.clone()) else { return; };
                    Some(target)
                };
                let was = SESSION.with(|s| s.borrow_mut().as_mut().and_then(|s| {
                    s.accessible_element = Some(*element);
                    s.over.replace(self.id)
                }));
                if let Some(was) = was && self.id != was { send(was, Call::Leave); }
                if cx[self.keyboard] && cx[self.target] == target { return; }
                cx[self.keyboard] = true;
                self.aim(cx, target);
            }
            Call::Arrive { from, forward } => {
                // Zone handlers can run after the key handler returns. Only
                // the first candidate that accepts the drag takes it.
                let pending = SESSION.with(|s| s.borrow().as_ref().is_some_and(|s| s.over == Some(*from)));
                if pending && self.arrive(cx, *forward) {
                    SESSION.with(|s| { if let Some(s) = s.borrow_mut().as_mut() { s.over = Some(self.id); } });
                    send(*from, Call::Leave);
                }
            }
            Call::End => {
                self.scroll_at.set(None);
                if cx[self.explore] { cx[self.explore] = false; }
                if cx[self.keyboard_explore] { cx[self.keyboard_explore] = false; }
                self.rest(cx, None);
                if cx[self.target].is_some() { cx[self.target] = None; }
                if cx[self.keyboard] { cx[self.keyboard] = false; }
                if !cx[self.dragged].is_empty() { cx[self.dragged] = BTreeSet::new(); }
                if cx[self.preview].is_some() { cx[self.preview] = None; }
                self.press.replace(None);
            }
            Call::Finished => {
                let Some(session) = SESSION.with(|s| s.borrow_mut().take()) else { return };
                let keys: Vec<K> = session.keys.downcast_ref::<Vec<K>>().cloned().unwrap_or_default();
                let internal = session.over == Some(self.id);
                if let Some(f) = &self.cfg.on_drag_end { f(cx, &DragEnd { keys: keys.clone(), operation: session.result, internal }); }
                if session.result == DropOperation::Cancel && session.input != DragInput::Pointer {
                    // Back where it started.
                    self.say(cx, KitMessage::DropCanceled);
                    if cx[self.root].is_some_and(|root| root.exposed_to_focus())
                        && let Some(k) = session.origin.downcast_ref::<K>()
                        && self.rows.borrow().get(k).is_none_or(|row| row.exposed_to_focus()) {
                        self.focus_after_settle(k.clone());
                    }
                }
            }
        }
    }

    fn track_pointer_target(&'b self, cx: &mut Ui<'b>, inc: &Incoming<'_, K>, (x, y): (f32, f32)) -> bool {
        let target = self.target_at(cx, inc, x, y);
        self.rest(cx, target.as_ref());
        let accepts = target.is_some();
        if cx[self.target] != target { cx[self.target] = target; }
        accepts
    }

    fn scroll_amount(&self, cx: &Ctx<'b>) -> f32 {
        let Some((x, y)) = self.scroll_at.get() else { return 0.0 };
        let Some(root) = cx[self.root] else { return 0.0 };
        let b = root.bounds();
        if self.w.orientation == Orientation::Horizontal { dnd::auto_scroll(x, b.x, b.x + b.width) }
        else { dnd::auto_scroll(y, b.y, b.y + b.height) }
    }

    fn schedule_scroll(&'b self, cx: &mut Ui<'b>) {
        let Some(scroll) = self.w.scroll_by else { return };
        if self.scroll_amount(cx) == 0.0 || self.scroll_scheduled.replace(true) { return; }
        cx.task(crate::tasks::sleep(16.0), move |cx, ()| {
            self.scroll_scheduled.set(false);
            let Some(point) = self.scroll_at.get() else { return };
            let Some(inc) = self.incoming() else { return };
            let speed = self.scroll_amount(cx);
            if speed != 0.0 && self.track_pointer_target(cx, &inc, point) && scroll(cx, speed) {
                self.schedule_scroll(cx);
            }
        });
    }

    /// A drag resting on `t`: a closed folder opens after a while.
    fn rest(&'b self, cx: &mut Ui<'b>, t: Option<&DropTarget<K>>) {
        let folder = match t {
            Some(DropTarget::Item(k, DropPosition::On)) if self.w.folder.is_some_and(|f| f(cx, k) == Some(false)) => Some(k.clone()),
            _ => None,
        };
        let mut hover = self.hover.borrow_mut();
        if hover.0 == folder { return; }
        hover.0 = folder.clone();
        hover.1 += 1;
        let count = hover.1;
        drop(hover);
        let (Some(k), Some(expand)) = (folder, self.w.expand) else { return };
        cx.task(crate::tasks::sleep(dnd::OPEN_AFTER_MS), move |cx, ()| {
            let still = { let h = self.hover.borrow(); h.1 == count && h.0.as_ref() == Some(&k) };
            if still && dragging() { expand(cx, &k); }
        });
    }

    /// Ends the drag: drops where it is (`drop`), else cancels.
    fn finish(&'b self, drop: bool) {
        finish_session(drop);
    }

    fn next_zone(&self, forward: bool) {
        let order = zones_in_order();
        let Some(i) = order.iter().position(|&id| id == self.id) else { return };
        let n = order.len();
        for step in 1..n {
            let next = order[if forward { (i + step) % n } else { (i + n - step) % n }];
            send(next, Call::Arrive { from: self.id, forward: Some(forward) });
        }
    }

    fn next_accessible_zone(&self, forward: bool) {
        let order = zones_in_order();
        let Some(i) = order.iter().position(|&id| id == self.id) else { return };
        let n = order.len();
        let source = SESSION.with(|s| s.borrow().as_ref().map(|s| (s.source, s.origin_element)));
        for step in 1..n {
            let next = order[if forward { (i + step) % n } else { (i + n - step) % n }];
            let target = if let Some((_, origin)) = source.filter(|&(id, _)| id == next) { origin }
                else { ZONES.with(|zones| first_accessible_target(zones.borrow().iter().find(|entry| entry.id == next)?)) };
            if let Some(target) = target.filter(ElementRef::exposed_to_focus) {
                target.focus();
                break;
            }
        }
    }

    /// The single target's accessible control also activates a keyboard drop.
    pub(crate) fn activate_root(&'b self, cx: &Ctx<'b>) {
        if cx[self.keyboard] && cx[self.target] == Some(DropTarget::Root) { self.finish(true); }
    }

    pub(crate) fn root_targeted(&self, cx: &Ctx<'b>) -> bool { self.which.is(cx, &Some(DropTarget::Root)) }

    /// The zone's root indicator owns the drag's keyboard interaction.
    pub(crate) fn keyboard_targets_root(&self, cx: &Ctx<'b>) -> bool {
        cx[self.keyboard] && self.root_targeted(cx)
    }

    /// A root control whose operation rule rejects the current keyboard drag.
    pub(crate) fn keyboard_drop_refused(&self, cx: &Ctx<'b>) -> bool {
        cx[self.keyboard_explore] && self.cfg.drop_operation.is_some()
            && self.incoming().is_some_and(|offer| self.operation(cx, &offer) == DropOperation::Cancel)
    }

    /// Whether an indicator takes focus in this zone during a keyboard drag.
    pub(crate) fn has_keyboard_target(&self, cx: &Ctx<'b>) -> bool { cx[self.keyboard] && cx[self.target].is_some() }

    fn handle_shown(&self, cx: &Ctx<'b>, key: &K) -> bool {
        if !self.has_keyboard_target(cx) { return true; }
        SESSION.with(|session| session.borrow().as_ref().is_some_and(|session| {
            session.source == self.id && session.origin.downcast_ref::<K>() == Some(key)
        }))
    }

    fn indicator_shown(&self, cx: &Ctx<'b>, target: &DropTarget<K>) -> bool {
        if self.which.is(cx, &Some(target.clone())) { return true; }
        if self.cfg.indicator_cell.is_none() || (!cx[self.keyboard] && !cx[self.explore]) { return false; }
        let Some(inc) = self.incoming() else { return false; };
        if cx[self.explore] && self.operation(cx, &inc) == DropOperation::Cancel { return false; }
        self.with_flow(cx, |flow| {
            if !self.valid(cx, flow, &inc, target) { return false; }
            match target {
                // Neighbors share an insertion point within each section.
                // Prefer the next row's leading edge unless the current drop
                // target uses the previous row's trailing edge.
                DropTarget::Item(key, DropPosition::Before) => {
                    let before = dnd::previous_sibling(flow, key).filter(|prev| flow.same_section(prev, key) != Some(false));
                    !before.is_some_and(|prev| self.which.is(cx, &Some(DropTarget::after(prev))))
                }
                DropTarget::Item(key, DropPosition::After) => {
                    let after = dnd::next_sibling(flow, key).filter(|next| flow.same_section(key, next) != Some(false));
                    after.is_none_or(|next| !self.valid(cx, flow, &inc, &DropTarget::before(next)))
                }
                _ => true,
            }
        })
    }

    fn can_drop_root(&self, cx: &Ctx<'b>) -> bool {
        let Some(inc) = self.incoming() else { return false; };
        self.operation(cx, &inc) != DropOperation::Cancel
            && self.with_flow(cx, |flow| self.valid(cx, flow, &inc, &DropTarget::Root))
    }

    pub(crate) fn root_drop_hint(&self, cx: &Ctx<'b>) -> Text {
        if cx[self.explore] && self.can_drop_root(cx) {
            assistive_drop_hint(cx)
        }
        else if cx[self.keyboard] && self.root_targeted(cx) { Text::from(KitMessage::DropHint) }
        else { Text::default() }
    }

    /// The pointer pressed a row.
    fn pointer_down(&'b self, cx: &mut Ui<'b>, key: K, at: (f32, f32)) {
        if !self.draggable(cx, &key) || dragging() { return; }
        let touch = crate::events::pressed_by_touch();
        let number = crate::events::current_press();
        self.press.replace(Some(Press { key: key.clone(), from: at, touch, number, started: false }));
        if touch && !crate::events::assistive_touch_pressed() {
            // A finger drags after a long press; before, it pans.
            cx.task(crate::tasks::sleep(crate::events::LONG_PRESS_MS), move |cx, ()| {
                // A prior tap's timer cannot claim a later touch.
                let ready = number.is_some() && crate::events::current_press() == number
                    && self.press.borrow().as_ref().is_some_and(|p| !p.started && p.number == number);
                if ready && crate::events::keep_touch() {
                    let (k, from) = { let p = self.press.borrow(); let p = p.as_ref().expect("pressed"); (p.key.clone(), p.from) };
                    if self.start(cx, &k, DragInput::Pointer, Modifiers::default()) {
                        if let Some(p) = self.press.borrow_mut().as_mut() { p.started = true; }
                        crate::events::press_dragged();
                        self.moved(cx, from, Modifiers::default());
                    }
                }
            });
        }
    }

    /// The pointer moved with a row pressed.
    fn pointer_move(&'b self, cx: &mut Ui<'b>, at: (f32, f32), modifiers: Modifiers) {
        let state = self.press.borrow().as_ref().map(|p| (p.started, p.touch, p.key.clone(), p.from));
        let Some((started, touch, key, from)) = state else { return };
        if !started {
            if touch || libm::hypotf(at.0 - from.0, at.1 - from.1) <= crate::events::DRAG_SLOP { return; }
            if !self.start(cx, &key, DragInput::Pointer, modifiers) { self.press.replace(None); return; }
            if let Some(p) = self.press.borrow_mut().as_mut() { p.started = true; }
        }
        crate::events::press_dragged();
        self.moved(cx, at, modifiers);
    }

    /// The drag's pointer is at `at`: the preview follows, and the zone
    /// under it hears.
    fn moved(&'b self, cx: &mut Ui<'b>, at: (f32, f32), modifiers: Modifiers) {
        let offset = self.preview_offset.get();
        cx[self.point] = (at.0 - offset.0, at.1 - offset.1);
        let now = zone_at(at.0, at.1);
        let was = SESSION.with(|s| s.borrow_mut().as_mut().map(|s| { s.modifiers = modifiers; core::mem::replace(&mut s.over, now) })).flatten();
        if let Some(was) = was && Some(was) != now { send(was, Call::Leave); }
        if let Some(now) = now { send(now, Call::Over(at.0, at.1)); }
    }

    /// The pointer let go of a row.
    fn pointer_up(&'b self, cx: &mut Ui<'b>, at: (f32, f32), modifiers: Modifiers) {
        let started = self.press.take().is_some_and(|p| p.started);
        if !started { return; }
        self.moved(cx, at, modifiers);
        self.finish(true);
    }

    /// A key while the collection has focus: a drag's when one goes on
    /// here, or Enter starting one. Whether it took the key.
    pub(crate) fn keys(&'b self, cx: &mut Ui<'b>, event: &KeyEvent) -> bool {
        let session = SESSION.with(|s| s.borrow().as_ref().map(|s| (s.input, s.over)));
        match session {
            Some((DragInput::Pointer, _)) if event.key == Key::Escape => {
                // A pointer drag let go of.
                self.finish(false);
                true
            }
            Some((DragInput::Accessible, _)) if cx[self.keyboard] => {
                match event.key {
                    Key::Escape => self.finish(false),
                    Key::Enter | Key::Space => self.finish(cx[self.target].is_some()),
                    Key::Tab => self.next_accessible_zone(!event.modifiers.shift),
                    _ => return false,
                }
                true
            }
            Some((DragInput::Keyboard, _)) if cx[self.keyboard] => {
                let Some(inc) = self.incoming() else { return false };
                let current = cx[self.target].clone();
                let forward = if self.w.rtl.holds(cx) { Key::Left } else { Key::Right };
                if event.key == forward && event.modifiers == Modifiers::default()
                    && let Some(DropTarget::Item(key, DropPosition::On)) = &current
                    && let Some(expand) = self.w.expand
                    && self.w.folder.is_some_and(|branch| branch(cx, key) == Some(false)) {
                    expand(cx, key);
                    return true;
                }
                if current.is_none() && inc.internal && matches!(event.key, Key::Enter | Key::Space) {
                    self.finish(false);
                    return true;
                }
                let step = self.with_flow(cx, |flow| {
                    let valid = |t: &DropTarget<K>| self.valid(cx, flow, &inc, t);
                    let rtl = self.w.rtl.holds(cx);
                    if let Some(len) = self.w.line_len
                        && let Some(forward) = dnd::forward_key(&event.key, self.w.orientation, rtl) {
                        let by_line = dnd::Paged(flow, crate::rx::collection::Paging::Rows(len));
                        return dnd::page(&by_line, current.as_ref(), forward, &valid).map_or(DropKey::Ignore, DropKey::Target);
                    }
                    dnd::drop_key(flow, current.as_ref(), event.key, event.modifiers, self.w.orientation, rtl, &valid)
                });
                match step {
                    DropKey::Target(t) => self.aim(cx, Some(t)),
                    DropKey::Drop => {
                        SESSION.with(|s| { if let Some(s) = s.borrow_mut().as_mut() { s.modifiers = event.modifiers; } });
                        self.finish(true);
                    }
                    DropKey::Cancel => self.finish(false),
                    DropKey::Leave { forward } => self.next_zone(forward),
                    DropKey::Ignore => {}
                }
                true
            }
            Some(_) => false,
            None => {
                if event.key != Key::Enter { return false; }
                let Some(k) = (self.w.focused)(cx) else { return false };
                // An item with an action runs it on Enter, and drags on Alt+Enter.
                let alt = event.modifiers.alt;
                if (self.w.acts)(cx, &k) != alt || event.modifiers.control || event.modifiers.platform || event.modifiers.shift { return false; }
                self.start(cx, &k, DragInput::Keyboard, Modifiers::default())
            }
        }
    }

    /// Wraps the collection's own element: it takes files from the
    /// desktop, shows the root's drop indicator, the drag preview and the
    /// announcements.
    pub(crate) fn wrap(&'b self, el: Element<'b>) -> Element<'b> {
        self.attach(el, None)
    }

    /// Uses a permanent accessible control for the root drop target.
    pub(crate) fn wrap_focus(&'b self, cx: &mut Ui<'b>, el: Element<'b>, control: Input<'b, Option<ElementRef>>) -> Element<'b> {
        cx.effect(move |cx| {
            if cx[self.keyboard] && self.root_targeted(cx) { cx[control] } else { None }
        }, move |_, target| if let Some(target) = target { target.focus(); });
        cx.effect(move |cx| {
            if cx[self.explore] && self.can_drop_root(cx) { cx[control] } else { None }
        }, move |_, root| self.accessible_root.set(root));
        if let Some(can_drop) = &self.cfg.root_droppable {
            cx.effect(move |cx| !can_drop(cx) && self.root_targeted(cx), move |_, disabled| if disabled && !accessible_dragging() { self.finish(false); });
        }
        self.attach(el, Some(control))
    }

    fn attach(&'b self, el: Element<'b>, control: Option<Input<'b, Option<ElementRef>>>) -> Element<'b> {
        let zone = self;
        let mut el = el.node_ref(self.root);
        el = el.on(crate::rx::Dropped, move |cx, e| {
            let files = match &e.data { crate::events::DragData::Files(f) => f.clone(), _ => Vec::new() };
            let texts = match &e.data { crate::events::DragData::Text(t) => alloc::vec![t.clone()], _ => Vec::new() };
            let data = texts.iter().map(|text| DragItem::text("text/plain", text.as_str())).collect();
            let keys = match &e.data { crate::events::DragData::App(a) => a.downcast_ref::<Vec<K>>().cloned(), _ => None };
            let file_types: Vec<_> = e.handles.iter().map(|file| file.mime()).filter(|mime| !mime.is_empty()).map(String::from).collect();
            let inc = Incoming {
                internal: false, keys: keys.clone(), text: !texts.is_empty(), files: !files.is_empty(), file_types: &file_types,
                operations: Operations::ALL, modifiers: Modifiers::default(),
            };
            let t = zone.target_at(cx, &inc, e.position.0, e.position.1);
            if t.is_none() { return; }
            cx[zone.target] = t;
            zone.perform(cx, DropItems { keys: keys.unwrap_or_default(), texts, data, files, handles: e.handles.clone() }, &inc);
            cx[zone.target] = None;
        });
        let live = {
            use crate::view::arrange::{ItemBuilder, OverlayItem};
            let mut d = div().live().node_ref(zone.live_node).w(crate::style::px(1.0)).h(crate::style::px(1.0)).overflow_hidden().pointer_events_none()
                .child(crate::rx::text(move |cx| cx[zone.announce].clone()));
            d.style.refine(&OverlayItem::out_of_flow().left(crate::style::px(0.0)).top(crate::style::px(0.0)).into_spec().base);
            d
        };
        let preview = crate::rx::show(move |cx| cx[zone.preview].clone()).then(move |row| {
            let item = row.cx[row.item].clone();
            let custom = zone.cfg.preview_content.as_ref().map(|render| render(row.cx, &item.keys));
            preview_layer(zone.point, custom, Text::data(item.title), item.size)
        });
        if control.is_none() {
            let indicator = crate::rx::show(move |cx| zone.indicator_shown(cx, &DropTarget::Root))
                .then(move |row| zone.indicator(row.cx, DropTarget::Root));
            if self.cfg.indicator_cell.is_some() { el.children.insert(0, indicator.into()); }
            else { el = el.child(indicator); }
        }
        if self.cfg.indicator_cell.is_some() {
            el = el.child(crate::rx::text(assistive_drop_hint).role(Role::Text).node_ref(zone.drop_instructions)
                .visually_hidden().style_with(move |cx, s| if cx[zone.explore] { s } else { s.hidden() }));
        }
        el.child(live).child(preview)
    }

    /// The indicator of target `t`: a line between rows, or a ring around
    /// a row or the collection; it takes focus while a keyboard drag is on
    /// it, named as React Aria names it.
    #[crate::view]
    fn indicator<'c>(&'b self, cx: &mut Ui<'c>, t: DropTarget<K>) where 'b: 'c {
        use crate::view::arrange::{ItemBuilder, OverlayItem};
        let zone = self;
        let me = cx.node_ref();
        let keyboard = self.keyboard;
        let which = self.which;
        let target = Some(t.clone());
        let active = move |cx: &Ctx<'c>| which.is(cx, &target);
        let focused = active.clone();
        cx.effect(move |cx| cx[me].is_some() && crate::rx::outer(cx)[keyboard] && focused(cx), move |cx, on| if on && let Some(el) = cx[me] { el.focus(); });
        let label_target = t.clone();
        let references = self.cfg.indicator_cell.map(|_| {
            let instructions = cx.node_ref();
            let collection = matches!(t, DropTarget::Root).then(|| cx.node_ref());
            let registered: &'c Cell<Option<ElementRef>> = cx.alloc(Cell::new(None));
            let target = t.clone();
            cx.effect(move |cx| {
                let outer = crate::rx::outer(cx);
                if outer[zone.explore] { (cx[me], outer[zone.drop_instructions], outer[zone.root]) }
                else { (None, None, None) }
            }, move |cx, (next, hint, name)| {
                cx[instructions] = hint;
                if let Some(collection) = collection { cx[collection] = name; }
                if registered.get() == next { return; }
                if let Some(previous) = registered.replace(next) {
                    zone.accessible_indicators.borrow_mut().retain(|el| *el != previous);
                    zone.indicator_targets.borrow_mut().retain(|(el, _)| *el != previous);
                }
                if let Some(el) = next {
                    zone.accessible_indicators.borrow_mut().push(el);
                    zone.indicator_targets.borrow_mut().push((el, target.clone()));
                }
            });
            cx.on_cleanup(move |_| if let Some(el) = registered.take() {
                zone.accessible_indicators.borrow_mut().retain(|old| *old != el);
                zone.indicator_targets.borrow_mut().retain(|(old, _)| *old != el);
            });
            (instructions, collection)
        });
        let role = self.cfg.indicator_cell.map_or(self.w.role, |_| Role::Button);
        let button = div().role(role).focusable().tab_stop(|_| false).node_ref(me).pointer_events_none()
            .aria_label_with(move |cx| zone.label(crate::rx::outer(cx), &label_target))
            .aria_role_description(KitMessage::DropIndicator)
            .aria_description_with(move |cx| {
                let cx = crate::rx::outer(cx);
                if cx[zone.explore] {
                    assistive_drop_hint(cx)
                } else if cx[keyboard] { Text::from(KitMessage::DropHint) } else { Text::default() }
            });
        let button = if let Some((instructions, collection)) = references {
            let button = button.aria_described_by_ref(instructions);
            if let Some(collection) = collection { button.aria_labelled_by_ref_with_own(collection) } else { button }
        } else { button };
        let button = match &self.cfg.indicator_content {
            Some(render) => button.child(render(cx, &t)),
            None => button,
        };
        let mut d = if let Some(cell_role) = self.cfg.indicator_cell {
            let clicked = t.clone();
            let button = button.size_full().on(crate::rx::Click, move |cx, event| {
                if !crate::rx::outer(cx)[keyboard] || crate::events::current_press().is_some() { return; }
                let target = clicked.clone();
                crate::rx::enter(cx, zone.this, move |cx| {
                    zone.aim(cx, Some(target));
                    zone.finish(true);
                });
                event.stop_propagation();
            });
            div().role(Role::Row).pointer_events_none().child(div().role(cell_role).size_full().child(button))
        } else { button };
        let horizontal = self.inserts_horizontally();
        let px = crate::style::px;
        let at = match t.position() {
            None | Some(DropPosition::On) => {
                d = d.rounded_md().ring(2.0, crate::theme::colors().ring);
                if matches!(t, DropTarget::Root) && let Some(moved) = self.w.moved {
                    d = d.style_with(move |cx, s| match moved(crate::rx::outer(cx)) { 0.0 => s, x => s.translate_x(x) });
                }
                OverlayItem::out_of_flow().left(px(0.0)).right(px(0.0)).top(px(0.0)).bottom(px(0.0))
            }
            Some(p) => {
                d = d.bg(crate::theme::colors().primary);
                let edge = if p == DropPosition::Before { -1.0 } else { 0.0 };
                if horizontal {
                    d = d.w(px(2.0));
                    // The layout's own direction mirrors logical insets.
                    let mirrored = super::components::rtl_here();
                    d = d.style_with(move |cx, mut s| {
                        let left = (p == DropPosition::Before) != zone.w.rtl.holds(crate::rx::outer(cx));
                        let line = OverlayItem::out_of_flow().top(px(0.0)).bottom(px(0.0));
                        let line = if left != mirrored { line.left(px(-1.0)) } else { line.right(px(-1.0)) };
                        s.refine(&line.into_spec().base);
                        s
                    });
                    OverlayItem::out_of_flow()
                } else {
                    d = d.h(px(2.0));
                    let at = OverlayItem::out_of_flow().left(px(0.0)).right(px(0.0));
                    if p == DropPosition::Before { at.top(px(edge)) } else { at.bottom(px(-1.0)) }
                }
            }
        };
        d.style.refine(&at.into_spec().base);
        if self.cfg.indicator_cell.is_some() { d.style_with(move |cx, s| if active(cx) { s } else { s.visually_hidden() }) } else { d }
    }

    /// A transparent layout wrapper puts the targets beside the data row
    /// in the collection's accessibility tree.
    pub(crate) fn wrap_row_indicators<'c>(&'b self, row: Element<'c>, key: K) -> Element<'c> where 'b: 'c {
        let indicator = |position| {
            let target = DropTarget::Item(key.clone(), position);
            let shown = target.clone();
            crate::rx::show(move |cx| self.indicator_shown(crate::rx::outer(cx), &shown))
                .then(move |row| self.indicator(row.cx, target.clone()))
        };
        let neighbors = div().child(indicator(DropPosition::Before)).child(row).child(indicator(DropPosition::On));
        if self.w.folder.is_none() { return neighbors.child(indicator(DropPosition::After)); }
        neighbors.child(crate::rx::regions::keyed(move |cx| {
            let cx = crate::rx::outer(cx);
            self.with_flow(cx, |flow| dnd::trailing_keys(flow, &key)).into_iter().filter_map(|key| {
                let target = DropTarget::after(key);
                self.indicator_shown(cx, &target).then(|| (target.clone(), target))
            }).collect::<Vec<_>>()
        }, move |row| {
            let target = row.cx[row.item].clone();
            self.indicator(row.cx, target).into()
        }))
    }

    /// A row of item `key`, its element `me`: it drags, shows it is
    /// dragged, holds the indicators of the targets at it, and is found
    /// by the pointer through `me`.
    pub(crate) fn row<'c>(&'b self, cx: &mut Ui<'c>, el: Element<'c>, key: K, me: Input<'c, Option<ElementRef>>) -> Element<'c> where 'b: 'c {
        self.row_with_touch_selection(cx, el, key, me, None)
    }

    /// A touch selecting an item must end before the next touch may drag it.
    pub(crate) fn row_with_touch_selection<'c>(
        &'b self,
        cx: &mut Ui<'c>,
        el: Element<'c>,
        key: K,
        me: Input<'c, Option<ElementRef>>,
        touch_selects: Option<ItemPredicate<'b, K>>,
    ) -> Element<'c> where 'b: 'c {
        let zone = self;
        // Found under the pointer while mounted.
        let k = key.clone();
        let last: &'c Cell<Option<ElementRef>> = cx.alloc(Cell::new(None));
        cx.effect(move |cx| cx[me], move |_, r| {
            let mut rows = zone.rows.borrow_mut();
            match r { Some(r) => { rows.insert(k.clone(), r); } None => if last.get().is_some() && rows.get(&k) == last.get().as_ref() { rows.remove(&k); } }
            last.set(r);
        });
        let k = key.clone();
        cx.on_cleanup(move |_| { let mut rows = zone.rows.borrow_mut(); if last.get().is_some() && rows.get(&k) == last.get().as_ref() { rows.remove(&k); } });
        if self.cfg.indicator_cell.is_some() {
            let key = key.clone();
            let registered: &'c Cell<Option<ElementRef>> = cx.alloc(Cell::new(None));
            cx.effect(move |cx| {
                let outer = crate::rx::outer(cx);
                if outer[zone.explore] && zone.exposes_drop_row(outer, &key) { cx[me] } else { None }
            }, move |_, next| {
                let mut rows = zone.accessible_rows.borrow_mut();
                if let Some(old) = registered.replace(next) { rows.retain(|el| *el != old); }
                if let Some(el) = next { rows.push(el); }
            });
            cx.on_cleanup(move |_| if let Some(el) = registered.take() { zone.accessible_rows.borrow_mut().retain(|old| *old != el); });
        }
        let mut el = el;
        let members = self.members;
        let k = key.clone();
        el = el.state(State::Dragging, move |cx| members.is(cx, &k));
        let k = key.clone();
        el = el.style_with(move |cx, s| if members.is(cx, &k) { s.opacity(0.5) } else { s });
        // The indicators at it: before, on and after.
        if self.cfg.indicator_cell.is_none() {
            let which = self.which;
            for p in [DropPosition::Before, DropPosition::On, DropPosition::After] {
                let t = DropTarget::Item(key.clone(), p);
                let shown = t.clone();
                el = el.child(crate::rx::show(move |cx| which.is(cx, &Some(shown.clone()))).then(move |row| zone.indicator(row.cx, t.clone())));
            }
        }
        if self.cfg.drags {
            let key = key.clone();
            let registered: &'c Cell<Option<ElementRef>> = cx.alloc(Cell::new(None));
            cx.effect(move |cx| {
                let outer = crate::rx::outer(cx);
                if zone.draggable(outer, &key) && !(zone.w.acts)(outer, &key) { cx[me] } else { None }
            }, move |_, next| {
                let mut sources = zone.accessible_sources.borrow_mut();
                if let Some(previous) = registered.replace(next) { sources.retain(|&el| el != previous); }
                if let Some(next) = next { sources.push(next); }
            });
            cx.on_cleanup(move |_| if let Some(el) = registered.take() { zone.accessible_sources.borrow_mut().retain(|&source| el != source); });
        }
        if self.cfg.drags && !self.cfg.pointer_from_handle { self.pointer_source(self.this, el, key, touch_selects) } else { el }
    }

    fn exposes_drop_row(&self, cx: &Ctx<'b>, key: &K) -> bool {
        let Some(incoming) = self.incoming() else { return false; };
        if incoming.internal || (self.w.disabled)(cx, key) || self.operation(cx, &incoming) == DropOperation::Cancel
            || self.cfg.item_droppable.as_ref().is_some_and(|is_target| !is_target(cx, key)) { return false; }
        self.with_flow(cx, |flow| [DropPosition::Before, DropPosition::On, DropPosition::After].into_iter()
            .any(|at| self.valid(cx, flow, &incoming, &DropTarget::Item(key.clone(), at))))
    }

    fn pointer_source<'c>(&'b self, this: Owner<'b>, el: Element<'c>, key: K, touch_selects: Option<ItemPredicate<'b, K>>) -> Element<'c> where 'b: 'c {
        let zone = self;
        el.bind(move |h, cx| {
            let key = key.clone();
            let down = cx.handler(move |cx, e: &PointerEvent| {
                let key = key.clone();
                let (at, touch) = (e.position, e.touch);
                crate::rx::enter(cx, this, move |cx| {
                    if !touch || !touch_selects.is_some_and(|selects| selects(cx, &key)) {
                        zone.pointer_down(cx, key, at);
                    }
                });
            });
            let moved = cx.handler(move |cx, e: &PointerEvent| if e.pressed {
                let (at, m) = (e.position, e.modifiers);
                crate::rx::enter(cx, this, move |cx| zone.pointer_move(cx, at, m));
            });
            let up = cx.handler(move |cx, e: &PointerEvent| {
                let (at, m) = (e.position, e.modifiers);
                crate::rx::enter(cx, this, move |cx| zone.pointer_up(cx, at, m));
            });
            h.mouse_down.push((MouseButton::Left, Box::new(move |e| crate::rx::element::call_handler(down, e))));
            h.mouse_move.push(Box::new(move |e| crate::rx::element::call_handler(moved, e)));
            h.mouse_up.push((MouseButton::Left, Box::new(move |e| crate::rx::element::call_handler(up, e))));
            // A finger on it pans until a long press starts a drag.
            h.pans = true;
        })
    }

    pub(crate) fn assistive_touch_hint(&self, cx: &Ctx<'b>, key: &K, selects: bool) -> Option<Text> {
        if !self.draggable(cx, key) || selects { return None; }
        if cx[self.explore] && self.members.is(cx, key) {
            return Some(Text::from(KitMessage::DragCancelTouchHint));
        }
        let selected = (self.w.selected)(cx);
        let count = if selected.contains(key) { selected.iter().filter(|item| self.draggable(cx, item)).count() } else { 1 };
        Some(Text::from(if count > 1 { KitMessage::DragLongPressMany(count) } else { KitMessage::DragLongPress }))
    }

    /// What a draggable row says after its name: how to drag it.
    pub(crate) fn hint(&self, cx: &Ctx<'b>, key: &K) -> Option<Text> {
        if !self.draggable(cx, key) { return None; }
        if (self.w.acts)(cx, key) { return Some(Text::from(KitMessage::DragHintAlt)); }
        if cx[self.explore] && self.members.is(cx, key) {
            return Some(Text::from(if coarse_pointer(cx) { KitMessage::DragCancelTouchHint } else { KitMessage::DragCancelHint }));
        }
        Some(Text::from(if coarse_pointer(cx) { KitMessage::DragTouchHint } else { KitMessage::DragHint }))
    }
}
