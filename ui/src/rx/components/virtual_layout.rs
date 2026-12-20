//! A spatial counterpart to the measured, single-column keyed list.
//! Geometry is indexed once, outside the reactive scroll calculation.
use crate::style::tailwind::{Tailwind, TailwindGrows, TailwindInsets};
use crate::{prelude::*, rx};
use alloc::{rc::Rc, vec, vec::Vec};

/// A stable key in reading order and its content-space rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    /// Zero-based logical position in reading order.
    pub index: usize,
    /// Absolute logical pixels within the full scrollable content.
    pub rect: Bounds,
}

/// A layout delegate. Return only intersecting tiles, in reading order.
/// Rebuild the delegate when the data or geometry changes.
pub trait VirtualLayout {
    /// The total number of tiles, including those currently outside the viewport.
    fn count(&self) -> usize;
    /// Full content width and height, in logical pixels.
    fn extent(&self) -> (f32, f32);
    /// Return each intersecting tile once, in reading order.
    fn visible(&self, viewport: Bounds) -> Vec<Tile>;
}

/// Two independent axes. Space use is constant, even for very large grids.
pub struct TileGrid {
    rows: usize,
    columns: usize,
    width: f32,
    height: f32,
}
impl TileGrid {
    /// Build a fixed-size grid with positive finite cell dimensions.
    /// The number of cells must fit in a usize.
    pub fn new(rows: usize, columns: usize, width: f32, height: f32) -> Self {
        assert!(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0);
        assert!(rows.checked_mul(columns).is_some());
        Self {
            rows,
            columns,
            width,
            height,
        }
    }
}

impl VirtualLayout for TileGrid {
    fn count(&self) -> usize {
        self.rows * self.columns
    }
    fn extent(&self) -> (f32, f32) {
        (
            self.width * self.columns as f32,
            self.height * self.rows as f32,
        )
    }
    fn visible(&self, v: Bounds) -> Vec<Tile> {
        let mut tiles = Vec::new();
        if v.width <= 0.0 || v.height <= 0.0 || self.count() == 0 {
            return tiles;
        }
        let x0 = (v.x / self.width) as usize;
        let y0 = (v.y / self.height) as usize;
        if x0 >= self.columns || v.x + v.width <= 0.0 {
            return tiles;
        }
        for y in y0..self.rows {
            let top = y as f32 * self.height;
            if top >= v.y + v.height {
                break;
            }
            for x in x0..self.columns {
                let left = x as f32 * self.width;
                if left >= v.x + v.width {
                    break;
                }
                tiles.push(Tile {
                    index: y * self.columns + x,
                    rect: Bounds {
                        x: left,
                        y: top,
                        width: self.width,
                        height: self.height,
                    },
                });
            }
        }
        tiles
    }
}

/// Variable-height tiles assigned to the shortest lane. Each lane's
/// monotone bottom edges support binary search at arbitrary scroll offsets.
pub struct Waterfall {
    lanes: Vec<Vec<Tile>>,
    width: f32,
    height: f32,
    count: usize,
}

impl Waterfall {
    /// Build a shortest-lane index with at least one lane and positive, finite
    /// column width and tile heights. Input order determines tile indices.
    pub fn new(columns: usize, width: f32, heights: impl IntoIterator<Item = f32>) -> Self {
        assert!(columns > 0 && width.is_finite() && width > 0.0);
        let mut lanes = vec![Vec::new(); columns];
        let mut ends = vec![0.0f32; columns];
        let mut count = 0;
        for height in heights {
            assert!(height.is_finite() && height > 0.0);
            let lane = (0..columns)
                .min_by(|&i, &j| ends[i].total_cmp(&ends[j]))
                .unwrap();
            lanes[lane].push(Tile {
                index: count,
                rect: Bounds {
                    x: lane as f32 * width,
                    y: ends[lane],
                    width,
                    height,
                },
            });
            ends[lane] += height;
            count += 1;
        }
        Self {
            lanes,
            width,
            height: ends.into_iter().fold(0.0, f32::max),
            count,
        }
    }
}

impl VirtualLayout for Waterfall {
    fn count(&self) -> usize {
        self.count
    }
    fn extent(&self) -> (f32, f32) {
        (self.width * self.lanes.len() as f32, self.height)
    }
    fn visible(&self, v: Bounds) -> Vec<Tile> {
        let mut tiles = Vec::new();
        if v.width <= 0.0 || v.height <= 0.0 {
            return tiles;
        }
        for (i, lane) in self
            .lanes
            .iter()
            .enumerate()
            .skip((v.x / self.width) as usize)
        {
            if i as f32 * self.width >= v.x + v.width {
                break;
            }
            let begin = lane.partition_point(|t| t.rect.y + t.rect.height <= v.y);
            tiles.extend(
                lane[begin..]
                    .iter()
                    .take_while(|t| t.rect.y < v.y + v.height)
                    .copied(),
            );
        }
        tiles.sort_unstable_by_key(|t| t.index);
        tiles
    }
}

/// A named, keyboard-scrollable viewport. Style it with a bounded height.
/// Pass an initial offset or share one to reveal a tile from a search.
pub fn virtual_tiles<'b>(
    cx: &mut Ui<'b>,
    label: impl Into<rx::Text>,
    layout: impl VirtualLayout + 'b,
    offset: impl IntoBinding<'b, (f32, f32)>,
    build: impl for<'c> Fn(&mut Sub<'c, 'b>, usize) -> View<'c> + 'b,
) -> Element<'b> {
    let offset = cx.bound_input(offset.into_binding());
    let size = cx.bounds_cell();
    let count = layout.count();
    let (width, height) = layout.extent();
    let layout = Rc::new(layout);
    let items = rx::for_each(move |cx| {
        let (x, y) = cx[offset];
        layout.visible(Bounds {
            x,
            y,
            width: cx[size].width,
            height: cx[size].height,
        })
    })
    .key(|t: &Tile| t.index)
    .row_element(move |r| {
        let Tile { index, rect } = r.cx[r.item];
        rx::div()
            .role(Role::ListItem)
            .aria_set_position(index + 1, count)
            .place(rx::At::overlay(move |at| {
                at.left(px(rect.x)).top(px(rect.y))
            }))
            .w(px(rect.width))
            .h(px(rect.height))
            .child(build(r.cx, index))
    });
    rx::div()
        .role(Role::List)
        .aria_label(label)
        .bounds(size)
        .scroll_both()
        .scroll_offset(offset)
        .focusable()
        .when(State::FocusVisible, |s| s.outline(2.0, colors().ring))
        .on(rx::KeyDown, move |cx, e| {
            let (x, y) = cx[offset];
            let v = cx[size];
            let (x, y) = match e.key {
                Key::Right => (x + 48.0, y),
                Key::Left => (x - 48.0, y),
                Key::Up => (x, y - 48.0),
                Key::Down => (x, y + 48.0),
                Key::PageUp => (x, y - v.height),
                Key::PageDown => (x, y + v.height),
                Key::Home => (0.0, 0.0),
                Key::End => (width, height),
                _ => return,
            };
            cx[offset] = (
                x.clamp(0.0, (width - v.width).max(0.0)),
                y.clamp(0.0, (height - v.height).max(0.0)),
            );
            e.stop_propagation();
        })
        .child(
            rx::div()
                .no_shrink()
                .w(px(width))
                .h(px(height))
                .child(items),
        )
}
