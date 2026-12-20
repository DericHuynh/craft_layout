//! Layout rules and text styles as inherited attributes
//! (`style::attribute`), and token readers kept in step with themes.
//!
//! Invariants:
//! - An element's rules come from its parent's record and its own style
//!   alone (`rules_step`): an edit invalidates exactly its subtree.
//! - A cached walk (`style_resolver`) gives the same answer as the full walk
//!   from the root (`layout_rules_walk`, `resolved_text_walk`).
//! - `restyle_themed` re-resolves token readers when the window's theme
//!   changed or a subtree theme was marked stale (`subtree_theme_changed`);
//!   each reader resolves under the theme of the scope it is in.

use super::*;

/// An element's layout rules as an inherited attribute (`Rules`): its
/// resolved rules and everything its children resolve theirs from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct RulesNode {
    pub(super) rules: crate::style::LayoutDefaults,
    pub(super) offers: bool,
    pub(super) mode: crate::style::Inherit<crate::style::LayoutDefaults>,
    pub(super) scope: Option<crate::style::ScopeRules>,
    pub(super) find: Option<crate::style::LayoutDefaults>,
    /// The edit it makes to its children's rules (`layout_for_children`).
    pub(super) for_children: crate::style::LayoutEdit,
}

impl RulesNode {
    /// What the root inherits: the window's rules, offered to no lookup,
    /// with no scope and no edit.
    pub(super) fn above_root(window: crate::style::LayoutDefaults) -> Self {
        RulesNode {
            rules: window,
            offers: false,
            mode: crate::style::Inherit::DEFAULT,
            scope: None,
            find: None,
            for_children: crate::style::LayoutEdit::new(),
        }
    }
}

/// An attribute's cache: values by element.
impl<V: Copy> Cache<El, V> for hashbrown::HashMap<El, V> {
    fn get(&self, k: El) -> Option<V> {
        hashbrown::HashMap::get(self, &k).copied()
    }

    fn put(&mut self, k: El, v: V) {
        self.insert(k, v);
    }

    fn remove(&mut self, k: El) {
        hashbrown::HashMap::remove(self, &k);
    }
}

/// What a node states of its layout rules: the fields of its style its
/// rules resolve from (`rules_step`), and its kind.
#[derive(Clone, Copy)]
pub(crate) struct RulesOwn<'a> {
    pub(super) style: RulesStyle<'a>,
    pub(super) kind: NodeKind,
}

/// The fields of a style layout rules resolve from.
#[derive(Clone, Copy)]
pub(super) struct RulesStyle<'a> {
    pub(super) layout: &'a Option<crate::style::ScopeRules>,
    pub(super) layout_edit: &'a crate::style::LayoutEdit,
    pub(super) layout_for_children: &'a crate::style::LayoutEdit,
}

impl<'a> RulesOwn<'a> {
    pub(super) fn of(style: &'a Style, kind: NodeKind) -> Self {
        RulesOwn { style: RulesStyle { layout: &style.layout, layout_edit: &style.layout_edit, layout_for_children: &style.layout_for_children }, kind }
    }
}

/// What an element states that the scene resolves it from
/// (`scene::Resolved`): its own style, its kind, the axes it scrolls on
/// and where it is anchored (`refresh_params`'s inputs of its own).
#[derive(Clone, Debug)]
pub(crate) struct Own {
    pub(crate) style: Arc<Style>,
    pub(crate) kind: NodeKind,
    pub(crate) scroll: [bool; 2],
    pub(crate) anchor: Option<(f32, f32)>,
    /// The window's size, for a style that reads it (screen lengths:
    /// `reads_viewport`); else none, so a resize leaves it alone.
    pub(crate) viewport: Option<Xy<f32>>,
}

impl PartialEq for Own {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.scroll == other.scroll && self.anchor == other.anchor && self.viewport == other.viewport
            && (Arc::ptr_eq(&self.style, &other.style) || *self.style == *other.style)
    }
}

