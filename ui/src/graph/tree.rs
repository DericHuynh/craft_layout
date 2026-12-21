//! The element tree: creating, finding, moving and removing elements, and
//! walking parents, siblings and children.
//!
//! Invariants:
//! - Structure lives in the element columns (`Elements`), not in `Node`.
//! - `remove` takes the whole subtree, its ids and records with it.
//! - Two live elements with one id are warned about; lookups find the newer.

use super::*;

impl Graph<'_> {
    pub(crate) fn data(&self, el: El) -> Option<&Node> {
        self.tree.context(el)
    }

    /// `el`'s children in source order, where they use `order`
    /// (`Extra::reading`).
    pub(crate) fn reading(&self, el: El) -> Option<&Vec<El>> {
        self.data(el)?.extra()?.reading.as_ref()
    }

    pub(super) fn reading_mut(&mut self, el: El) -> Option<&mut Vec<El>> {
        self.data_mut(el)?.extra_for(false)?.reading.as_mut()
    }

    pub(crate) fn data_mut(&mut self, el: El) -> Option<&mut Node> {
        self.tree.context_mut(el)
    }

    pub(crate) fn parent(&self, el: El) -> Option<El> {
        self.tree.parent(el)
    }

    /// The sibling just before `el` (O(1)).
    pub(crate) fn prev_sibling(&self, el: El) -> Option<El> {
        self.tree.prev_sibling(el)
    }

    /// The sibling just after `el` (O(1)).
    pub(crate) fn next_sibling(&self, el: El) -> Option<El> {
        self.tree.next_sibling(el)
    }

    /// `el`'s children, in order.
    pub(crate) fn children(&self, el: El) -> Vec<El> {
        self.tree.children(el).collect()
    }

    /// A new element under `parent`, before `before` or last; `None` when
    /// `parent` is gone.
    pub(crate) fn create(&mut self, kind: NodeKind, parent: El, before: Option<El>) -> Option<El> {
        self.create_inner(kind, parent, before, true)
    }

    /// [`create`](Self::create), then its style at once: a text element is
    /// shaped once, with its own style, not first with the default one.
    pub(crate) fn create_styled(&mut self, kind: NodeKind, parent: El, before: Option<El>, style: Style) -> Option<El> {
        let shared = self.styles.intern(style);
        self.create_shared(kind, parent, before, shared)
    }

    /// [`create_styled`](Self::create_styled) with a style interned
    /// already ([`intern_style`](Self::intern_style)): a template site's,
    /// the same for each of its rows.
    pub(crate) fn create_shared(&mut self, kind: NodeKind, parent: El, before: Option<El>, style: Arc<Style>) -> Option<El> {
        let restyles_text = style.text != crate::style::TextStyle::default();
        let el = self.create_inner(kind, parent, before, !restyles_text)?;
        self.set_style_shared(el, style);
        Some(el)
    }
}

impl Graph<'_> {
    pub(super) fn create_inner(&mut self, kind: NodeKind, parent: El, before: Option<El>, shape_text: bool) -> Option<El> {
        let style = self.styles.default_style();
        // Its layout parameters, direction and text style are the scene's,
        // resolved on the next pass (`take_resolved`).
        let node = Node::new(kind, style.clone());
        let el = self.tree.add(parent, before, node)?;
        // Made under the window's rules: under a scope or edit with other
        // rules (a direction, a shrink rule), its parameters follow those.
        // The scene resolves its style (`scene::Resolved`).
        self.tree.own_changed(el);
        if let Some(list) = self.reading_mut(parent) {
            let at = before.and_then(|before| list.iter().position(|&x| x == before)).unwrap_or(list.len());
            list.insert(at, el);
        }
        self.index_insert(el);
        if kind == NodeKind::Text && shape_text {
            self.refresh_text(el, true);
        }
        self.note_new(el, class::CREATED);
        self.layout_dirty = true;
        self.apply_order(parent);
        self.repaint_rules(parent);
        Some(el)
    }

    /// The element tree's store, for the mirror (`scene`).
    pub(crate) fn elements_mut(&mut self) -> &mut Elements { &mut self.tree }

    /// The element tree's store, for the mirror (`scene`).
    pub(crate) fn elements(&self) -> &Elements { &self.tree }
}

