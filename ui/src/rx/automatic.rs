//! Rendering for the development source reloader's data-only layout edits.

use alloc::vec::Vec;
use craft_flat::declare::Axis;
use craft_planes::hot::{Edit, StaticNode};

use super::{Derived, Element, Text, div, for_each, label};
use crate::style::{Axes, ContainerStyle, SequenceStyle, px};

/// Keep the original element, children, and handlers mounted. The generated
/// call supplies a sequence with its gap operation lifted into `hot`.
pub fn layout<'b>(mut element: Element<'b>, hot: Derived<'b, Edit>) -> Element<'b> {
    // A keyed region contributes its rows directly, including zero children
    // for an empty tail. A changed subtree gets a fresh mount. Equal siblings
    // are distinct occurrences of the same key.
    let tail = for_each(move |cx| match &cx[hot] {
        Edit::Layout { children, .. } => children.clone(),
        _ => Vec::new(),
    })
    .key(Clone::clone)
    .row_element(|row| render(row.cx.untracked(row.item)));

    // As in mount, a single style rule receives the populated base. Multiple
    // rules compute independent refinements. Preserve that distinction and
    // keep user rules above the lifted constructor and gap in either case.
    let single = if element.reactive.len() == 1 {
        element.reactive.pop()
    } else {
        None
    };
    element = element.style_with(move |cx, base| {
        let base = match &cx[hot] {
            Edit::Layout { row, gap, .. } => arrange(base, *row, *gap),
            _ => base,
        };
        match &single {
            Some(rule) => rule(cx, base),
            None => base,
        }
    });
    element.reactive.rotate_right(1);
    element.child(tail)
}

fn arrange<S: SequenceStyle + ContainerStyle>(base: S, row: bool, gap: Option<u8>) -> S {
    let style = base.axis(if row { Axis::X } else { Axis::Y });
    match gap {
        Some(units) => style.gap(Axes::BOTH, px(f32::from(units) * 4.0)),
        None => style,
    }
}

fn render<'b>(node: &StaticNode) -> Element<'b> {
    match node {
        StaticNode::Text(text) => label(Text::data(text.clone())),
        StaticNode::Untranslated(text) => label(Text::live_untranslated(text.clone())),
        StaticNode::Box { row, gap, children } => children
            .iter()
            .fold(arrange(div(), *row, *gap), |parent, child| {
                parent.child(render(child))
            }),
    }
}

#[cfg(test)]
mod tests {
    use super::{Edit, StaticNode, layout};
    use crate::prelude::*;
    use crate::rx::{self, button};
    use alloc::string::ToString;
    use alloc::vec;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    enum PartId {
        Panel,
        Toggle,
        Sibling,
    }
    impl Names<kind::Id> for PartId {}

    #[view]
    fn invoice(cx: &mut rx::Ui) {
        let units = cx.input(3u64);
        let fee = cx.input(2u64);
        let total = cx.derive(move |cx| cx[units].checked_mul(5u64)?.checked_add(cx[fee]));
        rx::row()
            .child(rx::text(move |cx| {
                Text::data(cx[total].unwrap().to_string())
            }))
            .child(rx::label(Text::untranslated("Total")))
    }

    #[test]
    fn ordinary_checked_closure_and_static_tail_render_with_compiled_values() {
        let app = Harness::rx(320., 240., invoice);
        assert_eq!(app.texts(), ["17", "Total"]);
        assert_eq!(app.untranslated_texts(), ["Total"]);
    }

    #[view]
    fn later_styles(_cx: &mut rx::Ui) {
        use alloc::string::String;
        let key = 0;
        let trim = move |items: &[String]| String::from(items[key].trim());
        let panel = rx::column();
        panel
            .axis(craft_flat::declare::Axis::X)
            .gap(Axes::BOTH, px(16.))
            .child(rx::label(Text::data(trim(&[String::from(" first ")]))))
            .child(rx::label(Text::data("second")))
    }

    #[test]
    fn a_local_builder_accepts_later_styles_and_an_unrelated_slice_closure() {
        let app = Harness::rx(320., 240., later_styles);
        let first = app.bounds(Target::Text("first"));
        let second = app.bounds(Target::Text("second"));
        assert_eq!(second.x, first.right() + 16.);
        assert_eq!(second.y, first.y);
    }

