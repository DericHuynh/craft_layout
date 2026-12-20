//! What elements show: text (shaped with its inherited style), images, icons
//! and canvases, and the content queries tests and accessibility read.
//!
//! Invariants:
//! - A paint input written here is noted (`note`) with the class that
//!   changed, which `invalidation::flags_for` (verified) turns into the
//!   frame's flags.
//! - A text is reshaped only when its text or its resolved style changed
//!   (`refresh_text`).
//! - An image update repaints the elements showing it and nothing else
//!   (`image_changed`).

use super::*;
use crate::held::TextContent;

impl Graph<'_> {
    pub(crate) fn set_text(&mut self, el: El, content: TextContent) {
        let (text, isolates) = content.resolve();
        self.set_isolates(el, isolates);
        let Some(data) = self.data_mut(el) else { return };
        if data.text_part.get().map_or(text.as_str().is_empty(), |part| *part.text == text) {
            return;
        }
        let change = data.text_part_mut().text.set(text);
        self.note(el, change);
        self.announce_from(el);
        self.refresh_text(el, true);
    }
    pub(crate) fn set_spans(&mut self, el: El, spans: Vec<crate::text::TextSpan>) {
        let Some(data) = self.data_mut(el) else { return };
        if data.text_spans() == &spans[..] {
            return;
        }
        data.text_part_mut().edit_rare(|rare| rare.spans = spans);
        // Shaped again (a run's weight changes its glyphs), and painted
        // again either way (its color does not).
        self.refresh_text(el, true);
        self.invalidate_with(el, crate::invalidation::flags_for(class::TEXT));
    }

    pub(crate) fn set_text_viewport(&mut self, el: El, viewport: Option<crate::text::TextViewport>) {
        let Some(data) = self.data_mut(el) else { return };
        if data.text_part.get().and_then(TextPart::viewport) == viewport.as_ref() { return; }
        data.text_part_mut().edit_rare(|rare| rare.viewport = viewport);
        self.refresh_text(el, true);
    }

    pub(crate) fn set_isolates(&mut self, el: El, isolates: Vec<(u32, u32)>) {
        let Some(data) = self.data_mut(el) else { return };
        if data.text_part.get().map_or(isolates.is_empty(), |part| part.isolates() == &isolates[..]) {
            return;
        }
        data.text_part_mut().edit_rare(|rare| rare.isolates = isolates);
        self.refresh_text(el, true);
    }

    /// A paint input of `el` changed: queue what the next frame needs for
    /// it (`invalidation::flags_for`, verified).
    pub(crate) fn note(&mut self, el: El, change: Change) {
        let flags = crate::invalidation::flags_for(change.classes());
        if flags != 0 {
            self.invalidate_with(el, flags);
        }
    }

    /// A change to `el` other than a write of its paint inputs: its
    /// creation (`class::CREATED`) or its move among its siblings
    /// (`class::ORDER`).
    pub(super) fn note_new(&mut self, el: El, classes: u32) {
        let flags = crate::invalidation::flags_for(classes);
        self.invalidate_with(el, flags);
    }
}

impl Graph<'_> {
    /// Show `image` in `el`, and repaint `el` when it updates.
    pub(crate) fn set_image(&mut self, el: El, image: Option<crate::image::ImageId>) {
        let shown = image.map(|id| (id.0, crate::image::version(id)));
        if let Some(data) = self.data_mut(el)
            && let Some(extra) = data.extra_for(shown.is_some())
        {
            let change = extra.image.set(shown);
            self.note(el, change);
        }
        for users in self.image_users.values_mut() { users.retain(|&u| u != el); }
        if let Some(id) = image { self.image_users.entry(id.0).or_default().push(el); }
    }

    /// Draw `icon` in `el`.
    pub(crate) fn set_icon(&mut self, el: El, icon: Option<IconPaint>) {
        if let Some(data) = self.data_mut(el)
            && let Some(extra) = data.extra_for(icon.is_some())
        {
            let change = extra.icon.set(icon);
            self.note(el, change);
        }
    }

    /// Draw `canvas` in `el`.
    pub(crate) fn set_canvas(&mut self, el: El, canvas: Option<Rc<Vec<CanvasOp>>>) {
        if let Some(data) = self.data_mut(el)
            && let Some(extra) = data.extra_for(canvas.is_some())
        {
            let change = extra.canvas.set(canvas);
            self.note(el, change);
        }
    }

    pub(crate) fn set_dismiss(&mut self, el: El, dismiss: Option<Held<crate::events::DismissHandler>>) {
        if let Some(data) = self.data_mut(el) {
            let registered = data.dismiss().is_some();
            if let Some(extra) = data.extra_for(dismiss.is_some()) {
                extra.dismiss = dismiss;
            }
            if !registered && self.data(el).is_some_and(|data| data.dismiss().is_some()) {
                self.overlays.dismissable.push(el);
            }
        }
    }
}

