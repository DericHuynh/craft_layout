//! Column preferences and exports for [`super::Table`]. Preferences may be
//! user-controlled. Keep the export schema and its authorization separate.

use crate::rx::{Ctx, Shown, Text, access::Decision};
use crate::style::tailwind::{Tailwind, TailwindGrows};
use alloc::{boxed::Box, collections::BTreeSet, string::String, vec::Vec};
use core::fmt::Write;

/// Logical placement. Start is the right edge in a right-to-left table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ColumnPin {
    /// Keep at the leading edge.
    Start,
    /// Scroll with the content.
    #[default]
    Free,
    /// Keep at the trailing edge.
    End,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Preference {
    id: String,
    pin: ColumnPin,
    hidden: bool,
    // Positive finite widths sort identically as floats and as bits.
    width: Option<u32>,
}

/// Stable, language-independent column IDs and presentation preferences.
/// Apply a snapshot with [`super::Table::column_layout`]. When using
/// [`crate::rx::dynamic`], keep the sort and selection in the outer scope.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ColumnLayout(Vec<Preference>);

impl ColumnLayout {
    /// Initial order. Duplicate IDs are ignored.
    pub fn new(ids: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let mut result = Self::default();
        let mut seen = BTreeSet::new();
        for id in ids {
            let id = id.into();
            if seen.insert(id.clone()) {
                result.0.push(Preference {
                    id,
                    pin: ColumnPin::Free,
                    hidden: false,
                    width: None,
                });
            }
        }
        result
    }

    /// The stored order, including hidden columns. Pinned groups keep
    /// this relative order when displayed.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|p| p.id.as_str())
    }

    /// Change the column's index in the stored order.
    pub fn move_to(&mut self, id: &str, index: usize) {
        if let Some(from) = self.0.iter().position(|p| p.id == id) {
            let pref = self.0.remove(from);
            self.0.insert(index.min(self.0.len()), pref);
        }
    }

    /// Change the column's logical edge.
    pub fn pin(&mut self, id: &str, edge: ColumnPin) {
        if let Some(pref) = self.0.iter_mut().find(|p| p.id == id) {
            pref.pin = edge;
        }
    }

    /// Its logical edge.
    pub fn pinned(&self, id: &str) -> ColumnPin {
        self.0
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.pin)
            .unwrap_or_default()
    }

    /// Hide or show a known column without losing its position or width.
    pub fn set_visible(&mut self, id: &str, visible: bool) {
        if let Some(pref) = self.0.iter_mut().find(|p| p.id == id) {
            pref.hidden = !visible;
        }
    }

    /// New columns are shown by default.
    pub fn visible(&self, id: &str) -> bool {
        !self.0.iter().any(|p| p.id == id && p.hidden)
    }

    /// Save a resized width in logical pixels. The table applies its own
    /// limits too, in case the schema changes between sessions.
    pub fn resize(&mut self, id: &str, pixels: f32) {
        if let Some(pref) = self.0.iter_mut().find(|p| p.id == id)
            && pixels.is_finite()
            && (1.0..=1_000_000.0).contains(&pixels)
        {
            pref.width = Some(pixels.to_bits());
        }
    }

    /// The saved width, if any.
    pub fn width(&self, id: &str) -> Option<f32> {
        self.0
            .iter()
            .find(|p| p.id == id)?
            .width
            .map(f32::from_bits)
    }

    pub(super) fn position(&self, id: &str) -> (ColumnPin, usize) {
        let rank = self.0.iter().position(|p| p.id == id).unwrap_or(usize::MAX);
        (self.pinned(id), rank)
    }

    /// Save in a versioned format. IDs are byte-length-prefixed, so
    /// arbitrary Unicode and delimiters round trip without escaping.
    pub fn encode(&self) -> String {
        let mut result = String::from("grid1;");
        for p in &self.0 {
            let edge = match p.pin {
                ColumnPin::Start => 's',
                ColumnPin::Free => 'f',
                ColumnPin::End => 'e',
            };
            let _ = write!(
                result,
                "{}:{}{}{}{};",
                p.id.len(),
                p.id,
                edge,
                u8::from(p.hidden),
                p.width.unwrap_or(0)
            );
        }
        result
    }

    /// Restore preferences. Reject a corrupt or future format as a unit.
    pub fn decode(input: &str) -> Option<Self> {
        let mut rest = input.strip_prefix("grid1;")?;
        let mut seen = BTreeSet::new();
        let mut prefs = Vec::new();
        while !rest.is_empty() {
            let (length, data) = rest.split_once(':')?;
            let (id, fields) = data.split_at_checked(length.parse().ok()?)?;
            if !seen.insert(id) {
                return None;
            }
            let (values, tail) = fields.split_once(';')?;
            let pin = match values.as_bytes().first()? {
                b's' => ColumnPin::Start,
                b'f' => ColumnPin::Free,
                b'e' => ColumnPin::End,
                _ => return None,
            };
            let hidden = match values.as_bytes().get(1)? {
                b'0' => false,
                b'1' => true,
                _ => return None,
            };
            let width = values.get(2..)?.parse::<u32>().ok()?;
            if width != 0 && !(1.0..=1_000_000.0).contains(&f32::from_bits(width)) {
                return None;
            }
            prefs.push(Preference {
                id: id.into(),
                pin,
                hidden,
                width: (width != 0).then_some(width),
            });
            rest = tail;
        }
        Some(Self(prefs))
    }
}

