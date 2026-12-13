//! A template's holes (`docs/design/HoleComponentRearchictecture.md`, step
//! 1), checked against a hand count of the inbox row (`tests/memory.rs`'s
//! list). `--nocapture` prints the analysis.
use craft_ui::prelude::*;
use craft_ui::rx::holes::{HoleKind, record_holes, take_holes};

#[derive(Clone, PartialEq)]
struct Msg { sender: String, subject: String, preview: String, time: String, unread: bool, starred: bool, tags: u32 }

fn inbox(n: u32) -> Harness {
    Harness::rx(800.0, 600.0, move |cx| {
        let msgs = cx.keyed::<u32, Msg>();
        for i in 0..n {
            cx.insert(msgs, i, Msg { sender: format!("Sender {i}"), subject: format!("Subject {i}"), preview: format!("Preview {i}"), time: format!("{}:00", i % 24), unread: i % 3 == 0, starred: i % 5 == 0, tags: i % 8 });
        }
        let shown = cx.filter(msgs, |_, _| true);
        column().child(for_each_in(shown).template(move |Template { item, .. }| {
            let tag = move |b: u32| row().px(px(6.0)).rounded_sm().bg(rgb(0xeef2ff))
                .style_with(move |cx, s| if cx[item].tags & (1 << b) != 0 { s } else { s.hidden() })
                .child(label(Text::data("tag")).text_xs());
            let button = |w: &'static str| row().px_2().rounded_md().border_1().child(label(Text::data(w)).text_xs());
            row().p_3().gap_3().border_1()
                .style_with(move |cx, s| s.bg(if cx[item].starred { rgb(0xeff6ff) } else { rgb(0xffffff) }))
                .child(column().size_10().rounded_full().bg(rgb(0x4f46e5)).items_center().justify_center()
                    .child(text(move |cx| Text::data(format!("S{}", cx[item].tags))).text_sm().font_bold()))
                .child(column().min_w_0().gap_1()
                    .child(row().items_center().gap_2()
                        .child(column().size_2().rounded_full().bg(rgb(0x2563eb)).style_with(move |cx, s| if cx[item].unread { s } else { s.hidden() }))
                        .child(text(move |cx| Text::data(cx[item].sender.clone())).text_sm().style_with(move |cx, s| if cx[item].unread { s.font_bold() } else { s.font_normal() }))
                        .child(column())
                        .child(text(move |cx| Text::data(cx[item].time.clone())).text_xs()))
                    .child(text(move |cx| Text::data(cx[item].subject.clone())).text_sm())
                    .child(text(move |cx| Text::data(cx[item].preview.clone())).text_sm())
                    .child(row().gap_1p5().child(tag(0)).child(tag(1)).child(tag(2)))
                    .child(row().gap_2().child(button("Reply")).child(button("Archive")).child(button("Star"))))
                .into()
        })).into()
    })
}

#[test]
fn inbox_row_holes_match_a_hand_count() {
    record_holes(true);
    let mut app = inbox(20);
    let _ = app.frame();
    record_holes(false);
    let templates = take_holes();
    assert_eq!(templates.len(), 1, "one template compiled, whatever the rows");
    let t = &templates[0];
    println!("{}", t.render());
    // By hand: the row, its avatar and text; the middle column; the
    // sender line (dot, sender, spacer, time); subject; preview; the tags
    // row and three tags with their labels; the buttons row and three
    // buttons with their labels.
    assert_eq!(t.sites.len(), 25);
    // Texts read per row: avatar, sender, time, subject, preview. The six
    // labels ("tag", "Reply", ...) are the same in every row.
    assert_eq!(t.count(HoleKind::Text), 5);
    assert_eq!(t.sites.iter().filter(|s| s.fixed_text).count(), 6);
    // Styles computed per row: the row (starred), the dot (unread), the
    // sender (unread) and the three tags (their bits).
    assert_eq!(t.count(HoleKind::Style), 6);
    for kind in [HoleKind::Conditions, HoleKind::State, HoleKind::Input, HoleKind::Semantics] { assert_eq!(t.count(kind), 0, "{kind:?}"); }
    // Every hole here can change a layout.
    assert_eq!(t.holes.iter().filter(|h| h.layout).count(), 11);
    // The subtrees reading no hole, laid out once for every row: the
    // spacer, the six labels, the buttons row and its three buttons.
    assert_eq!(t.fixed_subtrees(), 11);
    // A tag's subtree reads its own style alone; the tags row reads three.
    let tags_row = t.sites.iter().position(|s| s.depth == 2 && t.reads(t.sites.iter().position(|x| core::ptr::eq(x, s)).unwrap()).count() == 3).expect("the tags row");
    assert!(t.reads(tags_row).all(|h| h.kind == HoleKind::Style));
    assert_eq!(t.layout_reads(0).count(), 11, "the row reads every hole");
}

#[test]
fn analysis_is_off_unless_asked() {
    let mut app = inbox(3);
    let _ = app.frame();
    assert!(take_holes().is_empty());
}
