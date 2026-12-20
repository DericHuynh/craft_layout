//! Composite pickers use the same selection, typing and focus machinery as
//! the standalone tree, listbox and token field.
use super::{
    Binding, Button, Control, Disable, Focus, IntoBinding, Labeled, ListSection, Listbox,
    LiveAnnouncer, LivePriority, Popover, TextInput, Tree, TreeItem,
};
use crate::rx::{self, Ctx, Input, Text, Ui, View};
use crate::style::{
    px,
    tailwind::{Tailwind, TailwindContainer, TailwindGrows, TailwindSequence},
};
use alloc::{boxed::Box, collections::BTreeSet, string::String, vec::Vec};
use core::ops::Range;

// A virtual list needs a definite viewport. Keep short lists compact,
// and let the listbox reveal its active descendant in a long list.
fn bounded_list<'b, K: Ord + Clone + 'static>(
    list: Listbox<'b, K>,
    count: impl Fn(&Ctx<'b>) -> usize + 'b,
) -> rx::Element<'b> {
    const ROW: f32 = 32.;
    rx::column()
        .style_with(move |cx, s| {
            let n = count(cx);
            s.h(px(if n == 0 { 44. } else { n.min(6) as f32 * ROW }))
        })
        .child(list.virtualized(ROW).size_full())
}

/// A query at a collapsed caret. The replacement range includes the trigger
/// and any remaining letters of the same word after the caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionQuery {
    /// The matching trigger, e.g. '@' or '#'.
    pub trigger: char,
    /// The prefix typed after the trigger.
    pub prefix: String,
    /// UTF-8 bytes in the field to replace when a suggestion is accepted.
    pub range: Range<usize>,
}

impl MentionQuery {
    /// Find the query at a byte offset. Never cross a token or treat the
    /// middle of an email address as a trigger. Scan graphemes so that a
    /// combining mark on a letter stays part of the query.
    pub fn at(
        text: &str,
        caret: usize,
        tokens: &[(usize, usize)],
        triggers: &[char],
    ) -> Option<Self> {
        use unicode_segmentation::UnicodeSegmentation;
        let word = |g: &str| g.starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '-');
        let mut before = text.get(..caret)?.grapheme_indices(true).rev();
        let (start, mark) = before.find(|(_, g)| !word(g))?;
        let trigger = mark.chars().next()?;
        if !triggers.contains(&trigger) || before.next().is_some_and(|(_, g)| word(g) || g == mark)
        {
            return None;
        }
        let prefix = String::from(&text[start + mark.len()..caret]);
        let end = caret
            + text[caret..]
                .graphemes(true)
                .take_while(|g| word(g))
                .map(str::len)
                .sum::<usize>();
        if tokens.iter().any(|&(a, b)| start < b && end > a) {
            return None;
        }
        Some(Self {
            trigger,
            prefix,
            range: start..end,
        })
    }
}

/// An accessible suggestion with the exact text to insert as one token.
/// The display name can differ from the identifier, e.g. a person's full
/// name paired with their handle.
#[derive(Clone, Debug, PartialEq)]
pub struct MentionOption {
    /// Displayed and announced in the list.
    pub label: Text,
    /// Full replacement including the trigger.
    pub token: String,
}
impl MentionOption {
    /// One suggestion with its display name and insertion text.
    pub fn new(label: impl Into<Text>, token: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            token: token.into(),
        }
    }
}

/// A source of suggestions for [`super::TokenField::mentions`].
pub struct Mentions<'b> {
    pub(crate) label: Text,
    pub(crate) triggers: Vec<char>,
    pub(crate) options: Box<dyn Fn(&Ctx<'b>, &MentionQuery) -> Vec<MentionOption> + 'b>,
}