/// How to handle a paged or partially loaded collection.
#[derive(Clone, Copy, Debug)]
pub enum ExportPolicy {
    /// Export only the matching records in memory.
    Loaded,
    /// Abort unless exactly this many matching records are present.
    /// For a selected export pass the expected count after filtering.
    Require(usize),
}

/// No CSV is returned on error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportError {
    /// No authorized fields were selected.
    NoFields,
    /// The requested data is incomplete or has changed since the count.
    Incomplete {
        /// Expected matching records.
        expected: usize,
        /// Available matching records.
        loaded: usize,
    },
}

struct ExportField<'a, V> {
    id: String,
    heading: Text,
    read: Box<dyn Fn(&V) -> String + 'a>,
}

/// Explicit export schema for a table's source. Reads records, including
/// offscreen ones, without mounting views. Supply a filtered or ordered
/// [`Shown`] for the desired row policy and order. Only export rows already
/// accessible to the user. Enforce data access at the server as well.
pub struct GridExport<'a, V> {
    fields: Vec<ExportField<'a, V>>,
}

impl<'a, V: 'static> GridExport<'a, V> {
    /// An empty schema. No fields are exported implicitly.
    pub fn new() -> Self {
        Self { fields: Vec::new() }
    }

    /// Add one named field. A denied field never runs its accessor.
    pub fn field(
        mut self,
        id: impl Into<String>,
        heading: impl Into<Text>,
        read: impl Fn(&V) -> String + 'a,
    ) -> Self {
        self.fields.push(ExportField {
            id: id.into(),
            heading: heading.into(),
            read: Box::new(read),
        });
        self
    }

    /// UTF-8 CSV with localized headings, quoted fields, doubled quotes
    /// and CRLF records. Formula-like values are prefixed with an apostrophe.
    /// With a selection, export its intersection with the supplied rows.
    /// Authorization is evaluated afresh, independently of saved preferences.
    /// Only [`Decision::Allowed`] fields are included. The caller can
    /// also return a typed permission result from [`crate::rx::access::permission`].
    pub fn csv<'b, K: Ord + Clone + 'static, D: Into<Decision>>(
        &self,
        cx: &Ctx<'b>,
        rows: impl Shown<'b, K, V>,
        selected: Option<&[K]>,
        policy: ExportPolicy,
        mut decide: impl FnMut(&str) -> D,
    ) -> Result<String, ExportError> {
        let fields: Vec<_> = self
            .fields
            .iter()
            .filter(|field| decide(&field.id).into().allows())
            .collect();
        if fields.is_empty() {
            return Err(ExportError::NoFields);
        }
        let selected = selected.map(|keys| keys.iter().collect::<BTreeSet<_>>());
        let source = rows.source();
        let records: Vec<_> = rows
            .keys(cx)
            .into_iter()
            .filter(|k| selected.as_ref().is_none_or(|keys| keys.contains(k)))
            .filter_map(|k| cx.get(source, &k))
            .collect();
        if let ExportPolicy::Require(expected) = policy
            && records.len() != expected
        {
            return Err(ExportError::Incomplete {
                expected,
                loaded: records.len(),
            });
        }
        let mut result = String::new();
        csv_row(&mut result, fields.iter().map(|f| f.heading.words()));
        for v in records {
            csv_row(&mut result, fields.iter().map(|f| (f.read)(v)));
        }
        Ok(result)
    }
}