impl Own {
    pub(crate) fn of(data: &Node, viewport: Xy<f32>) -> Self {
        let viewport = reads_viewport(&data.style).then_some(viewport);
        Own { style: (*data.style).clone(), kind: data.kind, scroll: data.scroll().map_or([false; 2], |s| [s.x, s.y]), anchor: data.anchor_position(), viewport }
    }

    pub(crate) fn rules(&self) -> RulesOwn<'_> {
        RulesOwn::of(&self.style, self.kind)
    }
}

/// One node's layout rules from its parent's (`Graph::resolve_rules`):
/// `window` the window's rules, `own` its style and kind (`None` for a
/// node that is not an element).
pub(super) fn rules_step(window: crate::style::LayoutDefaults, own: Option<RulesOwn<'_>>, previous: &RulesNode) -> RulesNode {
    use crate::style::{Inherit, LayoutEdit, Lookup, Terminal};
    let terminal = |t: Terminal<crate::style::LayoutDefaults>| match t {
        Terminal::Root => window,
        Terminal::Value(rules) => rules,
    };
    let Some(RulesOwn { style, kind }) = own else {
        return RulesNode { rules: window, offers: true, mode: Inherit::DEFAULT, scope: None, find: None, for_children: LayoutEdit::new() };
    };
    let parent_edit = previous.for_children;
    // Its scope: the one it was built in; a text run is in its element's.
    let scope = style.layout.or_else(|| if kind == NodeKind::Text { previous.scope } else { None });
    let mode = style.layout_edit.inherit.or(parent_edit.inherit).unwrap_or(previous.mode);
    let offers = style.layout_edit.offers.or(parent_edit.offers).unwrap_or(true);
    // A scope entered between it and its parent is nearer than the parent.
    let entered = match (scope, previous.scope) {
        (Some(here), above) if above.map(|a| a.id) != Some(here.id) => Some(here.rules),
        _ => None,
    };
    let find = entered.or(if previous.offers { Some(previous.rules) } else { previous.find });
    let base = match mode {
        Inherit::From(t) => terminal(t),
        Inherit::Nearest(Lookup::Parent, or) => if previous.offers { previous.rules } else { terminal(or) },
        Inherit::Nearest(Lookup::Scope, or) => scope.map_or(terminal(or), |scope| scope.rules),
        Inherit::Nearest(Lookup::Offering, or) => find.unwrap_or(terminal(or)),
    };
    let rules = style.layout_edit.apply(parent_edit.apply(base));
    RulesNode { rules, offers, mode, scope, find, for_children: *style.layout_for_children }
}

/// Drop the cached values of `e`'s subtree, `e` included (the attribute's
/// cache contract; the scene resolves styles, so only a walk's cache uses
/// it).
#[allow(dead_code)]
pub(super) fn forget_subtree<V, C: Cache<El, V>>(graph: &Graph, cache: &mut C, e: El) {
    let mut stack = alloc::vec![e];
    while let Some(at) = stack.pop() {
        cache.remove(at);
        stack.extend(graph.children(at));
    }
}

/// Layout rules (`style::LayoutDefaults`) as an inherited attribute
/// (`style::attribute`): each element's from its parent's record and its own
/// style (`Graph::resolve_rules`).
pub(super) struct Rules<'g, 'w>(&'g Graph<'w>);

impl Inherit for Rules<'_, '_> {
    type Id = El;
    type Value = RulesNode;

    fn parent_of(&self, n: El) -> Option<El> {
        self.0.parent(n)
    }

    fn root_value(&self) -> RulesNode {
        RulesNode::above_root(self.0.layout_defaults)
    }

    fn step_of(&self, passed: RulesNode, n: El) -> RulesNode {
        self.0.resolve_rules(n, &passed)
    }

    fn same(&self, a: RulesNode, b: RulesNode) -> bool {
        a == b
    }

