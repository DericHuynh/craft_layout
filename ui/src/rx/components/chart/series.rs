//! Shared Cartesian mark geometry, independent of animation and hit testing.

use super::{Chart, Kind, Text, View, axis_over, number};
use crate::rx::components::{Changes, IntoBinding, Labeled, Table};
use crate::style::px;
use alloc::{boxed::Box, vec, vec::Vec};

/// A chart's vertical scale. The symmetric log accepts zeros and negative
/// observations, using a linear region around zero.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum ChartScale {
    /// Include zero and use equal spacing between ticks.
    #[default]
    Linear,
    /// Fit to the observed range. Bars keep a zero baseline.
    Fit,
    /// Transform absolute values with log(1 + x), preserving their signs.
    SymLog,
}

impl ChartScale {
    pub(super) fn project(self, x: f32) -> f32 {
        if self == Self::SymLog {
            libm::log1pf(x.abs()).copysign(x)
        } else {
            x
        }
    }

    pub(super) fn tick(self, value: f32) -> f32 {
        if self == Self::SymLog {
            libm::expm1f(value.abs()).copysign(value)
        } else {
            value
        }
    }
}

pub(super) struct Series<'b, T> {
    pub(super) name: Text,
    pub(super) value: Box<dyn Fn(&T) -> f32 + 'b>,
}

impl<'b, T: Clone + PartialEq + 'static> Chart<'b, T> {
    /// Name the first series for the legend, value readout and data table.
    pub fn series_label(mut self, name: impl Into<Text>) -> Self {
        self.primary = Some(name.into());
        self
    }

    /// Plot another measure of each row, on the same axis. Supported by
    /// bars, lines and areas. The theme supplies a color per series.
    pub fn series(mut self, name: impl Into<Text>, value: impl Fn(&T) -> f32 + 'b) -> Self {
        assert!(
            matches!(self.kind, Kind::Bar | Kind::Line { .. }),
            "series require bars, lines or areas"
        );
        self.extra.push(Series {
            name: name.into(),
            value: Box::new(value),
        });
        self
    }

    /// Stack each positive measure above zero and each negative measure
    /// below zero. Unstacked bars are grouped side by side.
    pub fn stacked(mut self) -> Self {
        self.stacked = true;
        self
    }

    /// The value axis for bars, lines, areas and candlesticks.
    pub fn scale(mut self, scale: ChartScale) -> Self {
        self.scale = scale;
        self
    }

    /// Restrict the chart to a shared range. Shift + arrows select a
    /// range, Enter zooms to it, + / - zoom around the active row,
    /// Page Up / Page Down pan, and 0 resets the range.
    pub fn window(self, window: impl IntoBinding<'b, super::ChartWindow>) -> Self {
        self.with_value(window)
    }

    /// Show the same observations in a windowed, keyboard-accessible
    /// table, with the category as the row header. Use the same chart
    /// builder for both views to share its source, measures and range.
    pub fn data_table(self, category: impl Into<Text>) -> View<'b> {
        let category = category.into();
        crate::rx::view(move |cx| {
            let Self {
                rows,
                window,
                label,
                name,
                primary,
                value,
                extra,
                id,
                style,
                ..
            } = self;
            let window = window.map(|value| cx.place(value));
            let data = cx.keyed::<usize, T>();
            let mut previous = 0;
            cx.effect(
                move |cx| {
                    let mut items = rows(cx);
                    if let Some(w) = window {
                        let visible = cx[w].visible(items.len());
                        items.truncate(visible.end);
                        items.drain(..visible.start);
                    }
                    items
                },
                move |cx, items| {
                    for key in items.len()..previous {
                        cx.remove(data, &key);
                    }
                    previous = items.len();
                    for (i, item) in items.into_iter().enumerate() {
                        if cx.get(data, &i) != Some(&item) {
                            cx.insert(data, i, item);
                        }
                    }
                },
            );
            let name = name.unwrap_or_else(|| Text::from(crate::strings::KitMessage::Chart));
            let mut table = Table::new(data).label(name.clone()).column(|c| {
                c.text(category, label)
                    .width(px(84.0))
                    .flex(1.0)
                    .row_header()
            });
            for Series { name, value } in core::iter::once(Series {
                name: primary.unwrap_or(name),
                value,
            })
            .chain(extra)
            {
                table = table.column(|c| {
                    c.text(name, move |_, row| Text::data(number(value(row))))
                        .width(px(90.0))
                        .flex(1.0)
                });
            }
            *super::super::Control::id_slot(&mut table) = id;
            super::super::restyle(table.into(), style)
        })
    }
}

#[derive(PartialEq)]
pub(super) struct Plot {
    /// Each series' extents per category. Unstacked marks start at zero.
    pub(super) layers: Vec<Vec<(f32, f32)>>,
    pub(super) axis: (f32, f32, Vec<f32>),
}

impl Plot {
    pub(super) fn new<T>(
        vals: &[f32],
        rows: &[T],
        extra: &[Series<'_, T>],
        stacked: bool,
        scale: ChartScale,
        kind: Kind,
        ticks: usize,
        ohlc: Option<&dyn Fn(&T) -> [f32; 4]>,
    ) -> Self {
        let mut spread = Vec::new();
        let mut sums = vec![[0.0; 2]; rows.len()];
        let mut layers = Vec::new();
        for s in 0..=extra.len() {
            let mut marks = Vec::with_capacity(rows.len());
            for (i, row) in rows.iter().enumerate() {
                let v = if s == 0 {
                    vals[i]
                } else {
                    (extra[s - 1].value)(row)
                };
                let sum = &mut sums[i][usize::from(v < 0.0)];
                let base = if stacked { *sum } else { 0.0 };
                *sum = base + v;
                marks.push((base, *sum));
                if let Some(ohlc) = ohlc {
                    let [_, high, low, _] = ohlc(row);
                    spread.extend([scale.project(high), scale.project(low)]);
                } else {
                    spread.push(scale.project(*sum));
                }
            }
            layers.push(marks);
        }
        let from_zero =
            kind == Kind::Bar || stacked || (kind != Kind::Candle && scale != ChartScale::Fit);
        Self {
            layers,
            axis: axis_over(&spread, ticks, from_zero),
        }
    }
}

/// Alternate across the theme's ramp so neighboring measures are distinct.
pub(super) fn tone(i: usize) -> crate::style::Color {
    super::palette([0, 3, 1, 4, 2][i % 5])
}

/// Point shapes are redundant with color. Use the same geometry in the key.
pub(super) fn marker(
    canvas: &mut crate::paint::Canvas,
    series: usize,
    (x, y): (f32, f32),
    r: f32,
    color: crate::style::Rgba,
) {
    match series % 5 {
        0 => canvas.circle(x, y, r).fill(color),
        1 => canvas.rect(x - r, y - r, 2.0 * r, 2.0 * r).fill(color),
        2 => canvas
            .move_to(x, y - r)
            .line_to(x + r, y)
            .line_to(x, y + r)
            .line_to(x - r, y)
            .close()
            .fill(color),
        3 => canvas
            .move_to(x, y - r)
            .line_to(x + r, y + r)
            .line_to(x - r, y + r)
            .close()
            .fill(color),
        _ => canvas.circle(x, y, r - 1.0).stroke(color, 2.0),
    };
}
