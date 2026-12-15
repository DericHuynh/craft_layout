//! The element census: how many live elements set each optional field, for
//! the storage measurements (`tests/census.rs`). It only reads.

use super::*;

/// What the live elements use (`docs/history/STORAGE.md` §6): for each optional field
/// how many elements set it, and how many distinct values the shared parts
/// take. For measuring (`tests/census.rs`).
#[doc(hidden)]
pub fn __element_census() -> Option<String> {
    with(|graph| graph.element_census())
}

impl Graph<'_> {
    pub(super) fn element_census(&self) -> String {
        use alloc::collections::{BTreeMap, BTreeSet};
        use alloc::format;
        let mut count: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut note = |field: &'static str, set: bool| if set { *count.entry(field).or_default() += 1 };
        let mut parts: BTreeMap<&'static str, BTreeSet<alloc::string::String>> = BTreeMap::new();
        let mut styles = BTreeSet::new();
        let mut kinds: BTreeMap<alloc::string::String, usize> = BTreeMap::new();
        let mut elements = 0usize;
        let mut stack = alloc::vec![self.body];
        while let Some(el) = stack.pop() {
            stack.extend(self.tree.children(el));
            let Some(node) = self.data(el) else { continue };
            elements += 1;
            *kinds.entry(format!("{:?}", node.kind)).or_default() += 1;
            styles.insert(Arc::as_ptr(&node.style) as usize);
            note("node.id", node.id.is_some());
            note("node.text_part", node.text_part.is_some());
            note("node.extra", node.extra.is_some());
            note("node.segment body", node.segment.has_body());
            note("node.segment local", node.segment.local().is_some());
            note("node.segment drawn", node.segment.drawn != IRect::default());
            note("node.child index", node.child_index().is_some());
            note("node.state", node.state != 0);
            note("node.focusable", node.focusable);
            note("node.skip_tab", node.skip_tab);
            note("node.inert", node.inert);
            note("node.effect_root", node.effect_root);
            note("node.rtl", node.rtl());
            note("node.stale", node.stale);
            note("node.below_waits", node.below_waits);
            note("node.z_children", node.z_children > 0);
            note("node.sets_text", *node.sets_text);
            if let Some(part) = node.text_part.get() {
                note("text.spans", !part.spans().is_empty());
                note("text.isolates", !part.isolates().is_empty());
                note("text.block", part.block.is_some());
            }
            if let Some(extra) = node.extra.get() {
                note("extra.handlers", extra.handlers.is_some());
                note("extra.opened_by", extra.opened_by.is_some());
                note("extra.group", extra.group.is_some());
                note("extra.peer", extra.peer.is_some());
                note("extra.container", extra.container.is_some());
                note("extra.watches_has", extra.watches_has);
                note("extra.has", extra.has != 0);
                note("extra.live", extra.live);
                note("extra.arrows", extra.arrows);
                note("extra.layers", extra.layers.is_some());
                note("extra.scroll", extra.scroll.is_some());
                note("extra.canvas", extra.canvas.is_some());
                note("extra.icon", extra.icon.is_some());
                note("extra.image", extra.image.is_some());
                note("extra.anchor", extra.anchor.is_some());
                note("extra.anchor_position", extra.anchor_position.is_some());
                note("extra.dismiss", extra.dismiss.is_some());
                note("extra.semantics", extra.semantics.is_some());
                note("extra.a11y_id", extra.a11y_id != 0);
                note("extra.concentric", extra.concentric != [0.0; 4]);
            }
            if let Some(params) = self.tree.params(el) {
                parts.entry("params (whole)").or_default().insert(format!("{params:?}"));
                parts.entry("params.rules").or_default().insert(format!("{:?}", params.rules));
                parts.entry("params.measure").or_default().insert(format!("{:?}", params.measure));
                parts.entry("params.layout").or_default().insert(format!("{:?}", params.layout));
                parts.entry("params.item").or_default().insert(format!("{:?}", params.item));
                parts.entry("params.node").or_default().insert(format!("{:?}", params.node));
            }
        }
        // How far each element is from the defaults (`docs/history/STORAGE.md`): its
        // style and params as leaves, compared one by one.
        let style_default = leaves(&format!("{:#?}", Style::default()));
        let params_default = leaves(&format!("{:#?}", craft_flat::declare::LayoutParams::DEFAULT));
        let mut deviating: BTreeMap<alloc::string::String, usize> = BTreeMap::new();
        let (mut style_off, mut params_off) = (0usize, 0usize);
        let mut stack = alloc::vec![self.body];
        while let Some(el) = stack.pop() {
            stack.extend(self.tree.children(el));
            let Some(node) = self.data(el) else { continue };
            for (path, value) in leaves(&format!("{:#?}", &*node.style)) {
                if style_default.iter().find(|(p, _)| *p == path).is_none_or(|(_, v)| *v != value) {
                    style_off += 1;
                    *deviating.entry(format!("style.{path}")).or_default() += 1;
                }
            }
            if let Some(params) = self.tree.params(el) {
                for (path, value) in leaves(&format!("{params:#?}")) {
                    if params_default.iter().find(|(p, _)| *p == path).is_none_or(|(_, v)| *v != value) {
                        params_off += 1;
                        *deviating.entry(format!("params.{path}")).or_default() += 1;
                    }
                }
            }
        }
        let mut out = format!("{elements} elements\n");
        out += &format!("  leaves: style {}, params {}; off default per element: style {:.2}, params {:.2}\n",
            style_default.len(), params_default.len(), style_off as f64 / elements.max(1) as f64, params_off as f64 / elements.max(1) as f64);
        let mut paths: alloc::vec::Vec<_> = deviating.into_iter().collect();
        paths.sort_by(|a, b| b.1.cmp(&a.1));
        for (path, n) in paths.iter().take(24) {
            out += &format!("    off default {n:>7} ({:5.1}%) {path}\n", 100.0 * *n as f64 / elements.max(1) as f64);
        }
        out += &format!("  bytes: Node {}, Extra {}, TextPart {}, tree slot {}, LayoutParams {}\n",
            core::mem::size_of::<Node>(), core::mem::size_of::<Extra>(), core::mem::size_of::<TextPart>(),
            elements::SLOT_BYTES, core::mem::size_of::<craft_flat::declare::LayoutParams>());
        out += &format!("  kinds: {kinds:?}\n");
        out += &format!("  caches: styles table {} buckets\n", self.styles.table.len());
        out += &format!("  distinct styles: {}\n", styles.len());
        for (part, values) in &parts {
            out += &format!("  distinct {part}: {}\n", values.len());
        }
        let mut fields: alloc::vec::Vec<_> = count.into_iter().collect();
        fields.sort_by(|a, b| b.1.cmp(&a.1));
        for (field, n) in fields {
            out += &format!("  {n:>7} ({:5.1}%) {field}\n", 100.0 * n as f64 / elements.max(1) as f64);
        }
        out
    }
}

