//! A persistent split tree. Panel ids are app keys, independent of translated
//! titles. Only topology changes rebuild views. Selection and resizing keep
//! the mounted editors and their focus.

use super::{Binding, Button, Disable, HasParts, PartStyles, Resizable, ResizablePanel, ResizablePart, Sizes, TabBar};
use crate::a11y::Role;
use crate::alloc_prelude::*;
use crate::components::{IconName, Size};
use crate::events::DragPhase;
use crate::paint::Bounds;
use crate::rx::{self, Derived, Input, Nested, Sub, Text, View, div};
use crate::strings::KitMessage;
use crate::style::StyleRefinement;
use alloc::collections::{BTreeMap, BTreeSet};
use core::cell::Cell;

/// How the two children of a split are laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockAxis {
    /// Side by side.
    Horizontal,
    /// One above the other.
    Vertical,
}

const DEPTH: usize = 24;

#[derive(Clone, Debug, PartialEq)]
enum Node {
    Tabs {
        ids: Vec<u32>,
        active: u32,
    },
    Split {
        axis: DockAxis,
        sizes: Vec<f32>,
        children: Box<[Node; 2]>,
    },
}

impl Node {
    fn single(id: u32) -> Self {
        Self::Tabs {
            ids: alloc::vec![id],
            active: id,
        }
    }

    fn path(&self, id: u32, path: &mut Vec<usize>) -> bool {
        match self {
            Self::Tabs { ids, .. } => ids.contains(&id),
            Self::Split { children, .. } => {
                for (i, child) in children.iter().enumerate() {
                    path.push(i);
                    if child.path(id, path) {
                        return true;
                    }
                    path.pop();
                }
                false
            }
        }
    }

    fn at(&self, path: &[usize]) -> Option<&Self> {
        match (self, path.split_first()) {
            (_, None) => Some(self),
            (Self::Split { children, .. }, Some((&i, rest))) => children[i].at(rest),
            _ => None,
        }
    }

    fn at_mut(&mut self, path: &[usize]) -> Option<&mut Self> {
        match path.split_first() {
            None => Some(self),
            Some((&i, rest)) => match self {
                Self::Split { children, .. } => children[i].at_mut(rest),
                _ => None,
            },
        }
    }

    fn groups(&self, out: &mut Vec<u32>) {
        match self {
            Self::Tabs { active, .. } => out.push(*active),
            Self::Split { children, .. } => {
                for child in children.iter() {
                    child.groups(out);
                }
            }
        }
    }

    fn encode(&self, out: &mut Vec<u32>, state: bool) {
        match self {
            Self::Tabs { ids, active } => {
                out.extend([0, ids.len() as u32]);
                if state {
                    out.push(*active);
                }
                out.extend(ids);
            }
            Self::Split {
                axis,
                sizes,
                children,
            } => {
                out.push(match axis {
                    DockAxis::Horizontal => 1,
                    DockAxis::Vertical => 2,
                });
                if state {
                    out.push(sizes.len() as u32);
                    out.extend(sizes.iter().map(|v| v.to_bits()));
                }
                for child in children.iter() {
                    child.encode(out, state);
                }
            }
        }
    }

    fn decode(
        input: &mut core::slice::Iter<'_, u32>,
        seen: &mut BTreeSet<u32>,
        depth: usize,
    ) -> Option<Self> {
        let tag = *input.next()?;
        match tag {
            0 => {
                let count = *input.next()? as usize;
                let active = *input.next()?;
                if count == 0 || count > input.len() {
                    return None;
                }
                let ids: Vec<_> = input.take(count).copied().collect();
                if !ids.contains(&active) || !ids.iter().all(|&id| seen.insert(id)) {
                    return None;
                }
                Some(Self::Tabs { ids, active })
            }
            1 | 2 if depth < DEPTH => {
                let axis = if tag == 1 {
                    DockAxis::Horizontal
                } else {
                    DockAxis::Vertical
                };
                let count = *input.next()? as usize;
                if !matches!(count, 0 | 2) {
                    return None;
                }
                let sizes: Vec<_> = input.take(count).copied().map(f32::from_bits).collect();
                if !sizes.iter().all(|v| v.is_finite() && *v >= 0.0) {
                    return None;
                }
                let children = Box::new([
                    Self::decode(input, seen, depth + 1)?,
                    Self::decode(input, seen, depth + 1)?,
                ]);
                Some(Self::Split {
                    axis,
                    sizes,
                    children,
                })
            }
            _ => None,
        }
    }
}

/// App-owned arrangement of tabs. Contains at least one panel, with unique
/// ids across all groups. Save panel contents separately from this layout.
#[derive(Clone, Debug, PartialEq)]
pub struct DockLayout(Node);