    fn forget_below<C: Cache<El, RulesNode>>(&self, cache: &mut C, e: El) {
        forget_subtree(self.0, cache, e);
    }
}

/// The inherited text style (`style::ResolvedText`) as an inherited
/// attribute: each element's text style over its parent's.
pub(super) struct TextStyle<'g, 'w>(&'g Graph<'w>);

impl Inherit for TextStyle<'_, '_> {
    type Id = El;
    type Value = ResolvedText;

    fn parent_of(&self, n: El) -> Option<El> {
        self.0.parent(n)
    }

    fn root_value(&self) -> ResolvedText {
        ResolvedText::default()
    }

    /// An element's text style over what its parent passes down; a node
    /// that is not an element passes the default on.
    fn step_of(&self, passed: ResolvedText, n: El) -> ResolvedText {
        match self.0.data(n) {
            Some(data) => data.style.text.inherit(&passed),
            None => ResolvedText::default(),
        }
    }

    fn same(&self, a: ResolvedText, b: ResolvedText) -> bool {
        a == b
    }

    fn forget_below<C: Cache<El, ResolvedText>>(&self, cache: &mut C, e: El) {
        forget_subtree(self.0, cache, e);
    }
}

impl Graph<'_> {
    /// Lay every element out again under `defaults`.
    pub(crate) fn set_layout_defaults(&mut self, defaults: crate::style::LayoutDefaults) {
        if self.layout_defaults == defaults {
            return;
        }
        self.layout_defaults = defaults;
        // The scene's root value carries them (`scene::Resolved`).
        self.layout_dirty = true;
    }

    /// Reapply the current styles of this provider's elements through the
    /// normal scene invalidation path. A scope can span disconnected roots
    /// (portals), and kept rows need the update even while hidden.
    pub(crate) fn refresh_scope_direction(&mut self, id: u32) {
        for slot in 0..self.tree.slot_count() {
            let Some(el) = self.tree.at(slot as u32) else { continue };
            let Some(data) = self.data(el) else { continue };
            if data.style.layout.is_some_and(|scope| scope.id == id) {
                self.apply_style(el, data.style.clone());
            }
        }
    }

    /// The layout rules `el` lays out under (`style::LayoutDefaults`),
    /// resolved down its ancestors: each node's mode (its own edit, else its
    /// parent's child edit, else its parent's mode, else `Inherit::DEFAULT`),
    /// its base from that mode (a terminal, or a lookup with its fallback),
    /// then its parent's child edit and its own edit over the base. Every
    /// step reads only ancestors, so it always ends.
    pub(crate) fn layout_rules(&self, el: El) -> crate::style::LayoutDefaults {
        // Where the scene resolves styles (`scene::Resolved`), the store
        // keeps no cache: a walk up the chain.
        let resolved = attribute::resolve::<RustVec, _, _>(&Rules(self), &mut hashbrown::HashMap::new(), el);
        #[cfg(debug_assertions)]
        assert_eq!(resolved.rules, self.layout_rules_walk(el), "cached layout rules differ from the walk");
        resolved.rules
    }

    /// One node's record from its parent's (`RulesNode::above_root` at the
    /// root): its mode (its own edit, else its parent's child edit, else its
    /// parent's mode), its base by that mode, then its parent's child edit
    /// and its own edit. `find` is what an `Offering` lookup from it finds: a
    /// scope entered at it, else its parent's rules if the parent offers,
    /// else the parent's `find`. It reads its own style and its parent's
    /// record only: the equation of `Rules`.
    pub(super) fn resolve_rules(&self, node: El, previous: &RulesNode) -> RulesNode {
        rules_step(self.layout_defaults, self.data(node).map(|data| RulesOwn::of(&data.style, data.kind)), previous)
    }

    /// Keep `el`'s static, token-reading style in step with the window's
    /// theme (`restyle_themed`), with no rule of its own.
    pub(crate) fn read_tokens(&mut self, el: El, themed: Themed) {
        if self.themed_with.is_none() {
            self.themed_with = Some(crate::theme::current_theme());
        }
        let Some(data) = self.data_mut(el) else { return };
        let extra = data.extra_mut();
        let listed = extra.themed.is_some();
        extra.themed = Some(Box::new(themed));
        if !listed {
            self.themed.push(el);
        }
    }

    /// The theme `el` is styled under: the subtree theme recorded nearest
    /// at or above it on its logical path (through a portal to where it was
    /// opened), by a token reader or a portal's top, else by the first token
    /// reader inside it, else the window's. A reader that recorded none (a
    /// template's, built once for every place) says nothing either way.
    /// Inside is the last resort: a part can restyle its content's tokens (a
    /// button's text over its fill).
    pub(crate) fn theme_of(&self, el: El) -> Rc<crate::theme::Theme> {
        let extra = |el: El| self.tree.context(el).and_then(|data| data.extra());
        let reader = |el: El| extra(el).and_then(|extra| extra.themed.as_deref()).and_then(|t| t.theme.as_ref());
        let mut at = Some(el);
        while let Some(el) = at {
            if let Some(theme) = reader(el).or_else(|| extra(el).and_then(|extra| extra.opened_under.as_ref())) { return theme.now(); }
            at = extra(el).and_then(|extra| extra.opened_by).or_else(|| self.parent(el));
        }
        let mut stack: Vec<El> = self.children(el).into_iter().rev().collect();
        while let Some(at) = stack.pop() {
            if let Some(theme) = reader(at) { return theme.now(); }
            stack.extend(self.children(at).into_iter().rev());
        }
        crate::theme::current_theme()
    }

    /// A subtree's theme changed: the token readers resolve again at the
    /// next `restyle_themed`, each under its subtree theme.
    pub(crate) fn subtree_theme_changed(&mut self) { self.themed_stale = true; }

    /// If the window's theme changed since the token readers were resolved,
    /// resolve them again under it (each under its subtree theme, which is
    /// built over the window's).
    pub(crate) fn restyle_themed(&mut self) {
        if self.themed.is_empty() {
            return;
        }
        let theme = crate::theme::current_theme();
        if !core::mem::take(&mut self.themed_stale) && self.themed_with.as_ref().is_some_and(|with| Rc::ptr_eq(with, &theme)) {
            return;
        }
        self.themed_with = Some(theme.clone());
        let mut listed = core::mem::take(&mut self.win.themed);
        let mut restyled: Vec<(El, Style)> = Vec::new();
        listed.retain(|&el| {
            let Some(themed) = self.tree.context(el).and_then(|data| data.extra()).and_then(|extra| extra.themed.as_deref()) else { return false };
            let own = themed.theme.as_ref().map_or_else(|| theme.clone(), |t| t.now());
            let mut style = Style::default();
            style.layout = themed.layout;
            themed.base.apply(&mut style, &own);
            restyled.push((el, style));
            true
        });
        self.win.themed = listed;
        for (el, style) in restyled {
            self.set_style(el, style);
        }
    }


    /// `layout_rules` resolved by walking the whole chain from the root.
    #[cfg(debug_assertions)]
    pub(super) fn layout_rules_walk(&self, el: El) -> crate::style::LayoutDefaults {
        use crate::style::{Inherit, LayoutDefaults, LayoutEdit, Lookup, ScopeRules, Terminal};
        struct Resolved {
            rules: LayoutDefaults,
            offers: bool,
            mode: Inherit<LayoutDefaults>,
            scope: Option<ScopeRules>,
        }
        let mut chain = Vec::new();
        let mut at = Some(el);
        while let Some(node) = at {
            chain.push(node);
            at = self.parent(node);
        }
        chain.reverse();
        let window = self.layout_defaults;
        let terminal = |t: Terminal<LayoutDefaults>| match t {
            Terminal::Root => window,
            Terminal::Value(rules) => rules,
        };
        let same = |a: Option<ScopeRules>, b: Option<ScopeRules>| a.map(|s| s.id) == b.map(|s| s.id);
        let mut done: Vec<Resolved> = Vec::with_capacity(chain.len());
        for (i, &node) in chain.iter().enumerate() {
            let previous = i.checked_sub(1).map(|p| &done[p]);
            let Some(data) = self.data(node) else {
                done.push(Resolved { rules: window, offers: true, mode: Inherit::DEFAULT, scope: None });
                continue;
            };
            let style = &data.style;
            let parent_edit = i.checked_sub(1).and_then(|p| self.data(chain[p])).map_or(LayoutEdit::new(), |p| p.style.layout_for_children);
            // Its scope: the one it was built in; a text run is in its element's.
            let scope = style.layout.or_else(|| if data.kind == NodeKind::Text { previous.and_then(|p| p.scope) } else { None });
            let mode = style.layout_edit.inherit.or(parent_edit.inherit).or(previous.map(|p| p.mode)).unwrap_or(Inherit::DEFAULT);
            let offers = style.layout_edit.offers.or(parent_edit.offers).unwrap_or(true);
            let base = match mode {
                Inherit::From(t) => terminal(t),
                Inherit::Nearest(Lookup::Parent, or) => match previous {
                    Some(parent) if parent.offers => parent.rules,
                    _ => terminal(or),
                },
                Inherit::Nearest(Lookup::Scope, or) => scope.map_or(terminal(or), |scope| scope.rules),
                Inherit::Nearest(Lookup::Offering, or) => {
                    // Up the nodes: a scope entered between a node and its
                    // parent is nearer than the parent.
                    let mut j = i;
                    let mut found = None;
                    loop {
                        let here = if j == i { scope } else { done[j].scope };
                        let above = j.checked_sub(1).and_then(|p| done[p].scope);
                        if !same(here, above) && let Some(entered) = here {
                            found = Some(entered.rules);
                            break;
                        }
                        if j == 0 {
                            break;
                        }
                        if done[j - 1].offers {
                            found = Some(done[j - 1].rules);
                            break;
                        }
                        j -= 1;
                    }
                    found.unwrap_or(terminal(or))
                }
            };
            let rules = style.layout_edit.apply(parent_edit.apply(base));
            done.push(Resolved { rules, offers, mode, scope });
        }
        done.last().map_or(window, |last| last.rules)
    }

    /// A container with gap rules repaints when its children change.
    pub(super) fn repaint_rules(&mut self, parent: El) {
        if self.data(parent).is_some_and(|data| data.style.gap_rules.iter().any(Option::is_some)) {
            let flags = crate::invalidation::flags_for(crate::invalidation::class::LAYOUT);
            self.invalidate_with(parent, flags & !frame::dirty::REGION);
        }
    }

    /// Lay `parent`'s children out by `order`, ties in source order.
    pub(super) fn apply_order(&mut self, parent: El) {
        let Some(list) = self.reading(parent) else { return };
        let mut desired = list.clone();
        desired.retain(|&el| self.data(el).is_some());
        desired.sort_by_key(|&el| self.data(el).map_or(0, |data| data.style.order));
        if desired.iter().all(|&el| self.data(el).is_none_or(|data| data.style.order == 0)) {
            // Back to source order: no separate reading order needed.
            if let Some(extra) = self.data_mut(parent).and_then(|data| data.extra_for(false)) { extra.reading = None; }
        }
        if desired == self.children(parent) {
            return;
        }
        for &el in &desired {
            if self.tree.move_to(el, parent, None) {
                self.note_new(el, class::ORDER);
            }
        }
        self.drop_index(parent);
        self.layout_dirty = true;
    }
}