impl Graph<'_> {
    /// `el`'s own inputs to its layout parameters changed (its scroll
    /// axes, its anchor): the scene resolves them again.
    pub(super) fn refresh_params(&mut self, el: El) {
        // The scene resolves them from its own inputs (`scene::Resolved`),
        // and `take_resolved` brings them back.
        self.tree.own_changed(el);
        self.layout_dirty = true;
    }

    /// Shape a text element's text with its inherited style. Unless
    /// `changed` (the text itself changed), an unchanged style keeps the
    /// shaped block.
    pub(super) fn refresh_text(&mut self, el: El, changed: bool) {
        // Its style as the scene last resolved it; one not yet shaped is
        // shaped once it is resolved (`take_resolved`).
        let resolved = match self.data(el) {
            Some(data) if data.block().is_some() => data.text_style(),
            _ => {
                self.layout_dirty = true;
                return;
            }
        };
        self.refresh_text_with(el, resolved, resolved, changed);
    }

    /// `refresh_text` with its style resolved: `resolved`, where it was
    /// `was` when its block was last shaped.
    pub(super) fn refresh_text_with(&mut self, el: El, was: ResolvedText, resolved: ResolvedText, changed: bool) {
        let Some(data) = self.data(el) else { return };
        let format = TextFormat {
            size: resolved.size,
            weight: resolved.weight,
            italic: resolved.italic,
            tracking: resolved.tracking,
            line_height: resolved.line_height,
            rtl: data.rtl(),
            auto: data.dir_auto(),
            family: resolved.font,
            features: resolved.features,
            stretch: resolved.stretch,
        };
        let unchanged = was == resolved && data.block().is_some_and(|block| block.format == format);
        if unchanged && !changed {
            return;
        }
        let no_wrap_changed = was.no_wrap != resolved.no_wrap;
        // Its text laid out again: what reads its carets runs again.
        self.tree.touched.note(el.slot_index() as u32);
        // Shaped with the others queued, before anything reads it.
        self.text_queue.push((el, no_wrap_changed));
        self.layout_dirty = true;
        self.paint_dirty = true;
    }

    /// Shapes the text elements queued (`refresh_text_with`), with their
    /// style as it is now: the paragraphs the cache lacks together on the
    /// pool, then each element's block. Layout and paint read blocks after
    /// this (`scene::pass`, `paint_frame`, `paint`).
    pub(crate) fn flush_texts(&mut self) {
        if self.text_queue.is_empty() { return; }
        let mut queue = core::mem::take(&mut self.text_queue);
        // Each once, in the order first queued, wrapping turned if it did
        // in any.
        let mut once: Vec<(El, bool)> = Vec::with_capacity(queue.len());
        if queue.len() <= 8 {
            for (el, turned) in queue.drain(..) {
                if let Some((_, previous)) = once.iter_mut().find(|(seen, _)| *seen == el) {
                    *previous |= turned;
                } else {
                    once.push((el, turned));
                }
            }
        } else {
            let mut at: hashbrown::HashMap<El, usize> = hashbrown::HashMap::with_capacity(queue.len());
            for (el, turned) in queue.drain(..) {
                match at.get(&el) {
                    Some(&i) => once[i].1 |= turned,
                    None => { at.insert(el, once.len()); once.push((el, turned)); }
                }
            }
        }
        let mut jobs: Vec<(El, bool, String, TextFormat, bool)> = Vec::with_capacity(once.len());
        for (el, turned) in once {
            let Some(data) = self.data(el) else { continue };
            if data.kind != NodeKind::Text { continue; }
            let resolved = data.text_style();
            let format = TextFormat {
                size: resolved.size,
                weight: resolved.weight,
                italic: resolved.italic,
                tracking: resolved.tracking,
                line_height: resolved.line_height,
                rtl: data.rtl(),
                auto: data.dir_auto(),
                family: resolved.font,
                features: resolved.features,
                stretch: resolved.stretch,
            };
            let (text, plain) = match resolved.transform {
                Transform::None => (String::new(), true),
                transform => (transform_text(data.text(), transform).into(), false),
            };
            jobs.push((el, turned, text, format, plain));
        }
        // Batch misses when workers can share them. On one thread, the
        // normal layout below shapes them with the instance's cached plans.
        #[cfg(feature = "std")]
        if craft_scene::__threads() > 1 {
            let texts: Vec<(&str, TextFormat, &[(u32, u32)])> = jobs.iter().filter_map(|(el, _, text, format, plain)| {
                let data = self.tree.context(*el)?;
                if !data.text_spans().is_empty() || data.text_part.get().and_then(TextPart::viewport).is_some() { return None; }
                Some(if *plain { (data.text(), *format, data.text_part.get().map_or(&[][..], TextPart::isolates)) } else { (text.as_str(), *format, &[][..]) })
            }).collect();
            let _s = crate::stages::span("shape.prepare");
            self.win.text.prepare(&texts);
        }
        let _s = crate::stages::span("shape.apply");
        for (el, no_wrap_changed, text, format, plain) in jobs {
            let Some(data) = self.tree.context(el) else { continue };
            let viewport = data.text_part.get().and_then(TextPart::viewport);
            let block = if let Some(viewport) = viewport.filter(|_| plain && data.text_style().no_wrap && !data.text_style().fit) {
                Arc::new(self.win.text.layout_viewport(data.text(), format, data.text_spans(), viewport, data.block()))
            } else if plain {
                let isolates = data.text_part.get().map_or(&[][..], TextPart::isolates);
                self.win.text.shared(data.text(), format, isolates, data.text_spans())
            } else {
                self.win.text.shared(&text, format, &[], &[])
            };
            if let Some(data) = self.data_mut(el) {
                let part = data.text_part_mut();
                let change = part.block.set(Some(block));
                part.generation = TEXT_GENERATIONS.fetch_add(1, core::sync::atomic::Ordering::Relaxed) + 1;
                self.note(el, change);
            }
            self.tree.content_changed(el);
            if no_wrap_changed {
                self.refresh_params(el);
            }
        }
        self.text_queue = queue;
    }

    /// Brings the store's copies of resolved styles up to date with the
    /// scene's (`scene::Resolved`), for the elements whose resolved value
    /// changed: what `refresh_params` and `refresh_text` did as each edit
    /// was made, done once a pass from the family's changes.
    pub(crate) fn take_resolved(&mut self, changed: Vec<(El, scene::Resolved)>) {
        // Texts restyled are shaped together (`flush_texts`) before their
        // parameters are read again, which read their blocks.
        let mut after = Vec::with_capacity(changed.len());
        for (el, resolved) in changed {
            let Some(data) = self.data(el) else { continue };
            let text = data.kind == NodeKind::Text;
            let (was_text, was_floor) = (data.text_style(), data.floor());
            let old = data.resolved.as_ref().map(|r| r.params.clone());
            let rules = resolved.layout_rules();
            let turned = data.rtl() != (rules.dir == crate::style::Dir::Rtl);
            // Its paragraphs start choosing their own direction, or stop.
            let auto_turned = data.dir_auto() != (rules.dir_auto || rules.dir == crate::style::Dir::Auto);
            // Drawn mirrored when it turned, and its text runs the other way.
            let classes = if turned { class::INHERITED | class::LAYOUT | class::CLIP | class::RADIUS } else { 0 };
            let Some(data) = self.data_mut(el) else { continue };
            let change = data.resolved.set_as(Some(resolved.clone()), classes);
            self.note(el, change);
            if text {
                self.refresh_text_with(el, was_text, resolved.text, turned || auto_turned);
            }
            after.push((el, text && was_floor != resolved.floor, old));
        }
        self.flush_texts();
        for (el, floor_changed, old) in after {
            // Its text's min-content width changes with the same params.
            if floor_changed {
                self.tree.content_changed(el);
            }
            self.tree.params_changed(el, old.as_deref());
        }
    }
}