impl Graph<'_> {
    /// Give `el` its id. Two live elements with one id are a mistake (a
    /// list keyed wrongly, a copy-pasted id): warned about, and lookups find
    /// the newer.
    pub(crate) fn set_id(&mut self, el: El, id: crate::name::Id) {
        if let Some(data) = self.data_mut(el) {
            data.id = Some(id);
        }
        if self.ids.len() <= id.index() {
            self.ids.resize(id.index() + 1, None);
        }
        if let Some(other) = self.ids[id.index()]
            && other != el
            && self.data(other).is_some()
        {
            crate::log::warn(alloc::format!("duplicate id {id} (2 live elements): {} and {}", self.describe(other), self.describe(el)));
        }
        self.ids[id.index()] = Some(el);
    }

    /// The live element with `id`.
    pub(crate) fn find_id(&self, id: crate::name::Id) -> Option<El> {
        self.ids.get(id.index()).copied().flatten().filter(|&el| self.data(el).is_some())
    }

    /// The live element whose id's text form is `text`
    /// (`Page::Issues / Issues::Row(42)`): for scripts outside Rust.
    pub(crate) fn find_id_text(&self, text: &str) -> Option<El> {
        self.ids.iter().flatten().copied().find(|&el| self.data(el).and_then(Node::id).is_some_and(|id| alloc::format!("{id}") == text))
    }

    /// The id of `el` or of its nearest ancestor that has one.
    pub(crate) fn nearest_id(&self, el: El) -> Option<crate::name::Id> {
        let mut at = Some(el);
        while let Some(el) = at {
            if let Some(id) = self.data(el).and_then(Node::id) {
                return Some(id);
            }
            at = self.parent(el);
        }
        None
    }

    /// Remove `el` and its subtree.
    pub(crate) fn remove(&mut self, el: El) {
        if self.tree.parent(el).is_none() { return; }
        if !self.image_users.is_empty() { for users in self.image_users.values_mut() { users.retain(|&u| u != el); } }
        let parent = self.parent(el);
        if let Some(parent) = parent
            && self.data(el).is_some_and(|data| paint_z(&data.style) != 0)
            && let Some(parent) = self.data_mut(parent)
        {
            parent.z_children = z_less(parent.z_children);
        }
        // The canvas still shows the subtree: repaint where it was.
        self.damage_removed(el);
        self.index_remove(el);
        self.release_focus(el);
        // Its token reading, keeping and flash scope go with its record;
        // the lists of them drop it as they find it gone.
        let mut watchers = 0;
        let mut stack = alloc::vec![el];
        let mut ids = Vec::new();
        let mut unstuck = Vec::new();
        while let Some(at) = stack.pop() {
            self.focus.scope_setup.remove(&at);
            if !self.tools.made_at.is_empty() { self.tools.made_at.remove(&at); }
            #[cfg(feature = "inspector")]
            if let Some(bindings) = self.tools.bindings.as_mut() { bindings.remove(&at); }
            if let Some(data) = self.data(at) {
                watchers += usize::from(data.extra().is_some_and(|extra| extra.watches_has));
                if moves(&data.style) {
                    frame::count_transformed(false);
                }
                if data.style.sticky.is_some() {
                    unstuck.push(at);
                }
                ids.extend(data.id().map(|id| (id, at)));
            }
            stack.extend(self.children(at));
        }
        if !unstuck.is_empty() {
            self.sticky.retain(|s| !unstuck.contains(s));
        }
        for (id, at) in ids {
            if let Some(slot) = self.ids.get_mut(id.index())
                && *slot == Some(at)
            {
                *slot = None;
            }
        }
        if !self.tree.remove(el) {
            return;
        }
        self.win.rotations.retain(|&r| self.tree.view(r).is_some());
        // The removed subtree's own reading orders went with it.
        if let Some(parent) = parent
            && let Some(list) = self.reading_mut(parent)
        {
            list.retain(|&x| x != el);
        }
        if let Some(parent) = parent {
            self.repaint_rules(parent);
        }
        self.has_watchers -= watchers;
        // Its states no longer count toward its ancestors' `has` bits.
        if let Some(parent) = parent {
            self.refresh_has_above(parent);
        }
        let live = |tree: &Elements, el: &El| tree.contains(*el);
        self.win.focus.modals.retain(|(el, ..)| live(&self.tree, el));
        self.win.pointer.hovered.retain(|el| live(&self.tree, el));
        self.win.pointer.pressed.retain(|el| live(&self.tree, el));
        if self.focus.focused.is_some_and(|el| !live(&self.tree, &el)) {
            self.focus.focused = None;
            // The removed subtree held the focus: its ancestors no longer do.
            if let Some(parent) = parent {
                self.set_focus_within(parent, false);
            }
        }
        for registry in [&mut self.win.scrolled, &mut self.win.overlays.anchored, &mut self.win.overlays.dismissable, &mut self.win.overlays.screen_sized] {
            registry.retain(|el| live(&self.tree, el));
        }
        self.layout_dirty = true;
    }

    /// Move `el` before `before` under its parent, or last.
    pub(crate) fn move_before(&mut self, el: El, before: Option<El>) {
        let Some(parent) = self.parent(el) else { return };
        // Under a parent that uses `order`, this moves the source order.
        if let Some(list) = self.reading_mut(parent) {
            list.retain(|&x| x != el);
            let at = before.and_then(|before| list.iter().position(|&x| x == before)).unwrap_or(list.len());
            list.insert(at, el);
            self.apply_order(parent);
            return;
        }
        if !self.tree.move_to(el, parent, before) {
            return;
        }
        if let Some(parent) = self.parent(el) {
            self.drop_index(parent);
        }
        // Its paint order changed: repaint it where it was and where it is.
        self.note_new(el, class::ORDER);
        self.layout_dirty = true;
    }
}