impl<V: 'static> Default for GridExport<'_, V> {
    fn default() -> Self {
        Self::new()
    }
}

fn csv_row(out: &mut String, fields: impl Iterator<Item = String>) {
    for (i, field) in fields.enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('"');
        if field
            .trim_start()
            .starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠'])
            || field.starts_with(['\r', '\n', '\t'])
        {
            out.push('\'');
        }
        for c in field.chars() {
            if c == '"' {
                out.push('"');
            }
            out.push(c);
        }
        out.push('"');
    }
    out.push_str("\r\n");
}

/// Labels and validation shared by a column of [`super::Editable`] controls.
pub struct GridEdit<'a> {
    pub(super) display: Option<alloc::rc::Rc<dyn Fn(&str) -> Text + 'a>>,
    pub(super) save: Text,
    pub(super) cancel: Text,
    pub(super) validate: Box<dyn Fn(&str) -> Result<(), Text> + 'a>,
}

impl<'a> GridEdit<'a> {
    /// Start with localized action labels.
    pub fn new(save: impl Into<Text>, cancel: impl Into<Text>) -> Self {
        Self {
            display: None,
            save: save.into(),
            cancel: cancel.into(),
            validate: Box::new(|_| Ok(())),
        }
    }

    /// Present a formatted value while the editor is closed.
    pub fn display_with(mut self, format: impl Fn(&str) -> Text + 'a) -> Self {
        self.display = Some(alloc::rc::Rc::new(format));
        self
    }

    /// A failed validation keeps focus in the field and announces its error.
    pub fn validate(mut self, check: impl Fn(&str) -> Result<(), Text> + 'a) -> Self {
        self.validate = Box::new(check);
        self
    }
}

// The existing table owns vertical windowing. A single horizontal scroll
// port moves the header and all rows together: one around the table where
// cells are frozen, else the table itself, so nothing is added to one whose
// columns fit. Only frozen cells subscribe to the translation that keeps
// them at their logical edge.
use crate::{
    rx::{Derived, Element, Input, Ui},
    style::{Dir, Styled, px},
};

#[derive(Clone, Copy)]
pub(super) struct Horizontal<'b> {
    rtl: bool,
    /// Whether cells are frozen: the table has a layout.
    frozen: bool,
    offset: Input<'b, (f32, f32)>,
    widths: Input<'b, Vec<f32>>,
    size: Derived<'b, crate::paint::Bounds>,
    /// How far it scrolls, as laid out: what a border takes counts too.
    range: Derived<'b, (f32, f32)>,
    frame: Derived<'b, Frame>,
}

#[derive(Clone, Copy, PartialEq)]
struct Frame {
    lead: f32,
    total: f32,
    start: f32,
    end: f32,
    port: f32,
}

impl Frame {
    fn pinned(self) -> bool {
        self.port >= self.start + self.end + 40.0
    }
}