impl Graph<'_> {
    /// `el`'s first child that is text.
    pub(crate) fn first_text_child(&self, el: El) -> Option<El> {
        self.tree.children(el).find(|&child| self.data(child).is_some_and(|data| data.kind == NodeKind::Text))
    }

    /// Where a caret before byte `byte` of text element `el` sits: its
    /// window position and line height.
    pub(crate) fn text_caret(&self, el: El, byte: usize) -> Option<Bounds> {
        let data = self.data(el)?;
        let block = data.block()?;
        let bounds = self.bounds(el)?;
        let wrap = if data.text_style().no_wrap { None } else { Some((bounds.width, self.scale)) };
        let (x, y) = block.caret(byte, wrap, Some((bounds.width, text_align(data))));
        Some(Bounds::new(bounds.x + x, bounds.y + y, 1.0, block.format.line_height))
    }

    /// The boxes a selection of bytes `from..to` of text element `el`
    /// covers, in window coordinates (`TextBlock::selection`).
    pub(crate) fn text_selection(&self, el: El, from: usize, to: usize) -> Vec<Bounds> {
        let (Some(data), Some(bounds)) = (self.data(el), self.bounds(el)) else { return Vec::new() };
        let Some(block) = data.block() else { return Vec::new() };
        let wrap = if data.text_style().no_wrap { None } else { Some((bounds.width, self.scale)) };
        block.selection(from, to, wrap, Some((bounds.width, text_align(data)))).into_iter()
            .map(|(x, y, w, h)| Bounds::new(bounds.x + x, bounds.y + y, w, h)).collect()
    }

    /// The byte of text element `el` nearest the window point `(x, y)`.
    pub(crate) fn text_byte_at(&self, el: El, x: f32, y: f32) -> Option<usize> {
        let data = self.data(el)?;
        let block = data.block()?;
        let bounds = self.bounds(el)?;
        let wrap = if data.text_style().no_wrap { None } else { Some((bounds.width, self.scale)) };
        Some(block.byte_at(x - bounds.x, y - bounds.y, wrap, Some((bounds.width, text_align(data)))).min(data.text().len()))
    }
}

