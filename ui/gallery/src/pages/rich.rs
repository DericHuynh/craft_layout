//! One document for formatting commands, keyboard shortcuts and paste.
use crate::ui::rx::{card, heading};
use alloc::{borrow::ToOwned, vec::Vec};
use craft_ui::{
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
    for (label, mark) in [
        (M::Bold, RichMark::Bold),
        (M::Italic, RichMark::Italic),
        (M::Underline, RichMark::Underline),
        (
            M::Link,
            RichMark::Link(Url::from_static("https://www.w3.org/TR/WCAG22/")),
        ),
    ] {
        let current = mark.clone();
        buttons = buttons.child(
            Button::new(label)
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
                .outline()
                .on_click(move |cx| editor.bullets(cx)),
        )
        .child(Button::new(M::Undo).ghost().on_click(move |cx| {
            editor.undo(cx);
        }))
        .child(Button::new(M::Redo).ghost().on_click(move |cx| {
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
            .child(rx::label(M::Notes))
            .child(buttons)
            .child(editor.field(M::Notes, 6).node_ref(node))
            .child(rx::text(move |cx| M::Selection(editor.selection(cx).len())))
            .child(
                rx::div()
                    .role(Role::Group)
                    .aria_label(M::Links)
                    .child(links),
            ),
    )
}
