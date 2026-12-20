//! Geometry and tree queries over the laid-out window: bounds, maps to window
//! coordinates, content reach, layout facts, paths and visibility.
//!
//! Invariants:
//! - Everything here reads; nothing changes the graph.
//! - `bounds` and `window_map` agree: the map takes the element's own frame
//!   to where `bounds` places it, through the transforms and scrolls paint
//!   applies.

use super::*;

impl Graph<'_> {
    /// `el`'s layout rectangle, before scrolling.
    pub(super) fn layout_rect(&self, el: El) -> Option<Bounds> {
        let rect = self.tree.layout(el)?;
        Some(Bounds::new(crate::math::px(rect.x[0]), crate::math::px(rect.y[0]), crate::math::px(rect.x[1] - rect.x[0]), crate::math::px(rect.y[1] - rect.y[0])))
    }
}

impl Graph<'_> {
    /// Where `el` is drawn, in window coordinates.
    pub(crate) fn bounds(&self, el: El) -> Option<Bounds> {
        let rect = self.layout_rect(el)?;
        // Where it shows: through paint-time transforms.
        let rect = self.tree.view(el).map_or(rect, |view| frame::transform_of(view).rect(&rect));
        // Under a rotation: the bounds of its corners through the scrolls
        // and rotations around it, in order.
        if let Some(corners) = frame::shown_corners(&self.tree, el, &rect, self.scale) {
            let (x0, x1) = corners.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p.0), hi.max(p.0)));
            let (y0, y1) = corners.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)));
            return Some(Bounds::new(x0, y0, x1 - x0, y1 - y0));
        }
        let (dx, dy) = self.scroll_offset(el);
        Some(Bounds::new(rect.x - dx, rect.y - dy, rect.width, rect.height))
    }

    /// [`bounds`](Self::bounds) for many elements in a row: each ancestor's
    /// scroll offsets and whether a rotation is on its path are found once
    /// (`memo`), not again for every element below it. Run inside
    /// `frame::transforms_kept`, which does the same for transforms.
    pub(crate) fn bounds_memo(&self, el: El, memo: &mut BoundsMemo) -> Option<Bounds> {
        let rect = self.layout_rect(el)?;
        let rect = self.tree.view(el).map_or(rect, |view| frame::transform_of(view).rect(&rect));
        let fast = if self.rotated(el, memo) {
            let corners = frame::shown_corners(&self.tree, el, &rect, self.scale)?;
            let (x0, x1) = corners.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p.0), hi.max(p.0)));
            let (y0, y1) = corners.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)));
            Bounds::new(x0, y0, x1 - x0, y1 - y0)
        } else {
            let (dx, dy) = self.scrolled(el, memo);
            Bounds::new(rect.x - dx, rect.y - dy, rect.width, rect.height)
        };
        debug_assert_eq!(Some(fast), self.bounds(el), "bounds_memo differs from bounds");
        Some(fast)
    }

    /// `scroll_offset(el)`: its ancestors' scroll offsets summed, each
    /// ancestor's sum kept in `memo`.
    fn scrolled(&self, el: El, memo: &mut BoundsMemo) -> (f32, f32) {
        // Up to the nearest ancestor whose sum is known, then down.
        let mut path = Vec::new();
        let mut at = self.parent(el);
        let mut sum = (0.0, 0.0);
        while let Some(id) = at {
            if let Some(&known) = memo.scroll.get(&id) {
                sum = known;
                break;
            }
            path.push(id);
            at = self.parent(id);
        }
        // `sum` is what the topmost unknown ancestor's own offset adds to:
        // its ancestors' scrolls. Each ancestor's entry is the sum below
        // it, its own scroll included.
        for &id in path.iter().rev() {
            if let Some(scroll) = self.data(id).and_then(|data| data.scroll()) {
                sum = (sum.0 + scroll.offset.0, sum.1 + scroll.offset.1);
            }
            memo.scroll.insert(id, sum);
        }
        sum
    }

    /// Whether a rotation is on `el`'s path (`frame::rotations_of` is
    /// `Some`), each ancestor's answer kept in `memo`.
    fn rotated(&self, el: El, memo: &mut BoundsMemo) -> bool {
        if !frame::transformed() {
            return false;
        }
        let mut path = Vec::new();
        let mut at = Some(el);
        let mut on = false;
        while let Some(id) = at {
            if let Some(&known) = memo.rotated.get(&id) {
                on = known;
                break;
            }
            path.push(id);
            at = self.parent(id);
        }
        for &id in path.iter().rev() {
            on = on || frame::rotation_at(&self.tree, id, self.scale).is_some();
            memo.rotated.insert(id, on);
        }
        on
    }

    /// The map from `el`'s own frame (its box's top-left at the origin,
    /// before its own and its ancestors' paint-time transforms) to window
    /// coordinates: through its translations and scales, then the scrolls
    /// and rotations around it, in the order `bounds` applies them, so the
    /// corners of its box map to where `bounds` finds them.
    pub(crate) fn window_map(&self, el: El) -> Option<frame::Mat> {
        let rect = self.layout_rect(el)?;
        let a = self.tree.view(el).map_or(frame::Affine2::IDENTITY, frame::transform_of);
        // Own frame to shown layout coordinates.
        let shown = frame::Mat { a: a.sx, b: 0.0, c: 0.0, d: a.sy, e: a.sx * rect.x + a.tx, f: a.sy * rect.y + a.ty };
        if frame::rotations_of(&self.tree, el, self.scale).is_none() {
            let (dx, dy) = self.scroll_offset(el);
            return Some(frame::Mat::translation(-dx, -dy).then(shown));
        }
        // In device pixels, as `frame::shown_corners` maps them.
        let s = self.scale;
        let mut m = frame::Mat { a: s, b: 0.0, c: 0.0, d: s, e: 0.0, f: 0.0 }.then(shown);
        let mut at = Some(el);
        let mut first = true;
        while let Some(current) = at {
            let Some(data) = self.data(current) else { break };
            if !first {
                let (sx, sy) = frame::scroll_shift(data, s);
                m = frame::Mat::translation(-(sx as f32), -(sy as f32)).then(m);
            }
            if let Some(r) = frame::rotation_at(&self.tree, current, s) {
                m = r.then(m);
            }
            first = false;
            at = self.parent(current);
        }
        Some(frame::Mat { a: 1.0 / s, b: 0.0, c: 0.0, d: 1.0 / s, e: 0.0, f: 0.0 }.then(m))
    }
}