impl Graph<'_> {
    /// Resolve concentric corners from the layout just solved, outer
    /// elements first (a concentric element may be another's ancestor):
    /// each corner the nearest rounded ancestor's radius less the
    /// element's insets from that corner (`shape::concentric`). An element
    /// whose radii change repaints, with its clip.
    pub(crate) fn resolve_concentric(&mut self) {
        if self.concentric.is_empty() {
            return;
        }
        let live: Vec<El> = self.concentric.iter().copied().filter(|&el| self.graph_has(el)).collect();
        self.concentric = live;
        let mut order: Vec<(usize, El)> = self.concentric.iter().map(|&el| (self.ancestors(el).len(), el)).collect();
        order.sort_by_key(|&(depth, _)| depth);
        for (_, el) in order {
            let Some(data) = self.data(el) else { continue };
            let mask = data.style.concentric;
            // Physical corners: right to left trades left and right.
            let mask = if data.rtl() { (mask & 0b0001) << 1 | (mask & 0b0010) >> 1 | (mask & 0b0100) << 1 | (mask & 0b1000) >> 1 } else { mask };
            let rounded = |graph: &Graph, a: El| graph.data(a).is_some_and(|d| d.style.concentric != 0 || frame::sided(d).radius.iter().any(|&r| r > 0.0));
            let ancestor = self.ancestors(el).into_iter().find(|&a| rounded(self, a));
            let radii = match (ancestor, frame::window_bounds(&self.tree, el)) {
                (Some(a), Some(inner)) => match (self.data(a), frame::window_bounds(&self.tree, a)) {
                    (Some(outer_data), Some(outer)) => {
                        let outer_radii = crate::paint::corner_radii(outer.width, outer.height, frame::sided(outer_data).radius);
                        crate::shape::concentric([outer.x, outer.y, outer.width, outer.height], outer_radii, [inner.x, inner.y, inner.width, inner.height])
                    }
                    _ => [0.0; 4],
                },
                _ => [0.0; 4],
            };
            let radii: [f32; 4] = core::array::from_fn(|c| if mask & (1 << c) != 0 { radii[c] } else { 0.0 });
            if self.data(el).is_some_and(|d| d.extra().map_or([0.0; 4], |x| x.concentric) != radii) {
                if let Some(data) = self.data_mut(el) {
                    data.extra_mut().concentric = radii;
                }
                self.invalidate_with(el, crate::invalidation::flags_for(class::RADIUS | class::CLIP));
            }
        }
    }
}

