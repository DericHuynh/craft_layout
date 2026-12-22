//! One document for formatting commands, keyboard shortcuts and paste.
use crate::ui::rx::{caption, card, card_title, heading};
use alloc::{borrow::ToOwned, vec::Vec};
use craft_ui::{
    components::{IconName, Size},
    prelude::*,
    rx,
    rx::components::{Button, Link, RichDocument, RichEditor, RichMark},
    url::Url,
};
#[messages]
pub enum RichMsg {
    #[text("Rich text")]
    Title,
    #[text(
        "Select text to format it, or paste Markdown. Undo restores both the words and their formatting."
    )]
    Hint,
    #[text("Project notes")]
    Notes,
    #[text("Write a short summary of the meeting.")]
    Sample,
    #[text("Bold")]
    Bold,
    #[text("Italic")]
    Italic,
    #[text("Underline")]
    Underline,
    #[text("Bullets")]
    List,
    #[text("Link to WCAG")]
    Link,
    #[text("Undo")]
    Undo,
    #[text("Redo")]
    Redo,
    #[text("Formatting")]
    Tools,
    #[text("Links in this document")]
    Links,
    #[text("Selection in bytes ({0})")]
    Selection(usize),
}
use RichMsg as M;

#[view]
pub fn page(cx: &mut rx::Ui) {
    let editor = RichEditor::new(cx, RichDocument::plain(Text::from(M::Sample).words()));
    let node = cx.node_ref();
    let mut buttons = rx::row()
        .role(Role::Group)
        .aria_label(M::Tools)
        .flex_wrap()
        .gap_2();
    for (label, icon, mark) in [
        (M::Bold, IconName::Bold, RichMark::Bold),
        (M::Italic, IconName::Italic, RichMark::Italic),
        (M::Underline, IconName::Underline, RichMark::Underline),
        (
            M::Link,
            IconName::ExternalLink,
            RichMark::Link(Url::from_static("https://www.w3.org/TR/WCAG22/")),
        ),
    ] {
        let current = mark.clone();
        buttons = buttons.child(
            Button::new(label)
                .icon(icon)
                .with_size(Size::Small)
                .outline()
                .pressed(move |cx| editor.document(cx).contains(editor.selection(cx), &current))
                .disabled(move |cx| editor.selection(cx).is_empty())
                .on_click(move |cx| {
                    editor.toggle(cx, mark.clone());
                    if let Some(n) = cx[node] {
                        n.focus();
                    }
                }),
        );
    }
    buttons = buttons
        .child(
            Button::new(M::List)
                .with_size(Size::Small)
                .outline()
                .on_click(move |cx| editor.bullets(cx)),
        )
        .child(Button::new(M::Undo).icon(IconName::Undo).ghost().with_size(Size::Small).on_click(move |cx| {
            editor.undo(cx);
        }))
        .child(Button::new(M::Redo).icon(IconName::Redo).ghost().with_size(Size::Small).on_click(move |cx| {
            editor.redo(cx);
        }));
    let links = rx::for_each(move |cx| {
        let doc = editor.document(cx);
        doc.marks()
            .iter()
            .filter_map(|r| match &r.mark {
                RichMark::Link(url) => Some((
                    r.bytes.start,
                    doc.text()[r.bytes.clone()].to_owned(),
                    url.clone(),
                )),
                _ => None,
            })
            .collect::<Vec<_>>()
    })
    .key(|r| (r.0, r.1.clone(), r.2.as_str().to_owned()))
    .row(|r| {
        let (_, title, url) = r.cx[r.item].clone();
        Link::new(Text::data(title)).href(url).into()
    });
    rx::div().gap_6().child(heading(M::Title, M::Hint)).child(
        card()
            .child(card_title(M::Notes, caption(rx::text(move |cx| M::Selection(editor.selection(cx).len()))).tabular_nums()).flex_wrap())
            .child(buttons)
            .child(editor.field(M::Notes, 6).node_ref(node))
            .child(
                rx::div()
                    .gap_2()
                    .role(Role::Group)
                    .aria_label(M::Links)
                    .child(links),
            ),
    )
}