impl DockLayout {
    /// Start with a single panel.
    pub fn new(id: u32) -> Self {
        Self(Node::single(id))
    }

    fn path(&self, id: u32) -> Option<Vec<usize>> {
        let mut path = Vec::new();
        self.0.path(id, &mut path).then_some(path)
    }

    /// The chosen tab in each group, in reading order.
    pub fn active_tabs(&self) -> Vec<u32> {
        let mut out = Vec::new();
        self.0.groups(&mut out);
        out
    }

    /// Tabs sharing a group with this id, in order.
    pub fn tabs(&self, id: u32) -> Option<&[u32]> {
        let Node::Tabs { ids, .. } = self.0.at(&self.path(id)?)? else {
            return None;
        };
        Some(ids)
    }

    /// Select an existing tab.
    pub fn select(&mut self, id: u32) -> bool {
        let Some(path) = self.path(id) else {
            return false;
        };
        let Some(Node::Tabs { active, .. }) = self.0.at_mut(&path) else {
            return false;
        };
        *active = id;
        true
    }

    /// Open a new or previously closed tab immediately after `after`.
    pub fn open(&mut self, id: u32, after: u32) -> bool {
        if self.path(id).is_some() {
            return false;
        }
        let Some(path) = self.path(after) else {
            return false;
        };
        let Some(Node::Tabs { ids, active }) = self.0.at_mut(&path) else {
            return false;
        };
        ids.insert(ids.iter().position(|&v| v == after).unwrap() + 1, id);
        *active = id;
        true
    }

    /// Detach a tab into a new adjacent group, keeping its siblings together.
    pub fn split(&mut self, id: u32, axis: DockAxis) -> bool {
        let Some(path) = self.path(id) else {
            return false;
        };
        if path.len() >= DEPTH || self.tabs(id).is_none_or(|ids| ids.len() < 2) {
            return false;
        }
        self.close(id);
        let slot = self.0.at_mut(&path).unwrap();
        let other = core::mem::replace(slot, Node::single(id));
        *slot = Node::Split {
            axis,
            sizes: Vec::new(),
            children: Box::new([other, Node::single(id)]),
        };
        true
    }

    /// Move a tab to another group or reorder it in place. Empty splits collapse.
    pub fn move_to(&mut self, id: u32, after: u32) -> bool {
        if id == after || self.path(after).is_none() {
            return false;
        }
        self.close(id) && self.open(id, after)
    }

    /// Close one panel, selecting a neighbor. The final panel stays open.
    pub fn close(&mut self, id: u32) -> bool {
        let Some(mut path) = self.path(id) else {
            return false;
        };
        let Some(Node::Tabs { ids, active }) = self.0.at_mut(&path) else {
            return false;
        };
        if ids.len() > 1 {
            let index = ids.iter().position(|&k| k == id).unwrap();
            ids.remove(index);
            if *active == id {
                *active = ids[index.min(ids.len() - 1)];
            }
        } else {
            let Some(index) = path.pop() else {
                return false;
            };
            let parent = self.0.at_mut(&path).unwrap();
            let Node::Split { children, .. } = parent else {
                return false;
            };
            *parent = core::mem::replace(&mut children[1 - index], Node::single(id));
        }
        true
    }

    /// A versioned, locale-independent sequence of words including active
    /// tabs and actual pixel sizes. Suitable for storing in app preferences.
    pub fn save(&self) -> Vec<u32> {
        let mut out = alloc::vec![1];
        self.0.encode(&mut out, true);
        out
    }

    /// Reject corrupt or excessively deep snapshots and unknown versions.
    /// Applications may also check the panel ids against their registry.
    pub fn restore(words: &[u32]) -> Option<Self> {
        let mut input = words.iter();
        if input.next() != Some(&1) {
            return None;
        }
        let node = Node::decode(&mut input, &mut BTreeSet::new(), 0)?;
        (input.len() == 0).then_some(Self(node))
    }
}

type Panel<'b> = Box<dyn for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b>;

/// Resizable groups of tabs. Drag the grip onto another group or press it to
/// move the selected tab to the next group. A split button detaches a tab.
/// Store document state above this component so it survives reparenting.
pub struct Dock<'b> {
    metadata: crate::rx::Metadata,
    layout: Binding<'b, DockLayout>,
    label: Text,
    content: DockContent<'b>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b> rx::DragPreview<'b> for Dock<'b> {
    type Item = u32;

    fn preview_slot(&mut self) -> &mut Option<rx::drag::PreviewContent<'b, u32>> {
        &mut self.content.preview
    }
}

struct DockContent<'b> {
    preview: Option<rx::drag::PreviewContent<'b, u32>>,
    parts: PartStyles<ResizablePart>,
    split: Text,
    move_tab: Text,
    axis: DockAxis,
    panels: BTreeMap<u32, (Text, Panel<'b>)>,
}

