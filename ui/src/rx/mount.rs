//! Mounting views into the graph, iteratively: each element's node, style,
//! state, handlers and children.

#[allow(unused_imports)]
use super::*;

pub(super) fn mount_ref<'b>(cx: &mut Ui<'b>, slot: super::capabilities::Slot<'b>, target: crate::view::ElementRef) {
    cx[slot] = Some(target);
    cx.on_cleanup(move |cx| {
        if cx[slot] == Some(target) { cx[slot] = None; }
    });
}

// Where a region's rows go: into its parent, before its marker (a
// `NodeKind::Anchor`, which takes no part in layout), so a row is laid out
// as a child of the parent, as if written there.
crate::local::ui_local! {
    pub(super) static INSERT: core::cell::Cell<Option<(El, El)>> = core::cell::Cell::new(None);
}

pub(super) fn with_insert<R>(at: Option<(El, El)>, f: impl FnOnce() -> R) -> R {
    with_set(&INSERT, at, f)
}

pub(super) fn create(kind: NodeKind, parent: El) -> Option<El> {
    create_with(kind, parent, |graph| graph.default_style())
}

/// A new element with its first style.
pub(super) fn create_styled(kind: NodeKind, parent: El, style: Style) -> Option<El> {
    create_with(kind, parent, |graph| graph.intern_style(style))
}

/// A new element with its first style, interned already
/// (`Graph::intern_style`): a template site's.
pub(super) fn create_shared(kind: NodeKind, parent: El, style: alloc::sync::Arc<Style>) -> Option<El> {
    create_with(kind, parent, |_| style)
}

fn create_with(kind: NodeKind, parent: El, style: impl FnOnce(&mut crate::graph::Graph) -> alloc::sync::Arc<Style>) -> Option<El> {
    let before = INSERT.with(|i| i.get()).filter(|&(p, _)| p == parent).map(|(_, marker)| marker);
    let opener = OPENER.with(|o| o.get());
    graph::with(|graph| {
        let style = style(graph);
        let el = graph.create_shared(kind, parent, before, style)?;
        // A portal's top element returns to where it was opened. A row
        // mounted later in the overlay inherits the owner from its marker.
        if graph.overlay == parent {
            let owner = opener.or_else(|| before.and_then(|marker| graph.data(marker)?.extra()?.opened_by));
            if let Some(owner) = owner {
                let extra = graph.data_mut(el)?.extra_mut();
                extra.opened_by = Some(owner);
                extra.opened_under = crate::rx::context::subtree_theme();
            }
        }
        Some(el)
    }).flatten()
}

/// What is left to do while mounting a view: a view to mount under a
/// parent, an element's removal to register once its children have
/// mounted, or a thread-local to restore once a subtree has.
pub(super) enum Work<'b> {
    Mount(View<'b>, El),
    Remove(El),
    RestoreOwner(Option<crate::name::Id>),
    RestoreContexts(Contexts),
    RestoreIdScope(Option<crate::name::Id>),
    RestoreOpener(Option<El>),
    RestoreStyle(Option<Rc<StyleRefinement>>),
}

impl Work<'_> {
    /// Puts back what it holds; nothing for the rest.
    fn restore(self) {
        match self {
            Work::Mount(..) | Work::Remove(_) => {}
            Work::RestoreOwner(owner) => PART_OWNER.with(|o| o.set(owner)),
            // The last use of a value provided may be this: it may look what is
            // provided here up as it goes.
            Work::RestoreContexts(contexts) => drop(CONTEXTS.with(|c| c.replace(contexts))),
            Work::RestoreIdScope(scope) => ID_SCOPE.with(|s| s.set(scope)),
            Work::RestoreOpener(opener) => OPENER.with(|o| o.set(opener)),
            Work::RestoreStyle(style) => VIEW_STYLE.with(|s| *s.borrow_mut() = style),
        }
    }
}

/// The work left of a mount: one that unwinds puts back what it had set.
struct Left<'b>(Vec<Work<'b>>);

impl Drop for Left<'_> {
    fn drop(&mut self) { while let Some(work) = self.0.pop() { work.restore(); } }
}

