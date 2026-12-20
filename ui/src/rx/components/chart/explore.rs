//! Shared point inspection for Cartesian, radial and flow charts.

use crate::a11y::Role;
use crate::events::Key;
use crate::rx::{self, Ctx, Element, Input, Text, Ui};
use crate::style::Styled;
use crate::style::tailwind::Tailwind;
use core::ops::Range;

/// A chart's visible rows and optional selection, in source order. Share an
/// input between the plot, navigation buttons and a companion data table.
/// Changes in the source length are clamped when computing each range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChartWindow {
    start: usize,
    count: Option<usize>,
    selection: Option<(usize, usize)>,
}

impl ChartWindow {
    /// Fit every row, including rows added later.
    pub const fn all() -> Self {
        Self {
            start: 0,
            count: None,
            selection: None,
        }
    }

    /// At most `count` consecutive rows, starting at `start` when possible.
    pub fn new(start: usize, count: usize) -> Self {
        Self {
            start,
            count: Some(count.max(1)),
            selection: None,
        }
    }

    /// The half-open range visible for a data set with `len` rows.
    pub fn visible(self, len: usize) -> Range<usize> {
        let count = self.count.unwrap_or(len).min(len);
        let start = self.start.min(len - count);
        start..start + count
    }

    /// Select two endpoints, inclusive, in either direction.
    pub fn select(&mut self, anchor: usize, to: usize) {
        self.selection = Some((anchor, to));
    }

    /// The portion of the selection still visible, in source order.
    pub fn selected(self, len: usize) -> Option<Range<usize>> {
        let (a, b) = self.selection?;
        let visible = self.visible(len);
        let range = a.min(b).max(visible.start)..a.max(b).saturating_add(1).min(visible.end);
        (!range.is_empty()).then_some(range)
    }

    /// Make the selected rows fill the plot.
    pub fn zoom_to_selection(&mut self, len: usize) {
        if let Some(range) = self.selected(len) {
            *self = Self::new(range.start, range.len());
        }
    }

    /// Move by a signed number of rows, keeping the visible count constant.
    pub fn pan(&mut self, len: usize, by: isize) {
        let visible = self.visible(len);
        self.start = visible
            .start
            .saturating_add_signed(by)
            .min(len - visible.len());
        self.selection = None;
    }

    /// Halve or double the visible count, keeping the focal row in the
    /// same relative position as far as the ends allow.
    pub fn zoom(&mut self, len: usize, focal: usize, closer: bool) {
        let old = self.visible(len);
        if old.is_empty() {
            return;
        }
        let count = if closer {
            old.len().div_ceil(2)
        } else {
            old.len().saturating_mul(2).min(len)
        };
        if count == len {
            *self = Self::all();
            return;
        }
        let focal = focal.clamp(old.start, old.end - 1);
        let offset = ((focal - old.start) as f64 + 0.5) * count as f64 / old.len() as f64;
        *self = Self::new(
            focal.saturating_sub(offset as usize).min(len - count),
            count,
        );
    }
}

#[derive(Clone, Copy)]
pub(super) struct Explorer<'b> {
    pub(super) active: Input<'b, Option<usize>>,
    pinned: Input<'b, Option<usize>>,
    window: Option<crate::rx::components::Bound<'b, ChartWindow>>,
    length: &'b dyn Fn(&Ctx<'b>) -> usize,
}

