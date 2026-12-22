//! Focus: what takes it, the order Tab follows, modals and scopes, where it returns, and arrow navigation.

#[allow(unused_imports)]
use super::*;

/// A field of a form as a submit finds it.
pub(crate) struct SubmittedValue {
    pub(crate) field: El,
    pub(crate) invalid: bool,
    /// What its controls hold, for comparing with later.
    pub(crate) value: String,
}

impl Graph<'_> {
    /// The fields in `root` that can hold its submit back, with what each
    /// holds.
    pub(crate) fn submitted_values(&mut self, root: El) -> Vec<SubmittedValue> {
        let nodes = self.accessibility();
        let paths: Vec<Vec<El>> = nodes.iter().map(|n| self.path(n.element)).collect();
        let mut out = Vec::new();
        for field in self.all() {
            let Some(semantics) = self.data(field).and_then(|d| d.extra()).and_then(|e| e.semantics.as_deref()) else { continue };
            if !semantics.declared.blocks_submit { continue; }
            let invalid = semantics.invalid;
            if !self.path(field).contains(&root) { continue; }
            let mut value = String::new();
            for (node, path) in nodes.iter().zip(&paths) {
                if path.contains(&field) {
                    value.push_str(&alloc::format!("{:?}{:?}{:?}{}{:?};", node.value_text, node.checked, node.selected, node.mixed, node.value));
                }
            }
            out.push(SubmittedValue { field, invalid, value });
        }
        out
    }

    /// Whether it takes focus: focusable and not disabled (a disabled
    /// control takes no focus, as in HTML).
    pub(crate) fn takes_focus(data: &Node) -> bool {
        data.focusable && !data.extra().and_then(|extra| extra.semantics.as_deref()).is_some_and(|s| s.disabled)
    }

    /// The first element in `root`, in reading order, that is invalid and
    /// holds its form's submit back (`Declared::blocks_submit`), as the
    /// element focus goes to: itself if it takes focus, else the first
    /// focusable in it (a radio group's radio). What a native form's
    /// submit focuses instead of submitting.
    pub(crate) fn first_blocking_invalid(&self, root: El) -> Option<El> {
        let mut stack = alloc::vec![root];
        while let Some(at) = stack.pop() {
            let Some(data) = self.data(at) else { continue };
            if !Self::visible(data) { continue; }
            let semantics = data.extra().and_then(|extra| extra.semantics.as_deref());
            if semantics.is_some_and(|s| s.invalid && s.declared.blocks_submit) {
                if let Some(target) = if Self::takes_focus(data) { Some(at) } else { self.entry_focus(at) } { return Some(target); }
            }
            let mut kids = self.children(at);
            kids.reverse();
            stack.extend(kids);
        }
        None
    }

    /// Resolve after mounting, once per opening. Match the last typed ID
    /// segment inside this scope, never an identically named background node.
    pub(crate) fn initial_focus(&self, scope: El, initial: Option<crate::name::NameId>) -> Option<El> {
        if let Some(name) = initial {
            let matches = self.exposed_in_order(scope, |_, node| node.id().is_some_and(|id| id.last_name() == name));
            if let Some(target) = matches.into_iter().find_map(|el| self.entry_focus(el)) {
                return Some(target);
            }
        }
        // A dismiss button in a sheet header comes first in Tab order.
        // Prefer the first task in the sheet when opening, keeping Close
        // available when it is the only stop. Explicit targets win above.
        let first = self.entry_focus(scope)?;
        if self.data(first).and_then(|node| node.id())
            .is_some_and(|id| id.last_name() == crate::name::intern(&crate::name::Part::Close))
        {
            return self.entry_focus_except(scope, Some(first)).or(Some(first));
        }
        Some(first)
    }

    /// Where focus goes when the scope `el` opens: its first Tab stop;
    /// else its selected focusable element (the chosen option); else its
    /// first focusable one. What an element keeps out of Tab's order
    /// (`State::ArrowsOnly`: a grid row's controls) is no Tab stop here.
    pub(crate) fn entry_focus(&self, el: El) -> Option<El> {
        self.entry_focus_except(el, None)
    }

    fn entry_focus_except(&self, el: El, except: Option<El>) -> Option<El> {
        let mut focusable = Vec::new();
        let mut stack = alloc::vec![(el, false)];
        while let Some((at, out)) = stack.pop() {
            let Some(data) = self.data(at) else { continue };
            if !Self::exposed(data) {
                continue;
            }
            if Some(at) != except && Self::takes_focus(data) {
                if !data.skip_tab && !out {
                    return Some(at);
                }
                focusable.push(at);
            }
            let out = out || data.state & ARROWS_ONLY != 0;
            stack.extend(self.reading_children(at, &[]).into_iter().rev().map(|c| (c, out)));
        }
        let selected = |&at: &El| self.data(at).and_then(|data| data.extra()).and_then(|extra| extra.semantics.as_deref()).is_some_and(|s| s.selected == Some(true));
        focusable.iter().copied().find(selected).or_else(|| focusable.first().copied())
    }

    /// The Tab stops in order (inside an open modal, its own, with the
    /// overlays opened inside it), and,
    /// when `from` is among the elements Tab passes but is not a stop
    /// itself (a landmark F6 focused, an element left out of Tab's
    /// order), how many stops come before it: Tab goes on from there.
    pub(crate) fn tab_order_from(&self, from: Option<El>, backwards: bool) -> (Vec<El>, Option<usize>) {
        use crate::a11y::Role;
        let portals = self.children(self.overlay).into_iter()
            .filter_map(|root| self.overlay_focus_owner(root).map(|owner| (owner, root)))
            .collect::<Vec<_>>();
        let mut candidates = Vec::new();
        let mut selected_groups = hashbrown::HashSet::new();
        let root = self.containing_scope().unwrap_or(self.body);
        let focused = self.focus.focused;
        // Each element, and whether an element around it keeps what is
        // inside it out of the order (`State::ArrowsOnly`).
        let mut stack = alloc::vec![(root, false, None)];
        while let Some((el, out, group)) = stack.pop() {
            let Some(data) = self.data(el) else { continue };
            if !Self::exposed(data) {
                continue;
            }
            let semantics = data.extra().and_then(|extra| extra.semantics.as_deref());
            let radio_group = group.filter(|_| semantics.is_some_and(|s| s.role == Some(Role::Radio)));
            if let Some(group) = radio_group && semantics.is_some_and(|s| s.checked == Some(true)) {
                selected_groups.insert(group);
            }
            let takes = Self::takes_focus(data);
            let ordinary = takes && ((!data.skip_tab && !out) || focused == Some(el));
            let radio_group = radio_group.filter(|_| takes && !out);
            if ordinary || radio_group.is_some() || Some(el) == from {
                candidates.push((el, ordinary, radio_group));
            }
            let group = if semantics.is_some_and(|s| s.role == Some(Role::RadioGroup)) {
                semantics.filter(|s| s.declared.roving_radios).map(|_| el)
            } else { group };
            let out = out || data.state & ARROWS_ONLY != 0;
            stack.extend(self.reading_children(el, &portals).into_iter().rev().map(|child| {
                // A popup can be read under an opener in a radio group,
                // while its controls belong to a separate scope.
                let group = group.filter(|_| self.parent(child) != Some(self.overlay));
                (child, out, group)
            }));
        }
        let mut order = Vec::new();
        let mut before = None;
        for (i, &(el, ordinary, group)) in candidates.iter().enumerate() {
            let takes_tab = if let Some(group) = group.filter(|group| !selected_groups.contains(group)) {
                // An unchecked group has one stop in each run of radios.
                // An intervening tabbable control starts another run.
                let adjacent = if backwards { candidates.get(i + 1) } else { i.checked_sub(1).and_then(|i| candidates.get(i)) };
                adjacent.and_then(|candidate| candidate.2) != Some(group) || focused == Some(el)
            } else { ordinary };
            if takes_tab {
                order.push(el);
            } else if Some(el) == from {
                before = Some(order.len());
            }
        }
        (order, before)
    }

    /// Within a restoring scope, Tab follows its controls. On leaving it,
    /// Tab resumes outside the scope on the same side of its opener.
    pub(crate) fn next_tab_focus(&self, backwards: bool) -> Option<El> {
        let from = self.focus.focused;
        let next_index = |order: &[El], before: Option<usize>, from: Option<El>| {
            if let Some(before) = before {
                if backwards { (before + order.len() - 1) % order.len() } else { before % order.len() }
            } else {
                let index = from.and_then(|el| order.iter().position(|&stop| stop == el));
                crate::routing::tab_next(index, order.len(), backwards)
            }
        };
        let (order, before) = self.tab_order_from(from, backwards);
        if order.is_empty() { return None; }
        let mut target = order[next_index(&order, before, from)];
        let Some(from) = from else { return Some(self.enter_toolbar_by_tab(target, &order)) };
        for &(scope, opener, _, kind) in self.focus.modals.iter().rev() {
            if !matches!(kind, FocusScope::Enter | FocusScope::Restore)
                || !self.scope_contains(scope, from) || self.scope_contains(scope, target)
            { continue; }
            let Some(opener) = opener.filter(|&el| self.focus_exposed(el) && !self.scope_contains(scope, el)) else { continue; };
            let (outside, before) = self.tab_order_from(Some(opener), backwards);
            if before.is_none() && !outside.contains(&opener) { continue; }
            let first = next_index(&outside, before, Some(opener));
            let stops = (0..outside.len()).map(|offset| {
                let i = if backwards { first + outside.len() - offset } else { first + offset };
                outside[i % outside.len()]
            });
            if let Some(next) = stops.filter(|&el| el != opener).find(|&el| !self.scope_contains(scope, el)) {
                target = next;
            }
        }
        if let Some(toolbar) = self.toolbar_tab_group(from) && self.contains(toolbar, target) {
            let at = order.iter().position(|&el| el == target).unwrap_or_else(|| next_index(&order, before, Some(from)));
            let mut stops = (0..order.len()).map(|offset| {
                let i = if backwards { at + order.len() - offset } else { at + offset };
                order[i % order.len()]
            });
            target = stops.find(|&el| !self.contains(toolbar, el)).unwrap_or(from);
        }
        Some(self.enter_toolbar_by_tab(target, &order))
    }

    /// The outermost single-stop toolbar containing a control.
    pub(super) fn toolbar_tab_group(&self, el: El) -> Option<El> {
        self.path(el).into_iter().rfind(|&at| self.data(at).and_then(|node| node.extra())
            .and_then(|extra| extra.semantics.as_deref()).is_some_and(|s| s.declared.toolbar_tab_stop))
    }

    fn enter_toolbar_by_tab(&self, target: El, order: &[El]) -> El {
        let Some(toolbar) = self.toolbar_tab_group(target) else { return target };
        self.toolbar_tab_stop(toolbar, order).unwrap_or(target)
    }

    pub(super) fn toolbar_tab_stop(&self, toolbar: El, order: &[El]) -> Option<El> {
        self.data(toolbar).and_then(Node::extra).and_then(|extra| extra.last_toolbar_control)
            .filter(|&last| self.contains(toolbar, last) && order.contains(&last))
            .or_else(|| order.iter().copied().find(|&el| self.contains(toolbar, el)))
    }

    pub(crate) fn remember_in_toolbar(&mut self, el: El) {
        if let Some(toolbar) = self.toolbar_tab_group(el) && let Some(node) = self.data_mut(toolbar) {
            node.extra_mut().last_toolbar_control = Some(el);
        }
    }

    /// The elements under `root` it exposes, in reading order, that pass
    /// `keep`.
    pub(crate) fn exposed_in_order(&self, root: El, keep: impl Fn(El, &Node) -> bool) -> Vec<El> {
        let mut out = Vec::new();
        let mut stack = alloc::vec![root];
        while let Some(el) = stack.pop() {
            let Some(data) = self.data(el) else { continue };
            if !Self::exposed(data) {
                continue;
            }
            if keep(el, data) {
                out.push(el);
            }
            stack.extend(self.reading_children(el, &[]).into_iter().rev());
        }
        out
    }

    /// Whether `el` is a landmark ([`Role::is_landmark`](crate::a11y::Role::is_landmark)):
    /// a region only when named.
    pub(crate) fn is_landmark(data: &Node) -> bool {
        let Some(s) = data.extra().and_then(|extra| extra.semantics.as_deref()) else { return false };
        s.role.is_some_and(|role| role.is_landmark() && (role != crate::a11y::Role::Region || s.label.as_ref().is_some_and(|l| !l.as_str().is_empty())))
    }

    /// The landmarks assistive technology reaches, in reading order: those
    /// of the open modal alone while one is open.
    pub(crate) fn landmarks(&self) -> Vec<El> {
        self.exposed_in_order(self.top_modal().unwrap_or(self.body), |_, data| Self::is_landmark(data))
    }

    /// Focus came to `el`: each landmark around it remembers it.
    pub(crate) fn remember_in_landmarks(&mut self, el: El) {
        // A landmark F6 focused is where focus is, not where it was in
        // the landmarks around it.
        if self.data(el).is_some_and(Self::is_landmark) { return; }
        let around: Vec<El> = self.path(el).into_iter().filter(|&at| at != el && self.data(at).is_some_and(Self::is_landmark)).collect();
        let live = |graph: &Self, at: El| graph.data(at).is_some();
        self.focus.landmark_last.retain(|&(landmark, _)| !around.contains(&landmark));
        let gone: Vec<(El, El)> = self.focus.landmark_last.iter().copied().filter(|&(landmark, last)| !live(self, landmark) || !live(self, last)).collect();
        self.focus.landmark_last.retain(|entry| !gone.contains(entry));
        self.focus.landmark_last.extend(around.into_iter().map(|landmark| (landmark, el)));
    }

    /// The focus owner of a portal is its anchor or the element that mounted
    /// it. An unpositioned portal keeps its logical focus ancestry.
    fn overlay_focus_owner(&self, root: El) -> Option<El> {
        let data = self.data(root)?;
        let valid = |&owner: &El| self.data(owner).is_some() && !self.contains(root, owner);
        data.anchor().and_then(|anchor| anchor.to).filter(valid)
            .or_else(|| data.extra()?.opened_by.filter(valid))
    }

    /// Logical scope membership follows portals back to their owners.
    pub(crate) fn scope_contains(&self, scope: El, mut el: El) -> bool {
        let mut seen = Vec::new();
        loop {
            if seen.contains(&el) { return false; }
            seen.push(el);
            let path = self.path(el);
            if path.contains(&scope) { return true; }
            let Some(root) = path.iter().find(|&&at| self.parent(at) == Some(self.overlay)) else { return false; };
            let Some(to) = self.overlay_focus_owner(*root) else { return false; };
            el = to;
        }
    }

    /// Focus cannot be assigned to an unmounted or inert/hidden descendant.
    pub(crate) fn focus_exposed(&self, el: El) -> bool {
        let path = self.path(el);
        !path.is_empty() && path.into_iter().all(|at| self.data(at).is_some_and(Self::exposed))
    }

    pub(super) fn enter_focus_scope(&mut self, el: El, kind: FocusScope) {
        let (opener, visible) = match self.focus.focused {
            Some(at) => (Some(at), self.data(at).is_some_and(|data| data.state & FOCUS_VISIBLE != 0)),
            // An independent scope may open in the same update that removes
            // its focused trigger with the previous scope. The pending return
            // remembers where focus came from before that trigger existed.
            None => self.focus.focus_return.as_ref().map_or((None, false), |restore| (restore.target, restore.visible)),
        };
        self.focus.modals.push((el, opener, visible, kind));
        if matches!(kind, FocusScope::Modal | FocusScope::Enter) {
            let initial = self.focus.scope_setup.get(&el).and_then(|s| s.initial_focus);
            self.focus.modal_focus = Some((el, visible, initial));
        }
    }

    /// `el` is going (removed or turned inert): focus inside an overlay
    /// goes back to what it is anchored to, and a focus scope gives focus
    /// back to what had it when it opened, if focus was inside it (or
    /// nowhere).
    pub(super) fn release_focus(&mut self, el: El) {
        if let Some(back) = self.focus_return_for(el) {
            self.focus.focus_return = Some(crate::focus::Return::to(back.0, back.1));
        }
        if let Some(at) = self.focus.modals.iter().position(|&(modal, ..)| modal == el) {
            let (_, opener, visible, kind) = self.focus.modals.remove(at);
            let inside = self.focus.focused.is_none_or(|focused| self.scope_contains(el, focused));
            // Closing a lower scope while another is open must not strand
            // that scope's opener in a removed tree.
            let rebase: Vec<_> = self.focus.modals.iter().enumerate().filter_map(|(i, &(_, from, ..))| from.filter(|&from| self.scope_contains(el, from)).map(|_| i)).collect();
            for i in rebase {
                self.focus.modals[i].1 = opener;
                self.focus.modals[i].2 = visible;
            }
            if inside {
                let setup = self.focus.scope_setup.get(&el);
                let explicit = setup.and_then(|scope| scope.restore_to);
                let callback = setup.and_then(|scope| scope.restore_with.clone());
                let valid = |&target: &El| self.focus_exposed(target) && !self.scope_contains(el, target);
                let target = explicit.filter(valid).or_else(|| opener.filter(valid)).or_else(|| {
                    // An anchored scope can mount already open. Its focused
                    // child may go first during disposal, before the panel can
                    // infer a return target from that child.
                    if opener.is_some() || kind != FocusScope::Enter { return None; }
                    let anchor = self.data(el)?.anchor()?.to?;
                    self.first_focusable(anchor).filter(valid)
                });
                if let Some(callback) = callback {
                    let fallback_scope = self.focus.modals[..at].iter().rev().map(|&(scope, ..)| scope)
                        .find(|&scope| self.scope_contains(scope, el) || opener.is_some_and(|opener| self.scope_contains(scope, opener)));
                    self.focus.focus_return = Some(crate::focus::Return { target, visible, fallback_scope, callback: Some(callback) });
                } else if (kind != FocusScope::Contain || explicit.is_some()) && let Some(target) = target {
                    self.focus.focus_return = Some(crate::focus::Return::to(target, visible));
                }
            }
            if self.focus.modal_focus.is_some_and(|(modal, ..)| modal == el) {
                self.focus.modal_focus = None;
            }
        } else if let Some(focused) = self.focus.focused
            && self.scope_contains(el, focused)
            && let Some(scope) = self.focus.modals.iter().rev().map(|m| m.0).find(|&scope| self.scope_contains(scope, focused) && !self.scope_contains(el, scope))
        {
            // A focused child went away, but its scope is still open.
            let visible = self.data(focused).is_some_and(|d| d.state & FOCUS_VISIBLE != 0);
            self.focus.modal_focus = Some((scope, visible, None));
        }
    }

    pub(crate) fn can_restore_focus_to(&self, el: El) -> bool {
        self.focus_exposed(el) && self.data(el).is_some_and(Self::takes_focus)
            && self.containing_scope().is_none_or(|scope| self.scope_contains(scope, el))
    }

    /// If the focused element is inside `el`, which is going, and `el` is
    /// in an overlay anchored to an element: where focus goes back to.
    pub(super) fn focus_return_for(&self, el: El) -> Option<(El, bool)> {
        let focused = self.focus.focused?;
        let path = self.path(focused);
        if !path.contains(&el) {
            return None;
        }
        let root = *path.iter().find(|&&at| self.parent(at) == Some(self.overlay))?;
        // Removing a child of the overlay does not close the overlay.
        if !self.scope_contains(el, root) { return None; }
        let to = self.data(root)?.anchor()?.to?;
        let visible = self.data(focused).is_some_and(|data| data.state & FOCUS_VISIBLE != 0);
        Some((self.first_focusable(to).unwrap_or(to), visible))
    }

    /// Set or clear `FOCUS_WITHIN` on `el` and every ancestor.
    pub(crate) fn set_focus_within(&mut self, el: El, on: bool) {
        let mut at = Some(el);
        while let Some(current) = at {
            self.set_state_bit(current, FOCUS_WITHIN, on);
            at = self.parent(current);
        }
    }

    /// The newest open modal overlay.
    pub(crate) fn top_modal(&self) -> Option<El> {
        self.focus.modals.iter().rev().find(|&&(el, _, _, kind)| kind == FocusScope::Modal && self.data(el).is_some()).map(|&(el, ..)| el)
    }

    /// The innermost active containment scope, or the modal enclosing it.
    pub(crate) fn containing_scope(&self) -> Option<El> {
        let modal = self.top_modal();
        self.focus.focused.and_then(|focused| {
            self.focus.modals.iter().rev().find_map(|&(scope, _, _, kind)| {
                (kind == FocusScope::Contain && self.scope_contains(scope, focused)
                    && modal.is_none_or(|modal| self.scope_contains(modal, scope))).then_some(scope)
            })
        }).or(modal)
    }

    /// Whether `path` passes through an open focus scope.
    pub(crate) fn in_focus_scope(&self, path: &[El]) -> bool {
        self.focus.modals.iter().any(|&(el, ..)| path.contains(&el))
    }

    /// The runs of `el`'s text with styles of their own (`Text::spans`).
    /// The focusable element arrow navigation moves to from the focused one
    /// in `direction` (`(dx, dy)`, one of the four), inside the nearest
    /// ancestor that navigates by arrows: of the candidates wholly past the
    /// focused element's edge that way, the one nearest along the arrow,
    /// with misalignment across it weighted heavily, so Right from a button
    /// lands on what is beside it, not on something far up the next column
    /// that comes first in the tree.
    pub(crate) fn spatial_next(&self, direction: (f32, f32)) -> Option<El> {
        let from = self.focus.focused?;
        let region = self.path(from).into_iter().find(|&el| el != from && self.data(el).and_then(|d| d.extra()).is_some_and(|x| x.arrows))?;
        let here = self.bounds(from)?;
        let mut best: Option<(f32, El)> = None;
        let mut stack = alloc::vec![region];
        while let Some(at) = stack.pop() {
            let Some(data) = self.data(at) else { continue };
            if !Self::exposed(data) { continue; }
            if at != from && Self::takes_focus(data) && let Some(b) = self.bounds(at) {
                let (dx, dy) = direction;
                // Along the arrow: how far past our edge it starts (it must
                // be past it); across it: how far apart the centers are.
                let along = if dx > 0.0 { b.x - here.right() } else if dx < 0.0 { here.x - b.right() } else if dy > 0.0 { b.y - here.bottom() } else { here.y - b.bottom() };
                let across = if dx != 0.0 { ((b.y + b.height / 2.0) - (here.y + here.height / 2.0)).abs() } else { ((b.x + b.width / 2.0) - (here.x + here.width / 2.0)).abs() };
                if along >= -0.5 {
                    let score = along.max(0.0) + 2.0 * across;
                    if best.is_none_or(|(s, _)| score < s) { best = Some((score, at)); }
                }
            }
            stack.extend(self.children(at));
        }
        best.map(|(_, el)| el)
    }

    /// Where roving focus goes from the focused element, inside
    /// `container`: the next (or previous) element in it that takes focus,
    /// in reading order, wrapping at the ends (a toolbar's arrow keys). Tab
    /// stops and elements left out of Tab's order both count. `None` when
    /// focus is not inside it or nothing else there takes focus.
    /// The elements inside `container` that take focus or would but for
    /// being disabled, in reading order, each with whether it takes focus
    /// now; and which of them focus is in. A toolbar's stops.
    pub(crate) fn roving_items(&self, container: El) -> (Vec<(El, bool)>, Option<usize>) {
        let mut items = Vec::new();
        let mut stack = alloc::vec![container];
        while let Some(at) = stack.pop() {
            let Some(data) = self.data(at) else { continue };
            if !Self::exposed(data) { continue; }
            if at != container && data.focusable { items.push((at, Self::takes_focus(data))); }
            stack.extend(self.reading_children(at, &[]).into_iter().rev());
        }
        let here = self.focus.focused.and_then(|from| { let path = self.path(from); items.iter().position(|(el, _)| path.contains(el)) });
        (items, here)
    }

    pub(crate) fn roving_next(&self, container: El, forward: bool) -> Option<El> {
        let from = self.focus.focused?;
        let path = self.path(from);
        if !path.contains(&container) { return None; }
        let mut items = Vec::new();
        let mut stack = alloc::vec![container];
        while let Some(at) = stack.pop() {
            let Some(data) = self.data(at) else { continue };
            if !Self::exposed(data) { continue; }
            if at != container && Self::takes_focus(data) { items.push(at); }
            stack.extend(self.reading_children(at, &[]).into_iter().rev());
        }
        let here = items.iter().position(|el| path.contains(el))?;
        if items.len() < 2 { return None; }
        let next = if forward { (here + 1) % items.len() } else { (here + items.len() - 1) % items.len() };
        Some(items[next])
    }

    /// Scrolls the scroll containers around the element waiting to be
    /// revealed, innermost first, each by the least that shows it
    /// (`block: "nearest"`): an element taller or wider than the container
    /// shows its start.
    pub(super) fn reveal(&mut self, el: El) {
        let Some(target) = self.bounds(el) else { return };
        self.reveal_bounds(el, target);
    }

    /// Reveals a region of an element through the same scroll containers.
    pub(super) fn reveal_bounds(&mut self, el: El, mut target: Bounds) {
        let mut at = self.scroller_of(el);
        while let Some(scroller) = at {
            let (Some(view), Some(state)) = (self.bounds(scroller), self.data(scroller).and_then(|d| d.scroll())) else { break };
            let nearest = |start: f32, end: f32, lo: f32, hi: f32| -> f32 {
                if start < lo || end - start > hi - lo { start - lo } else if end > hi { end - hi } else { 0.0 }
            };
            let dx = if state.x { nearest(target.x, target.right(), view.x, view.right()) } else { 0.0 };
            let dy = if state.y { nearest(target.y, target.bottom(), view.y, view.bottom()) } else { 0.0 };
            if dx != 0.0 || dy != 0.0 {
                let before = state.offset;
                self.scroll_to(scroller, (before.0 + dx, before.1 + dy));
                let after = self.data(scroller).and_then(|d| d.scroll()).map_or(before, |s| s.offset);
                target.x -= after.0 - before.0;
                target.y -= after.1 - before.1;
            }
            at = self.scroller_of(scroller);
        }
    }

    /// The nearest scroll container around `el`.
    pub(super) fn scroller_of(&self, el: El) -> Option<El> {
        let mut at = self.parent(el);
        while let Some(p) = at {
            if self.data(p).is_some_and(|data| data.scroll().is_some()) {
                return Some(p);
            }
            at = self.parent(p);
        }
        None
    }
}