impl Graph<'_> {
    /// The extent of `el`'s children, for scrolling.
    pub(crate) fn content_size(&self, el: El) -> (f32, f32) {
        let Some(own) = self.layout_rect(el) else { return (0.0, 0.0) };
        let Some(data) = self.data(el) else { return (0.0, 0.0) };
        let mut right = own.right();
        let mut bottom = own.bottom();
        // The padding and border after the last child: the scrollport is
        // the padding box, so the content scrolls fully clear of the border.
        let end = (data.style.padding[1] + data.style.border[1].max(0.0), data.style.padding[2] + data.style.border[2].max(0.0));
        #[cfg(debug_assertions)]
        let (r0, b0) = (right, bottom);
        self.reach(el, end, &mut right, &mut bottom);
        #[cfg(debug_assertions)]
        {
            let (mut r1, mut b1) = (r0, b0);
            self.reach_every(el, end, &mut r1, &mut b1);
            debug_assert!((r1 - right).abs() <= 1e-3 && (b1 - bottom).abs() <= 1e-3, "a list's reach by runs is its rows': {right},{bottom} vs {r1},{b1}");
        }
        (right - own.x, bottom - own.y)
    }

    /// Widen `right` and `bottom` to what `el`'s content reaches, plus
    /// `end`: its children, and what overflows a child that does not clip
    /// (CSS's scrollable overflow counts descendants, so a row stretched to
    /// its scroller whose items run past it still scrolls). Only a child
    /// whose content overflows it (`facts().overflowing`) is looked into.
    pub(super) fn reach(&self, el: El, end: (f32, f32), right: &mut f32, bottom: &mut f32) {
        use crate::math::px;
        let into = |child: El, right: &mut f32, bottom: &mut f32| {
            let clips = self.data(child).is_none_or(|data| data.style.clip || data.scroll().is_some());
            if !clips { self.reach(child, end, right, bottom); }
        };
        // A long list's rows, by their runs' reach (`Elements::runs_reach`).
        if let Some((far, over)) = self.tree.runs_reach(el) {
            if let (Some((x, y)), Some(own)) = (far, self.tree.layout(el)) {
                *right = right.max(px(own.x[0] + x) + end.0);
                *bottom = bottom.max(px(own.y[0] + y) + end.1);
            }
            for child in over { into(child, right, bottom); }
            return;
        }
        for child in self.children(el) {
            let Some(rect) = self.tree.layout(child) else { continue };
            *right = right.max(px(rect.x[1]) + end.0);
            *bottom = bottom.max(px(rect.y[1]) + end.1);
            if self.tree.overflowing(child) != [false; 2] { into(child, right, bottom); }
        }
    }

    /// `reach` row by row, for checks.
    #[cfg(debug_assertions)]
    pub(super) fn reach_every(&self, el: El, end: (f32, f32), right: &mut f32, bottom: &mut f32) {
        for child in self.children(el) {
            let Some(rect) = self.tree.layout(child) else { continue };
            *right = right.max(crate::math::px(rect.x[1]) + end.0);
            *bottom = bottom.max(crate::math::px(rect.y[1]) + end.1);
            let clips = self.data(child).is_none_or(|data| data.style.clip || data.scroll().is_some());
            if !clips && self.tree.overflowing(child) != [false; 2] { self.reach_every(child, end, right, bottom); }
        }
    }

    /// `el`'s layout facts, packed: bit 0 overflowing across, bit 1 down,
    /// bit 2 first in its wrap line, bit 3 last, bit 4 in a wrap line; its
    /// line in the high half.
    pub(crate) fn facts_word(&self, el: El) -> u64 {
        let Some(facts) = self.tree.view(el).and_then(|view| view.facts()) else { return 0 };
        let bit = |on: bool, at: u32| u64::from(on) << at;
        bit(facts.overflowing[0], 0) | bit(facts.overflowing[1], 1) | bit(facts.first_in_line, 2) | bit(facts.last_in_line, 3) | bit(facts.line.is_some(), 4)
            | (u64::from(facts.line.unwrap_or(0)) << 32)
    }
}