impl<'b> Explorer<'b> {
    pub(super) fn new(
        cx: &mut Ui<'b>,
        window: Option<crate::rx::components::Bound<'b, ChartWindow>>,
        length: impl Fn(&Ctx<'b>) -> usize + 'b,
    ) -> Self {
        Self {
            active: cx.input(None),
            pinned: cx.input(None),
            window,
            length: cx.alloc(length),
        }
    }

    // Hover temporarily supersedes keyboard/tap focus. A tap comes through
    // Click only after the platform has ruled out touch scrolling.
    pub(super) fn track(
        self,
        surface: Element<'b>,
        row_at: impl Fn(&Ctx<'b>, (f32, f32)) -> Option<usize> + Copy + 'b,
    ) -> Element<'b> {
        surface
            .allows_touch_pan()
            .on(rx::MouseMove, move |cx, event| {
                if event.touch {
                    return;
                }
                let at = row_at(cx, event.local).or(cx[self.pinned]);
                if cx[self.active] != at {
                    cx[self.active] = at;
                }
            })
            .on(rx::Hover, move |cx, &on| {
                if !on {
                    cx[self.active] = cx[self.pinned];
                }
            })
            .on(rx::Click, move |cx, event| {
                let at = row_at(cx, event.local);
                if let (Some(w), Some(i)) = (self.window, at) {
                    let start = cx[w].visible((self.length)(cx)).start;
                    if event.modifiers.shift {
                        let anchor = cx[w]
                            .selection
                            .map(|s| s.0)
                            .unwrap_or(start + cx[self.pinned].unwrap_or(i));
                        cx[w].select(anchor, start + i);
                    } else {
                        cx[w].selection = None;
                    }
                }
                self.pin(cx, at);
            })
    }

    fn pin(self, cx: &mut Ui<'b>, at: Option<usize>) {
        cx[self.active] = at;
        cx[self.pinned] = at;
    }

    fn visible(self, cx: &Ctx<'b>) -> Range<usize> {
        self.window
            .map(|w| cx[w])
            .unwrap_or_default()
            .visible((self.length)(cx))
    }

    pub(super) fn wrap(
        self,
        chart: Element<'b>,
        describe: impl Fn(&Ctx<'b>, usize) -> Text + 'b,
    ) -> Element<'b> {
        let image = chart
            .focusable()
            .on(rx::Focus, move |cx, &on| {
                if !on {
                    self.pin(cx, None);
                } else if crate::events::focus_is_visible() && !self.visible(cx).is_empty() {
                    self.pin(cx, Some(0));
                }
            })
            .on(rx::KeyDown, move |cx, event| {
                let m = event.modifiers;
                if m.control || m.alt || m.platform {
                    return;
                }
                let visible = self.visible(cx);
                if visible.is_empty() {
                    return;
                }
                let last = visible.len() - 1;
                let at = cx[self.active].unwrap_or(0).min(last);
                let next = match event.key {
                    Key::Left | Key::Up => at.saturating_sub(1),
                    Key::Right | Key::Down => (at + 1).min(last),
                    Key::Home => 0,
                    Key::End => last,
                    Key::Escape => {
                        if let Some(w) = self.window
                            && cx[w].selection.is_some()
                        {
                            cx[w].selection = None;
                        } else if cx[self.active].is_some() {
                            self.pin(cx, None);
                        } else {
                            return;
                        }
                        event.stop_propagation();
                        return;
                    }
                    key => {
                        let Some(w) = self.window else {
                            return;
                        };
                        let len = (self.length)(cx);
                        let focal = visible.start + at;
                        let mut window = cx[w];
                        match key {
                            Key::PageUp | Key::PageDown => {
                                let step = visible.len().div_ceil(2) as isize;
                                window.pan(len, if key == Key::PageUp { -step } else { step });
                            }
                            Key::Char('+' | '=' | '-') => {
                                window.zoom(len, focal, key != Key::Char('-'))
                            }
                            Key::Char('0') => window = ChartWindow::all(),
                            Key::Enter if window.selected(len).is_some() => {
                                window.zoom_to_selection(len)
                            }
                            _ => return,
                        }
                        cx[w] = window;
                        let range = window.visible(len);
                        let next = if matches!(key, Key::PageUp | Key::PageDown) {
                            at
                        } else {
                            focal.saturating_sub(range.start).min(range.len() - 1)
                        };
                        self.pin(cx, Some(next));
                        event.stop_propagation();
                        return;
                    }
                };
                if let Some(w) = self.window {
                    let len = (self.length)(cx);
                    if m.shift {
                        let anchor = cx[w].selection.map(|s| s.0).unwrap_or(visible.start + at);
                        cx[w].select(anchor, visible.start + next);
                    } else {
                        cx[w].selection = None;
                        // Continue inspecting into the adjacent window at its edge.
                        if at == next && matches!(event.key, Key::Left | Key::Right) {
                            let direction = if event.key == Key::Left { -1 } else { 1 };
                            cx[w].pan(len, direction);
                        }
                    }
                }
                self.pin(cx, Some(next));
                event.stop_propagation();
            });
        // A live region must be outside an image, whose descendants may
        // be treated as presentational by the platform accessibility tree.
        rx::div().size_full().child(image).child(
            rx::div()
                .role(Role::Status)
                .live()
                .visually_hidden()
                .pointer_events_none()
                .place(rx::At::overlay(|at| at))
                .child(rx::text(move |cx| {
                    let Some(i) = cx[self.pinned].filter(|&i| i < self.visible(cx).len()) else {
                        return Text::default();
                    };
                    let point = describe(cx, i);
                    if let Some(w) = self.window
                        && let Some(range) = cx[w].selected((self.length)(cx))
                    {
                        let first = self.visible(cx).start;
                        return Text::data(alloc::format!(
                            "{} – {}",
                            describe(cx, range.start - first).words(),
                            describe(cx, range.end - first - 1).words()
                        ));
                    }
                    point
                })),
        )
    }
}