/// Where a text element's lines sit across its box, as its paint puts
/// them: 0 left, 0.5 centered, 1 right (for its left-to-right paragraphs;
/// `TextBlock` turns it for paragraphs that run the other way).
pub(crate) fn text_align(data: &Node) -> f32 {
    match super::frame::sided_align(data.text_style().align, data.rtl()) {
        crate::style::TextAlign::Left => 0.0,
        crate::style::TextAlign::Center => 0.5,
        crate::style::TextAlign::Right => 1.0,
    }
}

impl Graph<'_> {
    /// The message `el`'s content came from: its one visible text, if that
    /// was made from a message.
    pub(crate) fn content_message(&self, el: El) -> Option<crate::name::NameId> {
        let mut found = None;
        let mut texts = 0;
        let mut stack = vec![el];
        while let Some(id) = stack.pop() {
            let Some(data) = self.data(id) else { continue };
            if !Self::visible(data) {
                continue;
            }
            if data.kind == NodeKind::Text && !data.text().is_empty() {
                texts += 1;
                found = data.extra().and_then(|extra| extra.semantics.as_deref()).and_then(|s| s.label_message);
            }
            stack.extend(self.children(id));
        }
        if texts == 1 { found } else { None }
    }

    /// The text shown by `el` and its descendants, for tests and lookups.
    pub(crate) fn text_content(&self, el: El) -> String {
        let mut out = String::new();
        let mut stack = vec![el];
        while let Some(id) = stack.pop() {
            let Some(data) = self.data(id) else { continue };
            if !Self::visible(data) {
                continue;
            }
            if data.kind == NodeKind::Text && !data.text().is_empty() {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(data.text());
            }
            let mut children = self.children(id);
            children.reverse();
            stack.extend(children);
        }
        out
    }
}

