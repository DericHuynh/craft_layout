//! An element's record: `Node` (the visual data its layout node carries),
//! with the rarer parts boxed off it (`Aux`, `Extra`, `RareText`) and the
//! small types it holds (`Scroll`, `Placement`, `AnchorSpec`, `IconPaint`).
//!
//! Invariants:
//! - What most elements leave unset lives in a box made on the first write
//!   (`Node::extra_mut`, `TextPart::edit_rare`), so a plain element stays
//!   small (`tests/census.rs` measures it).
//! - `at()` is `own_at()` plus its run's shift: paint moves a run of
//!   children by changing the shift alone (`frame::moves`).
//! - A text's `generation` changes whenever its shaped block does.

use super::*;

pub(crate) fn transform_text(text: &str, transform: Transform) -> String {
    match transform {
        Transform::None => text.to_string(),
        Transform::Upper => text.to_uppercase(),
        Transform::Lower => text.to_lowercase(),
        Transform::Capitalize => text
            .split(' ')
            .map(|word| {
                let mut chars = word.chars();
                chars.next().map_or(String::new(), |first| first.to_uppercase().collect::<String>() + chars.as_str())
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// A stroked or filled icon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct IconPaint {
    pub data: &'static str,
    /// The path drawn right to left, for an icon that points along the line.
    pub mirrored: Option<&'static str>,
    pub stroke_width: f32,
    pub fill: bool,
}

/// Where an anchored overlay sits relative to its trigger.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// Above, centered.
    Top,
    /// Above, aligned with the trigger's left edge.
    TopStart,
    /// Above, aligned with the trigger's right edge.
    TopEnd,
    /// Below, centered.
    Bottom,
    /// Below, aligned with the trigger's left edge.
    BottomStart,
    /// Below, aligned with the trigger's right edge.
    BottomEnd,
    /// To the left, centered.
    Left,
    /// To the left, aligned with the trigger's top.
    LeftStart,
    /// To the right, centered.
    Right,
    /// To the right, aligned with the trigger's top.
    RightStart,
    /// The center of the window, as a dialog.
    Center,
    /// Centered on the trigger's outline toward its top-left: on a rounded
    /// trigger, on the corner's arc (`shape::Shape::boundary`), so a status
    /// dot sits on a circular avatar's edge whatever its size or radius.
    /// The gap moves it outward along that direction (inward when
    /// negative).
    OutlineTopLeft,
    /// `OutlineTopLeft` toward the top-right.
    OutlineTopRight,
    /// `OutlineTopLeft` toward the bottom-right.
    OutlineBottomRight,
    /// `OutlineTopLeft` toward the bottom-left.
    OutlineBottomLeft,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct AnchorSpec {
    pub to: Option<El>,
    pub placement: Placement,
    pub gap: f32,
    /// A fixed point instead of an element, as a context menu's.
    pub point: Option<(f32, f32)>,
}

/// A scroll container's state.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Scroll {
    pub x: bool,
    pub y: bool,
    /// Always within `[0, max]` on each axis (`clamp_offset`): only
    /// `Graph::scroll_to` writes it, and layouts re-clamp it.
    pub offset: (f32, f32),
    /// The furthest the content can scroll, as of the last layout.
    pub max: (f32, f32),
}

/// `v` within `[0, max]`, for any floats: NaN becomes 0, and a maximum
/// that is not a positive finite number allows only 0.
pub(crate) fn clamp_offset(v: f32, max: f32) -> f32 {
    let max = if max.is_finite() && max > 0.0 { max } else { 0.0 };
    if v > 0.0 {
        if v < max { v } else { max }
    } else {
        0.0
    }
}

/// The styles stored most recently, shared by every element styled the same
/// way: a list of rows built from one template stores its styles once.
/// A token reader's static style: its refinement, the subtree theme it was
/// built under (`env::provide(env::Theme, ..)`), and its layout scope.
pub(crate) struct Themed {
    pub base: Rc<crate::style::StyleRefinement>,
    pub theme: Option<crate::theme::RxTheme>,
    pub layout: Option<crate::style::ScopeRules>,
}

/// An element's visual data: the context of its layout node.
pub(crate) struct Node {
    pub kind: NodeKind,
    pub state: u32,
    pub focusable: bool,
    /// Focusable, but Tab passes over it (a roving tab stop: arrows move
    /// focus within a group, which has one stop).
    pub skip_tab: bool,
    /// Shown but not there for the user: content leaving with an exit
    /// transition. Its subtree takes no pointer events, focus or reading.
    pub inert: bool,
    /// It is a composited effect layer's root (`compositor`): its segment
    /// and its subtree's are painted without its opacity, which the
    /// compositor applies.
    pub(crate) effect_root: bool,
    /// What the next frame needs for it (`frame::dirty` flags); on the
    /// dirty list when nonzero.
    pub(super) queued: u8,
    /// What the scene resolved for it (`scene::Resolved`: its layout rules
    /// and parameters, its inherited text style, its content floor), as of
    /// the last pass: the scene's value, shared, not a copy. `None` until a
    /// pass resolves it. Written only by `Graph::take_resolved`, which
    /// names the classes a change reaches.
    pub(super) resolved: Watched<Option<scene::Resolved>, { u32::MAX }>,
    /// Its segment was not built: it lies far outside what the frame shows
    /// (`docs/history/FRAMEWORK.md` §12, `Graph::cull_distance`); built when it comes near.
    pub(crate) stale: bool,
    /// Its children were not visited when it last was: they wait with it
    /// (`frame::waits_below`), unbuilt, and its next visit builds them.
    pub(crate) below_waits: bool,
    // Paint inputs (`inputs::Watched`): every write is noted.
    /// Whether the style sets any text property; painting passes the
    /// inherited text style through unchanged otherwise.
    pub(super) sets_text: Watched<bool, { class::INHERITED }>,
    /// How many children have a nonzero z-index; painting sorts only then.
    /// Saturates and then stays at `u16::MAX`: painting then always sorts.
    pub(super) z_children: u16,
    /// Its id: 4 bytes, so an element with only an id needs no `Extra`.
    pub(super) id: Option<crate::name::Id>,
    /// Where its words came from (`rx::Text`): a message, data, or
    /// English written in place. A byte, so bound text needs no `Extra`.
    pub(crate) text_origin: Option<crate::rx::words::TextOrigin>,
    /// The frame that last recomputed its segment (frame numbers modulo
    /// 2^32: only compared for equality with the current frame).
    pub(super) painted: u32,
    /// The frame in which it moved in paint order or scrolled: what it and
    /// its descendants show moved.
    pub(super) moved: u32,
    /// Shared with every element styled the same way (`Styles`).
    pub style: Watched<Arc<Style>, { u32::MAX }>,
    /// Device pixels, in its content space, covering the element's bounds
    /// and the footprints of it and its descendants, as of the last frame
    /// (possibly larger; a clipping element's children stay within its
    /// bounds). Frames skip subtrees whose extent misses the damage; hit
    /// testing skips those whose extent misses the point.
    pub(super) extent: Cell<IRect>,
    /// Device pixels, in its content space, covering the footprints of it
    /// and its descendants (a clipping element's bounds when a child
    /// draws), as of the last frame: its extent without the bounds. What
    /// moving, adding or removing it damages (`extent::draws_within`).
    pub(super) ink: Cell<IRect>,
    /// The element's own paint operations, as of the last frame.
    pub(super) segment: frame::Segment,
    /// Its corner less its parent's, in device pixels, when its segment,
    /// extent and ink were last stored: those are in its own frame (its
    /// corner, `frame::origin_px`), and this many device pixels from its
    /// parent's. A move by whole device pixels changes only this.
    /// Less its run's shift while its parent keeps an index of its
    /// children (`run`): `at()` is the sum.
    pub(super) at: Cell<(i32, i32)>,
    /// The run of its parent's child index it is in (`frame::Run`), and
    /// where in it, last seen: rows slid together move by their run.
    /// Its children by extent (`Aux::index`). Boxed and made the first
    /// time either is set: few elements are a long list's rows or parents.
    pub(super) aux: core::cell::OnceCell<alloc::boxed::Box<Aux>>,
    /// Text content, for text elements (its box reused, `pool`).
    pub(super) text_part: pool::Pooled<TextPart>,
    /// Everything else an element may set, stored only once it sets any
    /// (its box reused, `pool`).
    pub(super) extra: pool::Pooled<Extra>,
}

/// What only a long list's rows and their parents keep (`Node::aux`).
#[derive(Default)]
pub(crate) struct Aux {
    /// The run of its parent's child index it is in (`frame::Run`), and
    /// where in it, last seen: rows slid together move by their run.
    pub(super) run: core::cell::RefCell<Option<Rc<frame::Run>>>,
    pub(super) run_at: Cell<u32>,
    /// Its children by extent, for walks over many children: kept as
    /// children come, go, and change extent; rebuilt after their order
    /// changes.
    pub(super) index: Cell<Option<Rc<frame::ChildIndex>>>,
}

/// A text element's content: its text, and the text shaped with its
/// inherited style.
#[derive(Default)]
pub(crate) struct TextPart {
    pub text: Watched<ElementText, { class::TEXT }>,
    /// Its inserted values and styled runs: boxed, since few texts have
    /// any (`None` when both are empty).
    pub(super) rare: Option<Box<RareText>>,
    /// Shared with every element showing the same words the same way
    /// (`TextSystem::shared`).
    pub(super) block: Watched<Option<alloc::sync::Arc<TextBlock>>, { class::TEXT }>,
    /// Which laying out of its text this is, unique to it: it changes
    /// whenever its size at some width may (its block or text style).
    pub(super) generation: u64,
}

/// What few texts have (`TextPart::rare`).
#[derive(Default)]
pub(super) struct RareText {
    /// Byte ranges of inserted values (a message's arguments) that bidi
    /// isolates (`strings::isolate`).
    pub(super) isolates: Vec<(u32, u32)>,
    /// Its runs with styles of their own (`Text::spans`), colors resolved.
    pub(super) spans: Vec<crate::text::TextSpan>,
    pub(super) viewport: Option<crate::text::TextViewport>,
}

impl TextPart {
    pub(super) fn isolates(&self) -> &[(u32, u32)] { self.rare.as_ref().map_or(&[], |r| &r.isolates[..]) }
    pub(super) fn spans(&self) -> &[crate::text::TextSpan] { self.rare.as_ref().map_or(&[], |r| &r.spans[..]) }
    pub(super) fn viewport(&self) -> Option<&crate::text::TextViewport> { self.rare.as_ref()?.viewport.as_ref() }

    /// Changes its rarer parts, unboxed again once both are empty.
    pub(super) fn edit_rare(&mut self, edit: impl FnOnce(&mut RareText)) {
        edit(self.rare.get_or_insert_with(Default::default));
        if self.rare.as_ref().is_some_and(|r| r.isolates.is_empty() && r.spans.is_empty() && r.viewport.is_none()) { self.rare = None; }
    }
}

pool::recycle!(TextPart, TEXT_PARTS);
pool::recycle!(Extra, EXTRAS);

/// The last text generation given out (`TextPart::generation`).
pub(super) static TEXT_GENERATIONS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// What few elements set: handlers and identity, interaction signals,
/// scrolling, drawings and anchoring.
#[derive(Default)]
pub(crate) struct Extra {
    /// The control to revisit on keyboard entry into a toolbar.
    pub(crate) last_toolbar_control: Option<El>,
    /// In the arena of the scope that mounted the element, which removes
    /// the element before freeing it.
    pub handlers: Option<Held<crate::events::Handlers<'static>>>,
    /// The element that opened the portal this one is the top of: where
    /// app events go on from it (`logical_path`).
    pub opened_by: Option<El>,
    /// A portal top's subtree theme where it was opened (its tree parent,
    /// the overlay, is under the window's): what `Graph::theme_of` reads.
    pub opened_under: Option<crate::theme::RxTheme>,
    pub group: Option<crate::name::NameId>,
    /// Its peer name: later siblings style themselves by its states.
    pub peer: Option<crate::name::NameId>,
    /// Its container name, for container conditions.
    pub container: Option<crate::name::NameId>,
    /// Whether `has` bits are kept for it, and their value.
    pub(super) watches_has: bool,
    pub(super) has: u32,
    /// The template row it is of, when its handlers are its site's: they
    /// run as that row's (`rx::InRow`).
    pub row: Option<crate::rx::TemplateRow>,
    /// A live region: text changing in it is announced.
    pub live: bool,
    /// Arrow keys move focus spatially inside it (`arrow_navigation`).
    pub arrows: bool,
    /// Its style's layers and what each sets (`Command::Layers`).
    pub(super) layers: Option<Layers>,
    pub scroll: Watched<Option<Scroll>, { class::SCROLL_SETUP }>,
    pub canvas: Watched<Option<Rc<Vec<CanvasOp>>>, { class::CREATED }>,
    pub icon: Watched<Option<IconPaint>, { class::CREATED }>,
    /// The image it shows (`crate::image`) and the version painted.
    pub image: Watched<Option<(u32, u32)>, { class::CREATED }>,
    pub anchor: Option<AnchorSpec>,
    pub(super) anchor_position: Option<(f32, f32)>,
    /// As `handlers`.
    pub dismiss: Option<Held<crate::events::DismissHandler>>,
    /// Declared accessibility semantics (`.role`, `.aria_label`).
    pub semantics: Option<Box<crate::a11y::Semantics>>,
    /// Its accessibility id, once the tree has exposed it (0 before).
    pub a11y_id: u64,
    /// The radii of its concentric corners (`Style::concentric`), physical
    /// corner order, as last resolved (`Graph::resolve_concentric`).
    pub concentric: [f32; 4],
    /// Its style is static but reads theme tokens: what resolves it again
    /// when the window's theme changes (`Graph::restyle_themed`).
    pub(super) themed: Option<Box<Themed>>,
    /// Kept (`Graph::set_kept`): its own style, while it shows a hidden
    /// copy.
    pub(super) kept: Option<Arc<Style>>,
    /// Whether its subtree's updates flash, where it says
    /// (`rx::Element::flash_updates`).
    pub(super) flash_scope: Option<bool>,
    /// Its children in source order, where they use `order`: the layout
    /// tree holds them in layout order (`Graph::apply_order`).
    pub(super) reading: Option<Vec<El>>,
    /// What it last said, as a live region (`Graph::announce_from`).
    pub(super) live_said: Option<String>,
}

/// One fewer z-indexed child, unless the count saturated (it no longer
/// knows how many there are).
pub(super) fn z_less(count: u16) -> u16 {
    if count == u16::MAX { count } else { count.saturating_sub(1) }
}

impl Node {
    /// Its extent in its parent's frame (`at` on from its own).
    #[inline]
    pub(crate) fn extent_in(&self) -> IRect {
        frame::moved_rect(self.extent.get(), self.at())
    }

    /// Its ink in its parent's frame.
    #[inline]
    pub(crate) fn ink_in(&self) -> IRect {
        frame::moved_rect(self.ink.get(), self.at())
    }

    /// Its corner less its parent's, in device pixels, as paint last
    /// placed it (`at`, and its run's shift).
    #[inline]
    pub(crate) fn at(&self) -> (i32, i32) {
        let own = self.at.get();
        match self.shift() {
            Some(by) => (own.0 + by.0, own.1 + by.1),
            None => own,
        }
    }

    /// Its run's shift, if it is in a run.
    #[inline]
    pub(super) fn shift(&self) -> Option<(i32, i32)> {
        self.aux.get()?.run.borrow().as_ref().map(|run| run.shift.get())
    }

    /// The run of its parent's child index it is in, last seen.
    pub(crate) fn run(&self) -> Option<Rc<frame::Run>> {
        self.aux.get()?.run.borrow().clone()
    }

    pub(crate) fn set_run(&self, run: Option<Rc<frame::Run>>) {
        if run.is_none() && self.aux.get().is_none() { return; }
        *self.aux.get_or_init(Default::default).run.borrow_mut() = run;
    }

    /// Where in its run it is, last seen.
    pub(crate) fn run_at(&self) -> u32 {
        self.aux.get().map_or(0, |aux| aux.run_at.get())
    }

    pub(crate) fn set_run_at(&self, at: u32) {
        if at == 0 && self.aux.get().is_none() { return; }
        self.aux.get_or_init(Default::default).run_at.set(at);
    }

    /// Its children by extent, if kept.
    pub(crate) fn child_index(&self) -> Option<Rc<frame::ChildIndex>> {
        let aux = self.aux.get()?;
        let index = aux.index.take();
        aux.index.set(index.clone());
        index
    }

    pub(crate) fn set_child_index(&self, index: Option<Rc<frame::ChildIndex>>) {
        if index.is_none() && self.aux.get().is_none() { return; }
        self.aux.get_or_init(Default::default).index.set(index);
    }

    /// Sets `at()`.
    #[inline]
    pub(crate) fn set_at(&self, at: (i32, i32)) {
        let by = self.shift().unwrap_or((0, 0));
        self.at.set((at.0 - by.0, at.1 - by.1));
    }

    /// `at()` less its run's shift.
    #[inline]
    pub(crate) fn own_at(&self) -> (i32, i32) {
        self.at.get()
    }

    #[inline]
    pub(crate) fn extra(&self) -> Option<&Extra> {
        self.extra.get()
    }

    /// The element's `Extra`, made when it first sets anything in it.
    #[inline]
    pub(crate) fn extra_mut(&mut self) -> &mut Extra {
        self.extra.get_or_default()
    }

    /// The element's `Extra` for a write that sets something (`set`), made
    /// if needed; for a write that clears, the one it has, if any.
    #[inline]
    pub(super) fn extra_for(&mut self, set: bool) -> Option<&mut Extra> {
        if set { Some(self.extra_mut()) } else { self.extra.get_mut() }
    }

    #[inline]
    pub(super) fn text_part_mut(&mut self) -> &mut TextPart {
        self.text_part.get_or_default()
    }

    /// The element's text ("" without any).
    #[inline]
    pub(crate) fn text(&self) -> &str {
        self.text_part.get().map_or("", |part| part.text.as_str())
    }

    /// Screen readers, inspection and test queries never receive revealed
    /// credentials. Paint and hit testing use the actual text.
    pub(crate) fn public_text(&self) -> &str {
        if self.text_origin == Some(crate::rx::words::TextOrigin::Protected) && !self.text().is_empty() {
            "••••"
        } else {
            self.text()
        }
    }

    pub(crate) fn text_len(&self) -> usize {
        self.text_part.get().map_or(0, |part| part.text.len())
    }

    /// The text's runs with styles of their own (none for a plain text).
    #[inline]
    pub(crate) fn text_spans(&self) -> &[crate::text::TextSpan] {
        self.text_part.get().map_or(&[], TextPart::spans)
    }

    #[inline]
    /// Its text's generation (`TextPart::generation`; 0 without a text).
    pub(crate) fn text_generation(&self) -> u64 {
        self.text_part.get().map_or(0, |part| part.generation)
    }

    /// Its text's block, shared: what a measure on another thread reads.
    pub(crate) fn shared_block(&self) -> Option<alloc::sync::Arc<TextBlock>> {
        self.text_part.get().and_then(|part| (*part.block).clone())
    }

    pub(crate) fn block(&self) -> Option<&TextBlock> {
        self.text_part.get().and_then(|part| part.block.as_deref())
    }

    /// Its text's size, wrapped at `wrap` or on one line: what layout
    /// measures it by.
    pub(crate) fn text_size(&self, wrap: Option<craft_flat::declare::Lu>) -> Xy<craft_flat::declare::Lu> {
        text_size_of(self.block(), self.text_style(), wrap, false)
    }

    /// [`text_size`](Self::text_size) at `wrap`, and the least wider wrap
    /// at which it is other (`None`: none): one breaking, where a size
    /// alone would take a search for that width. `None` for a text whose
    /// size follows its room otherwise (`text_fit`).
    pub(crate) fn text_size_next(&self, wrap: craft_flat::declare::Lu) -> Option<(Xy<craft_flat::declare::Lu>, Option<craft_flat::declare::Lu>)> {
        use craft_flat::declare::Lu;
        let Some(block) = self.block() else { return Some((self.text_size(Some(wrap)), None)) };
        if self.text_style().fit { return None; }
        let size = self.text_size(Some(wrap));
        let next = block.next_break(crate::math::px(wrap)).map(|needed| {
            // The least wrap whose limit (as `TextBlock::lines` adds its
            // slack, in f32) holds the width needed.
            let holds = |u: i64| needed <= crate::math::px(Lu::from_units(u)) + 0.01;
            let mut u = crate::math::lu(needed - 0.01).units().max(wrap.units() + 1);
            while !holds(u) { u += 1; }
            while u - 1 > wrap.units() && holds(u - 1) { u -= 1; }
            Lu::from_units(u)
        });
        Some((size, next))
    }

    /// Its text's min-content width: a line that does not wrap stays
    /// whole, and wrapping text keeps its longest word (CSS's min-content).
    pub(crate) fn text_min_width(&self) -> craft_flat::declare::Lu {
        text_min_width_of(self.block(), self.text_style(), false)
    }

    #[inline]
    /// Its inherited text style, as the scene resolved it.
    pub(crate) fn text_style(&self) -> ResolvedText {
        self.resolved.as_ref().map_or_else(ResolvedText::default, |r| r.text)
    }

    /// Whether it lays out right to left (its layout rules' `Dir`): it is
    /// drawn and hit with its sides traded (`frame::sided`).
    #[inline]
    pub(crate) fn rtl(&self) -> bool {
        self.resolved.as_ref().is_some_and(|r| r.layout_rules().dir == crate::style::Dir::Rtl)
    }

    /// Whether its text's paragraphs choose their own direction
    /// (`Dir::Auto`).
    pub(crate) fn dir_auto(&self) -> bool {
        self.resolved.as_ref().is_some_and(|r| { let rules = r.layout_rules(); rules.dir_auto || rules.dir == crate::style::Dir::Auto })
    }

    /// How its min-content treats words, for its text's min-content width
    /// and its children's floor (from its layout parameters).
    pub(crate) fn floor(&self) -> crate::style::ContentFloor {
        self.resolved.as_ref().map_or(crate::style::ContentFloor::None, |r| r.floor)
    }

    /// Its layout parameters, as the scene resolved them.
    #[inline]
    pub(crate) fn params(&self) -> Option<&craft_flat::declare::LayoutParams> {
        self.resolved.as_ref().map(|r| &*r.params)
    }

    #[inline]
    pub(crate) fn scroll(&self) -> Option<Scroll> {
        self.extra().and_then(|extra| *extra.scroll)
    }

    #[inline]
    pub(crate) fn canvas(&self) -> Option<&Rc<Vec<CanvasOp>>> {
        self.extra().and_then(|extra| extra.canvas.as_ref())
    }

    #[inline]
    pub(crate) fn image(&self) -> Option<u32> {
        self.extra().and_then(|extra| *extra.image).map(|(id, _)| id)
    }

    pub(crate) fn icon(&self) -> Option<IconPaint> {
        self.extra().and_then(|extra| *extra.icon)
    }

    #[inline]
    pub(crate) fn id(&self) -> Option<crate::name::Id> {
        self.id
    }

    #[inline]
    pub(crate) fn group(&self) -> Option<crate::name::NameId> {
        self.extra().and_then(|extra| extra.group)
    }

    #[inline]
    pub(crate) fn handlers(&self) -> Option<Held<crate::events::Handlers<'static>>> {
        self.extra().and_then(|extra| extra.handlers.clone())
    }

    #[inline]
    pub(crate) fn anchor(&self) -> Option<AnchorSpec> {
        self.extra().and_then(|extra| extra.anchor)
    }

    #[inline]
    pub(super) fn anchor_position(&self) -> Option<(f32, f32)> {
        self.extra().and_then(|extra| extra.anchor_position)
    }

    #[inline]
    pub(crate) fn dismiss(&self) -> Option<Held<crate::events::DismissHandler>> {
        self.extra().and_then(|extra| extra.dismiss.clone())
    }

    #[inline]
    pub(crate) fn peer(&self) -> Option<crate::name::NameId> {
        self.extra().and_then(|extra| extra.peer)
    }

    #[inline]
    pub(crate) fn container(&self) -> Option<crate::name::NameId> {
        self.extra().and_then(|extra| extra.container)
    }
}

impl Node {
    pub(super) fn new(kind: NodeKind, style: Arc<Style>) -> Self {
        Self {
            kind,
            state: 0,
            focusable: false,
            skip_tab: false,
            effect_root: false,
            inert: false,
            queued: 0,
            resolved: Watched::new(None),
            stale: false,
            below_waits: false,
            sets_text: Watched::new(false),
            z_children: 0,
            id: None,
            text_origin: None,
            painted: 0,
            moved: 0,
            style: Watched::new(style),
            extent: Cell::new(IRect::default()),
            ink: Cell::new(IRect::default()),
            segment: frame::Segment::default(),
            at: Cell::new((0, 0)),
            aux: core::cell::OnceCell::new(),
            text_part: pool::Pooled::none(),
            extra: pool::Pooled::none(),
        }
    }
}