impl<'b> Horizontal<'b> {
    pub(super) fn new(
        cx: &mut Ui<'b>,
        rtl: bool,
        widths: Input<'b, Vec<f32>>,
        pins: &'b [ColumnPin],
        frozen: bool,
        lead_width: impl Fn(&Ctx<'b>) -> f32 + 'b,
    ) -> Self {
        let size = cx.bounds_cell();
        let range = cx.scroll_range_cell();
        let offset = cx.input((0.0, 0.0));
        let frame = cx.derive(move |cx| {
            let lead = lead_width(cx);
            let mut f = Frame {
                lead,
                total: lead,
                start: if frozen { lead } else { 0.0 },
                end: 0.0,
                port: cx[size].width,
            };
            for (&width, pin) in cx[widths].iter().zip(pins) {
                f.total += width;
                match pin {
                    ColumnPin::Start => f.start += width,
                    ColumnPin::End => f.end += width,
                    ColumnPin::Free => (),
                }
            }
            f
        });
        // Scroll offsets are physical. Preserve distance from the logical
        // start when an RTL viewport is initialized or resized.
        if rtl {
            let previous = core::cell::Cell::new(0.0);
            cx.effect(
                move |cx| cx[range].0,
                move |cx, range| {
                    let from_start = previous.replace(range) - cx[offset].0;
                    cx[offset].0 = (range - from_start).clamp(0.0, range);
                },
            );
        }
        Self {
            rtl,
            frozen,
            offset,
            widths,
            size,
            range,
            frame,
        }
    }

    /// The table, scrolling: in a port of its own, all of it, or itself,
    /// the parts of it that [`span`](Self::span) the columns.
    pub(super) fn port(self, root: Element<'b>) -> Element<'b> {
        let scrolls = move |port: Element<'b>| {
            port.scroll_x()
                .scroll_offset(self.offset)
                .scroll_range(self.range)
                .bounds(self.size)
        };
        if self.frozen {
            let content = root
                .dir(if self.rtl { Dir::Rtl } else { Dir::Ltr })
                .flex_shrink_0()
                .style_with(move |cx, s| s.min_w(px(cx[self.frame].total)));
            return scrolls(crate::rx::div().size_full().dir(Dir::Ltr)).child(content);
        }
        let root = scrolls(root);
        if !self.rtl {
            return root;
        }
        // What runs past an edge is scrolled to at the right one alone.
        root.style_with(move |cx, s| {
            let f = cx[self.frame];
            if f.port > 0.0 && f.total > f.port { s.dir(Dir::Ltr) } else { s }
        })
    }

    /// A part of the table that is as wide as the columns, at least.
    pub(super) fn span(self, part: Element<'b>) -> Element<'b> {
        if self.frozen {
            return part;
        }
        self.directed(part)
            .style_with(move |cx, s| s.min_w(px(cx[self.frame].total)))
    }

    /// A part of the table that keeps its place as the columns scroll.
    pub(super) fn stay<'c>(self, part: Element<'c>) -> Element<'c>
    where
        'b: 'c,
    {
        if self.frozen {
            return part;
        }
        self.directed(part)
            .style_with(move |cx, s| match cx[self.offset].0 {
                0.0 => s,
                x => s.translate_x(x),
            })
    }

    fn directed<'c>(self, part: Element<'c>) -> Element<'c> {
        if self.rtl { part.dir(Dir::Rtl) } else { part }
    }

    pub(super) fn freeze<'c>(self, cell: Element<'c>, pin: ColumnPin) -> Element<'c>
    where
        'b: 'c,
    {
        if !self.frozen || pin == ColumnPin::Free {
            return cell;
        }
        let left = (pin == ColumnPin::Start) != self.rtl;
        cell.z_order(1)
            .bg(crate::theme::colors().background)
            .style_with(move |cx, s| {
                let frame = cx[self.frame];
                if !frame.pinned() {
                    return s;
                }
                let x = cx[self.offset].0;
                s.translate_x(if left { x } else { x - cx[self.range].0 })
            })
    }

    pub(super) fn reveal(self, cx: &mut Ctx<'b>, index: usize, pin: ColumnPin) {
        let (f, range) = (cx[self.frame], cx[self.range].0);
        if range <= 0.0 || f.pinned() && pin != ColumnPin::Free {
            return;
        }
        let port = f.total - range;
        let (start, end) = if f.pinned() {
            (f.start, f.end)
        } else {
            (0.0, 0.0)
        };
        let x = if self.rtl {
            range - cx[self.offset].0
        } else {
            cx[self.offset].0
        };
        let widths = &cx[self.widths];
        let to = f.lead + widths[..=index].iter().sum::<f32>();
        // The checkboxes come with the first column where they are not
        // frozen.
        let from = if index == 0 { start } else { to - widths[index] };
        let next = if from < x + start || to - from > port - start - end {
            from - start
        } else if to > x + port - end {
            to - port + end
        } else {
            return;
        }
        .clamp(0.0, range);
        cx[self.offset].0 = if self.rtl { range - next } else { next };
    }
}

