//! The accessibility tree, in reading order, and live regions.

#[allow(unused_imports)]
use super::*;

struct AccessibleOverlay {
    roots: hashbrown::HashSet<El>,
    paths: hashbrown::HashSet<El>,
}

impl Graph<'_> {
    /// The words of the element `el` is named by first (its
    /// `aria-labelledby`): of those whose id ends in `by`, the nearest to
    /// `el` in the tree; its own label, else its text.
    fn labelled_by(&self, el: El, by: crate::name::NameId) -> Option<String> {
        let mine = self.ancestors_and_self(el);
        let by_el = self.ids.iter().flatten().copied()
            .filter(|&other| other != el && self.data(other).and_then(Node::id).is_some_and(|id| id.last_name() == by))
            // Nearest: the one whose common ancestor with `el` is deepest.
            .max_by_key(|&other| { let theirs = self.ancestors_and_self(other); mine.iter().rev().zip(theirs.iter().rev()).take_while(|(a, b)| a == b).count() })?;
        let data = self.data(by_el)?;
        let label = data.extra().and_then(|extra| extra.semantics.as_deref()).and_then(|s| s.label.as_ref()).map(|l| l.as_str().to_string());
        let words = label.unwrap_or_else(|| self.text_content(by_el));
        (!words.is_empty()).then_some(words)
    }

    /// The words of what overlay `el` is anchored to: its name, else its
    /// text.
    fn anchor_words(&self, el: El) -> Option<String> {
        let to = self.data(el)?.anchor()?.to?;
        let data = self.data(to)?;
        let label = data.extra().and_then(|extra| extra.semantics.as_deref()).and_then(|s| s.label.as_ref()).map(|l| l.as_str().to_string());
        let words = label.unwrap_or_else(|| self.text_content(to));
        (!words.is_empty()).then_some(words)
    }

    /// The dismissals of the overlays that close on a scroll
    /// (`Declared::closes_on_scroll`) and are anchored inside `container`,
    /// which just scrolled: what they hang from moved.
    pub(crate) fn scrolled_away(&self, container: El) -> Vec<Held<crate::events::DismissHandler>> {
        self.anchored_overlays().into_iter()
            .filter(|&(anchor, root)| {
                let closes = self.data(root).and_then(|data| data.extra()).and_then(|extra| extra.semantics.as_deref()).is_some_and(|s| s.declared.closes_on_scroll);
                closes && self.path(anchor).contains(&container) && !self.path(container).contains(&root)
            })
            .filter_map(|(_, root)| self.data(root).and_then(|data| data.dismiss()))
            .collect()
    }

    /// `el` and its ancestors, `el` first.
    fn ancestors_and_self(&self, el: El) -> Vec<El> {
        let mut out = alloc::vec![el];
        while let Some(parent) = out.last().and_then(|&e| self.parent(e)) { out.push(parent); }
        out
    }

    /// The accessibility tree: every shown element with meaning, in tree
    /// order, under its nearest exposed ancestor (see `crate::a11y`).
    pub(crate) fn accessibility(&mut self) -> Vec<crate::a11y::A11yNode> {
        // Walking the tree changes no layout, style or scroll offset: the
        // transforms and ancestors' offsets are found once for all.
        frame::transforms_kept(|| self.accessibility_walk())
    }

    fn accessibility_walk(&mut self) -> Vec<crate::a11y::A11yNode> {
        use crate::a11y::{A11yNode, Role};
        let mut memo = super::queries::BoundsMemo::default();
        let mut kids = Vec::new();
        let mut out = Vec::new();
        // In reading order (`reading_children`): an overlay is read under
        // what it is anchored to.
        let anchored = self.anchored_overlays();
        // A modal hides the content behind it. Notifications in the top layer
        // remain exposed, including ones mounted after the modal opens.
        let top = self.top_modal();
        let isolation = self.overlay_accessibility(top, &anchored);
        let touch = self.focus.modality == crate::focus::Modality::Pointer && crate::events::pressed_by_touch();
        let (drag_sources, drag_controls) = crate::rx::drag::accessibility_nodes();
        let drag_sources: hashbrown::HashSet<_> = drag_sources.into_iter().collect();
        let drag_visible = drag_controls.map(|controls| {
            let mut visible = hashbrown::HashSet::new();
            for control in controls {
                visible.extend(self.path(control));
                if let Some(extra) = self.data(control).and_then(|node| node.extra()) {
                    if extra.live { visible.extend(self.children(control)); }
                    if let Some(semantics) = extra.semantics.as_deref() {
                        if semantics.role == Some(Role::Row) {
                            // A dragged row keeps the cells and content it owns.
                            let mut children = self.children(control);
                            while let Some(child) = children.pop() {
                                visible.insert(child);
                                children.extend(self.children(child));
                            }
                        }
                        for source in semantics.label_source.into_iter().chain(semantics.description_source).chain([semantics.details_source]).flatten() {
                            visible.extend(self.path(source.0));
                        }
                    }
                }
            }
            visible
        });
        // (element, nearest exposed ancestor, names suppressed, inside an exposed subtree, excluded from Tab by an ancestor)
        let mut stack = Vec::new();
        if let Some(modal) = top {
            stack.extend(self.children(self.overlay).into_iter().rev().filter(|&el| {
                !self.scope_contains(modal, el) && self.data(el).and_then(|d| d.extra())
                    .and_then(|x| x.semantics.as_deref()).is_some_and(|s| s.declared.top_layer)
            }).map(|el| (el, None, false, true, false)));
        }
        stack.push((top.unwrap_or(self.body), None::<u64>, false, isolation.is_none(), false));
        // Wrappers lending their popup and expanded state to the first
        // control inside them.
        let mut lenders: Vec<(El, Option<crate::a11y::Popup>, Option<bool>)> = Vec::new();
        let mut links = Vec::new();
        let mut labels = Vec::new();
        let mut descriptions = Vec::new();
        let mut details = Vec::new();
        let mut single_stop_toolbars = Vec::new();
        let mut named_by_controller = hashbrown::HashSet::new();
        while let Some((el, parent, named_above, kept, arrows_only)) = stack.pop() {
            let Some(data) = self.data(el) else { continue };
            let child_arrows_only = arrows_only || data.state & ARROWS_ONLY != 0;
            if !Self::exposed(data) || drag_visible.as_ref().is_some_and(|visible| !visible.contains(&el)) {
                continue;
            }
            let semantics = data.extra().and_then(|extra| extra.semantics.as_deref());
            if !touch && semantics.is_some_and(|s| s.declared.touch_only) { continue; }
            let kept = kept || semantics.is_some_and(|s| s.declared.top_layer)
                || isolation.as_ref().is_some_and(|scope| scope.roots.contains(&el));
            if !kept && isolation.as_ref().is_some_and(|scope| !scope.paths.contains(&el)) {
                continue;
            }
            if let Some(target) = semantics.and_then(|s| s.controls) { links.push((el, target.0)); }
            if let Some(s) = semantics && s.label_source.iter().any(Option::is_some) {
                labels.push((el, s.label_source, s.declared.label_source_keeps_own));
            }
            if let Some(s) = semantics && s.description_source.iter().any(Option::is_some) {
                descriptions.push((el, s.description_source));
            }
            if let Some(source) = semantics.and_then(|s| s.details_source) { details.push((el, source.0)); }
            if let Some(s) = semantics.filter(|s| s.declared.lends) {
                lenders.push((el, s.declared.has_popup, s.expanded));
            }
            let clickable = drag_sources.contains(&el)
                || data.handlers().is_some_and(|handlers| !handlers.get().click.is_empty());
            let role = if !kept { None } else { semantics.and_then(|s| s.role).or(if data.focusable && clickable {
                Some(Role::Button)
            } else if data.scroll().is_some() {
                Some(Role::ScrollRegion)
            } else if data.kind == NodeKind::Text && !named_above && !data.public_text().is_empty() {
                Some(Role::Text)
            } else if data.focusable {
                Some(Role::Group)
            } else {
                None
            }) };
            // Text inside what its words already name (a button's label,
            // a decoration's mark) is not read again.
            let role = if named_above && role == Some(Role::Text) { None } else { role };
            let mut next_parent = parent;
            let mut names_children = named_above;
            // Decoration: what it shows is not read (a separator, a
            // caption that already names its control).
            if role == Some(Role::Presentation) { names_children = true; }
            if let Some(role) = role
                && role != Role::Presentation
            {
                let (name, label_message) = match semantics.and_then(|s| s.label.as_ref()) {
                    Some(label) => (label.as_str().to_string(), semantics.and_then(|s| s.label_message)),
                    None if data.kind == NodeKind::Text => (data.public_text().to_string(), semantics.and_then(|s| s.label_message)),
                    None if role.named_by_content() || role == Role::ListItem || role == Role::Text => self.content_label(el, &mut kids),
                    None => (String::new(), None),
                };
                // ARIA's "children presentational": a separator's words are
                // its name, not text of their own.
                if role.named_by_content() || role == Role::Text || role == Role::Separator {
                    names_children = true;
                }
                let id = self.a11y_id(el);
                let Some(data) = self.data(el) else { continue };
                let semantics = data.extra().and_then(|extra| extra.semantics.as_deref());
                let declared = semantics.map(|s| s.declared).unwrap_or_default();
                if declared.password.is_some() { names_children = true; }
                if declared.toolbar_tab_stop { single_stop_toolbars.push(el); }
                if declared.named_by_controller || declared.named_by_anchor { named_by_controller.insert(el); }
                // Named by another element's words, then its own.
                let name = match declared.labelled_by.and_then(|by| self.labelled_by(el, by)) {
                    Some(first) if name.is_empty() => first,
                    Some(first) => alloc::format!("{first} {name}"),
                    None => name,
                };
                // An overlay with no name of its own: its anchor's words.
                let name = if name.is_empty() && declared.named_by_anchor { self.anchor_words(el).unwrap_or(name) } else { name };
                out.push(A11yNode {
                    id,
                    parent,
                    role,
                    name,
                    description: semantics.and_then(|s| s.description.as_ref()).map_or("", ElementText::as_str).to_string(),
                    bounds: self.bounds_memo(el, &mut memo).unwrap_or_default(),
                    focusable: Self::takes_focus(data),
                    skip_tab: data.skip_tab || arrows_only,
                    focused: self.focus.focused == Some(el),
                    checked: semantics.and_then(|s| s.checked),
                    mixed: semantics.is_some_and(|s| s.mixed),
                    selected: semantics.and_then(|s| s.selected),
                    expanded: semantics.and_then(|s| s.expanded),
                    disabled: semantics.is_some_and(|s| s.disabled),
                    invalid: semantics.is_some_and(|s| s.invalid),
                    read_only: semantics.is_some_and(|s| s.read_only),
                    required: semantics.is_some_and(|s| s.required),
                    multiline: semantics.is_some_and(|s| s.multiline),
                    value: semantics.and_then(|s| s.value),
                    value_step: declared.value_step,
                    value_text: semantics.and_then(|s| {
                        if matches!(role, Role::ProgressBar | Role::Meter) && s.value.is_none() { None } else { s.value_text.as_ref() }
                    }).map(|text| text.as_str().to_string()),
                    orientation: declared.orientation,
                    level: declared.structure.level.or(declared.level).or(match role { Role::Heading(level) => Some(usize::from(level)), _ => None }),
                    pos_in_set: declared.set_position.map(|(pos, _)| pos),
                    size_of_set: declared.set_position.map(|(_, size)| size),
                    is_active_descendant: semantics.is_some_and(|s| s.active_descendant),
                    active_descendant: None,
                    clickable,
                    focus_declined: declared.focus_declined,
                    has_popup: declared.has_popup,
                    controls: None,
                    labelled_by: None,
                    also_labelled_by: None,
                    own_label: None,
                    live_assertive: declared.live_assertive,
                    described_by: None,
                    also_described_by: None,
                    details: None,
                    autocomplete: declared.autocomplete,
                    editable_text: declared.editable_text,
                    password: declared.password,
                    rtl: data.rtl(),
                    href: semantics.and_then(|s| s.href.as_ref()).map(|href| href.as_str().to_string()),
                    element: el,
                    element_id: data.id(),
                    label_message,
                    live: data.extra().is_some_and(|extra| extra.live),
                    scroll: data.scroll().map(|scroll| scroll.offset),
                    structure: declared.structure,
                    busy: semantics.is_some_and(|s| s.busy),
                    multiselectable: declared.multiselectable,
                    current: semantics.is_some_and(|s| s.current),
                    current_kind: declared.current_kind,
                    role_description: semantics.and_then(|s| s.role_description.as_ref()).map_or("", ElementText::as_str).to_string(),
                });
                next_parent = Some(id);
            }
            // Children onto the stack in reverse, so the first is read first.
            let from = stack.len();
            kids.clear();
            self.reading_children_into(el, &anchored, &mut kids);
            // Text in an anchored overlay belongs to that overlay. An
            // item's name must not suppress the headings of its submenu.
            // Composite controls own a single Tab stop. Keep descendants
            // focusable for arrow keys, matching Graph::tab_order_from.
            stack.extend(kids.iter().map(|&child| {
                (child, next_parent, names_children && self.parent(child) != Some(self.overlay), kept, child_arrows_only)
            }));
            stack[from..].reverse();
        }
        // The DOM mirror exposes the same sequential focus stop as a
        // Tab press, while every tool remains individually focusable.
        if !single_stop_toolbars.is_empty() {
            let (order, _) = self.tab_order_from(None, false);
            let mut skipped = hashbrown::HashSet::new();
            for toolbar in single_stop_toolbars {
                if self.toolbar_tab_group(toolbar) != Some(toolbar) { continue; }
                let entry = self.toolbar_tab_stop(toolbar, &order);
                let (members, _) = self.roving_items(toolbar);
                skipped.extend(members.into_iter().map(|(el, _)| el).filter(|&el| Some(el) != entry));
            }
            for node in &mut out { if skipped.contains(&node.element) { node.skip_tab = true; } }
        }
        // Resolve node refs against this exposed tree. An old reference,
        // a hidden target, or an overlay fading out must never dangle.
        if !links.is_empty() || !lenders.is_empty() || !labels.is_empty() || !descriptions.is_empty() || !details.is_empty() {
            let mut index: hashbrown::HashMap<El, usize> = out.iter().enumerate().map(|(i, n)| (n.element, i)).collect();
            let labels: Vec<_> = labels.into_iter().filter_map(|(el, sources, keeps_own)| {
                let &el = index.get(&el)?;
                let mut targets = sources.into_iter().flatten().filter_map(|source| {
                    let &label = index.get(&source.0)?;
                    let node = &out[label];
                    (el != label && !node.name.is_empty()).then_some(node)
                });
                let first = targets.next()?;
                let second = targets.find(|node| node.id != first.id);
                let name = second.map_or_else(|| first.name.clone(), |node| alloc::format!("{} {}", first.name, node.name));
                let message = if second.is_none() { first.label_message } else { None };
                Some((el, first.id, second.map(|node| node.id), name, message, keeps_own))
            }).collect();
            for (el, source, second, name, message, keeps_own) in labels {
                let node = &mut out[el];
                node.labelled_by = Some(source);
                node.also_labelled_by = second;
                if keeps_own && !node.name.is_empty() {
                    let own = core::mem::take(&mut node.name);
                    node.name = alloc::format!("{own} {name}");
                    node.own_label = Some(own);
                    node.label_message = None;
                } else {
                    node.name = name;
                    node.label_message = message;
                }
            }
            for (el, sources) in descriptions {
                let Some(&el) = index.get(&el) else { continue };
                let mut targets = sources.into_iter().flatten().filter_map(|source| {
                    let &at = index.get(&source.0)?;
                    if at == el { return None; }
                    let node = &out[at];
                    let words = if node.name.is_empty() { self.text_content(source.0) } else { node.name.clone() };
                    (!words.is_empty()).then_some((node.id, words))
                });
                let Some((first, mut words)) = targets.next() else { continue };
                let second = targets.find(|(id, _)| *id != first);
                let extra = second.map(|(id, more)| {
                    words.push(' ');
                    words.push_str(&more);
                    id
                });
                out[el].described_by = Some(first);
                out[el].also_described_by = extra;
                out[el].description = words;
            }
            for (el, detail) in details {
                let (Some(&el), Some(&detail)) = (index.get(&el), index.get(&detail)) else { continue };
                if el != detail { out[el].details = Some(out[detail].id); }
            }
            for (lender, popup, expanded) in lenders {
                // Disabled controls have no focus but still own the disclosure.
                let Some(i) = out.iter().position(|n| (n.focusable || n.disabled && n.role == Role::Button) && n.element != lender && self.path(n.element).contains(&lender)) else { continue };
                let node = &mut out[i];
                if node.has_popup.is_none() { node.has_popup = popup; }
                if node.expanded.is_none() { node.expanded = expanded; }
                index.insert(lender, i);
            }
            for (from, to) in links {
                let (Some(&from), Some(&to)) = (index.get(&from), index.get(&to)) else { continue };
                if from == to || out[from].expanded == Some(false) { continue; }
                out[from].controls = Some(out[to].id);
                // An unlabelled menu takes the name of the button or item
                // that opened it. Context menus have no such controller.
                if (out[to].role == Role::Menu && out[to].name.is_empty() || named_by_controller.contains(&out[to].element)) && !out[from].name.is_empty() {
                    out[to].name = out[from].name.clone();
                    out[to].labelled_by = Some(out[from].id);
                }
            }
        }
        crate::a11y::relate(&mut out);
        out
    }

    /// The frontmost isolated overlay, its retained subtrees, and the paths
    /// for reaching them through both ordinary children and anchored portals.
    fn overlay_accessibility(&self, top: Option<El>, anchored: &[(El, El)]) -> Option<AccessibleOverlay> {
        use crate::a11y::OverlayAccessibility;
        let (panel, trigger) = self.children(self.overlay).into_iter().rev().find_map(|panel| {
            let data = self.data(panel)?;
            let mode = data.extra()?.semantics.as_deref()?.declared.isolate_overlay?;
            if !self.focus_exposed(panel) || top.is_some_and(|modal| !self.scope_contains(modal, panel)) {
                return None;
            }
            let trigger = data.anchor().and_then(|anchor| anchor.to);
            if self.focus.focused.is_some_and(|focus| {
                !self.scope_contains(panel, focus) && !trigger.is_some_and(|trigger| self.scope_contains(trigger, focus))
            }) {
                return None;
            }
            Some((panel, match mode {
                OverlayAccessibility::Panel => None,
                OverlayAccessibility::PanelAndTrigger => trigger,
            }))
        })?;
        let mut scope = AccessibleOverlay { roots: [Some(panel), trigger].into_iter().flatten().collect(), paths: hashbrown::HashSet::new() };
        let mut pending: Vec<_> = scope.roots.iter().copied().collect();
        let mut visited = hashbrown::HashSet::new();
        while let Some(el) = pending.pop() {
            let Some(data) = self.data(el) else { continue };
            if !Self::exposed(data) || !visited.insert(el) { continue; }
            self.reading_children_into(el, anchored, &mut pending);
            if let Some(s) = data.extra().and_then(|extra| extra.semantics.as_deref()) {
                for source in s.label_source.into_iter().chain(s.description_source).chain([s.details_source]).flatten() {
                    if scope.roots.insert(source.0) { pending.push(source.0); }
                }
            }
        }
        for &root in &scope.roots {
            scope.paths.extend(self.path(root));
        }
        for &(opener, panel) in anchored.iter().rev() {
            if scope.paths.contains(&panel) { scope.paths.extend(self.path(opener)); }
        }
        Some(scope)
    }

    /// Shown and there for the user: visible and not inert.
    pub(super) fn exposed(data: &Node) -> bool {
        Self::visible(data) && !data.inert
    }

    /// The inspector's header: `el`'s headless identity (the nearest exposed
    /// element at or above it: its id path, role, label, states) and a
    /// harness target a test can paste.
    pub(super) fn identity_header(&mut self, el: El) -> String {
        let nodes = self.accessibility();
        let path = self.path(el);
        let Some(node) = path.iter().find_map(|&at| nodes.iter().find(|node| node.element == at)) else { return String::new() };
        let named = path.iter().find_map(|&at| self.data(at).and_then(Node::id));
        let mut out = String::new();
        out.push_str(&match named {
            Some(id) => alloc::format!("identity {id}\n"),
            None => String::from("identity (no id above)\n"),
        });
        let label = match node.label_message {
            Some(message) => alloc::format!("{} (message)", crate::name::name_text(message)),
            None if node.name.is_empty() => String::from("(unnamed)"),
            None => alloc::format!("{:?} (text)", node.name),
        };
        let mut states = Vec::new();
        for (on, name) in [(node.checked, "checked"), (node.selected, "selected"), (node.expanded, "expanded")] {
            if let Some(on) = on {
                states.push(alloc::format!("{name}: {on}"));
            }
        }
        if node.disabled {
            states.push(String::from("disabled"));
        }
        if node.focused {
            states.push(String::from("focused"));
        }
        let states = if states.is_empty() { String::new() } else { alloc::format!("  [{}]", states.join(", ")) };
        out.push_str(&alloc::format!("  {} {label}{states}\n", node.role.aria()));
        let by_role = match node.label_message {
            Some(message) => Some(alloc::format!("Role::{:?}.named({})", node.role, crate::name::name_text(message))),
            None if !node.name.is_empty() => Some(alloc::format!("Role::{:?}.labeled({:?})", node.role, node.name)),
            None => None,
        };
        let target = match (node.element_id, by_role, named) {
            (Some(id), _, _) => alloc::format!("Id {id}"),
            (None, Some(by_role), Some(scope)) => alloc::format!("within({scope}).click({by_role})"),
            (None, Some(by_role), None) => by_role,
            (None, None, _) => String::from("(none: give it an id or a name)"),
        };
        out.push_str(&alloc::format!("  target: {target}\n"));
        out
    }

    /// `el`'s accessibility id, handed out the first time it is exposed.
    pub(super) fn a11y_id(&mut self, el: El) -> u64 {
        let next = self.next_a11y;
        let Some(data) = self.data_mut(el) else { return 0 };
        let extra = data.extra_mut();
        if extra.a11y_id != 0 {
            return extra.a11y_id;
        }
        extra.a11y_id = next;
        self.next_a11y += 1;
        self.a11y_ids.insert(next, el);
        next
    }

    /// The focusable elements in tree order.
    /// The overlays (children of the overlay layer) that are anchored to an
    /// element that exists, with that element.
    pub(super) fn anchored_overlays(&self) -> Vec<(El, El)> {
        self.children(self.overlay)
            .into_iter()
            .filter_map(|root| Some((self.data(root)?.anchor()?.to.filter(|&to| self.data(to).is_some())?, root)))
            .collect()
    }

    /// The tree as it is read and tabbed through, from the body: each
    /// element's children, then the overlays anchored to it, so a menu sits
    /// right under what opened it. The overlay layer itself keeps only the
    /// overlays anchored to nothing (dialogs).
    pub(super) fn reading_children(&self, el: El, anchored: &[(El, El)]) -> Vec<El> {
        let mut out = Vec::new();
        self.reading_children_into(el, anchored, &mut out);
        out
    }

    /// [`reading_children`](Self::reading_children), appended to `out`.
    pub(super) fn reading_children_into(&self, el: El, anchored: &[(El, El)], out: &mut Vec<El>) {
        if el == self.overlay {
            out.extend(self.tree.children(el).filter(|root| !anchored.iter().any(|(_, anchored)| anchored == root)));
            return;
        }
        let visual = self.data(el).is_some_and(|data| data.style.reading_order == crate::style::ReadingOrder::Visual);
        match self.reading(el) {
            Some(list) if !visual => out.extend(list.iter().copied().filter(|&child| self.data(child).is_some())),
            _ => out.extend(self.tree.children(el)),
        }
        out.extend(anchored.iter().filter(|(to, _)| *to == el).map(|&(_, root)| root));
    }

    /// Announce the changed entry in a live log. Other live regions
    /// announce their full text when it changes.
    pub(super) fn announce_from(&mut self, el: El) {
        let mut at = Some(el);
        while let Some(current) = at {
            if let Some(extra) = self.data(current).and_then(|data| data.extra()).filter(|extra| extra.live) {
                if extra.semantics.as_deref().and_then(|semantics| semantics.role) == Some(crate::a11y::Role::Log) {
                    if let Some(data) = self.data(el) && !data.public_text().is_empty() {
                        let entry = String::from(data.public_text());
                        self.a11y.announcements.push(entry);
                    }
                    return;
                }
                let mut words = Vec::new();
                let mut stack = alloc::vec![current];
                while let Some(node) = stack.pop() {
                    if let Some(data) = self.data(node) && !data.public_text().is_empty() { words.push(String::from(data.public_text())); }
                    let mut kids = self.children(node);
                    kids.reverse();
                    stack.extend(kids);
                }
                let said = words.join(" ");
                let last = self.data(current).and_then(|data| data.extra()).and_then(|extra| extra.live_said.as_ref());
                if !said.is_empty() && last != Some(&said) {
                    if let Some(data) = self.data_mut(current) { data.extra_mut().live_said = Some(said.clone()); }
                    self.a11y.announcements.push(said);
                }
                return;
            }
            at = self.parent(current);
        }
    }

    /// Every visible element, in tree order.
    /// Every visible text run, in reading order.
    /// The texts on screen written in place (`Text::untranslated`), not messages.
    pub(crate) fn untranslated_texts(&self) -> Vec<String> {
        use crate::rx::words::TextOrigin;
        self.all().into_iter().filter_map(|el| self.data(el).filter(|data| data.kind == NodeKind::Text && data.text_origin == Some(TextOrigin::Untranslated)).map(|data| String::from(data.public_text()))).collect()
    }

    pub(crate) fn texts(&self) -> Vec<String> {
        self.all().into_iter().filter_map(|el| self.data(el).filter(|data| data.kind == NodeKind::Text && !data.public_text().is_empty()).map(|data| String::from(data.public_text()))).collect()
    }

    /// Every visible text element with where its glyphs are drawn: each
    /// line's box, as painting places them (wrapped at the element's
    /// width unless it does not wrap; one line when it ends in an ellipsis).
    /// Each visible text's color and the color under it, for WCAG contrast:
    /// its ancestors' solid backgrounds composited over `page`, with the
    /// ancestors' opacity applied to both. Gradients count by their average
    /// stop. Overlapping siblings (a popover over a page) are not modeled:
    /// a text's background is its own ancestors'. A text drawn fully
    /// transparent (visually hidden) is left out.
    pub(crate) fn text_contrasts(&self, page: Rgba) -> Vec<TextContrast> {
        let mut out = Vec::new();
        for el in self.all() {
            let Some(data) = self.data(el) else { continue };
            if data.kind != NodeKind::Text || data.public_text().trim().is_empty() || data.block().is_none() || self.bounds(el).is_none() {
                continue;
            }
            // Ancestors from the root down.
            let mut chain = Vec::new();
            let mut at = Some(el);
            let mut shown = true;
            let mut disabled = false;
            while let Some(node) = at {
                if let Some(d) = self.data(node) {
                    shown &= Graph::visible(d);
                    disabled |= d.extra().and_then(|extra| extra.semantics.as_deref()).is_some_and(|s| s.disabled);
                    chain.push(node);
                }
                at = self.parent(node);
            }
            // WCAG 1.4.3 exempts inactive controls; so does this.
            if !shown || disabled { continue; }
            let mut under = page;
            let mut opacity = 1.0f32;
            for &node in chain.iter().rev() {
                let Some(d) = self.data(node) else { continue };
                opacity *= d.style.opacity;
                let fill = match &d.style.bg {
                    Some(crate::style::Background::Solid(color)) => Some(*color),
                    Some(crate::style::Background::Linear(_, stops) | crate::style::Background::Radial(_, stops)) if !stops.is_empty() => Some(average(stops.iter().map(|s| s.1))),
                    Some(crate::style::Background::Conic(_, _, stops)) if !stops.is_empty() => Some(average(stops.iter().map(|s| s.1))),
                    _ => None,
                };
                if let Some(fill) = fill { under = fill.with_alpha(opacity).over(under); }
            }
            // Not drawn at all (visually hidden): nothing to read by eye.
            if opacity <= 0.0 { continue; }
            let resolved = data.text_style();
            let color = resolved.color.with_alpha(opacity).over(under);
            // WCAG's large text: 18pt, or 14pt bold (24 and 18.67 px).
            let large = resolved.size >= 24.0 || (resolved.size >= 18.66 && resolved.weight >= 700);
            out.push(TextContrast { text: String::from(data.public_text()), color, background: under, ratio: color.contrast_ratio(under), large });
        }
        out
    }

    pub(crate) fn text_inks(&self) -> Vec<(String, Bounds)> {
        let mut out = Vec::new();
        self.visit_text_inks(|el, ink| out.push((String::from(self.data(el).unwrap().public_text()), ink)));
        out
    }

    pub(crate) fn message_inks<M: crate::name::Message>(&self) -> Vec<(M, Bounds)> {
        let mut out = Vec::new();
        self.visit_text_inks(|el, ink| {
            let semantics = self.data(el).and_then(|d| d.extra()).and_then(|e| e.semantics.as_deref());
            // An explicit accessible name can differ from the visible text.
            if let Some(id) = semantics.filter(|s| s.label.is_none()).and_then(|s| s.label_message)
                && let Ok(message) = crate::name::message_as::<M>(id)
            {
                out.push((message, ink));
            }
        });
        out
    }

    /// The first text saying `wanted`: one that is displayed if any is,
    /// drawn or not, else a hidden one.
    #[cfg(feature = "std")]
    pub(crate) fn find_message<M: crate::name::Message>(&self, wanted: &M) -> Option<El> {
        let mut every = Vec::new();
        let mut stack = alloc::vec![self.body];
        while let Some(el) = stack.pop() {
            every.push(el);
            let mut children = self.children(el);
            children.reverse();
            stack.extend(children);
        }
        let says = |&el: &El| {
            let Some(data) = self.data(el).filter(|d| d.kind == NodeKind::Text) else { return false };
            data.extra().and_then(|e| e.semantics.as_deref()).filter(|s| s.label.is_none()).and_then(|s| s.label_message)
                .is_some_and(|id| crate::name::message_as::<M>(id).is_ok_and(|message| message == *wanted))
        };
        self.all().into_iter().find(says).or_else(|| every.into_iter().find(says))
    }

    /// Why `el`, which is in the window, is not drawn.
    #[cfg(feature = "std")]
    pub(crate) fn unseen(&self, el: El) -> String {
        if let Some(hidden) = self.path(el).into_iter().find(|&at| self.data(at).is_some_and(|d| !Self::visible(d))) {
            return alloc::format!("hidden: {} is not displayed", self.describe(hidden));
        }
        if !self.shown(el) { return String::from("made invisible by its style"); }
        let Some(bounds) = self.bounds(el) else { return String::from("not laid out yet") };
        let mut at = self.parent(el);
        while let Some(p) = at {
            if let (Some(data), Some(port)) = (self.data(p), self.bounds(p))
                && frame::clips(data)
                && (bounds.right() <= port.x || bounds.x >= port.right() || bounds.bottom() <= port.y || bounds.y >= port.bottom())
            {
                let how = if data.scroll().is_some() { "scrolled out of view" } else { "clipped away" };
                return alloc::format!("{how}: it is at {bounds:?}, and {} shows {port:?}", self.describe(p));
            }
            at = self.parent(p);
        }
        alloc::format!("not drawn at {bounds:?}")
    }

    /// The first area that cuts its content off at a side edge, by scrolling
    /// or by clipping, with how far the content goes past it and the text
    /// and controls it cuts. A text field scrolls its own line and is left
    /// out, and so are a carousel's slides and an area too narrow to be seen
    /// (text for screen readers alone).
    #[cfg(feature = "std")]
    pub(crate) fn sideways(&mut self) -> Option<(El, f32, Vec<String>)> {
        let nodes = self.accessibility();
        let fields: Vec<El> = nodes.iter().filter(|n| matches!(n.role, crate::a11y::Role::TextInput | crate::a11y::Role::Searchbox | crate::a11y::Role::SpinButton | crate::a11y::Role::Combobox)).map(|n| n.element).collect();
        let mut found: Option<(El, f32, Vec<String>)> = None;
        for n in nodes.iter().filter(|n| !n.name.is_empty()) {
            let mut inner = Some(n.element);
            while let Some(at) = inner {
                // A field scrolls the text in it, but can itself be cut off.
                if at != n.element && fields.contains(&at) { break; }
                inner = self.parent(at);
                let Some(area) = inner else { break };
                let Some(port) = self.data(area).filter(|d| frame::clips(d)).and_then(|_| self.bounds(area)) else { continue };
                let pages = self.data(area).and_then(|d| d.extra()).and_then(|e| e.semantics.as_deref()).is_some_and(|s| s.declared.pages);
                if port.width <= 1.0 || pages { break; }
                let past = (port.x - n.bounds.x).max(n.bounds.right() - port.right());
                if past <= 0.5 { continue; }
                let what = alloc::format!("{:?} {:?}", n.role, n.name);
                match &mut found {
                    None => found = Some((area, past, alloc::vec![what])),
                    Some((first, most, cut)) if *first == area => {
                        *most = most.max(past);
                        if !cut.contains(&what) { cut.push(what); }
                    }
                    Some(_) => {}
                }
                break;
            }
        }
        found
    }

    fn visit_text_inks(&self, mut visit: impl FnMut(El, Bounds)) {
        for el in self.all() {
            let Some(data) = self.data(el) else { continue };
            if data.kind != NodeKind::Text || data.public_text().trim().is_empty() || !self.shown(el) {
                continue;
            }
            let (Some(block), Some(bounds)) = (data.block(), self.bounds(el)) else { continue };
            let sided = frame::sided(data);
            let style = &*sided;
            let content_x = bounds.x + style.padding[3] + style.border[3];
            let content_y = bounds.y + style.padding[0] + style.border[0];
            let width = bounds.width - style.padding[1] - style.padding[3] - style.border[1] - style.border[3];
            let resolved = data.text_style();
            // The last row its shape leaves room on, when its lines follow it.
            let mut shape_last = None;
            let lines = if resolved.no_wrap || resolved.fit { block.lines(None) }
                else if matches!(style.containment, craft_flat::declare::Containment::FollowShape | craft_flat::declare::Containment::FollowShapeCenter) {
                    let height = bounds.height - style.padding[0] - style.padding[2] - style.border[0] - style.border[2];
                    let rows = crate::text::shaped_rows(style.radius, style.corners, [bounds.width, bounds.height],
                        [content_x - bounds.x, content_y - bounds.y, width, height], block.format.line_height);
                    shape_last = rows.last().map(|row| row.row);
                    if style.containment == craft_flat::declare::Containment::FollowShapeCenter { block.centred_shaped_lines(&rows, width, self.scale) }
                    else { block.shaped_lines(&rows, width, self.scale) }
                }
                else { block.wrapped_lines(width, self.scale, resolved.wrap) };
            // A fitting text's lines, at the size that fits.
            let fit = if resolved.fit { lines.iter().map(|l| l.width).fold(0.0f32, f32::max) } else { 0.0 };
            let ratio = if fit > width && fit > 0.0 { width / fit } else { 1.0 };
            let (shown, cut) = resolved.shown_shaped_lines(&lines, shape_last);
            let lines = &lines[..shown];
            let align = match frame::sided_align(resolved.align, data.rtl()) {
                crate::style::TextAlign::Left => 0.0,
                crate::style::TextAlign::Center => 0.5,
                crate::style::TextAlign::Right => 1.0,
            };
            let mut ink: Option<Bounds> = None;
            for (row, line) in lines.iter().enumerate() {
                // A line that follows the shape: on its row, in its span.
                let (content_x, width, row) = match line.shape {
                    Some(shaped) => (content_x + shaped.offset, shaped.width, shaped.row as usize),
                    None => (content_x, width, row),
                };
                // An ellipsis keeps a line within the element.
                let line_width = if resolved.ellipsis || cut { line.width.min(width) } else { line.width * ratio };
                let x = content_x + (width - line_width) * block.paragraph_align(line.paragraph, align);
                let height = block.format.line_height * ratio;
                let rect = Bounds::new(x, content_y + row as f32 * height, line_width, height);
                ink = Some(match ink {
                    None => rect,
                    Some(b) => {
                        let (x0, y0) = (b.x.min(rect.x), b.y.min(rect.y));
                        Bounds::new(x0, y0, (b.x + b.width).max(rect.x + rect.width) - x0, (b.y + b.height).max(rect.y + rect.height) - y0)
                    }
                });
            }
            // Where it is drawn: within every ancestor that clips (a scroll
            // container's rows scrolled out of it are not drawn).
            let mut ink = ink;
            let mut at = self.parent(el);
            while let (Some(p), Some(b)) = (at, ink) {
                if let (Some(pd), Some(clip)) = (self.data(p), self.bounds(p)) && frame::clips(pd) {
                    let (x0, y0) = (b.x.max(clip.x), b.y.max(clip.y));
                    let (x1, y1) = ((b.x + b.width).min(clip.x + clip.width), (b.y + b.height).min(clip.y + clip.height));
                    ink = (x1 > x0 && y1 > y0).then(|| Bounds::new(x0, y0, x1 - x0, y1 - y0));
                }
                at = self.parent(p);
            }
            if let Some(ink) = ink { visit(el, ink); }
        }
    }

    /// A developer's view of `el` and its ancestors (deepest first): id,
    /// kind, resolved style, the layout parameters the engine got, bounds
    /// and extent, interaction state, queued frame flags, and what
    /// assistive technology sees. For `WebApp::inspect` and the harness.
    pub(crate) fn inspect(&mut self, el: El) -> String {
        let mut out = self.identity_header(el);
        self.describe_nodes(&mut out, self.path(el));
        out
    }

    pub(crate) fn describe_nodes(&self, out: &mut String, nodes: impl IntoIterator<Item = El>) {
        for (depth, id) in nodes.into_iter().enumerate() {
            let Some(data) = self.data(id) else { continue };
            let label = data.id().map(|id| alloc::format!("#{id}")).unwrap_or_default();
            out.push_str(&alloc::format!("{depth}: {:?} {label}\n", data.kind));
            if let Some(site) = self.tools.made_at.get(&id) {
                out.push_str(&alloc::format!("   made at {}:{}:{}\n", site.file(), site.line(), site.column()));
            }
            if let Some(b) = self.bounds(id) {
                out.push_str(&alloc::format!("   bounds {:.1},{:.1} {:.1}x{:.1}\n", b.x, b.y, b.width, b.height));
            }
            let extent = data.extent.get();
            out.push_str(&alloc::format!("   extent ({},{})-({},{}) device px\n", extent.x0, extent.y0, extent.x1, extent.y1));
            if let Some(params) = self.tree.params(id) {
                out.push_str(&alloc::format!("   layout size {:?} min {:?} max {:?} children {:?}\n", params.rules.size, params.rules.min, params.rules.max, params.layout.arrangement));
            }
            let style = &*data.style;
            out.push_str(&alloc::format!(
                "   style display {:?} w {:?} h {:?} padding {:?} margin {:?} gap {:?} bg {:?} z {} clip {} opacity {}\n",
                style.display, style.width, style.height, style.padding, style.margin, style.gap, style.bg, style.z, style.clip, style.opacity
            ));
            let state = data.state;
            if state != 0 || data.queued != 0 {
                out.push_str(&alloc::format!("   state hover {} active {} focus {} focus-visible {} bits {state:#x}; queued flags {:#06b}\n",
                    state & HOVER != 0, state & ACTIVE != 0, state & FOCUS != 0, state & FOCUS_VISIBLE != 0, data.queued));
            }
            // Where each property came from: the layers in resolution order.
            if let Some(layers) = data.extra().and_then(|extra| extra.layers.as_deref()) {
                out.push_str("   layers (later win):");
                for (layer, fields) in layers {
                    out.push_str(&alloc::format!(" {layer} {{{}}};", fields.join(", ")));
                }
                out.push('\n');
            }
            if let Some(role) = data.extra().and_then(|extra| extra.semantics.as_deref()).and_then(|s| s.role) {
                out.push_str(&alloc::format!("   role {}\n", role.aria()));
            }
            if data.kind == NodeKind::Text {
                out.push_str(&alloc::format!("   text {:?}\n", data.public_text().to_string()));
            }
        }
    }
}