crate::local::window_local! {
    /// The element a portal being mounted was opened from: its top
    /// elements record it, so app events go on from them to it.
    static OPENER: core::cell::Cell<Option<El>> = core::cell::Cell::new(None);
}

/// Mount `view` under `parent`, depth first, on a work list rather than the
/// native stack: a tree tens of thousands of elements deep costs heap.
pub(super) fn mount_view<'b>(cx: &mut Ui<'b>, view: View<'b>, parent: El) {
    super::layout::mounting(|| mount_all(cx, view, parent))
}

fn mount_all<'b>(cx: &mut Ui<'b>, view: View<'b>, parent: El) {
    // A view mounted from inside another's mount (a component's own) is
    // not given the style of the view around it.
    let mut work = Left(alloc::vec![Work::RestoreStyle(VIEW_STYLE.with(|s| s.take())), Work::Mount(view, parent)]);
    while let Some(next) = work.0.pop() {
        match next {
            Work::Mount(view, parent) => mount_step(cx, view, parent, &mut work.0),
            // After its children's, so it runs first (cleanups run newest
            // first): the subtree goes at once, and effect layers in it
            // recomposite instead of the canvas repainting where it showed.
            Work::Remove(el) => cx.on_cleanup(move |_| graph::send(Command::Remove(el))),
            restore => restore.restore(),
        }
    }
}

