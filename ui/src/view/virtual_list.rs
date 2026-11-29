//! A scrolling list that mounts only the rows near its viewport.
//!
//! The rows to mount come from `virtual_window::window` (verified: exactly
//! the rows meeting the viewport widened by half a viewport each way).
//! Unmeasured rows take the estimated height; each mounted row is measured
//! after layout. When measured heights move the rows above the viewport,
//! `virtual_window::anchored_offset` (verified) moves the scroll offset by
//! the same amount, so the first visible row stays where the reader sees it
//! (scroll anchoring).

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::reactive::{Scope, untrack};
use crate::style::{StyleRefinement, Styled, px};
use crate::view::{Div, InteractiveElement, IntoView, ParentElement, View, div, for_each, scoped};
use crate::virtual_window::{UNIT, anchored_offset, window};
use alloc::boxed::Box;
use core::cell::RefCell;

fn units(pixels: f32) -> i64 {
    let v = crate::math::round(pixels * UNIT as f32);
    if v.is_nan() { 0 } else { (v as i64).clamp(0, 1 << 40) }
}

fn tops_of(heights: &[f32]) -> Vec<i64> {
    let mut tops = Vec::with_capacity(heights.len() + 1);
    let mut at = 0i64;
    tops.push(0);
    for &h in heights {
        at = (at + units(h)).min(1 << 50);
        tops.push(at);
    }
    tops
}

/// A vertical list of `count()` rows drawn by `row(cx, index)`, each about
/// `estimate` pixels tall, that mounts only the rows near its viewport.
/// Give it a height (or let a fixed-height parent give it one). Style it
/// and give it an id as any element.
pub fn virtual_list<'a>(
    count: impl Fn() -> usize + 'a,
    estimate: f32,
    row: impl for<'b> Fn(Scope<'b, 'a>, usize) -> View<'b> + 'a,
) -> VirtualList<'a> {
    VirtualList { container: div(), count: Box::new(count), estimate, row: Box::new(row) }
}

/// A list built by [`virtual_list`].
pub struct VirtualList<'a> {
    container: Div<'a>,
    count: Box<dyn Fn() -> usize + 'a>,
    estimate: f32,
    row: Box<dyn for<'b> Fn(Scope<'b, 'a>, usize) -> View<'b> + 'a>,
}

impl Styled for VirtualList<'_> {
    fn style(&mut self) -> &mut StyleRefinement {
        self.container.style()
    }
}

impl<'a> InteractiveElement<'a> for VirtualList<'a> {
    fn div_mut(&mut self) -> &mut Div<'a> {
        &mut self.container
    }
}

impl<'a> IntoView<'a> for VirtualList<'a> {
    fn into_view(self) -> View<'a> {
        let VirtualList { container, count, estimate, row } = self;
        scoped(move |list| {
            let cx = list;
            let handle = cx.scroll_handle();
            let heights = cx.signal_with(Vec::<f32>::new(), crate::reactive::Equals::Never);
            // Heights for the current count: measured, else the estimate.
            let sized = cx.memo(move || {
                let n = count();
                let mut h = heights.get();
                h.resize(n, estimate);
                h
            });
            let tops = cx.memo(move || sized.with(|sized| tops_of(sized)));
            // The viewport's height, from the list's own bounds (reactive:
            // they update after each layout).
            let own = cx.node_ref();
            let shown = cx.memo(move || {
                let offset = units(handle.offset().1);
                let height = units(own.get().map_or(0.0, |el| el.bounds().height));
                tops.with(|tops| window(tops, offset, height, height / 2))
            });
            // Scroll anchoring: keep the first visible row in place when
            // heights above it change.
            let previous = cx.alloc(RefCell::new(None::<Vec<i64>>));
            cx.effect(
                move || tops.get(),
                move |new, _| {
                    let old = previous.borrow_mut().replace(new.clone());
                    let Some(old) = old else { return };
                    let (offset_px, max_px) = untrack(|| {
                        (handle.offset().1, {
                            let ((_, view), (_, content)) = handle.extent();
                            (content - view).max(0.0)
                        })
                    });
                    let offset = units(offset_px);
                    let (anchor, _) = window(&old, offset, 0, 0);
                    if anchor >= new.len() || anchor >= old.len() {
                        return;
                    }
                    let max = units(max_px).max(units((new[new.len() - 1] as f32) / UNIT as f32));
                    let next = anchored_offset(&old, new, anchor, offset, max);
                    if next != offset {
                        handle.scroll_to((untrack(|| handle.offset().0), next as f32 / UNIT as f32));
                    }
                },
            );
            let row = cx.alloc(row);
            let spacer_top = move || tops.with(|t| t[shown.with(|s| s.0)]) as f32 / UNIT as f32;
            let spacer_bottom = move || tops.with(|t| t[t.len() - 1] - t[shown.with(|s| s.1)]) as f32 / UNIT as f32;
            container
                .flex()
                .flex_col()
                .overflow_y_scroll()
                .track_scroll(handle)
                .node_ref(own)
                .child(div().reactive(move |s| s.h(px(spacer_top()))))
                .child(for_each(
                    move || {
                        let (a, b) = shown.get();
                        (a..b).collect::<Vec<usize>>()
                    },
                    |index| *index,
                    move |cx, index, _| {
                        let cx = cx.nest(list);
                        let index = index.get_untracked();
                        let slot = cx.node_ref();
                        cx.effect(
                            move || slot.get().map(|el| el.bounds().height),
                            move |measured, _| {
                                if let Some(h) = *measured
                                    && h > 0.0
                                {
                                    heights.update(|heights| {
                                        if heights.len() <= index {
                                            heights.resize(index + 1, estimate);
                                        }
                                        if heights[index] != h {
                                            heights[index] = h;
                                        }
                                    });
                                }
                            },
                        );
                        div().node_ref(slot).child(row(cx, index)).into_view()
                    },
                ))
                .child(div().reactive(move |s| s.h(px(spacer_bottom()))))
                .into_view()
        })
    }
}