impl<'b> Dock<'b> {
    /// Bind the arrangement and name the region, split and move controls.
    pub fn new(
        layout: impl super::IntoBinding<'b, DockLayout>,
        label: impl Into<Text>,
        split: impl Into<Text>,
        move_tab: impl Into<Text>,
    ) -> Self {
        Self {
            metadata: Default::default(),
            layout: layout.into_binding(),
            label: label.into(),
            content: DockContent {
                preview: None,
                parts: PartStyles::default(),
                split: split.into(),
                move_tab: move_tab.into(),
                axis: DockAxis::Horizontal,
                panels: BTreeMap::new(),
            },
            id: None,
            style: StyleRefinement::default(),
        }
    }
    /// Stack newly detached panels vertically.
    pub fn vertical(mut self) -> Self {
        self.content.axis = DockAxis::Vertical;
        self
    }
    /// Register an app panel, including panels that may later reopen.
    pub fn panel(
        mut self,
        id: u32,
        title: impl Into<Text>,
        build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b,
    ) -> Self {
        self.content.panels.insert(id, (title.into(), Box::new(build)));
        self
    }
}

impl HasParts for Dock<'_> {
    type Part = ResizablePart;
    fn parts_mut(&mut self) -> &mut PartStyles<Self::Part> {
        &mut self.content.parts
    }
}

impl Styled for Dock<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

controls! { { Dock => value(DockLayout): layout; id: id } }

accessible!(Dock, metadata);

impl<'b> crate::rx::Component<'b> for Dock<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let layout = cx.place(self.layout);
        let mut root = div()
            .role(Role::Region)
            .aria_label(self.label)
            .size_full()
            .style(self.style);
        root.id = self.id;
        root = self.metadata.apply(root);
        let dock = &*cx.alloc(self.content);
        let focus = &*cx.alloc(Cell::new(None));
        root.child(rx::dynamic(
            move |cx| {
                let mut shape = Vec::new();
                cx[layout].0.encode(&mut shape, false);
                shape
            },
            move |cx, _| {
                let model = cx.untracked(layout).clone();
                let groups = model.active_tabs();
                let targets = groups
                    .iter()
                    .map(|&k| (k, cx.bounds_cell()))
                    .collect::<Vec<_>>();
                let targets = &**cx.alloc(targets);
                let next_focus = focus.take();
                let destination = cx.input(None::<usize>);
                render(
                    cx,
                    dock,
                    layout,
                    &model.0,
                    Vec::new(),
                    targets,
                    focus,
                    next_focus,
                    destination,
                )
            },
        ))
    }
}