/// A pretty `Debug` rendering as its leaves: each scalar's path of field
/// names and its text. For the census.
pub(super) fn leaves(pretty: &str) -> alloc::vec::Vec<(alloc::string::String, alloc::string::String)> {
    use alloc::string::String;
    let mut path: alloc::vec::Vec<String> = alloc::vec::Vec::new();
    let mut out = alloc::vec::Vec::new();
    let mut index: alloc::vec::Vec<usize> = alloc::vec::Vec::new();
    for line in pretty.lines() {
        let line = line.trim().trim_end_matches(',');
        if line.starts_with('}') || line.starts_with(']') || line.starts_with(')') {
            path.pop();
            index.pop();
            continue;
        }
        let (name, value) = match line.split_once(": ") {
            Some((name, value)) => (String::from(name), value),
            None => {
                // An item of a list or tuple: named by its position.
                let at = index.last_mut().map_or(0, |i| { *i += 1; *i - 1 });
                (alloc::format!("{at}"), line)
            }
        };
        if value.ends_with('{') || value.ends_with('[') || value.ends_with('(') {
            path.push(name);
            index.push(0);
        } else if !line.is_empty() && path.len() > 0 || !line.ends_with('{') {
            let mut full = path.iter().skip(1).cloned().collect::<alloc::vec::Vec<_>>();
            full.push(name);
            out.push((full.join("."), String::from(value)));
        }
    }
    out
}