    #[test]
    fn direction_gap_and_static_children_change_without_replacing_live_controls() {
        use PartId::*;
        let mut app = Harness::rx(320., 240., |cx| {
            let clicks = cx.input(0);
            let hot = cx.derive(move |cx| match cx[clicks] {
                0 => Edit::Layout {
                    row: true,
                    gap: Some(2),
                    children: vec![],
                },
                1 => Edit::Layout {
                    row: false,
                    gap: Some(3),
                    children: vec![
                        StaticNode::Box {
                            row: true,
                            gap: Some(1),
                            children: vec![
                                StaticNode::Text("left".into()),
                                StaticNode::Untranslated("right".into()),
                            ],
                        },
                        StaticNode::Text("same".into()),
                        StaticNode::Text("same".into()),
                    ],
                },
                _ => Edit::Layout {
                    row: false,
                    gap: None,
                    children: vec![],
                },
            });
            let panel = row()
                .id(Panel)
                .padding(Sides::ALL, px(5.))
                .style_with(|_, style| {
                    assert_eq!(style.padding, [Some(5.); 4]);
                    style.width(240.)
                })
                .child(
                    button()
                        .id(Toggle)
                        .width(40.)
                        .height(24.)
                        .on(Click, move |cx, _| cx[clicks] += 1),
                )
                .child(div().id(Sibling).width(20.).height(16.));
            column().child(layout(panel, hot)).into()
        });

        let control = app.element(Toggle).unwrap();
        let first = app.bounds(Toggle);
        assert_eq!(app.bounds(Sibling).x, first.right() + 8.);
        assert_eq!(app.bounds(Panel).height, 34.);
        app.focus(Toggle).click(Toggle);
        assert_eq!(app.element(Toggle), Some(control));
        assert!(app.is_focused(Toggle));
        assert_eq!(app.bounds(Panel).width, 240.);
        assert_eq!(app.bounds(Toggle), first);
        assert_eq!(app.bounds(Sibling).y, first.bottom() + 12.);
        assert_eq!(app.texts(), ["left", "right", "same", "same"]);
        assert_eq!(app.untranslated_texts(), ["right"]);
        let left = app.bounds(Target::Text("left"));
        assert_eq!(left.y, app.bounds(Sibling).bottom() + 12.);
        assert_eq!(app.bounds(Target::Text("right")).x, left.right() + 4.);

        app.click(Toggle);
        assert_eq!(app.element(Toggle), Some(control));
        assert!(app.is_focused(Toggle));
        assert!(app.texts().is_empty());
        assert!(app.untranslated_texts().is_empty());
        assert_eq!(app.bounds(Sibling).y, first.bottom());
        assert_eq!(app.bounds(Panel).height, 50.);
    }

    #[test]
    fn keyed_literals_move_without_losing_user_style_precedence() {
        use PartId::*;
        let mut app = Harness::rx(320., 240., |cx| {
            let swapped = cx.input(false);
            let hot = cx.derive(move |cx| {
                let mut children = vec![
                    StaticNode::Text("red".into()),
                    StaticNode::Text("blue".into()),
                ];
                if cx[swapped] {
                    children.reverse();
                }
                Edit::Layout {
                    row: true,
                    gap: Some(4),
                    children,
                }
            });
            let panel = column()
                .style_with(|_, style| style.width(240.))
                .style_with(|_, style| style.gap(Axes::BOTH, px(3.)))
                .child(
                    button()
                        .id(Toggle)
                        .width(40.)
                        .height(24.)
                        .on(Click, move |cx, _| cx[swapped] = !cx[swapped]),
                );
            column().child(layout(panel, hot)).into()
        });
        let red = app.element(Target::Text("red")).unwrap();
        let blue = app.element(Target::Text("blue")).unwrap();
        assert_eq!(app.texts(), ["red", "blue"]);
        assert_eq!(red.bounds().x, app.bounds(Toggle).right() + 3.);
        app.click(Toggle);
        assert_eq!(app.texts(), ["blue", "red"]);
        assert_eq!(app.element(Target::Text("red")), Some(red));
        assert_eq!(app.element(Target::Text("blue")), Some(blue));
        assert_eq!(blue.bounds().x, app.bounds(Toggle).right() + 3.);
    }
}
