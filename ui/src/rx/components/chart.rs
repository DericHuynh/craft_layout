mod explore;
mod series;
pub use explore::ChartWindow;
pub use series::ChartScale;
use explore::Explorer;
use series::{Plot, Series};
use super::{Ctx, View, div};
use crate::style::{StyleRefinement, Styled};
use crate::a11y::Role;
use crate::rx::Text;
use crate::style::{Color, Rgba, TextAlign};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

/// A round step for about `count` ticks over `span`: 1, 2 or 5 times a
/// power of ten.
pub(crate) fn nice_step(span: f32, count: usize) -> f32 {
    if !(span > 0.0) || count == 0 { return 1.0; }
    let raw = span / count as f32;
    let power = libm::powf(10.0, libm::floorf(libm::log10f(raw)));
    let unit = raw / power;
    // The nearest of 1, 2, 5 and 10 (d3's thresholds: their geometric
    // means), so the count comes out close to the one asked for.
    power * if unit >= libm::sqrtf(50.0) { 10.0 } else if unit >= libm::sqrtf(10.0) { 5.0 } else if unit >= libm::sqrtf(2.0) { 2.0 } else { 1.0 }
}

/// The value axis for `values`: from a round number at or below the least
/// (zero, unless all are below it) to one at or above the most, and its
/// ticks, about `count` of them.
pub(crate) fn value_axis(values: &[f32], count: usize) -> (f32, f32, Vec<f32>) {
    axis_over(values, count, true)
}

/// [`value_axis`], taking in zero only when `from_zero` (prices sit far
/// from it).
pub(crate) fn axis_over(values: &[f32], count: usize, from_zero: bool) -> (f32, f32, Vec<f32>) {
    let start = if from_zero { 0.0 } else { values.first().copied().unwrap_or(0.0) };
    let lo = values.iter().copied().fold(start, f32::min);
    let hi = values.iter().copied().fold(start, f32::max);
    let hi = if hi == lo { lo + 1.0 } else { hi };
    let step = nice_step(hi - lo, count);
    let (from, to) = (libm::floorf(lo / step) * step, libm::ceilf(hi / step) * step);
    let n = libm::roundf((to - from) / step) as usize;
    (from, to, (0..=n).map(|i| from + step * i as f32).collect())
}

/// Row `i` of `n`'s band across `width`: where it starts and how wide its
/// bar is, `gap` (a share of a band) between bars.
pub(crate) fn band(i: usize, n: usize, width: f32, gap: f32) -> (f32, f32) {
    if n == 0 { return (0.0, 0.0); }
    let step = width / n as f32;
    let bar = step * (1.0 - gap);
    (step * i as f32 + (step - bar) / 2.0, bar)
}

/// Round only the far end. A negative observation grows downward.
fn bar_path(c: &mut crate::paint::Canvas, x: f32, w: f32, base: f32, tip: f32, radius: f32) -> &mut crate::paint::Canvas {
    let height = (base - tip).abs();
    let r = radius.min(w * 0.5).min(height);
    if r <= 0.0 { return c.rect(x, base.min(tip), w, height); }
    let shoulder = if tip < base { tip + r } else { tip - r };
    c.move_to(x, base).line_to(x, shoulder)
        .quad_to(x, tip, x + r, tip).line_to(x + w - r, tip)
        .quad_to(x + w, tip, x + w, shoulder).line_to(x + w, base).close()
}

/// The exposed ends of each positive and negative stack. Zero-length
/// marks do not hide the preceding mark.
fn stack_tips(layers: &[Vec<(f32, f32)>]) -> Vec<[usize; 2]> {
    let mut tips = alloc::vec![[usize::MAX; 2]; layers.first().map_or(0, Vec::len)];
    for (series, layer) in layers.iter().enumerate() {
        for (tip, &(start, end)) in tips.iter_mut().zip(layer) {
            if start != end { tip[usize::from(end < start)] = series; }
        }
    }
    tips
}

/// How many labels to skip between those drawn, so labels about `label`
/// wide fit `width` for `n` rows.
pub(crate) fn label_every(n: usize, width: f32, label: f32) -> usize {
    if n == 0 || width <= 0.0 { return 1; }
    let fit = (width / label.max(1.0)).max(1.0) as usize;
    n.div_ceil(fit).max(1)
}

/// `value` written for the region, with the digits an `f32` has (0.1, not
/// 0.100000001).
fn number(value: f32) -> String {
    let exact: f64 = alloc::format!("{value}").parse().unwrap_or(0.0);
    crate::intl::Quantity::shortest(exact).map(crate::intl::number).unwrap_or_default()
}

/// The plot's insets inside a chart's box: the value labels on the left,
/// the row labels under it.
const LEFT: f32 = 44.0;
const BOTTOM: f32 = 22.0;
const TOP: f32 = 8.0;
const RIGHT: f32 = 8.0;
const LABEL_SIZE: f32 = 11.0;

/// What a chart is: bars, a line, or slices.
#[derive(Clone, Copy, PartialEq)]
enum Kind { Bar, Line { area: bool, dots: bool }, Pie { inner: f32 }, Candle, Radar }

type Rule<'b, T> = Box<dyn Fn(&Ctx<'b>) -> Vec<T> + 'b>;