/// Limits for an atomic row edit or rectangular clipboard import.
#[derive(Clone, Copy, Debug)]
pub struct GridPaste {
    /// UTF-8 bytes, including row and column separators.
    pub max_bytes: usize,
    /// Maximum number of rows to touch.
    pub max_rows: usize,
    /// Maximum number of fields in each row.
    pub max_columns: usize,
}

/// A rejected import. No source rows have been written.
#[derive(Clone, Debug, PartialEq)]
pub enum GridPasteError {
    /// The input exceeded a configured limit.
    Limit,
    /// The input is empty, ragged, or contains an unsupported delimiter.
    Shape,
    /// A target key is missing or repeated.
    Target,
    /// At least one target cell is unavailable to this user.
    Denied,
    /// A staged record failed validation.
    Invalid {
        /// Zero-based input row.
        row: usize,
        /// Localized validation message.
        message: Text,
    },
}

impl GridPaste {
    /// Stage one or more tab-separated rows in explicit target order.
    /// The caller maps field positions to a trusted schema. Supply ordinary
    /// value types with independent clones and a side-effect-free validator.
    /// All cell permissions are checked before passing a draft to `edit`.
    /// LF and CRLF separate rows. TSV has no quote or escape processing.
    pub fn apply<'b, K: Ord + Clone + 'static, V: Clone + 'static, D: Into<Decision>>(
        self,
        cx: &mut Ui<'b>,
        source: crate::rx::Keyed<'b, K, V>,
        targets: &[K],
        tsv: &str,
        mut decide: impl FnMut(&K, usize) -> D,
        mut edit: impl FnMut(&mut V, &[&str]) -> Result<(), Text>,
    ) -> Result<usize, GridPasteError> {
        use GridPasteError as Error;
        if tsv.len() > self.max_bytes {
            return Err(Error::Limit);
        }
        if tsv.is_empty() {
            return Err(Error::Shape);
        }
        let mut seen = BTreeSet::new();
        let mut width = None;
        let mut rows = Vec::new();
        for (row, line) in tsv.lines().enumerate() {
            if row >= self.max_rows {
                return Err(Error::Limit);
            }
            let key = targets.get(row).ok_or(Error::Target)?;
            if !seen.insert(key) {
                return Err(Error::Target);
            }
            if line.contains(['\r', '\0']) {
                return Err(Error::Shape);
            }
            let count = line.split('\t').count();
            if count > self.max_columns {
                return Err(Error::Limit);
            }
            if *width.get_or_insert(count) != count {
                return Err(Error::Shape);
            }
            if !(0..count).all(|i| decide(key, i).into().allows()) {
                return Err(Error::Denied);
            }
            rows.push((key, line));
        }
        let mut staged = Vec::with_capacity(rows.len());
        for (row, (key, line)) in rows.into_iter().enumerate() {
            let mut value = cx.get(source, key).ok_or(Error::Target)?.clone();
            let fields: Vec<_> = line.split('\t').collect();
            edit(&mut value, &fields).map_err(|message| Error::Invalid { row, message })?;
            staged.push((key.clone(), value));
        }
        let count = staged.len();
        for (key, value) in staged {
            cx.insert(source, key, value);
        }
        Ok(count)
    }
}