impl Graph<'_> {
    /// Whether `el` paints and takes the pointer: its own `visible`
    /// setting, else its nearest ancestor's (`Style::visible`).
    pub(crate) fn shown(&self, el: El) -> bool {
        let mut at = Some(el);
        while let Some(node) = at {
            if let Some(visible) = self.data(node).and_then(|data| data.style.visible) { return visible; }
            at = self.parent(node);
        }
        true
    }

    pub(crate) fn visible(data: &Node) -> bool {
        data.style.display != Display::Hidden
    }
}

impl Graph<'_> {
    /// `el` and its ancestors as the app built them: from the top of a
    /// portal, on through the element that opened it rather than the
    /// overlay layer it draws in.
    pub(crate) fn logical_path(&self, el: El) -> Vec<El> {
        let mut path = Vec::new();
        let mut current = Some(el);
        while let Some(id) = current {
            let Some(data) = self.data(id) else { break };
            path.push(id);
            current = data.extra().and_then(|extra| extra.opened_by).or_else(|| self.parent(id));
        }
        path
    }

    /// `el` for a person reading an error: its kind, its id (else the
    /// nearest ancestor's), where it was made (when sites are recorded,
    /// [`record_sites`](crate::graph::record_sites)) and the start of its
    /// text.
    pub(crate) fn describe(&self, el: El) -> String {
        let Some(data) = self.data(el) else { return alloc::format!("a removed element ({el:?})") };
        let mut out = alloc::format!("the {:?} element", data.kind);
        match data.id() {
            Some(id) => out.push_str(&alloc::format!(" #{id}")),
            None => match self.nearest_id(el) {
                Some(id) => out.push_str(&alloc::format!(" inside #{id}")),
                None => out.push_str(" (no id above it)"),
            },
        }
        if let Some(site) = self.tools.made_at.get(&el) {
            out.push_str(&alloc::format!(" made at {}:{}:{}", site.file(), site.line(), site.column()));
        }
        let text = data.public_text();
        if !text.is_empty() {
            let start: String = text.chars().take(40).collect();
            let more = if start.len() < text.len() { "…" } else { "" };
            out.push_str(&alloc::format!(" with text {start:?}{more}"));
        }
        out
    }

    /// `el` and its ancestors, deepest first.
    pub(crate) fn path(&self, el: El) -> Vec<El> {
        let mut path = Vec::new();
        let mut current = Some(el);
        while let Some(id) = current {
            if self.data(id).is_none() {
                break;
            }
            path.push(id);
            current = self.parent(id);
        }
        path
    }

    /// Whether `ancestor` is `el` or contains it.
    pub(crate) fn contains(&self, ancestor: El, el: El) -> bool {
        self.path(el).contains(&ancestor)
    }







    /// Whether Enter (or, with `space`, Space) activates `el` as a click:
    /// buttons and items on either; links on Enter only; checkboxes,
    /// switches and radios on Space only.
    pub(crate) fn activates(&self, el: El, space: bool) -> bool {
        use crate::a11y::Role;
        let role = self.data(el).and_then(|data| data.extra()).and_then(|extra| extra.semantics.as_deref()).and_then(|semantics| semantics.role);
        match role {
            Some(Role::Button | Role::Tab | Role::MenuItem | Role::MenuItemCheckbox | Role::MenuItemRadio | Role::Option | Role::TreeItem) => true,
            Some(Role::Link) => !space,
            // Space toggles a box, a switch or a radio; Enter is the
            // form's, as a native one's (its implicit submission).
            Some(Role::Checkbox | Role::Switch | Role::Radio) => space,
            _ => false,
        }
    }


    /// The first focusable element in `el`'s subtree.
    pub(crate) fn first_focusable(&self, el: El) -> Option<El> {
        let mut stack = alloc::vec![el];
        while let Some(at) = stack.pop() {
            let data = self.data(at)?;
            if !Self::exposed(data) {
                continue;
            }
            if Self::takes_focus(data) {
                return Some(at);
            }
            stack.extend(self.reading_children(at, &[]).into_iter().rev());
        }
        None
    }
}

/// What [`Graph::bounds_memo`] keeps between elements: each ancestor's
/// scroll offsets summed (its own included) and whether a rotation is on
/// its path. Valid while layout, styles and scroll offsets hold still.
#[derive(Default)]
pub(crate) struct BoundsMemo {
    scroll: hashbrown::HashMap<El, (f32, f32)>,
    rotated: hashbrown::HashMap<El, bool>,
}