impl Graph<'_> {
    /// A glyph outline in ems, for renderers.
    pub(crate) fn glyph_outline(&mut self, font: crate::text::FontKey, glyph: u32) -> Rc<[f32]> {
        self.text.outline(font, glyph)
    }
}

/// A visible text, the colors it is drawn with and on, and their WCAG
/// contrast ratio ([`crate::app::Harness::text_contrasts`]).
#[derive(Clone, Debug, PartialEq)]
pub struct TextContrast {
    /// The text.
    pub text: String,
    /// The text's color as seen (its opacity applied over the background).
    pub color: Rgba,
    /// The background color behind it.
    pub background: Rgba,
    /// The contrast ratio, from 1 to 21.
    pub ratio: f32,
    /// WCAG's large text (24 px, or 18.67 px bold): it needs 3, not 4.5.
    pub large: bool,
}

impl TextContrast {
    /// Whether it meets WCAG 2 AA: 4.5, or 3 for large text.
    pub fn meets_aa(&self) -> bool {
        self.ratio >= if self.large { 3.0 } else { 4.5 }
    }
}

pub(super) fn average(colors: impl Iterator<Item = Rgba>) -> Rgba {
    let (mut sum, mut n) = ([0.0f32; 4], 0.0f32);
    for c in colors { sum[0] += c.r; sum[1] += c.g; sum[2] += c.b; sum[3] += c.a; n += 1.0; }
    Rgba { r: sum[0] / n, g: sum[1] / n, b: sum[2] / n, a: sum[3] / n }
}

/// An image's pixels changed (`image::update`): the elements showing it
/// repaint, and nothing else does.
pub(crate) fn image_changed(image: crate::image::ImageId) {
    with(|graph| {
        let users = graph.image_users.get(&image.0).cloned().unwrap_or_default();
        for el in users { graph.set_image(el, Some(image)); }
    });
}

/// A text's size, its block and style as they are: wrapped at `wrap` or on
/// one line. What layout measures it by, on whichever thread (`apart`:
/// not through the block's kept lines, shared with other elements).
pub(crate) fn text_size_of(block: Option<&TextBlock>, style: ResolvedText, wrap: Option<craft_flat::declare::Lu>, apart: bool) -> Xy<craft_flat::declare::Lu> {
    let Some(block) = block else { return Xy::new(craft_flat::declare::Lu::ZERO, craft_flat::declare::Lu::ZERO) };
    let measure = |wrap: Option<f32>| if apart { block.measure_apart(wrap) } else { block.measure(wrap) };
    // `text_fit`: one line, as wide as the box allows, its height
    // shrunk with the font.
    if style.fit {
        let (width, height) = measure(None);
        return match wrap {
            Some(limit) if width > crate::math::px(limit) && width > 0.0 => Xy::new(limit, crate::math::lu(height * (crate::math::px(limit) / width).max(0.05))),
            _ => Xy::new(crate::math::lu(width), crate::math::lu(height)),
        };
    }
    let (width, height) = measure(wrap.map(crate::math::px));
    // A clamp shows at most its lines.
    let shown = style.shown_lines(libm::roundf(height / block.format.line_height) as usize).0;
    Xy::new(crate::math::lu(width), if shown == 0 { crate::math::lu(height) } else { crate::math::lu(shown as f32 * block.format.line_height) })
}

/// A text's min-content width, its block and style as they are: a line
/// that does not wrap stays whole, and wrapping text keeps its longest word
/// (CSS's min-content).
pub(crate) fn text_min_width_of(block: Option<&TextBlock>, style: ResolvedText, apart: bool) -> craft_flat::declare::Lu {
    let Some(block) = block else { return craft_flat::declare::Lu::ZERO };
    if style.fit {
        // A fitting text shrinks to whatever room it gets.
        craft_flat::declare::Lu::ZERO
    } else if style.no_wrap {
        crate::math::lu(if apart { block.measure_apart(None) } else { block.measure(None) }.0)
    } else {
        crate::math::lu(block.min_content_width())
    }
}
