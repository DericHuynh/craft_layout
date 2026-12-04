//! Mounting views into the graph, iteratively: each element's node, style,
//! state, handlers and children.

#[allow(unused_imports)]
use super::*;

// Where a region's rows go: into its parent, before its marker (a
// `NodeKind::Anchor`, which takes no part in layout), so a row is laid out
// as a child of the parent, as if written there.
crate::local::ui_local! {
    pub(super) static INSERT: core::cell::Cell<Option<(El, El)>> = core::cell::Cell::new(None);
}

pub(super) fn with_insert<R>(at: Option<(El, El)>, f: impl FnOnce() -> R) -> R {
    let outer = INSERT.with(|i| i.replace(at));
    let out = f();
    INSERT.with(|i| i.set(outer));
    out
}

pub(super) fn create(kind: NodeKind, parent: El) -> Option<El> {
    create_styled(kind, parent, Style::default())
}

/// A new element with its first style.
pub(super) fn create_styled(kind: NodeKind, parent: El, style: Style) -> Option<El> {
    let before = INSERT.with(|i| i.get()).filter(|&(p, _)| p == parent).map(|(_, marker)| marker);
    let opener = OPENER.with(|o| o.get());
    graph::with(|graph| {
        let el = graph.create_styled(kind, parent, before, style)?;
        // A portal's top element: it goes on to where it was opened.
        if let Some(opener) = opener && graph.overlay == parent { graph.data_mut(el)?.extra_mut().opened_by = Some(opener); }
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
}

crate::local::window_local! {
    /// The element a portal being mounted was opened from: its top
    /// elements record it, so app events go on from them to it.
    static OPENER: core::cell::Cell<Option<El>> = core::cell::Cell::new(None);
}

/// Mount `view` under `parent`, depth first, on a work list rather than the
/// native stack: a tree tens of thousands of elements deep costs heap.
pub(super) fn mount_view<'b>(cx: &mut Ui<'b>, view: View<'b>, parent: El) {
    let mut work = alloc::vec![Work::Mount(view, parent)];
    while let Some(next) = work.pop() {
        match next {
            Work::Mount(view, parent) => mount_step(cx, view, parent, &mut work),
            // After its children's, so it runs first (cleanups run newest
            // first): the subtree goes at once, and effect layers in it
            // recomposite instead of the canvas repainting where it showed.
            Work::Remove(el) => cx.on_cleanup(move |_| graph::send(Command::Remove(el))),
            Work::RestoreOwner(owner) => PART_OWNER.with(|o| o.set(owner)),
            Work::RestoreContexts(contexts) => CONTEXTS.with(|c| *c.borrow_mut() = contexts),
            Work::RestoreIdScope(scope) => ID_SCOPE.with(|s| s.set(scope)),
            Work::RestoreOpener(opener) => OPENER.with(|o| o.set(opener)),
        }
    }
}

/// One step of [`mount_view`]: `view` itself; what is under it goes on
/// `work`.
pub(super) fn mount_step<'b>(cx: &mut Ui<'b>, view: View<'b>, parent: El, work: &mut Vec<Work<'b>>) {
    match view.0 {
        Inner::Empty => {}
        // The work is a stack: pushed last to first, mounted first to last.
        Inner::Many(views) => for view in views.into_iter().rev() { work.push(Work::Mount(view, parent)) },
        Inner::Element(element) => {
            let Element { kind, made_at, text, transition, arrangement: _, app_states, part, conditions, names, style: base, reactive, id, handlers, focusable, tab_stop, bounds, node_ref, recipe, arrows, flags, semantics, overlay, scrolling, drawing, children } = *element;
            use super::element::{Drawing, Overlay, Scrolling, Semantics};
            // Several reactive styles: each its own rule, computing what it
            // changes, so a change runs only the rules that read it; the
            // element's style is their overlay, in order.
            let reactive: Vec<Box<dyn Fn(&Ctx, StyleRefinement) -> StyleRefinement + 'b>> = if reactive.len() > 1 {
                let parts: Vec<&'b craft_reactive::Derived<'static, StyleRefinement>> = reactive.into_iter().map(|f| cx.derive(move |cx| f(cx, StyleRefinement::default()))).collect();
                alloc::vec![Box::new(move |cx: &Ctx, mut style: StyleRefinement| { for part in &parts { style.refine(&cx[*part]); } style })]
            } else {
                reactive
            };
            let Semantics { role, label, label_message, description, live, href, value, value_text, label_rule } = semantics.map(|p| *p).unwrap_or_default();
            let Overlay { anchor, anchor_point, modal, dismiss, inert } = overlay.map(|p| *p).unwrap_or_default();
            let Scrolling { scroll, scroll_offset, scroll_range } = scrolling.map(|p| *p).unwrap_or_default();
            let Drawing { icon, image, canvas } = drawing.map(|p| *p).unwrap_or_default();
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
                Some(super::element::TextRule::Borrowed(f)) => (None, Some(f)),
                None => (None, None),
            };
            if let Some(f) = built {
                // Run where it was built: a message is in the subtree's
                // strings, a run's color in its theme, each time it runs.
                let f = super::context::rule(f);
                let own = subtree_theme();
                // What it last sent: runs to clear, a key to clear (a key it
                // did not set is an `aria_label`'s, and stays).
                let had: &'b core::cell::Cell<(bool, bool)> = cx.alloc(core::cell::Cell::new((false, false)));
                cx.effect(move |cx| {
                    let text = f(cx);
                    // Runs' colors follow the theme (its version is part of
                    // what changes); plain words do not.
                    let theme = if text.runs().is_empty() { 0 } else { super::env::track(cx, super::env::Env::Theme) };
                    (text, theme)
                }, move |_, (text, _)| {
                    graph::send(Command::Text(el, ElementText::Owned(text.shown())));
                    let (had_runs, had_key) = had.get();
                    if !text.runs().is_empty() || had_runs {
                        let theme = own.as_ref().map_or_else(crate::theme::current_theme, |t| t.now());
                        graph::send(Command::TextSpans(el, text.runs().iter().map(|run| run.resolve(&theme)).collect()));
                    }
                    let (key, origin) = (text.key(), text.origin());
                    had.set((!text.runs().is_empty(), key.is_some()));
                    graph::with(|graph| if let Some(data) = graph.data_mut(el) {
                        let extra = data.extra_mut();
                        if key.is_some() || had_key {
                            extra.semantics.get_or_insert_with(Default::default).label_message = key;
                        }
                        extra.text_origin = Some(origin);
                    });
                });
            }
            if let Some(f) = borrowed {
                // The words in one buffer, rewritten where they changed, and
                // a count of changes: the effect compares the count, so the
                // words are copied once a change, into the drawn text.
                let words = cx.derive_in_place((0u64, String::new()), move |cx, (changes, buffer): &mut (u64, String)| {
                    let now = f(cx);
                    if buffer == now { return false; }
                    buffer.clear();
                    buffer.push_str(now);
                    *changes += 1;
                    true
                });
                cx.effect(move |cx| cx[words].0, move |cx, _| {
                    graph::send(Command::Text(el, ElementText::Owned(cx[words].1.clone())));
                    graph::with(|graph| if let Some(data) = graph.data_mut(el) { data.extra_mut().text_origin = Some(super::words::TextOrigin::Data); });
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
            let layer_names: Vec<String> = conditions.iter().map(|(c, _)| alloc::format!("when {}", c.describe())).collect();
            // Which conditions hold, a bit each: the frame writes it after
            // each layout, from the graph's state.
            let holding: Option<&'b Input<'static, u64>> = if conditions.is_empty() { None } else {
                if conditions.iter().any(|(c, _)| c.terms().iter().any(|k| matches!(k, crate::condition::Kind::Has(_)))) { graph::with(|graph| graph.watch_has(el)); }
                let cell = cx.input(0u64);
                let id = cx.handler(move |cx, bits: &u64| if cx[cell] != *bits { cx[cell] = *bits });
                let tests: Rc<[crate::condition::Condition]> = conditions.iter().map(|(c, _)| c.clone()).collect();
                track(cx, el, Output::Conditions(id, tests, None));
                Some(cell)
            };
            // The inspector's layers: what each style layer sets.
            if crate::condition::recording_layers() {
                let site = alloc::format!("{}:{}", made_at.file(), made_at.line());
                let base_layers: Vec<(String, Vec<&'static str>)> = match &recipe {
                    // The recipe's look, then what the element's own
                    // builder set over it, and where.
                    Some(r) => {
                        let (source, look, after) = &**r;
                        let name = match source {
                            Some(crate::recipe::LookSource::Provided(c)) => alloc::format!("recipe (provided) for {c}"),
                            Some(crate::recipe::LookSource::Kit(c)) => alloc::format!("recipe (kit) for {c}"),
                            None => String::from("recipe"),
                        };
                        let _ = after;
                        alloc::vec![(name, look.set_fields()), (alloc::format!("inline at {site}"), base.fields_over(look))]
                    }
                    None => alloc::vec![(alloc::format!("inline at {site}"), base.set_fields())],
                };
                let layers = base_layers.into_iter()
                    .chain((0..reactive.len()).map(|n| (alloc::format!("reactive {}", n + 1), Vec::new())))
                    .chain(conditions.iter().zip(&layer_names).map(|((_, r), name)| (name.clone(), r.set_fields())))
                    .collect();
                graph::send(Command::Layers(el, layers));
            }
            let conditions: Vec<StyleRefinement> = conditions.into_iter().map(|(_, r)| r).collect();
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
                let base: &'b StyleRefinement = cx.alloc(base);
                let moving: &'b RefCell<Option<crate::motion::Transition>> = cx.alloc(RefCell::new(None));
                let clock = clock();
                cx.rule_effect(move |cx| {
                    if themed { super::env::track(cx, super::env::Env::Theme); }
                    let refined = reactive.iter().fold(base.clone(), |style, f| f(cx, style));
                    let mut style = resolve(&refined);
                    let theme = theme_now();
                    let bits = holding.map_or(0, |cell| cx[cell]);
                    for (i, refinement) in conditions.iter().enumerate() {
                        if bits >> i & 1 == 1 { refinement.apply(&mut style, &theme); }
                    }
                    let now = crate::tasks::now().max(*cx.untracked(clock));
                    let (style, done) = crate::motion::transitioned_at(moving, style, props, motion, now);
                    if !done { let _ = cx[clock]; }
                    style
                }, move |_, style| graph::send(Command::Style(el, Box::new(style))));
            } else {
                let base: &'b StyleRefinement = cx.alloc(base);
                // With no reactive style, the first run gives the style it
                // was made with (no condition holds yet): nothing to send.
                let made_with = core::cell::Cell::new(reactive.is_empty());
                cx.rule_effect(move |cx| {
                    // Resolved under the theme in the apply: its version is
                    // part of the result, so a new theme applies.
                    let theme = if themed { super::env::track(cx, super::env::Env::Theme) } else { 0 };
                    let refined = reactive.iter().fold(base.clone(), |style, f| f(cx, style));
                    let bits = holding.map_or(0, |cell| cx[cell]);
                    (refined, bits, theme)
                }, move |_, (refined, bits, _)| {
                    if made_with.replace(false) && bits == 0 { return; }
                    let mut style = resolve(&refined);
                    let theme = theme_now();
                    for (i, refinement) in conditions.iter().enumerate() {
                        if bits >> i & 1 == 1 { refinement.apply(&mut style, &theme); }
                    }
                    graph::send(Command::Style(el, Box::new(style)));
                });
            }
            if !handlers.is_empty() {
                let mut bound = crate::events::Handlers::default();
                for bind in handlers { bind(&mut bound, cx); }
                // Focus may have come to it (a modal's first field) before
                // its handlers were in place: it hears it now.
                let (has, within) = graph::with(|graph| match graph.focus.focused {
                    Some(f) => (f == el, graph.path(f).contains(&el)),
                    None => (false, false),
                }).unwrap_or((false, false));
                if has { for handler in &bound.focus { handler(true); } }
                if within { for handler in &bound.focus_within { handler(true); } }
                // The graph owns the table: it holds only handler ids.
                let table = graph::Held::Owned(alloc::rc::Rc::new(bound));
                graph::with(|graph| if let Some(data) = graph.data_mut(el) { data.extra_mut().handlers = Some(table) });
            }
            if focusable { graph::with(|graph| if let Some(data) = graph.data_mut(el) { data.focusable = true }); }
            if let Some(f) = tab_stop {
                cx.rule_effect(move |cx| f(cx), move |_, on| graph::send(Command::TabStop(el, on)));
            }
            if let Some((to, placement, gap)) = anchor {
                cx.rule_effect(move |cx| (to.and_then(|to| cx[to]).map(|r| r.0), anchor_point.map(|p| cx[p])), move |_, (to, point)| {
                    graph::send(Command::Anchor(el, Some(crate::graph::AnchorSpec { to, placement, gap, point })));
                });
            }
            if let Some(trap) = modal { graph::send(Command::FocusScope(el, trap)); }
            if let Some(f) = dismiss {
                let id = cx.handler(move |cx, (): &()| f(cx));
                let dismiss: Box<dyn Fn()> = Box::new(move || call(id, &()));
                graph::with(|graph| graph.set_dismiss(el, Some(graph::Held::Owned(alloc::rc::Rc::new(dismiss)))));
            }
            if let Some(paint) = canvas {
                // Its size as a cell, as `bounds` gives one.
                let size: &'b Input<'static, crate::paint::Bounds> = cx.input(crate::paint::Bounds::default());
                let id = cx.handler(move |cx, b: &crate::paint::Bounds| if cx[size] != *b { cx[size] = *b });
                track(cx, el, Output::Bounds(id, None, false));
                cx.rule_effect(move |cx| {
                    let b = cx[size];
                    let mut canvas = crate::paint::Canvas::default();
                    paint(cx, &mut canvas, crate::paint::Bounds::new(0.0, 0.0, b.width, b.height));
                    alloc::rc::Rc::new(canvas.ops)
                }, move |_, ops| graph::send(Command::Canvas(el, Some(ops))));
            }
            if let Some((cell, in_content)) = bounds {
                let id = cx.handler(move |cx, b: &crate::paint::Bounds| if cx[cell] != *b { cx[cell] = *b });
                track(cx, el, Output::Bounds(id, None, in_content));
            }
            if let Some((x, y)) = scroll {
                graph::with(|graph| graph.set_scroll(el, crate::graph::Scroll { x, y, offset: (0.0, 0.0), max: (0.0, 0.0) }));
                if let Some(cell) = scroll_offset {
                    // The frame writes the cell when the content scrolls;
                    // the app's writes scroll it, clamped by the graph, and
                    // the clamped offset comes back to the cell.
                    let id = cx.handler(move |cx, at: &(f32, f32)| if cx[cell] != *at { cx[cell] = *at });
                    track(cx, el, Output::Scroll(id, None));
                    cx.rule_effect(move |cx| cx[cell], move |_, at| graph::send(Command::ScrollTo(el, at)));
                }
                if let Some(cell) = scroll_range {
                    let id = cx.handler(move |cx, range: &(f32, f32)| if cx[cell] != *range { cx[cell] = *range });
                    track(cx, el, Output::ScrollRange(id, None));
                }
            }
            if let Some(slot) = node_ref {
                cx[slot] = Some(crate::view::ElementRef(el));
                cx.on_cleanup(move |cx| cx[slot] = None);
            }
            if let Some((data, mirrored, stroke_width, fill)) = icon {
                graph::with(|graph| graph.set_icon(el, Some(crate::graph::IconPaint { data, mirrored, stroke_width, fill })));
            }
            if role.is_some() || label.is_some() || href.is_some() || description.is_some() {
                let semantics = crate::a11y::Semantics { role, label: label.map(ElementText::Owned), label_message, href: href.map(ElementText::Owned), description: description.map(ElementText::Owned), ..Default::default() };
                graph::with(|graph| if let Some(data) = graph.data_mut(el) { data.extra_mut().semantics = Some(Box::new(semantics)) });
            }
            // After the semantics above, which it fills in.
            if let Some(f) = value {
                cx.rule_effect(move |cx| f(cx), move |_, v| graph::send(Command::Value(el, v)));
            }
            if let Some(f) = label_rule {
                let f = super::context::rule(f);
                cx.rule_effect(move |cx| f(cx), move |_, text| {
                    let key = text.message_parts().map(|(key, _)| key);
                    graph::send(Command::Label(el, crate::graph::ElementText::Owned(text.into_words()), key));
                });
            }
            if let Some(f) = value_text {
                let f = super::context::rule(f);
                cx.rule_effect(move |cx| f(cx), move |_, text| graph::send(Command::ValueText(el, crate::graph::ElementText::Owned(text.into_words()))));
            }
            if let Some(f) = inert {
                cx.rule_effect(move |cx| f(cx), move |_, on| graph::send(Command::Inert(el, on)));
            }
            for (bit, f) in app_states {
                cx.rule_effect(move |cx| f(cx), move |_, on| graph::send(Command::StateBit(el, bit, on)));
            }
            for (state, f) in flags {
                cx.rule_effect(move |cx| f(cx), move |_, on| graph::send(Command::State(el, state, on)));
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
            let mut list: Vec<_> = CONTEXTS.with(|c| c.borrow().as_ref().clone());
            list.push((ty, value));
            work.push(Work::RestoreContexts(CONTEXTS.with(|c| c.replace(Rc::new(list)))));
            work.push(Work::Mount(*view, parent));
        }
        Inner::IdScope(name, view) => {
            let scope = crate::name::Id::under(ID_SCOPE.with(|s| s.get()), name);
            work.push(Work::RestoreIdScope(ID_SCOPE.with(|s| s.replace(Some(scope)))));
            work.push(Work::Mount(*view, parent));
        }
        Inner::Keyed(mount) => {
            let Some(anchor) = create(NodeKind::Anchor, parent) else { return };
            mount(cx, parent, anchor);
            cx.on_cleanup(move |_| graph::send(Command::Remove(anchor)));
        }
    }
}
