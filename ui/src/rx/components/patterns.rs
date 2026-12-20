//! Compositions using the kit's existing links, tabs, and modal focus scope.
use super::{Button, Dialog, Disable, Link, TabBar};
use crate::style::tailwind::{Tailwind, TailwindContainer, TailwindGrows, TailwindSequence};
use crate::{prelude::*, rx};
use alloc::{rc::Rc, vec::Vec};

/// Wrap a set of route links or a TabBar. The host supplies the bottom
/// safe-area inset in logical pixels. Long labels wrap onto another line.
pub fn bottom_navigation<'b>(label: impl Into<rx::Text>, safe_bottom: f32) -> Element<'b> {
    rx::row()
        .role(Role::Navigation)
        .aria_label(label)
        .items_center()
        .justify_around()
        .flex_wrap()
        .gap_2()
        .pt_2()
        .pb(px(safe_bottom.max(0.0) + 8.0))
        .no_shrink()
}

/// For in-place content keep tab semantics and the usual arrow keys.
pub fn bottom_tabs<T: Clone + PartialEq + 'static>(
    label: impl Into<rx::Text>,
    safe_bottom: f32,
    tabs: TabBar<'_, T>,
) -> Element<'_> {
    bottom_navigation(label, safe_bottom).child(tabs.wrap())
}

/// For destinations keep native link behavior, including aria-current.
pub fn bottom_links<'b>(
    label: impl Into<rx::Text>,
    safe_bottom: f32,
    links: impl IntoIterator<Item = Link<'b>>,
) -> Element<'b> {
    links
        .into_iter()
        .fold(bottom_navigation(label, safe_bottom), |nav, link| {
            nav.child(link.min_h(px(44.0)))
        })
}

/// A tour skips unmounted targets. Use `bounds` to skip hidden elements too.
pub struct TourStep<'b> {
    target: Input<'b, Option<ElementRef>>,
    bounds: Option<Derived<'b, Bounds>>,
    explanation: rx::Text,
}
impl<'b> TourStep<'b> {
    /// Attach the step to the node reference filled by the target element.
    pub fn new(target: Input<'b, Option<ElementRef>>, explanation: impl Into<rx::Text>) -> Self {
        Self {
            target,
            bounds: None,
            explanation: explanation.into(),
        }
    }
    /// Supply the same bounds cell as the target to skip it while hidden.
    pub fn bounds(mut self, bounds: Derived<'b, Bounds>) -> Self {
        self.bounds = Some(bounds);
        self
    }
}

/// Caller-provided messages, including the accessible name of the dialog.
pub struct TourLabels {
    /// Accessible dialog title.
    pub title: rx::Text,
    /// Go to the previous available step.
    pub previous: rx::Text,
    /// Go to the next available step.
    pub next: rx::Text,
    /// Close the tour on its last step.
    pub finish: rx::Text,
}

/// Start with `true` or set the shared `open` input. Closed and skipped steps never take
/// focus. Escape and backdrop dismissal restore the original trigger.
pub fn tour<'b>(
    cx: &mut Ui<'b>,
    open: impl IntoBinding<'b, bool>,
    steps: Vec<TourStep<'b>>,
    labels: TourLabels,
) -> Dialog<'b> {
    let open = cx.place(open.into_binding());
    let steps = Rc::new(steps);
    let active = cx.input(0usize);
    let available = cx.derive({
        let steps = steps.clone();
        move |cx| {
            steps
                .iter()
                .enumerate()
                .filter_map(|(i, s)| {
                    cx[s.target]?;
                    s.bounds
                        .is_none_or(|b| cx[b].width > 0.0 && cx[b].height > 0.0)
                        .then_some(i)
                })
                .collect::<Vec<_>>()
        }
    });
    cx.effect(
        move |cx| (cx[open], cx[available].clone()),
        move |cx, (show, visible)| {
            if !show {
                cx[active] = 0;
            } else if visible.is_empty() {
                cx[open] = false;
            } else if !visible.contains(&cx[active]) {
                cx[active] = visible
                    .iter()
                    .copied()
                    .find(|i| *i >= cx[active])
                    .unwrap_or(visible[0]);
            }
        },
    );
    cx.effect(
        {
            let steps = steps.clone();
            move |cx| {
                if cx[open] {
                    steps.get(cx[active]).and_then(|s| cx[s.target])
                } else {
                    None
                }
            }
        },
        |_, target| {
            if let Some(node) = target {
                node.scroll_into_view()
            }
        },
    );
    Dialog::new(open)
        .title(labels.title)
        .focus_title()
        .content_element(move |_| {
            let steps = steps.clone();
            rx::div()
                .role(Role::Status)
                .live()
                .child(rx::text(move |cx| {
                    steps
                        .get(cx[active])
                        .map(|s| s.explanation.clone())
                        .unwrap_or_default()
                }))
        })
        .footer_with_open(move |_, open| {
            let next = labels.next.clone();
            let finish = labels.finish.clone();
            rx::row()
                .gap_2()
                .flex_wrap()
                .child(
                    Button::new(labels.previous.clone())
                        .outline()
                        .disabled(move |cx| !cx[available].iter().any(|i| *i < cx[active]))
                        .on_click(move |cx| {
                            if let Some(i) = cx[available]
                                .iter()
                                .rev()
                                .find(|i| **i < cx[active])
                                .copied()
                            {
                                cx[active] = i;
                            }
                        }),
                )
                .child(
                    Button::new(next.clone())
                        .primary()
                        .label_with(move |cx| {
                            if cx[available].iter().any(|i| *i > cx[active]) {
                                next.clone()
                            } else {
                                finish.clone()
                            }
                        })
                        .on_click(move |cx| {
                            if let Some(i) =
                                cx[available].iter().find(|i| **i > cx[active]).copied()
                            {
                                cx[active] = i;
                            } else {
                                cx[open] = false;
                            }
                        }),
                )
                .into()
        })
}