/// An element's style rule: its reactive styles over `base` (shared by
/// value with an equal one another row's site made), which of its
/// conditions hold, and the theme's version when it reads tokens (so a
/// new theme applies).
pub(super) fn style_rule<'b>(base: Rc<StyleRefinement>, reactive: Vec<Box<dyn Fn(&Ctx<'b>, StyleRefinement) -> StyleRefinement + 'b>>, holding: Option<Derived<'b, u64>>, themed: bool) -> Box<dyn Fn(&Ctx<'b>) -> super::bind::StyleValue + 'b> {
    Box::new(move |cx| {
        let theme = if themed { super::env::track(cx, super::env::Env::Theme) } else { 0 };
        let refined = if reactive.is_empty() { base.clone() } else { super::template::style(reactive.iter().fold((*base).clone(), |style, f| f(cx, style))) };
        let bits = holding.map_or(0, |cell| cx[cell]);
        (refined, bits, theme)
    })
}

/// The inspector's layers of an element: its recipe's look and what its
/// builder set over it (and where), its reactive styles, then its
/// condition styles; what each sets.
pub(super) fn layer_list(made_at: &'static core::panic::Location<'static>, recipe: Option<&(Option<crate::recipe::LookSource>, StyleRefinement, StyleRefinement)>, base: &StyleRefinement, reactive: usize, conditions: &[(crate::condition::Condition, StyleRefinement)]) -> Vec<(String, Vec<&'static str>)> {
    let site = alloc::format!("{}:{}", made_at.file(), made_at.line());
    let base_layers: Vec<(String, Vec<&'static str>)> = match recipe {
        // The recipe's look, then what the element's own builder set over
        // it, and where.
        Some((source, look, _after)) => {
            let name = match source {
                Some(crate::recipe::LookSource::Provided(c)) => alloc::format!("recipe (provided) for {c}"),
                Some(crate::recipe::LookSource::Kit(c)) => alloc::format!("recipe (kit) for {c}"),
                None => String::from("recipe"),
            };
            alloc::vec![(name, look.set_fields()), (alloc::format!("inline at {site}"), base.fields_over(look))]
        }
        None => alloc::vec![(alloc::format!("inline at {site}"), base.set_fields())],
    };
    base_layers.into_iter()
        .chain((0..reactive).map(|n| (alloc::format!("reactive {}", n + 1), Vec::new())))
        .chain(conditions.iter().map(|(c, r)| (alloc::format!("when {}", c.describe()), r.set_fields())))
        .collect()
}

/// One step of [`mount_view`]: `view` itself; what is under it goes on
/// `work`.
pub(super) fn mount_step<'b>(cx: &mut Ui<'b>, view: View<'b>, parent: El, work: &mut Vec<Work<'b>>) {
    match view.0 {
        Inner::Empty => {}
        // The work is a stack: pushed last to first, mounted first to last.
        Inner::Many(views) => for view in views.into_iter().rev() { work.push(Work::Mount(view, parent)) },
        Inner::Element(element) => {
            let Element { kind, made_at, text, transition, arrangement: _, app_states, part, mut conditions, names, style: mut base, reactive, id, handlers, focusable, tab_stop, bounds, node_ref, recipe, arrows, flags, semantics, overlay, scrolling, drawing, children, wraps: _ } = *element;
            // The style of the view it stands for, over its own; its
            // children mount without it, the siblings after it with it.
            if let Some(style) = VIEW_STYLE.with(|s| s.take()) {
                if style.bg.is_some() { super::element::tint_states(&mut conditions); }
                base.refine(&style);
                work.push(Work::RestoreStyle(Some(style)));
            }
            // A component can pass a motion choice through its style,
            // including through named parts. Keep explicit element masks.
            let transition = transition.or_else(|| base.component_motion().map(|motion| {
                use crate::motion::Props;
                (Props::COLORS | Props::OPACITY | Props::TRANSFORM, motion)
            }));
            // Conditional styles that came with its style (a component's or a
            // look's `.when`) are its own conditions.
            super::element::take_layers(&mut conditions, &mut base);
            use super::element::{Drawing, Overlay, Scrolling, Semantics};
            // Several reactive styles: each its own rule, computing what it
            // changes, so a change runs only the rules that read it; the
            // element's style is their overlay, in order.
            let reactive: Vec<Box<dyn Fn(&Ctx<'b>, StyleRefinement) -> StyleRefinement + 'b>> = if reactive.len() > 1 {
                let parts: Vec<Derived<'b, StyleRefinement>> = reactive.into_iter().map(|f| cx.derive(move |cx| f(cx, StyleRefinement::default()))).collect();
                alloc::vec![Box::new(move |cx: &Ctx<'b>, mut style: StyleRefinement| { for part in &parts { style.refine(&cx[*part]); } style })]
            } else {
                reactive
            };
            let Semantics { role, label, description, role_description, live, href, value, value_text, controls, label_source, description_source, details_source, description_rule, label_rule, set_position_rule, structure_rule, declared } = semantics.map(|p| *p).unwrap_or_default();
            let Overlay { drag, anchor, anchor_point, modal, initial_focus, restore_target, restore_callback, dismiss, inert } = overlay.map(|p| *p).unwrap_or_default();
            let Scrolling { scroll, scroll_offset, scroll_range } = scrolling.map(|p| *p).unwrap_or_default();
            let Drawing { icon, image, canvas, flash } = drawing.map(|p| *p).unwrap_or_default();
            // Its style from the start (its own, before reactive styles and
            // conditions), so the graph works out its layout and text once.
            let layout = crate::style::scoped_layout();
            // Its theme: the subtree's ([`env::provide`](crate::env::provide)), else the window's.
            let own_theme = subtree_theme();
            let theme_now = { let own_theme = own_theme.clone(); move || own_theme.as_ref().map_or_else(crate::theme::current_theme, |t| t.now()) };
            let resolve = { let theme_now = theme_now.clone(); move |refinement: &StyleRefinement| {
                let mut style = Style::default();
                style.layout = layout;
                refinement.apply(&mut style, &theme_now());
                style
            } };
            // With reactive styles its rule sets the style right away
            // anyway: made plain, it is styled once.
            let made = if reactive.is_empty() { create_styled(kind, parent, resolve(&base)) } else { create(kind, parent) };
            let Some(el) = made else { return };
            if let Some(image) = image {
                graph::with(|graph| graph.set_image(el, Some(image)));
            }
            if live || arrows {
                graph::with(|graph| if let Some(data) = graph.data_mut(el) { let extra = data.extra_mut(); extra.live = live; extra.arrows = arrows; });
            }
            if graph::recording_sites() {
                graph::with(|graph| graph.tools.made_at.insert(el, made_at));
            }
            let (built, borrowed) = match text {
                Some(super::element::TextRule::Built(f)) => (Some(f), None),
                Some(super::element::TextRule::Fixed(t)) => (Some(super::element::fixed_text(*t)), None),
                Some(super::element::TextRule::Borrowed(f)) => (None, Some(f)),
                None => (None, None),
            };
            let families = super::bind::families();
            if let Some(f) = built {
                // Run where it was built: a message is in the subtree's
                // strings, a run's color in its theme, each time it runs.
                // Its target keeps what it last sent: runs to clear, a key
                // to clear (a key it did not set is an `aria_label`'s, and
                // stays).
                let target = super::bind::TextTarget { el, own: subtree_theme(), had: Default::default() };
                cx.bind(families.text, target, Box::new(move |cx| {
                    let text = f(cx);
                    // Runs' colors follow the theme (its version is part of
                    // what changes); plain words do not.
                    let theme = if text.runs().is_empty() { 0 } else { super::env::track(cx, super::env::Env::Theme) };
                    (text, theme)
                }));
            }
            if let Some(f) = borrowed {
                // The words in one buffer, rewritten where they changed, and
                // a count of changes: the effect compares the count, so the
                // words are copied once a change, into the drawn text.
                #[cfg(feature = "inspector")]
                let reads = crate::debug::observe(el, "text");
                let words = cx.derive_in_place((0u64, String::new()), move |cx, (changes, buffer): &mut (u64, String)| {
                    let _within = crate::blame::Within::new(el, "text");
                    let now = f(cx);
                    #[cfg(feature = "inspector")]
                    if let Some(record) = &reads { record.capture(cx); }
                    if buffer == now { return false; }
                    buffer.clear();
                    buffer.push_str(now);
                    *changes += 1;
                    true
                });
                cx.effect(move |cx| cx[words].0, move |cx, _| {
                    let text = crate::held::TextContent::Marked(ElementText::Owned(cx[words].1.clone()));
                    graph::set(el, graph::Attr::Text(text));
                    graph::with(|graph| if let Some(data) = graph.data_mut(el) { data.text_origin = Some(super::words::TextOrigin::Data); });
                });
            }
            if names.iter().any(Option::is_some) {
                graph::with(|graph| if let Some(data) = graph.data_mut(el) {
                    let extra = data.extra_mut();
                    extra.group = names[0];
                    (extra.peer, extra.container) = (names[1], names[2]);
                });
            }
            // Keyboard focus shows the focus indicator's ring on a
            // focusable element with no outline of its own (as the old API).
            // Preferences as this subtree has them (`env::provide(env::Pref(..), ..)`).
            let mut conditions: Vec<_> = conditions.into_iter().map(|(c, s)| (c.in_subtree(), s)).collect();
            if focusable && !base.set_fields().iter().any(|f| f.starts_with("outline")) {
                let ring = crate::recipe::ambient_look::<crate::looks::FocusIndicator>(&()).base;
                conditions.insert(0, (crate::condition::Condition::from(crate::a11y::State::FocusVisible), ring));
            }
            // Its hover, focus and pressed styles come after its other
            // conditions, which they override.
            conditions.sort_by_key(|(c, _)| super::element::layer_rank(c));
            // Which conditions hold, a bit each: an output of the layout
            // family, from the graph's state.
            let holding: Option<Derived<'b, u64>> = if conditions.is_empty() { None } else {
                let tests: Rc<[crate::condition::Condition]> = conditions.iter().map(|(c, _)| c.clone()).collect();
                Some(super::layout::track_new(cx, el, super::layout::Track::conditions(tests), super::layout::pick_conditions, 0))
            };
            // The inspector's layers: what each style layer sets.
            if crate::condition::recording_layers() {
                graph::send(Command::Layers(el, layer_list(made_at, recipe.as_deref(), &base, reactive.len(), &conditions)));
            }
            // A template's sites hold these once, whichever row they are
            // in (`template`).
            let conditions = super::template::conditions(conditions.into_iter().map(|(_, r)| r).collect());
            // Whether its style follows the window's theme: it uses a token
            // (a subtree theme is built over the window's, so it follows too).
            let themed = base.uses_theme() || !reactive.is_empty();
            let themed = themed || conditions.iter().any(|r| r.uses_theme());
            if reactive.is_empty() && holding.is_none() && (!themed || transition.is_none()) {
                // Set when it was made. A static style that reads tokens is a
                // token reader: the graph resolves it again when the theme
                // changes (no rule of its own).
                if themed {
                    let themed = crate::graph::Themed { base: Rc::new(base), theme: own_theme.clone(), layout };
                    graph::with(|graph| graph.read_tokens(el, themed));
                }
            } else if let Some((props, motion)) = transition {
                // The whole style in the rule, eased last: while easing it
                // reads the clock, so it runs again each frame until it lands.
                let base = super::template::style(base);
                let moving: &'b RefCell<Option<crate::motion::Transition>> = cx.alloc(RefCell::new(None));
                let clock = clock();
                #[cfg(feature = "inspector")]
                let reads = crate::debug::observe(el, "style");
                cx.rule_effect(move |cx| {
                    let _within = crate::blame::Within::new(el, "style");
                    super::env::track(cx, super::env::Env::Theme);
                    let refined = reactive.iter().fold((*base).clone(), |style, f| f(cx, style));
                    let mut style = resolve(&refined);
                    let theme = theme_now();
                    let bits = holding.map_or(0, |cell| cx[cell]);
                    for (i, refinement) in conditions.iter().enumerate() {
                        if bits >> i & 1 == 1 { refinement.apply(&mut style, &theme); }
                    }
                    let now = crate::tasks::now().max(*cx.untracked(clock));
                    let duration = if !motion.is_delay() && crate::env::get(cx, crate::env::ReducedMotion) {
                        0.0
                    } else { theme.motion.duration(motion) };
                    let (style, done) = crate::motion::transitioned_at(moving, style, props, duration, now);
                    if !done { let _ = cx[clock]; }
                    #[cfg(feature = "inspector")]
                    if let Some(record) = &reads { record.capture(cx); }
                    style
                }, move |_, style| graph::send(Command::Style(el, Box::new(style))));
            } else {
                // A member of the style family. With no reactive style, the
                // first run gives the style it was made with (no condition
                // holds yet): nothing to send.
                let site = Rc::new(super::bind::StyleSite { layout, theme: own_theme.clone(), conditions, resolved: Default::default() });
                let target = super::bind::StyleTarget { el, site, made_with: reactive.is_empty() };
                cx.bind(families.style, target, style_rule(super::template::style(base), reactive, holding, themed));
            }
            if !handlers.is_empty() || drag.is_some() {
                let mut bound = crate::events::Handlers::default();
                for bind in handlers { bind(&mut bound, cx, Some(crate::view::ElementRef(el))); }
                if let Some(source) = drag { source.attach(cx, &mut bound, None); }
                // Focus may have come to it (a modal's first field) before
                // its handlers were in place: it hears it now.
                let (has, within) = graph::with(|graph| match graph.focus.focused {
                    Some(f) => (f == el, graph.path(f).contains(&el)),
                    None => (false, false),
                }).unwrap_or((false, false));
                if has { for handler in &bound.focus { handler(true); } }
                if within { for handler in &bound.focus_within { handler(true); } }
                if bound.auto_focus { graph::with(|graph| graph.focus.auto_focus = Some(el)); }
                // The graph owns the table: it holds only handler ids.
                let table = graph::Held::Owned(alloc::rc::Rc::new(bound));
                graph::with(|graph| if let Some(data) = graph.data_mut(el) { data.extra_mut().handlers = Some(table) });
            }
            if focusable { graph::with(|graph| if let Some(data) = graph.data_mut(el) { data.focusable = true }); }
            if let Some(f) = tab_stop {
                cx.bind(families.tab_stop, el, f);
            }
            if let Some((to, placement, gap)) = anchor {
                let anchor_point = anchor_point.map(|point| cx.place(point));
                cx.rule_effect(move |cx| (to.and_then(|to| cx[to]).map(|r| r.0), anchor_point.map(|p| cx[p])), move |_, (to, point)| {
                    graph::send(Command::Anchor(el, Some(crate::graph::AnchorSpec { to, placement, gap, point })));
                });
            }
            if let Some(kind) = modal { graph::send(Command::FocusScope(el, kind, initial_focus)); }
            if let Some(target) = restore_target { cx.rule_effect(move |cx| cx[target], move |_, target| graph::send(Command::RestoreTarget(el, target.map(|r| r.0)))); }
            if let Some(callback) = restore_callback { graph::send(Command::RestoreCallback(el, callback)); }
            if let Some(f) = dismiss {
                let id = cx.handler(move |cx, cause: &crate::events::DismissCause| f(cx, *cause));
                let dismiss: crate::events::DismissHandler = Box::new(move |cause| call(id, &cause));
                graph::with(|graph| graph.set_dismiss(el, Some(graph::Held::Owned(alloc::rc::Rc::new(dismiss)))));
            }
            if let Some(paint) = canvas {
                // Its size as a cell, as `bounds` gives one.
                let size = super::layout::track_new(cx, el, super::layout::Track::Bounds(false), super::layout::pick_bounds, crate::paint::Bounds::default());
                cx.rule_effect(move |cx| {
                    let b = cx[size];
                    let mut canvas = crate::paint::Canvas::default();
                    paint(cx, &mut canvas, crate::paint::Bounds::new(0.0, 0.0, b.width, b.height));
                    alloc::rc::Rc::new(canvas.ops)
                }, move |_, ops| graph::send(Command::Canvas(el, Some(ops))));
            }
            if let Some((cell, in_content)) = bounds.map(|b| *b) {
                super::layout::track(cx, super::layout::key_of(cell), el, super::layout::Track::Bounds(in_content));
            }
            if let Some((x, y)) = scroll {
                graph::with(|graph| graph.set_scroll(el, crate::graph::Scroll { x, y, offset: (0.0, 0.0), max: (0.0, 0.0) }));
                if let Some(offset) = scroll_offset {
                    let cell = cx.place(offset);
                    // The frame writes the cell when the content scrolls;
                    // the app's writes scroll it, clamped by the graph, and
                    // the clamped offset comes back to the cell.
                    let id = cx.handler(move |cx, at: &(f32, f32)| if cx[cell] != *at { cx[cell] = *at });
                    super::layout::track_scroll(cx, el, id);
                    cx.bind(families.scroll_to, el, Box::new(move |cx| cx[cell]));
                }
                if let Some(cell) = scroll_range {
                    super::layout::track(cx, super::layout::key_of(cell), el, super::layout::Track::Range);
                }
            }
            if let Some(f) = flash {
                // Removing the element drops its scope with it.
                cx.rule_effect(move |cx| f(cx), move |_, on| { graph::with(|graph| graph.set_flash_scope(el, Some(on))); });
            }
            if let Some(slot) = node_ref {
                mount_ref(cx, slot, crate::view::ElementRef(el));
            }
            if let Some((data, mirrored, stroke_width, fill)) = icon {
                graph::with(|graph| graph.set_icon(el, Some(crate::graph::IconPaint { data, mirrored, stroke_width, fill })));
            }
            let (label, label_rule) = super::element::semantic_text(label, label_rule);
            let (description, description_rule) = super::element::semantic_text(description, description_rule);
            let (role_description, role_description_rule) = super::element::semantic_text(role_description, None);
            if role.is_some() || label.is_some() || href.is_some() || description.is_some() || role_description.is_some() || declared != Default::default() {
                let semantics = crate::a11y::Semantics { role, label: label.map(ElementText::Owned), href: href.map(ElementText::Owned), description: description.map(ElementText::Owned), role_description: role_description.map(ElementText::Owned), declared, ..Default::default() };
                graph::with(|graph| if let Some(data) = graph.data_mut(el) { data.extra_mut().semantics = Some(Box::new(semantics)) });
            }
            // After the semantics above, which it fills in.
            if let Some(f) = value {
                cx.bind(families.value, el, f);
            }
            if let Some(f) = label_rule {
                cx.bind(families.label, el, f);
            }
            if let Some(f) = set_position_rule {
                cx.bind(families.set_position, el, f);
            }
            if let Some(f) = structure_rule {
                cx.bind(families.structure, el, f);
            }
            if let Some(f) = controls { cx.bind(families.controls, el, f); }
            if let Some(f) = label_source { cx.bind(families.label_source, el, f); }
            if let Some(f) = description_source { cx.bind(families.description_source, el, f); }
            if let Some(f) = details_source { cx.bind(families.details_source, el, f); }
            if let Some(f) = value_text {
                cx.bind(families.value_text, el, f);
            }
            if let Some(f) = description_rule {
                cx.bind(families.description, el, f);
            }
            if let Some(f) = role_description_rule {
                cx.bind(families.role_description, el, f);
            }
            if let Some(f) = inert {
                cx.bind(families.inert, el, f);
            }
            for (bit, f) in app_states {
                cx.bind(families.state_bit, (el, bit), f);
            }
            for (state, f) in flags {
                cx.bind(families.state, (el, state), f);
            }
            if let Some(name) = id {
                let owner = if part {
                    graph::with(|graph| graph.nearest_id(parent)).flatten()
                        .or_else(|| PART_OWNER.with(|o| o.get()))
                        .or_else(|| ID_SCOPE.with(|s| s.get()))
                } else { ID_SCOPE.with(|s| s.get()) };
                let id = crate::name::Id::under(owner, name);
                graph::with(|graph| graph.set_id(el, id));
            }
            // Its removal registers once its children have mounted (they
            // mount first, in order).
            work.push(Work::Remove(el));
            for child in children.into_iter().rev() { work.push(Work::Mount(child, el)); }
        }
        Inner::Placed(place) => place(cx, parent),
        Inner::Component(component) => {
            let view = component(cx);
            work.push(Work::Mount(view, parent));
        }
        Inner::Portal(view) => {
            let Some(overlay) = graph::with(|graph| graph.overlay) else { return };
            // Parts in it are named under where it was opened.
            let owner = graph::with(|graph| graph.nearest_id(parent)).flatten().or_else(|| PART_OWNER.with(|o| o.get()));
            work.push(Work::RestoreOwner(PART_OWNER.with(|o| o.replace(owner))));
            work.push(Work::RestoreOpener(OPENER.with(|o| o.replace(Some(parent)))));
            work.push(Work::Mount(*view, overlay));
        }
        Inner::Contexts(contexts, view) => {
            work.push(Work::RestoreContexts(CONTEXTS.with(|c| c.replace(contexts))));
            work.push(Work::Mount(*view, parent));
        }
        Inner::Provided(ty, value, view) => {
            let contexts = super::context::captured().with((ty, value));
            work.push(Work::RestoreContexts(CONTEXTS.with(|c| c.replace(contexts))));
            work.push(Work::Mount(*view, parent));
        }
        Inner::IdScope(name, view) => {
            let scope = crate::name::Id::under(ID_SCOPE.with(|s| s.get()), name);
            work.push(Work::RestoreIdScope(ID_SCOPE.with(|s| s.replace(Some(scope)))));
            work.push(Work::Mount(*view, parent));
        }
        Inner::Styled(style, view) => {
            // Its own under the style of the view around it, if any.
            let outer = VIEW_STYLE.with(|s| s.take());
            let mut style = *style;
            if let Some(outer) = &outer { style.refine(outer); }
            work.push(Work::RestoreStyle(outer));
            VIEW_STYLE.with(|s| *s.borrow_mut() = Some(Rc::new(style)));
            work.push(Work::Mount(*view, parent));
        }
        Inner::Keyed(mount) => {
            let Some(anchor) = create(NodeKind::Anchor, parent) else { return };
            mount(cx, parent, anchor);
            cx.on_cleanup(move |_| graph::send(Command::Remove(anchor)));
        }
    }
}