fn render<'c, 'b: 'c>(
    cx: &mut Sub<'c, 'b>,
    dock: &'b DockContent<'b>,
    layout: super::Bound<'b, DockLayout>,
    node: &Node,
    path: Vec<usize>,
    targets: &'c [(u32, Derived<'c, Bounds>)],
    focus: &'b Cell<Option<u32>>,
    next_focus: Option<u32>,
    destination: Input<'c, Option<usize>>,
) -> View<'c> {
    let path = &**cx.alloc(path);
    match node {
        Node::Split { axis, children, .. } => {
            let split = match axis {
                DockAxis::Horizontal => Resizable::horizontal(),
                DockAxis::Vertical => Resizable::vertical(),
            };
            let mut split = split.sizes(Binding::split(
                move |cx| match cx[layout].0.at(path) {
                    Some(Node::Split { sizes, .. }) => sizes.clone(),
                    _ => Vec::new(),
                },
                move |cx, value| {
                    if let Some(Node::Split { sizes, .. }) = cx[layout].0.at_mut(path) {
                        *sizes = value;
                    }
                },
            ));
            // All nested splits, including those opened after mounting,
            // receive the dock's grip and rule overrides.
            for part in [ResizablePart::Grip, ResizablePart::Rule] {
                if let Some(style) = dock.parts.get(part) {
                    split = split.part(part, |s| s.style(style));
                }
            }
            for (i, child) in children.iter().enumerate() {
                let mut path = path.to_vec();
                path.push(i);
                let pane = render(
                    cx,
                    dock,
                    layout,
                    child,
                    path,
                    targets,
                    focus,
                    next_focus,
                    destination,
                );
                split = split.panel(ResizablePanel::new(pane));
            }
            split.into()
        }
        Node::Tabs { ids, active } => {
            let first = ids[0];
            let selected = cx.derive(move |cx| match cx[layout].0.at(path) {
                Some(Node::Tabs { active, .. }) => *active,
                _ => first,
            });
            let mut bar = TabBar::new(Binding::split(
                move |cx| cx[selected],
                move |cx, id| {
                    cx[layout].select(id);
                },
            ))
            .wrap()
            .with_size(Size::Small);
            for &id in ids {
                if let Some((name, build)) = dock.panels.get(&id) {
                    bar = bar.tab(id, name.clone()).panel(id, build(cx));
                } else {
                    bar = bar.disabled_tab(id, Text::data(id.to_string()));
                }
            }
            let index = targets.iter().position(|t| t.0 == *active).unwrap();
            let next = targets[(index + 1) % targets.len()].0;
            let can_split = ids.len() > 1 && path.len() < DEPTH;
            let can_move = targets.len() > 1;
            let can_close = ids.len() > 1 || can_move;
            let axis = dock.axis;
            let split = Button::blank()
                .icon(if axis == DockAxis::Vertical {
                    IconName::PanelBottom
                } else {
                    IconName::PanelRight
                })
                .tooltip(dock.split.clone())
                .ghost()
                .with_size(Size::Medium)
                .disabled(move |_| !can_split)
                .on_click(move |cx| {
                    let id = cx[selected];
                    if cx[layout].split(id, axis) {
                        focus.set(Some(id));
                    }
                });
            let transfer = Button::blank()
                .icon(IconName::GripVertical)
                .tooltip(dock.move_tab.clone())
                .ghost()
                .with_size(Size::Medium)
                .cursor(if can_move { crate::style::Cursor::Grab } else { crate::style::Cursor::Default })
                .disabled(move |_| !can_move)
                .on_click(move |cx| {
                    let id = cx[selected];
                    if cx[layout].move_to(id, next) {
                        focus.set(Some(id));
                    }
                });
            let dragged = cx.input(None::<u32>);
            let point = cx.input((0.0, 0.0));
            let preview = rx::show(move |cx| cx[dragged]).then(move |row| {
                let id = row.cx[row.item];
                let title = dock.panels.get(&id).map(|(name, _)| name.clone())
                    .unwrap_or_else(|| Text::data(id.to_string()));
                let custom = dock.preview.as_ref().map(|render| render(row.cx.nested(), &[id]));
                rx::drag::preview_layer(point, custom, title, None)
            });
            let transfer = div()
                .on(rx::Drag, move |cx, event| {
                    if !can_move || event.phase == DragPhase::Start { return; }
                    let (x, y) = event.position;
                    let hover = targets.iter()
                        .position(|(_, bounds)| cx[*bounds].contains(x, y))
                        .filter(|&i| i != index);
                    if event.phase == DragPhase::Move {
                        // A press inside the grip is also a click-to-move action.
                        // Lift once, keeping that tab even if selection changes.
                        if cx[dragged].is_none() {
                            if libm::hypotf(event.delta.0, event.delta.1) <= crate::events::DRAG_SLOP { return; }
                            cx[dragged] = Some(cx[selected]);
                        }
                        cx[point] = (x + 12.0, y + 12.0);
                        cx[destination] = hover;
                    } else {
                        cx[destination] = None;
                        if let Some(id) = cx[dragged].take()
                            && let Some(i) = hover
                            && cx[layout].move_to(id, targets[i].0)
                        {
                            focus.set(Some(id));
                        }
                    }
                })
                .on(rx::DragCancel, move |cx, _| {
                    cx[dragged] = None;
                    cx[destination] = None;
                })
                .child(transfer)
                .child(preview);
            let close = Button::icon_only(IconName::Close, KitMessage::Close)
                .ghost()
                .with_size(Size::Medium)
                .disabled(move |_| !can_close)
                .on_click(move |cx| {
                    let id = cx[selected];
                    if cx[layout].close(id) {
                        let active = cx[layout].active_tabs();
                        focus.set(Some(active[index.min(active.len() - 1)]));
                    }
                });
            let actions = rx::row()
                .gap_1()
                .flex_wrap()
                .child(transfer)
                .child(split)
                .child(close);
            let mut group = div()
                .role(Role::Group)
                .bounds(targets[index].1)
                .style_with(move |cx, s| {
                    if cx[destination] == Some(index) {
                        s.tint(crate::theme::ColorToken::Primary, 0.12)
                            .outline(2.0, crate::theme::colors().primary)
                            .outline_offset(-2.0)
                    } else {
                        s
                    }
                })
                .scroll_y()
                .size_full()
                .gap_1()
                .p_2()
                .aria_label_with(move |cx| {
                    dock.panels
                        .get(&cx[selected])
                        .map(|(name, _)| name.clone())
                        .unwrap_or_default()
                });
            if next_focus == Some(*active) {
                group = group.focusable().tab_stop(|_| false).auto_focus();
            }
            group.child(actions).child(bar).into()
        }
    }
}