impl Graph<'_> {
    /// The ancestors of `el`, nearest first.
    pub(super) fn ancestors(&self, el: El) -> Vec<El> {
        let mut out = Vec::new();
        let mut at = self.parent(el);
        while let Some(p) = at {
            out.push(p);
            at = self.parent(p);
        }
        out
    }

    pub(super) fn graph_has(&self, el: El) -> bool {
        self.data(el).is_some_and(|data| data.style.concentric != 0)
    }

    /// What the stages changed that geometry's readers depend on.
    pub(crate) fn touched(&mut self) -> &mut elements::Touched { &mut self.tree.touched }

    /// The element in slot `index`, if one is.
    pub(crate) fn el_at(&self, index: u32) -> Option<El> { self.tree.at(index) }
}

impl Graph<'_> {
    /// The element an accessibility id names, if it still lives.
    pub(crate) fn from_a11y_id(&mut self, id: u64) -> Option<El> {
        let el = *self.a11y_ids.get(&id)?;
        if self.data(el).and_then(|data| data.extra()).is_some_and(|extra| extra.a11y_id == id) {
            Some(el)
        } else {
            self.a11y_ids.remove(&id);
            None
        }
    }
}

impl Graph<'_> {
    pub(crate) fn all(&self) -> Vec<El> {
        let mut order = Vec::new();
        let mut stack = vec![self.body];
        while let Some(el) = stack.pop() {
            let Some(data) = self.data(el) else { continue };
            if !Self::visible(data) {
                continue;
            }
            order.push(el);
            let mut children = self.children(el);
            children.reverse();
            stack.extend(children);
        }
        order
    }
}