/// A chart: [`Chart::bar`], [`Chart::line`],
///
/// Charts drawn on a canvas, after the kit's `chart`s: bars, lines (and
/// the area under them), pie and donut slices, candlesticks and radars;
/// [`Sankey`] draws flows between nodes.
///
/// Each takes its rows (following cells), a label and a value for a row,
/// and a color unless the theme's chart colors do. A bar or line chart
/// has a value axis whose ticks fall on round numbers and take in zero,
/// and a label under each row (fewer when they would crowd). The pointer
/// over a chart shows the row under it in a tooltip of real text. A chart
/// is an image to assistive technology, named by the app, its rows read as
/// its value. Focus it to inspect points with the arrows, Home and End,
/// tap to hold a value or press Escape to clear it. A live region reads
/// the point. A pie chart and named series have legends.
/// [`Chart::area`] or [`Chart::pie`].
pub struct Chart<'b, T: 'static> {
    caps: crate::rx::Capabilities<'b>,
    kind: Kind,
    rows: Rule<'b, T>,
    label: Box<dyn Fn(&Ctx<'b>, &T) -> Text + 'b>,
    value: Box<dyn Fn(&T) -> f32 + 'b>,
    primary: Option<Text>,
    extra: Vec<Series<'b, T>>,
    stacked: bool,
    bar_radius: f32,
    scale: ChartScale,
    window: Option<super::Binding<'b, ChartWindow>>,
    /// A candle's open, high, low and close.
    ohlc: Option<Box<dyn Fn(&T) -> [f32; 4] + 'b>>,
    color: Option<Box<dyn Fn(&T) -> Color + 'b>>,
    ticks: usize,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<T: 'static> Styled for Chart<'_, T> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

/// The common case: a series of `(label, value)` pairs, the label any
/// [`ItemText`](crate::rx::ItemText) (a message, a string, a number), so
/// a chart needs no closures: `Chart::bars(rows(points))`,
/// `Chart::lines(|_| vec![(1, 3.0), (2, 5.0)])`.
impl<'b, L: crate::rx::ItemText + Clone + PartialEq + 'static> Chart<'b, (L, f32)> {
    /// A bar per pair.
    pub fn bars(series: impl Fn(&Ctx<'b>) -> Vec<(L, f32)> + 'b) -> Self { Chart::new(Kind::Bar, series, |_, p: &(L, f32)| p.0.item_text(), |p| p.1) }
    /// A line through the pairs, a dot at each.
    pub fn lines(series: impl Fn(&Ctx<'b>) -> Vec<(L, f32)> + 'b) -> Self { Chart::new(Kind::Line { area: false, dots: true }, series, |_, p: &(L, f32)| p.0.item_text(), |p| p.1) }
    /// The pairs as a filled area.
    pub fn areas(series: impl Fn(&Ctx<'b>) -> Vec<(L, f32)> + 'b) -> Self { Chart::new(Kind::Line { area: true, dots: false }, series, |_, p: &(L, f32)| p.0.item_text(), |p| p.1) }
    /// A slice per pair.
    pub fn pies(series: impl Fn(&Ctx<'b>) -> Vec<(L, f32)> + 'b) -> Self { Chart::new(Kind::Pie { inner: 0.0 }, series, |_, p: &(L, f32)| p.0.item_text(), |p| p.1) }
    /// A spoke per pair.
    pub fn radars(series: impl Fn(&Ctx<'b>) -> Vec<(L, f32)> + 'b) -> Self { Chart::new(Kind::Radar, series, |_, p: &(L, f32)| p.0.item_text(), |p| p.1) }
}

impl<'b, T: Clone + PartialEq + 'static> Chart<'b, T> {
    fn new<L: Into<Text>>(kind: Kind, rows: impl Fn(&Ctx<'b>) -> Vec<T> + 'b, label: impl Fn(&Ctx<'b>, &T) -> L + 'b, value: impl Fn(&T) -> f32 + 'b) -> Self {
        Chart { caps: Default::default(), kind, primary: None, extra: Vec::new(), scale: ChartScale::Linear, stacked: false, bar_radius: 0.0, window: None, rows: Box::new(rows), label: Box::new(move |cx, t| label(cx, t).into()), value: Box::new(value), ohlc: None, color: None, ticks: 4, name: None, id: None, style: StyleRefinement::default() }
    }
    /// A bar per row.
    pub fn bar<L: Into<Text>>(rows: impl Fn(&Ctx<'b>) -> Vec<T> + 'b, label: impl Fn(&Ctx<'b>, &T) -> L + 'b, value: impl Fn(&T) -> f32 + 'b) -> Self { Chart::new(Kind::Bar, rows, label, value) }
    /// A line through the rows, a dot on each.
    pub fn line<L: Into<Text>>(rows: impl Fn(&Ctx<'b>) -> Vec<T> + 'b, label: impl Fn(&Ctx<'b>, &T) -> L + 'b, value: impl Fn(&T) -> f32 + 'b) -> Self { Chart::new(Kind::Line { area: false, dots: true }, rows, label, value) }
    /// A line with the area under it filled.
    pub fn area<L: Into<Text>>(rows: impl Fn(&Ctx<'b>) -> Vec<T> + 'b, label: impl Fn(&Ctx<'b>, &T) -> L + 'b, value: impl Fn(&T) -> f32 + 'b) -> Self { Chart::new(Kind::Line { area: true, dots: false }, rows, label, value) }
    /// A slice per row, a share of the whole; a legend under it.
    pub fn pie<L: Into<Text>>(rows: impl Fn(&Ctx<'b>) -> Vec<T> + 'b, label: impl Fn(&Ctx<'b>, &T) -> L + 'b, value: impl Fn(&T) -> f32 + 'b) -> Self { Chart::new(Kind::Pie { inner: 0.0 }, rows, label, value) }
    /// A candle per row from its open, high, low and close: a wick from low
    /// to high, a body from open to close, the theme's bullish color when
    /// it closed at or above its open and bearish below. The axis fits the
    /// prices, not zero.
    pub fn candlestick<L: Into<Text>>(rows: impl Fn(&Ctx<'b>) -> Vec<T> + 'b, label: impl Fn(&Ctx<'b>, &T) -> L + 'b, ohlc: impl Fn(&T) -> [f32; 4] + 'b) -> Self {
        let ohlc: alloc::rc::Rc<dyn Fn(&T) -> [f32; 4] + 'b> = alloc::rc::Rc::new(ohlc);
        let close = ohlc.clone();
        let mut chart = Chart::new(Kind::Candle, rows, label, move |t| close(t)[3]);
        chart.ohlc = Some(Box::new(move |t| ohlc(t)));
        chart
    }
    /// A spoke per row around a center, the rows' values joined into a
    /// shape over rings at the axis's ticks.
    pub fn radar<L: Into<Text>>(rows: impl Fn(&Ctx<'b>) -> Vec<T> + 'b, label: impl Fn(&Ctx<'b>, &T) -> L + 'b, value: impl Fn(&T) -> f32 + 'b) -> Self { Chart::new(Kind::Radar, rows, label, value) }
    /// A pie with a hole, its radius this share of the pie's (a donut).
    pub fn inner_radius(mut self, ratio: f32) -> Self { if let Kind::Pie { inner } = &mut self.kind { *inner = ratio.clamp(0.0, 0.95); } self }
    /// Round the ends of bars away from zero, in logical pixels. Defaults
    /// to square corners. Stacked bars keep square joins between series.
    pub fn bar_radius(mut self, radius: f32) -> Self { self.bar_radius = radius.max(0.0); self }
    /// Each row's color (else the theme's chart colors in turn; a line's is
    /// its first row's).
    pub fn color(mut self, f: impl Fn(&T) -> Color + 'b) -> Self { self.color = Some(Box::new(f)); self }
    /// About how many ticks the value axis has.
    pub fn ticks(mut self, count: usize) -> Self { self.ticks = count.max(1); self }
}

/// The theme's chart colors, in turn.
fn palette(i: usize) -> Color {
    let c = crate::theme::colors();
    [c.chart_2, c.chart_3, c.chart_4, c.chart_5, c.chart_1][i % 5]
}

impl<'b, T: 'static> super::Changes<'b> for Chart<'b, T> {
    type Value = ChartWindow;

    fn value_slot(&mut self) -> &mut super::Binding<'b, ChartWindow> {
        self.window.get_or_insert_with(|| super::Binding::own(ChartWindow::all()))
    }
}

capabilities!([T: Clone + PartialEq + 'static] Chart<T>, caps => );

impl<'b, T: Clone + PartialEq + 'static> crate::rx::Component<'b> for Chart<'b, T> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Chart { caps, kind, rows, label, value, ohlc, color, ticks, name, id, style, primary, extra, scale, stacked, bar_radius, window } = self;
        let root = {
            let ohlc: Option<&'b dyn Fn(&T) -> [f32; 4]> = match ohlc { Some(f) => Some(&**cx.alloc(f)), None => None };
            let label: &'b dyn Fn(&Ctx<'b>, &T) -> Text = cx.alloc(label);
            let value: &'b dyn Fn(&T) -> f32 = cx.alloc(value);
            let color: Option<&'b dyn Fn(&T) -> Color> = match color { Some(f) => Some(&**cx.alloc(f)), None => None };
            let window = window.map(|value| cx.place(value));
            let all = cx.derive(move |cx| rows(cx));
            let rows = if let Some(w) = window {
                cx.derive(move |cx| cx[all][cx[w].visible(cx[all].len())].to_vec())
            } else { all };
            let name = name.unwrap_or_else(|| Text::from(crate::strings::KitMessage::Chart));
            let extra: &'b [Series<'b, T>] = cx.alloc(extra);
            let named = (!extra.is_empty() || primary.is_some()) && matches!(kind, Kind::Bar | Kind::Line { .. });
            let first: &'b Text = cx.alloc(primary.unwrap_or_else(|| name.clone()));
            let color_of = move |i: usize, t: &T| {
                if named { palette(0) } else { color.map_or_else(|| palette(i), |f| f(t)) }
            };
            let explorer = Explorer::new(cx, window, move |cx| cx[all].len());
            let hovered = explorer.active;
            let readings = move |t: &T| {
                if !named { return number(value(t)); }
                let mut words = alloc::vec![alloc::format!("{} {}", first.words(), number(value(t)))];
                for measure in extra {
                    words.push(alloc::format!("{} {}", measure.name.words(), number((measure.value)(t))));
                }
                crate::intl::list(&words, crate::intl::ListKind::And)
            };
            let describe = move |cx: &Ctx<'b>, i: usize| {
                cx[rows].get(i).map(|t| Text::data(alloc::format!("{} {}", label(cx, t).words(), readings(t)))).unwrap_or_default()
            };
            // Its entrance: bars and lines grow from the baseline, slices
            // sweep round, over the theme's motion (none under reduced motion).
            let motion = crate::theme::theme().motion.normal;
            let appear = cx.animated_from(Some(0.0), |_| 1.0, move |_| if crate::motion::reduced_motion() { 0.0 } else { motion });
            let frame = cx.bounds_cell();
            // The plot's place within the chart's box.
            let plot = move |b: crate::paint::Bounds| (LEFT, TOP, (b.width - LEFT - RIGHT).max(0.0), (b.height - TOP - BOTTOM).max(0.0));
            let values = move |cx: &Ctx<'b>| cx[rows].iter().map(|t| value(t)).collect::<Vec<f32>>();
            // The pie's center and radius, and each slice's angles.
            let pie_geometry = move |b: crate::paint::Bounds| {
                let r = (b.width.min(b.height) / 2.0 - 4.0).max(0.0);
                (b.width / 2.0, b.height / 2.0, r)
            };
            // A radar's spokes: room around it for their labels.
            let radar_geometry = move |b: crate::paint::Bounds| {
                // Labels beside the side spokes need more room than those
                // above and below.
                let r = (b.width / 2.0 - 72.0).min(b.height / 2.0 - 22.0).max(0.0);
                (b.width / 2.0, b.height / 2.0, r)
            };
            let spoke = move |i: usize, n: usize| -core::f32::consts::FRAC_PI_2 + core::f32::consts::TAU * i as f32 / n.max(1) as f32;
            let slices = move |vals: &[f32]| {
                let total: f32 = vals.iter().map(|v| v.max(0.0)).sum();
                let mut at = -core::f32::consts::FRAC_PI_2;
                vals.iter().map(|v| { let sweep = if total > 0.0 { v.max(0.0) / total * core::f32::consts::TAU } else { 0.0 }; let s = (at, at + sweep); at += sweep; s }).collect::<Vec<_>>()
            };
            // Which row is under a point in the chart's box.
            let row_at = move |cx: &Ctx<'b>, (x, y): (f32, f32)| -> Option<usize> {
                let n = cx[rows].len();
                if n == 0 { return None; }
                let b = cx[frame];
                match kind {
                    Kind::Pie { inner } => {
                        let (cx0, cy0, r) = pie_geometry(b);
                        let (dx, dy) = (x - cx0, y - cy0);
                        let d = libm::sqrtf(dx * dx + dy * dy);
                        if d > r || d < r * inner { return None; }
                        let mut a = libm::atan2f(dy, dx);
                        if a < -core::f32::consts::FRAC_PI_2 { a += core::f32::consts::TAU; }
                        slices(&values(cx)).iter().position(|&(s, e)| a >= s && a < e)
                    }
                    Kind::Radar => {
                        // The spoke nearest the pointer's direction.
                        let (x0, y0, r) = radar_geometry(b);
                        let (dx, dy) = (x - x0, y - y0);
                        if libm::sqrtf(dx * dx + dy * dy) > r + 12.0 { return None; }
                        let a = libm::atan2f(dy, dx);
                        (0..n).min_by(|&i, &j| {
                            let off = |k: usize| { let d = crate::math::rem_euclid(a - spoke(k, n), core::f32::consts::TAU); d.min(core::f32::consts::TAU - d) };
                            off(i).total_cmp(&off(j))
                        })
                    }
                    _ => {
                        let (px, py, pw, ph) = plot(b);
                        if pw <= 0.0 || ph <= 0.0 || x < px || x > px + pw || y < py || y > py + ph { return None; }
                        Some((((x - px) / pw * n as f32) as usize).min(n - 1))
                    }
                }
            };
            let geometry = cx.derive(move |cx| {
                if matches!(kind, Kind::Radar | Kind::Pie { .. }) { return None; }
                let plot = Plot::new(&values(cx), &cx[rows], extra, stacked, scale, kind, ticks, ohlc);
                let tips = if stacked && kind == Kind::Bar && bar_radius > 0.0 { stack_tips(&plot.layers) } else { Vec::new() };
                Some((plot, tips))
            });
            let canvas = explorer.track(div().size_full().bounds(frame), row_at)
                .paint(move |cx, c, b| {
                    let theme = crate::env::get(cx, crate::env::Theme);
                    let tone = |col: Color| -> Rgba { col.resolve(&theme) };
                    let colors = crate::theme::colors();
                    let (muted, grid) = (tone(colors.muted_foreground), tone(colors.chart_grid));
                    let list = &cx[rows];
                    let hover = cx[hovered].filter(|&i| i < list.len());
                    // How far in its entrance: values drawn this share of the
                    // way from zero (the axis stays where it ends).
                    let k = cx[appear];
                    match kind {
                        Kind::Pie { inner } => {
                            let vals = values(cx);
                            let (x0, y0, r) = pie_geometry(b);
                            let start = -core::f32::consts::FRAC_PI_2;
                            for (i, &(s, e)) in slices(&vals).iter().map(|&(s, e)| (start + (s - start) * k, start + (e - start) * k)).collect::<Vec<_>>().iter().enumerate() {
                                if e - s <= 0.0 { continue; }
                                let grow = if hover == Some(i) { 3.0 } else { 0.0 };
                                let (ro, ri) = (r + grow - 3.0, (r - 3.0) * inner);
                                let point = |rad: f32, a: f32| (x0 + rad * libm::cosf(a), y0 + rad * libm::sinf(a));
                                let large = e - s > core::f32::consts::PI;
                                let (a, bb) = (point(ro, s), point(ro, e));
                                c.move_to(a.0, a.1).arc_to(ro, ro, large, true, bb.0, bb.1);
                                if ri > 0.0 { let (p, q) = (point(ri, e), point(ri, s)); c.line_to(p.0, p.1).arc_to(ri, ri, large, false, q.0, q.1); } else { c.line_to(x0, y0); }
                                c.close().fill(tone(color_of(i, &list[i])));
                            }
                        }
                        Kind::Radar => {
                            let (x0, y0, r) = radar_geometry(b);
                            let vals = values(cx);
                            let n = list.len();
                            let (_, hi, marks) = value_axis(&vals, ticks);
                            let at = |i: usize, v: f32| { let a = spoke(i, n); let d = if hi > 0.0 { v.max(0.0) / hi * r } else { 0.0 }; (x0 + d * libm::cosf(a), y0 + d * libm::sinf(a)) };
                            // Rings at the ticks, and a spoke per row.
                            for t in marks.iter().skip(1) {
                                for i in 0..n { let p = at(i, *t); if i == 0 { c.move_to(p.0, p.1); } else { c.line_to(p.0, p.1); } }
                                c.close().stroke(grid, 1.0);
                            }
                            for (i, t) in list.iter().enumerate() {
                                let end = at(i, hi);
                                c.move_to(x0, y0).line_to(end.0, end.1).stroke(grid, 1.0);
                                let a = spoke(i, n);
                                let align = if libm::cosf(a) > 0.3 { TextAlign::Left } else if libm::cosf(a) < -0.3 { TextAlign::Right } else { TextAlign::Center };
                                c.text(x0 + (r + 8.0) * libm::cosf(a), y0 + (r + 8.0) * libm::sinf(a) + 4.0, label(cx, t).words(), LABEL_SIZE, muted, align);
                            }
                            if n > 0 {
                                let col = tone(color_of(0, &list[0]));
                                for i in 0..n { let p = at(i, vals[i] * k); if i == 0 { c.move_to(p.0, p.1); } else { c.line_to(p.0, p.1); } }
                                c.close().fill(col.with_alpha(0.25));
                                for i in 0..n { let p = at(i, vals[i] * k); if i == 0 { c.move_to(p.0, p.1); } else { c.line_to(p.0, p.1); } }
                                c.close().stroke(col, 2.0);
                                for i in 0..n { let p = at(i, vals[i] * k); c.circle(p.0, p.1, if hover == Some(i) { 4.5 } else { 3.0 }).fill(col); }
                            }
                        }
                        _ => {
                            let (px, py, pw, ph) = plot(b);
                            let Some((data, tips)) = &cx[geometry] else { return; };
                            let (lo, hi, marks) = &data.axis;
                            let y = |t: f32| py + ph - (t - lo) / (hi - lo) * ph;
                            let y_of = |v: f32| y(scale.project(v).clamp(*lo, *hi));
                            if let Some(w) = window {
                                let len = cx[all].len();
                                let visible = cx[w].visible(len);
                                if let Some(range) = cx[w].selected(len) {
                                    let step = pw / visible.len() as f32;
                                    c.rect(px + (range.start - visible.start) as f32 * step, py, range.len() as f32 * step, ph)
                                        .fill(tone(colors.foreground).with_alpha(0.12));
                                }
                            }
                            for &t in marks {
                                let at = y(t);
                                c.move_to(px, at).line_to(px + pw, at).stroke(grid, 1.0);
                                let raw = scale.tick(t);
                                let v = if scale == ChartScale::SymLog { libm::roundf(raw * 10.0) / 10.0 } else { raw };
                                c.text(px - 6.0, at + 4.0, number(v), LABEL_SIZE, muted, TextAlign::Right);
                            }
                            let n = list.len();
                            let every = label_every(n, pw, 56.0);
                            for (i, t) in list.iter().enumerate() {
                                let (x, w) = band(i, n, pw, 0.3);
                                if i % every == 0 { c.text(px + x + w / 2.0, py + ph + 16.0, label(cx, t).words(), LABEL_SIZE, muted, TextAlign::Center); }
                            }
                            match kind {
                                Kind::Bar => for (series, layer) in data.layers.iter().enumerate() {
                                    for (i, &(start, end)) in layer.iter().enumerate() {
                                        let (x, width) = band(i, n, pw, 0.3);
                                        let (x, w) = if stacked { (x, width) } else {
                                            let share = width / data.layers.len() as f32;
                                            (x + series as f32 * share, share)
                                        };
                                        let (a, b) = (y_of(start * k), y_of(end * k));
                                        let col = tone(if named { series::tone(series) } else { color_of(i, &list[i]) });
                                        let radius = if tips.is_empty() || tips[i][usize::from(end < start)] == series { bar_radius } else { 0.0 };
                                        bar_path(c, px + x, w, a, b, radius).fill(if hover.is_some_and(|h| h != i) { col.with_alpha(0.6) } else { col });
                                    }
                                },
                                Kind::Line { area, dots } => for (series, layer) in data.layers.iter().enumerate() {
                                    let col = tone(if named { series::tone(series) } else { list.first().map_or_else(|| palette(0), |t| color_of(0, t)) });
                                    let point = |i: usize, base: bool| {
                                        let (x, w) = band(i, n, pw, 0.3);
                                        let (start, end) = layer[i];
                                        let baseline = y_of(0.0);
                                        let y = baseline + (y_of(if base { start } else { end }) - baseline) * k;
                                        (px + x + w / 2.0, y)
                                    };
                                    if area && n > 0 {
                                        let p = point(0, true);
                                        c.move_to(p.0, p.1);
                                        for i in 0..n { let p = point(i, false); c.line_to(p.0, p.1); }
                                        for i in (0..n).rev() { let p = point(i, true); c.line_to(p.0, p.1); }
                                        c.close().fill(col.with_alpha(0.25));
                                    }
                                    for i in 0..n { let p = point(i, false); if i == 0 { c.move_to(p.0, p.1); } else { c.line_to(p.0, p.1); } }
                                    c.stroke(col, 2.0);
                                    if series == 0 && let Some(h) = hover.filter(|&h| h < n) { let p = point(h, false); c.move_to(p.0, py).line_to(p.0, py + ph).stroke(grid, 1.0); }
                                    for i in 0..n {
                                        if dots || hover == Some(i) || n == 1 || (named && n <= 24) {
                                            series::marker(c, series, point(i, false), if hover == Some(i) { 4.5 } else { 3.0 }, col);
                                        }
                                    }
                                },
                                Kind::Candle => if let Some(f) = ohlc {
                                    let (up, down) = (tone(colors.chart_bullish), tone(colors.chart_bearish));
                                    for (i, t) in list.iter().enumerate() {
                                        let [open, high, low, close] = f(t);
                                        // A candle opens out from its middle.
                                        let mid = (high + low) / 2.0;
                                        let [open, high, low, close] = [open, high, low, close].map(|v| mid + (v - mid) * k);
                                        let (x, w) = band(i, n, pw, 0.4);
                                        let col = if close >= open { up } else { down };
                                        let col = if hover.is_some_and(|h| h != i) { col.with_alpha(0.6) } else { col };
                                        let mid = px + x + w / 2.0;
                                        c.move_to(mid, y_of(high)).line_to(mid, y_of(low)).stroke(col, 1.0);
                                        let (top, bottom) = (y_of(open.max(close)), y_of(open.min(close)));
                                        c.rect(px + x, top, w, (bottom - top).max(1.0)).fill(col);
                                    }
                                },
                                Kind::Pie { .. } | Kind::Radar => {}
                            }
                        }
                    }
                });
            // The row under the pointer, in real text near it.
            let tip_at = move |cx: &Ctx<'b>| -> (f32, f32) {
                let b = cx[frame];
                let n = cx[rows].len().max(1);
                let Some(i) = cx[hovered] else { return (0.0, 0.0) };
                match kind {
                    Kind::Pie { .. } => { let (x0, y0, _) = pie_geometry(b); (x0, y0) }
                    Kind::Radar => {
                        let (x0, y0, r) = radar_geometry(b);
                        let a = spoke(i, n);
                        (x0 + r * 0.5 * libm::cosf(a), y0 + r * 0.5 * libm::sinf(a))
                    }
                    _ => { let (px, py, pw, _) = plot(b); let (x, w) = band(i, n, pw, 0.3); (px + x + w / 2.0, py) }
                }
            };
            let tip_bounds = cx.bounds_cell();
            let surface = super::kit::<crate::looks::Surface>(&crate::looks::SurfaceKind::Tooltip);
            let tip = crate::rx::show(move |cx| cx[hovered].and_then(|i| cx[rows].get(i).cloned().map(|t| (i, t)))).then(move |row| {
                let item = row.item;
                crate::rx::row().items_center().gap_2().look(&surface).px_2().py_1().text_xs().max_w_full().bounds(tip_bounds).pointer_events_none()
                    .child(div().size_2().rounded_full().style_with(move |cx, s| { let (i, t) = &cx[item]; s.bg(color_of(*i, t)) }))
                    .child(crate::rx::text(move |cx| label(crate::rx::outer(cx), &cx[item].1)))
                    .child(div().font_semibold().child(crate::rx::text(move |cx| Text::data(readings(&cx[item].1)))))
                    .place(crate::rx::At::overlay_with(move |cx, at| {
                        let (x, y) = tip_at(crate::rx::outer(cx));
                        let (bounds, tip) = (cx[frame], cx[tip_bounds]);
                        at.left(crate::style::px((x + 8.0).min((bounds.width - tip.width).max(0.0))))
                            .top(crate::style::px(y.min((bounds.height - tip.height).max(0.0))))
                    }))
                    .into()
            });
            let summary = cx.derive(move |cx| {
                let parts: Vec<String> = (0..cx[rows].len()).map(|i| describe(cx, i).words()).collect();
                Text::data(crate::intl::list(&parts, crate::intl::ListKind::And))
            });
            let mut root = crate::rx::column().size_full().gap_2().role(Role::Image)
                .aria_label(name)
                // Browsers may ignore aria-valuetext on images. Keep the
                // native value and expose the same summary as a description.
                .aria_description_with(move |cx| cx[summary].clone())
                .aria_value_text(move |cx| cx[summary].clone())
                .child(div().w_full().min_h_0().child(canvas).child(tip).flex_1());
            if let Kind::Pie { .. } = kind {
                // The legend: a swatch and a label per slice.
                let legend = crate::rx::for_each(move |cx| cx[rows].iter().cloned().enumerate().collect::<Vec<_>>()).row(move |row| {
                    let item = row.item;
                    crate::rx::row().items_center().gap_1p5().text_xs()
                        .child(div().size_2().rounded_full().style_with(move |cx, s| { let (i, t) = &cx[item]; s.bg(color_of(*i, t)) }))
                        .child(crate::rx::text(move |cx| label(crate::rx::outer(cx), &cx[item].1))).into()
                });
                root = root.child(crate::rx::row().flex_wrap().justify_center().gap_3().child(legend));
            }
            if named {
                let mut legend = crate::rx::row().flex_wrap().justify_center().gap_3().text_xs();
                for (i, title) in core::iter::once(first).chain(extra.iter().map(|s| &s.name)).enumerate() {
                    let swatch = div().size_2().paint(move |cx, c, bounds| {
                        let theme = crate::env::get(cx, crate::env::Theme);
                        let color = series::tone(i).resolve(&theme);
                        let center = (bounds.width / 2.0, bounds.height / 2.0);
                        if kind == Kind::Bar { c.rect(0.0, 0.0, bounds.width, bounds.height).fill(color); }
                        else { series::marker(c, i, center, 4.0, color); }
                    });
                    legend = legend.child(crate::rx::row().items_center().gap_1p5()
                        .child(swatch)
                        .child(crate::rx::label(title.clone())));
                }
                root = root.child(legend);
            }
            root = caps.apply(root);
            root.id = id;
            explorer.wrap(root, describe)
        };
        super::restyle(root.into(), style)
    }
}


controls! {
    { [T: Clone + PartialEq + 'static] Chart<T> => id: id; label: name }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GPUI's `test_value_tick_positions` and
    /// `value_tick_labels_walk_the_domain_from_the_far_end`.
    #[test]
    fn ticks_fall_on_round_numbers_from_zero() {
        let (lo, hi, marks) = value_axis(&[12.0, 87.0, 45.0], 4);
        assert_eq!((lo, hi), (0.0, 100.0));
        assert_eq!(marks, [0.0, 20.0, 40.0, 60.0, 80.0, 100.0]);
        assert_eq!(nice_step(7.0, 4), 2.0);
        assert_eq!(nice_step(3000.0, 4), 1000.0);
    }

    /// GPUI's `test_y_domain_replaces_the_fit_from_zero` and
    /// `test_min_length_extends_away_from_zero`: values below zero take the
    /// axis below it.
    #[test]
    fn negative_values_take_the_axis_below_zero() {
        let (lo, hi, _) = value_axis(&[-30.0, 40.0], 4);
        assert!(lo <= -30.0 && hi >= 40.0);
        assert!(lo < 0.0 && hi > 0.0);
        let (lo, hi, _) = value_axis(&[0.0, 0.0], 4);
        assert!(hi > lo, "a flat series still has an axis");
    }

    /// GPUI's `a_band_count_keeps_each_bar_in_its_band`.
    #[test]
    fn each_bar_stays_in_its_band() {
        for i in 0..5 {
            let (x, w) = band(i, 5, 500.0, 0.3);
            assert!(x >= i as f32 * 100.0 && x + w <= (i + 1) as f32 * 100.0);
            assert_eq!(w, 70.0);
        }
    }

    #[test]
    fn bar_radius_is_opt_in_and_zero_height_stays_flat() {
        let chart = Chart::bar(|_| Vec::<u8>::new(), |_, _| Text::default(), |_| 0.0);
        assert_eq!(chart.bar_radius, 0.0);
        let chart = chart.bar_radius(-2.0);
        assert_eq!(chart.bar_radius, 0.0);
        let radius = chart.bar_radius(6.0).bar_radius;
        assert_eq!(radius, 6.0);
        for (tip, requested) in [(2.0, 0.0), (18.0, 0.0), (10.0, radius)] {
            let mut actual = crate::paint::Canvas::default();
            let mut expected = crate::paint::Canvas::default();
            bar_path(&mut actual, 3.0, 8.0, 10.0, tip, requested);
            expected.rect(3.0, tip.min(10.0), 8.0, (10.0 - tip).abs());
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn bar_radius_rounds_the_tip_and_clamps_to_width_and_height() {
        for (tip, shoulder, r) in [(2.0, 5.0, 3.0), (18.0, 15.0, 3.0),
                                   (9.0, 10.0, 1.0), (11.0, 10.0, 1.0)] {
            let mut actual = crate::paint::Canvas::default();
            let mut expected = crate::paint::Canvas::default();
            bar_path(&mut actual, 2.0, 6.0, 10.0, tip, 8.0);
            expected.move_to(2.0, 10.0).line_to(2.0, shoulder)
                .quad_to(2.0, tip, 2.0 + r, tip).line_to(8.0 - r, tip)
                .quad_to(8.0, tip, 8.0, shoulder).line_to(8.0, 10.0).close();
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn rounded_stacks_keep_the_last_nonzero_tip_on_each_side() {
        let layers = [
            alloc::vec![(0.0, 4.0), (0.0, -2.0)],
            alloc::vec![(0.0, -3.0), (0.0, 2.0)],
            alloc::vec![(4.0, 9.0), (-2.0, -3.0)],
            alloc::vec![(9.0, 9.0), (2.0, 2.0)],
        ];
        assert_eq!(stack_tips(&layers), [[2, 1], [1, 2]]);
    }

    /// GPUI's `a_label_count_spreads_labels_from_the_first_item_to_the_last`.
    #[test]
    fn labels_thin_out_to_fit() {
        assert_eq!(label_every(12, 600.0, 56.0), 2);
        assert_eq!(label_every(4, 600.0, 56.0), 1);
        assert_eq!(label_every(100, 100.0, 56.0), 100);
    }
}

/// A node of a laid-out sankey: its column, box and flow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SankeyNode { pub column: usize, pub x: f32, pub y: f32, pub height: f32, pub value: f32 }

/// A link of a laid-out sankey: where its band leaves its source (top and
/// bottom) and where it reaches its target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SankeyLink { pub from: usize, pub to: usize, pub x0: f32, pub y0: f32, pub x1: f32, pub y1: f32, pub thickness: f32 }

/// How wide a sankey's nodes are, and the gap between nodes in a column.
const NODE_WIDTH: f32 = 12.0;
const NODE_GAP: f32 = 10.0;

/// Lays out `n` nodes joined by `links` (source, target, value) in a
/// `width` by `height` box: a node's column is its longest path from a
/// node nothing flows into; its height is its flow (the larger of in and
/// out), at one scale for every column; links leave and arrive in the
/// order given.
pub(crate) fn sankey_layout(n: usize, links: &[(usize, usize, f32)], width: f32, height: f32) -> (Vec<SankeyNode>, Vec<SankeyLink>) {
    let mut column = alloc::vec![0usize; n];
    // Longest path, relaxed at most `n` times (a cycle stops there).
    for _ in 0..n {
        let mut moved = false;
        for &(a, b, _) in links { if a < n && b < n && column[b] < column[a] + 1 && column[a] + 1 < n { column[b] = column[a] + 1; moved = true; } }
        if !moved { break; }
    }
    let columns = column.iter().copied().max().map_or(1, |c| c + 1);
    let (mut into, mut out) = (alloc::vec![0.0f32; n], alloc::vec![0.0f32; n]);
    for &(a, b, v) in links { if a < n && b < n { out[a] += v.max(0.0); into[b] += v.max(0.0); } }
    let value: Vec<f32> = (0..n).map(|i| into[i].max(out[i])).collect();
    // One scale: the fullest column fills the height.
    let scale = (0..columns).map(|c| {
        let members: Vec<usize> = (0..n).filter(|&i| column[i] == c).collect();
        let total: f32 = members.iter().map(|&i| value[i]).sum();
        if total > 0.0 { (height - NODE_GAP * members.len().saturating_sub(1) as f32).max(0.0) / total } else { f32::INFINITY }
    }).fold(f32::INFINITY, f32::min);
    let scale = if scale.is_finite() { scale } else { 0.0 };
    let step = if columns > 1 { (width - NODE_WIDTH) / (columns - 1) as f32 } else { 0.0 };
    let mut nodes = alloc::vec![SankeyNode { column: 0, x: 0.0, y: 0.0, height: 0.0, value: 0.0 }; n];
    for c in 0..columns {
        let mut y = 0.0;
        for i in (0..n).filter(|&i| column[i] == c) {
            let h = value[i] * scale;
            nodes[i] = SankeyNode { column: c, x: step * c as f32, y, height: h, value: value[i] };
            y += h + NODE_GAP;
        }
    }
    let (mut left, mut arrived) = (alloc::vec![0.0f32; n], alloc::vec![0.0f32; n]);
    let mut bands = Vec::new();
    for &(a, b, v) in links {
        if a >= n || b >= n { continue; }
        let t = v.max(0.0) * scale;
        bands.push(SankeyLink { from: a, to: b, x0: nodes[a].x + NODE_WIDTH, y0: nodes[a].y + left[a], x1: nodes[b].x, y1: nodes[b].y + arrived[b], thickness: t });
        left[a] += t;
        arrived[b] += t;
    }
    (nodes, bands)
}

/// Flows between nodes, after the kit's `SankeyChart`: nodes in columns
/// (a node's column is its longest path from a source), each as tall as
/// its flow, joined by bands as thick as theirs. The pointer over a node
/// shows its name and flow; assistive technology reads the flows.
pub struct Sankey<'b, N: 'static> {
    caps: crate::rx::Capabilities<'b>,
    links: Box<dyn Fn(&Ctx<'b>) -> Vec<(N, N, f32)> + 'b>,
    label: Box<dyn Fn(&Ctx<'b>, &N) -> Text + 'b>,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<N: 'static> Styled for Sankey<'_, N> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, N: Clone + PartialEq + 'static> Sankey<'b, N> {
    /// The flows `links` gives (source, target, amount), nodes named by
    /// `label`.
    pub fn new<L: Into<Text>>(links: impl Fn(&Ctx<'b>) -> Vec<(N, N, f32)> + 'b, label: impl Fn(&Ctx<'b>, &N) -> L + 'b) -> Self {
        Sankey { caps: Default::default(), links: Box::new(links), label: Box::new(move |cx, n| label(cx, n).into()), name: None, id: None, style: StyleRefinement::default() }
    }
}

capabilities!([N: Clone + PartialEq + 'static] Sankey<N>, caps => );

impl<'b, N: Clone + PartialEq + 'static> crate::rx::Component<'b> for Sankey<'b, N> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Sankey { caps, links, label, name, id, style } = self;
        let root = {
            let label: &'b dyn Fn(&Ctx<'b>, &N) -> Text = cx.alloc(label);
            // The nodes in order of first mention, and the links by index.
            let graph = cx.derive(move |cx| {
                let given = links(cx);
                let mut nodes: Vec<N> = Vec::new();
                let index = |node: &N, nodes: &mut Vec<N>| nodes.iter().position(|x| x == node).unwrap_or_else(|| { nodes.push(node.clone()); nodes.len() - 1 });
                let joined: Vec<(usize, usize, f32)> = given.iter().map(|(a, b, v)| (index(a, &mut nodes), index(b, &mut nodes), *v)).collect();
                (nodes, joined)
            });
            let frame = cx.bounds_cell();
            let explorer = Explorer::new(cx, None, move |cx| cx[graph].0.len());
            let hovered = explorer.active;
            // The labels need room at the sides.
            let inset = 72.0;
            let layout = move |cx: &Ctx<'b>| {
                let b = cx[frame];
                let (nodes, joined) = &cx[graph];
                sankey_layout(nodes.len(), joined, (b.width - 2.0 * inset).max(0.0), (b.height - 8.0).max(0.0))
            };
            let canvas = explorer.track(div().size_full().bounds(frame), move |cx, (x, y)| {
                    let (x, y) = (x - inset, y - 4.0);
                    let (nodes, _) = layout(cx);
                    nodes.iter().position(|n| x >= n.x - 2.0 && x <= n.x + NODE_WIDTH + 2.0 && y >= n.y && y <= n.y + n.height)
                })
                .paint(move |cx, c, b| {
                    let theme = crate::env::get(cx, crate::env::Theme);
                    let tone = |col: Color| -> Rgba { col.resolve(&theme) };
                    let muted = tone(crate::theme::colors().muted_foreground);
                    let (nodes, bands) = layout(cx);
                    let names = &cx[graph].0;
                    let last = nodes.iter().map(|n| n.column).max().unwrap_or(0);
                    let hover = cx[hovered];
                    for band in &bands {
                        let col = tone(palette(band.from));
                        let lit = hover.is_none_or(|h| h == band.from || h == band.to);
                        let mid = (band.x0 + band.x1) / 2.0;
                        let (x0, x1) = (band.x0 + inset, band.x1 + inset);
                        let (m, y0, y1, t) = (mid + inset, band.y0 + 4.0, band.y1 + 4.0, band.thickness);
                        c.move_to(x0, y0).cubic_to(m, y0, m, y1, x1, y1).line_to(x1, y1 + t).cubic_to(m, y1 + t, m, y0 + t, x0, y0 + t).close()
                            .fill(col.with_alpha(if lit { 0.35 } else { 0.12 }));
                    }
                    for (i, node) in nodes.iter().enumerate() {
                        c.rect(node.x + inset, node.y + 4.0, NODE_WIDTH, node.height.max(1.0)).fill(tone(palette(i)));
                        let words = names.get(i).map(|n| label(cx, n).words()).unwrap_or_default();
                        let y = node.y + 4.0 + node.height / 2.0 + 4.0;
                        if node.column == last && last > 0 { c.text(node.x + inset + NODE_WIDTH + 6.0, y, words, LABEL_SIZE, muted, TextAlign::Left); }
                        else { c.text(node.x + inset - 6.0, y, words, LABEL_SIZE, muted, TextAlign::Right); }
                    }
                    let _ = b;
                });
            let tip_bounds = cx.bounds_cell();
            let surface = super::kit::<crate::looks::Surface>(&crate::looks::SurfaceKind::Tooltip);
            let tip = crate::rx::show(move |cx| cx[hovered].and_then(|i| cx[graph].0.get(i).cloned().map(|n| (i, n)))).then(move |row| {
                let item = row.item;
                crate::rx::row().items_center().gap_2().look(&surface).px_2().py_1().text_xs().max_w_full().bounds(tip_bounds).pointer_events_none()
                    .child(crate::rx::text(move |cx| label(crate::rx::outer(cx), &cx[item].1)))
                    .child(div().font_semibold().child(crate::rx::text(move |cx| { let i = cx[item].0; Text::data(number(layout(crate::rx::outer(cx)).0.get(i).map_or(0.0, |n| n.value))) })))
                    .place(crate::rx::At::overlay_with(move |cx, at| {
                        let i = cx[item].0;
                        let (nodes, _) = layout(crate::rx::outer(cx));
                        let n = nodes.get(i).copied().unwrap_or(SankeyNode { column: 0, x: 0.0, y: 0.0, height: 0.0, value: 0.0 });
                        let (bounds, tip) = (cx[frame], cx[tip_bounds]);
                        at.left(crate::style::px((n.x + inset + NODE_WIDTH + 6.0).min((bounds.width - tip.width).max(0.0))))
                            .top(crate::style::px(n.y.min((bounds.height - tip.height).max(0.0))))
                    }))
                    .into()
            });
            let summary = cx.derive(move |cx| {
                let (nodes, joined) = &cx[graph];
                let parts: Vec<String> = joined.iter().map(|&(a, b, v)| alloc::format!("{} → {} {}", label(cx, &nodes[a]).words(), label(cx, &nodes[b]).words(), number(v))).collect();
                Text::data(crate::intl::list(&parts, crate::intl::ListKind::And))
            });
            let mut root = div().size_full().role(Role::Image)
                .aria_label(name.unwrap_or_else(|| Text::from(crate::strings::KitMessage::Chart)))
                // Browsers may ignore aria-valuetext on images. Keep the
                // native value and expose the same summary as a description.
                .aria_description_with(move |cx| cx[summary].clone())
                .aria_value_text(move |cx| cx[summary].clone())
                .child(canvas).child(tip);
            root = caps.apply(root);
            root.id = id;
            explorer.wrap(root, move |cx, i| {
                let Some(node) = cx[graph].0.get(i) else { return Text::default() };
                let value = layout(cx).0.get(i).map_or(0.0, |n| n.value);
                Text::data(alloc::format!("{} {}", label(cx, node).words(), number(value)))
            })
        };
        super::restyle(root.into(), style)
    }
}


controls! {
    { [N: Clone + PartialEq + 'static] Sankey<N> => id: id; label: name }
}

#[cfg(test)]
mod sankey_tests {
    use super::*;

    /// GPUI's `test_sankey_chart_builder`: columns by longest path, nodes
    /// as tall as their flow at one scale, bands stacked in order.
    #[test]
    fn nodes_stand_in_columns_as_tall_as_their_flow() {
        // 0 → 1 (30), 0 → 2 (10), 1 → 2 (20): 2 is two steps from 0.
        let (nodes, bands) = sankey_layout(3, &[(0, 1, 30.0), (0, 2, 10.0), (1, 2, 20.0)], 212.0, 120.0);
        assert_eq!(nodes.iter().map(|n| n.column).collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!(nodes[0].value, 40.0);
        assert_eq!(nodes[2].value, 30.0);
        // The fullest column (40) fills the height.
        assert_eq!(nodes[0].height, 120.0);
        assert_eq!(nodes[1].height, 90.0);
        assert_eq!(nodes[2].x, 200.0, "the last column at the right");
        // Out of node 0: the first band at its top, the next under it.
        assert_eq!((bands[0].y0, bands[1].y0), (0.0, 90.0));
        assert_eq!(bands[1].thickness, 30.0);
        // Into node 2: from 0 first, then from 1.
        assert_eq!((bands[1].y1, bands[2].y1), (0.0, 30.0));
    }

    #[test]
    fn a_cycle_does_not_loop_forever() {
        let (nodes, _) = sankey_layout(2, &[(0, 1, 5.0), (1, 0, 5.0)], 100.0, 100.0);
        assert_eq!(nodes.len(), 2);
    }
}