impl Graph<'_> {
    /// Elements' layout rules and text styles, resolved with caches shared
    /// across the calls: a sweep over every element (the scene's style
    /// check) resolves each ancestor once, not once per descendant.
    pub(crate) fn style_resolver(&self) -> impl FnMut(El) -> (crate::style::LayoutDefaults, ResolvedText) + '_ {
        let (mut rules, mut text) = (hashbrown::HashMap::new(), hashbrown::HashMap::new());
        move |el| (attribute::resolve::<RustVec, _, _>(&Rules(self), &mut rules, el).rules, attribute::resolve::<RustVec, _, _>(&TextStyle(self), &mut text, el))
    }

    pub(crate) fn resolved_text(&self, el: El) -> ResolvedText {
        let resolved = attribute::resolve::<RustVec, _, _>(&TextStyle(self), &mut hashbrown::HashMap::new(), el);
        #[cfg(debug_assertions)]
        assert_eq!(resolved, self.resolved_text_walk(el), "cached text style differs from the walk");
        resolved
    }

    /// `resolved_text` folded down the whole chain from the root.
    #[cfg(debug_assertions)]
    pub(super) fn resolved_text_walk(&self, el: El) -> ResolvedText {
        let mut chain = Vec::new();
        let mut current = Some(el);
        while let Some(id) = current {
            let Some(data) = self.data(id) else { break };
            chain.push(data.style.clone());
            current = self.parent(id);
        }
        let mut resolved = ResolvedText::default();
        for style in chain.into_iter().rev() {
            resolved = style.text.inherit(&resolved);
        }
        resolved
    }
}