impl<'b> Mentions<'b> {
    /// A named list with application-defined matching. The rule can read
    /// reactive inputs, including asynchronously loaded choices.
    pub fn new(
        label: impl Into<Text>,
        triggers: impl IntoIterator<Item = char>,
        options: impl Fn(&Ctx<'b>, &MentionQuery) -> Vec<MentionOption> + 'b,
    ) -> Self {
        Self {
            label: label.into(),
            triggers: triggers.into_iter().collect(),
            options: Box::new(options),
        }
    }

    pub(crate) fn popup(
        cx: &mut Ui<'b>,
        label: Text,
        list: Input<'b, Option<crate::view::ElementRef>>,
        point: Input<'b, (f32, f32)>,
        options: rx::Derived<'b, Vec<MentionOption>>,
        active: Input<'b, Option<usize>>,
        showing: rx::Derived<'b, bool>,
        choose: impl Fn(&mut Ui<'b>, usize) + Copy + 'b,
        dismiss: impl Fn(&mut Ui<'b>) + Copy + 'b,
    ) -> View<'b> {
        let this = cx.this();
        rx::show(move |cx| cx[showing])
            .then(move |_| {
                let mut choices = Listbox::popup(list.within(), move |cx, &i: &usize| {
                    cx[options]
                        .get(i)
                        .map(|item| item.label.clone())
                        .unwrap_or_default()
                })
                .sections(move |cx| alloc::vec![ListSection::new(0..cx[options].len())])
                .label(label.clone())
                .focused(active.within())
                .focus(Focus::Virtual)
                .no_typeahead()
                .on_action(move |cx, &i| {
                    rx::enter(cx, this, move |cx| choose(cx, i));
                });
                choices.outside_field = true;
                let menu = rx::div()
                    .part(crate::name::Part::List)
                    .look(&super::kit::<crate::looks::Surface>(
                        &crate::looks::SurfaceKind::Listbox,
                    ))
                    .place(
                        rx::At::at_point(point, crate::graph::Placement::BottomStart).gap(px(4.0)),
                    )
                    .on(rx::Dismiss, move |cx, _| {
                        rx::enter(cx, this, dismiss);
                    })
                    .keeps_focus_outside()
                    .closes_on_scroll()
                    .p_1()
                    .min_w(px(160.0))
                    .max_w(px(280.0))
                    .child(bounded_list(choices, move |cx| cx[options].len()));
                rx::portal(menu)
            })
            .into()
    }
}

/// A searchable hierarchical choice. Single selection returns the chosen
/// item's key. Multiple selection stores leaf keys only, so opening a
/// folder never changes the application's value.
pub struct TreeSelect<'b, K: 'static> {
    choice: TreeChoice<'b, K>,
    items: super::Rule<'b, Vec<TreeItem<K>>>,
    label: Text,
    id: Option<crate::name::NameId>,
    disabled: Option<super::Prop<'b, bool>>,
}

enum TreeChoice<'b, K: 'static> {
    One(Binding<'b, Option<K>>),
    Leaves(Binding<'b, BTreeSet<K>>),
}

impl<'b, K: Ord + Clone + 'static> TreeSelect<'b, K> {
    /// Choose a single item. A choice closes the popover.
    pub fn new(
        label: impl Into<Text>,
        value: impl IntoBinding<'b, Option<K>>,
        items: impl Fn(&Ctx<'b>) -> Vec<TreeItem<K>> + 'b,
    ) -> Self {
        Self {
            label: label.into(),
            choice: TreeChoice::One(value.into_binding()),
            items: Box::new(items),
            id: None,
            disabled: None,
        }
    }

    /// Choose multiple leaves. A branch toggles all enabled leaves matching
    /// the filter, preserving disabled and filtered-out values.
    pub fn multiple(
        label: impl Into<Text>,
        value: impl IntoBinding<'b, BTreeSet<K>>,
        items: impl Fn(&Ctx<'b>) -> Vec<TreeItem<K>> + 'b,
    ) -> Self {
        Self {
            label: label.into(),
            choice: TreeChoice::Leaves(value.into_binding()),
            items: Box::new(items),
            id: None,
            disabled: None,
        }
    }
}

controls! {
    { ['b, K: Ord + Clone + 'static] TreeSelect<'b, K> => id: id; disabled: disabled }
}

// Work on one copy of the hierarchy. Cloning an entire branch at
// each matching ancestor would revisit the same descendants repeatedly.
fn filter_tree<K>(items: &mut Vec<TreeItem<K>>, needle: &str) {
    if needle.is_empty() {
        return;
    }
    items.retain_mut(|item| {
        if item.label.words().to_lowercase().contains(needle) {
            return true;
        }
        filter_tree(&mut item.children, needle);
        !item.children.is_empty()
    });
}

fn folders<K: Clone + Ord>(items: &[TreeItem<K>], all: bool, out: &mut BTreeSet<K>) {
    for item in items {
        if item.is_folder() && (all || item.expanded) {
            out.insert(item.key.clone());
        }
        folders(&item.children, all, out);
    }
}

// Derive both checked and mixed states in one postorder traversal.
#[derive(PartialEq, Clone)]
struct Checks<K> {
    checked: BTreeSet<K>,
    mixed: BTreeSet<K>,
}

impl<K: Ord + Clone> Checks<K> {
    fn collect(&mut self, items: &[TreeItem<K>], value: &BTreeSet<K>) -> (usize, usize) {
        let (mut checked, mut total) = (0, 0);
        for item in items {
            let (n, count) = if item.is_folder() {
                self.collect(&item.children, value)
            } else if item.disabled {
                (0, 0)
            } else {
                (usize::from(value.contains(&item.key)), 1)
            };
            if n > 0 {
                if n == count {
                    self.checked.insert(item.key.clone());
                } else {
                    self.mixed.insert(item.key.clone());
                }
            }
            checked += n;
            total += count;
        }
        (checked, total)
    }

    fn apply(
        &self,
        items: &[TreeItem<K>],
        proposed: &BTreeSet<K>,
        value: &mut BTreeSet<K>,
        parent: Option<bool>,
    ) {
        for item in items {
            let next = proposed.contains(&item.key);
            let changed = parent.or_else(|| {
                (!item.disabled && next != self.checked.contains(&item.key)).then_some(next)
            });
            if item.is_folder() {
                self.apply(&item.children, proposed, value, changed);
            } else if !item.disabled
                && let Some(on) = changed
            {
                if on {
                    value.insert(item.key.clone());
                } else {
                    value.remove(&item.key);
                }
            }
        }
    }
}

impl<'b, K: Ord + Clone + 'static> From<TreeSelect<'b, K>> for View<'b> {
    fn from(picker: TreeSelect<'b, K>) -> Self {
        use crate::strings::KitMessage;
        rx::view(move |cx| {
            let TreeSelect {
                label,
                items,
                choice,
                id,
                disabled,
            } = picker;
            let items = cx.derive(items);
            let disabled = cx.disabled_flag(disabled);
            let rtl = super::rtl_reader();
            let (one, many) = match choice {
                TreeChoice::One(binding) => (Some(cx.place(binding)), None),
                TreeChoice::Leaves(binding) => (None, Some(cx.place(binding))),
            };
            let mut initial = BTreeSet::new();
            folders(&cx[items], false, &mut initial);
            let expanded = cx.input(initial);
            let open = cx.input(false);
            cx.effect(
                move |cx| disabled.holds(cx),
                move |cx, off| {
                    if off && cx[open] {
                        cx[open] = false;
                    }
                },
            );
            let this = cx.this();
            let toggle = Button::new(label.clone())
                .dropdown_caret()
                .disabled(move |cx| disabled.holds(cx));
            let mut panel = Popover::new()
                .trigger(toggle)
                .dialog()
                .isolate_accessibility()
                .label(label.clone())
                .open(open)
                .w(px(276.0))
                .content_element(move |cx| {
                    let input = cx.input(String::new());
                    let filter = cx.derive(move |cx| cx[input].trim().to_lowercase());
                    let shown = cx.derive(move |cx| {
                        let mut rows = cx[items].clone();
                        filter_tree(&mut rows, &cx[filter]);
                        rows
                    });
                    let found = cx.input(BTreeSet::new());
                    // Filtering has its own expansion state. Clearing the
                    // query restores exactly the branches opened before it.
                    cx.effect(
                        move |cx| {
                            let mut all = BTreeSet::new();
                            if !cx[filter].is_empty() {
                                folders(&cx[shown], true, &mut all);
                            }
                            (cx[filter].clone(), all)
                        },
                        move |cx, (_, all)| cx[found] = all,
                    );
                    let opened = Binding::split(
                        move |cx| {
                            if cx[filter].is_empty() {
                                cx[expanded].clone()
                            } else {
                                cx[found].clone()
                            }
                        },
                        move |cx, value| {
                            if cx[filter].is_empty() {
                                cx[expanded] = value;
                            } else {
                                cx[found] = value;
                            }
                        },
                    );
                    let tree = Tree::new(Binding::own(None), move |cx| cx[shown].clone())
                        .expanded(opened)
                        .label(label.clone())
                        .rtl_when(move |_| rtl())
                        .select_on_focus(false)
                        .escape(rx::collection::Escape::Keep)
                        .empty(KitMessage::NoMatches);
                    let tree = match (one, many) {
                        (Some(one), _) => tree.disallow_empty().selection(Binding::split(
                            move |cx| rx::outer(cx)[one].clone(),
                            move |cx, choice| {
                                rx::enter(cx, this, move |cx| {
                                    cx[one] = choice;
                                    cx[open] = false;
                                });
                            },
                        )),
                        (_, Some(many)) => {
                            let states = cx.derive(move |cx| {
                                let mut states = Checks {
                                    checked: BTreeSet::new(),
                                    mixed: BTreeSet::new(),
                                };
                                states.collect(&cx[shown], &rx::outer(cx)[many]);
                                states
                            });
                            tree.checkboxes()
                                .indeterminate(move |cx, key| cx[states].mixed.contains(key))
                                .selection(Binding::split(
                                    move |cx| cx[states].checked.clone(),
                                    move |cx, proposed| {
                                        let mut next = rx::outer(cx)[many].clone();
                                        cx[states].apply(&cx[shown], &proposed, &mut next, None);
                                        rx::enter(cx, this, move |cx| cx[many] = next);
                                    },
                                ))
                        }
                        _ => unreachable!(),
                    };
                    rx::column()
                        .gap_2()
                        .child(
                            TextInput::new(input)
                                .search()
                                .auto_focus()
                                .label(KitMessage::Search)
                                .placeholder(KitMessage::Search),
                        )
                        .child(
                            rx::column()
                                .max_h(px(240.0))
                                .overflow_y_scroll()
                                .child(tree),
                        )
                        .child(Button::new(KitMessage::Close).on_click(move |cx| cx[open] = false))
                });
            *panel.id_slot() = id;
            // Retain the trigger's stable name and expose the chosen
            // labels independently, including after focus has returned.
            let summary = rx::text(move |cx| {
                fn gather<K>(
                    items: &[TreeItem<K>],
                    chosen: &impl Fn(&K) -> bool,
                    names: &mut Vec<String>,
                ) {
                    for item in items {
                        if chosen(&item.key) {
                            names.push(item.label.words());
                        }
                        gather(&item.children, chosen, names);
                    }
                }
                let mut names = Vec::new();
                gather(
                    &cx[items],
                    &|k| {
                        one.is_some_and(|v| cx[v].as_ref() == Some(k))
                            || many.is_some_and(|v| cx[v].contains(k))
                    },
                    &mut names,
                );
                Text::data(crate::intl::list(&names, crate::intl::ListKind::And))
            });
            rx::column()
                .gap_1()
                .child(panel)
                .child(rx::div().text_sm().truncate().live().child(summary))
        })
    }
}

/// The visible and accessible names for one side of a transfer list.
pub struct TransferSide {
    name: Text,
    action: Text,
}
impl TransferSide {
    /// A list and the button that moves its selected items to the other side.
    pub fn new(name: impl Into<Text>, action: impl Into<Text>) -> Self {
        Self {
            name: name.into(),
            action: action.into(),
        }
    }
}

/// Two multi-select listboxes. `assigned` is the set of keys on the second
/// side. Rows keep their source order in either list. On small screens each
/// list wraps together with its button.
pub struct TransferList<'b, K: 'static> {
    assigned: Binding<'b, BTreeSet<K>>,
    items: super::Rule<'b, Vec<K>>,
    name: Box<dyn Fn(&Ctx<'b>, &K) -> Text + 'b>,
    disabled: Option<Box<dyn Fn(&Ctx<'b>, &K) -> bool + 'b>>,
    sides: [TransferSide; 2],
    status: Box<dyn Fn(bool, usize) -> Text + 'b>,
    id: Option<crate::name::NameId>,
}

impl<'b, K: Ord + Clone + 'static> TransferList<'b, K> {
    /// The list names and transfer actions are required, as is the status
    /// message spoken after a successful move. Its arguments are `assign`
    /// (true for moves to the second list) and the number of moved items.
    pub fn new<L: Into<Text>, S: Into<Text>>(
        assigned: impl IntoBinding<'b, BTreeSet<K>>,
        items: impl Fn(&Ctx<'b>) -> Vec<K> + 'b,
        name: impl Fn(&Ctx<'b>, &K) -> L + 'b,
        sides: [TransferSide; 2],
        status: impl Fn(bool, usize) -> S + 'b,
    ) -> Self {
        Self {
            assigned: assigned.into_binding(),
            items: Box::new(items),
            name: Box::new(move |cx, key| name(cx, key).into()),
            disabled: None,
            sides,
            status: Box::new(move |assign, n| status(assign, n).into()),
            id: None,
        }
    }
    /// These keys cannot be selected or moved.
    pub fn disabled_items(mut self, disabled: impl Fn(&Ctx<'b>, &K) -> bool + 'b) -> Self {
        self.disabled = Some(Box::new(disabled));
        self
    }
}

controls! {
    { ['b, K: Ord + Clone + 'static] TransferList<'b, K> => value(BTreeSet<K>): assigned; id: id }
}

impl<'b, K: Ord + Clone + 'static> From<TransferList<'b, K>> for View<'b> {
    fn from(picker: TransferList<'b, K>) -> Self {
        rx::view(move |cx| {
            let TransferList {
                assigned,
                items,
                name,
                disabled,
                sides,
                status,
                id,
            } = picker;
            let assigned = cx.place(assigned);
            let items = cx.derive(items);
            let name = &**cx.alloc(name);
            let status = &**cx.alloc(status);
            let disabled = disabled.map(|f| &**cx.alloc(f));
            let off = move |cx: &Ctx<'b>, key: &K| disabled.is_some_and(|f| f(cx, key));
            let lists = [cx.node_ref(), cx.node_ref()];
            let focused = [cx.input(None::<K>), cx.input(None::<K>)];
            let announcer = LiveAnnouncer::new(cx);
            let live = announcer.region(LivePriority::Polite, sides[1].name.clone());
            let mut panel = rx::row().named(id).flex_wrap().gap_3();
            for (index, side) in sides.into_iter().enumerate() {
                let assign = index == 0;
                let destination = 1 - index;
                let selected = cx.input(BTreeSet::<K>::new());
                let here = cx.derive(move |cx| {
                    cx[items]
                        .iter()
                        .filter(|k| cx[assigned].contains(*k) != assign)
                        .cloned()
                        .collect::<Vec<_>>()
                });
                // Re-check eligibility at the time of the transfer. A host
                // can disable, remove or reassign rows while they are marked.
                let moving = cx.derive(move |cx| {
                    cx[here]
                        .iter()
                        .filter(|k| cx[selected].contains(*k) && !off(cx, k))
                        .cloned()
                        .collect::<Vec<_>>()
                });
                let mut list = Listbox::labeled(name)
                    .label(side.name.clone())
                    .sections(move |cx| alloc::vec![ListSection::new(cx[here].clone())])
                    .disabled(off)
                    .selection(selected)
                    .focused(focused[index])
                    .focus(Focus::Virtual)
                    .empty(crate::strings::KitMessage::NoRows);
                list.list_ref = Some(lists[index]);
                let action = Button::new(side.action)
                    .disabled(move |cx| cx[moving].is_empty())
                    .on_click(move |cx| {
                        let moved = cx[moving].clone();
                        let Some(first) = moved.first() else { return };
                        if assign {
                            cx[assigned].extend(moved.iter().cloned());
                        } else {
                            for key in &moved {
                                cx[assigned].remove(key);
                            }
                        }
                        cx[selected].clear();
                        cx[focused[destination]] = Some(first.clone());
                        if let Some(target) = cx[lists[destination]] {
                            target.focus();
                        }
                        announcer.announce(cx, LivePriority::Polite, status(assign, moved.len()));
                    });
                panel = panel.child(
                    rx::column()
                        .flex_1()
                        .min_w(px(180.0))
                        .gap_2()
                        .child(rx::div().font_medium().text_sm().child(side.name.element()))
                        .child(bounded_list(list, move |cx| cx[here].len()))
                        .child(action),
                );
            }
            rx::column().child(panel).child(live)
        })
    }
}
