//! Public model handles round-trip through component and element builders.
use craft_ui::{
    prelude::*,
    rx::components::{Button, CodeEditor},
};

#[name(Id)]
enum Ids {
    Replace,
    Source,
    Editor,
    Scroller,
    Jump,
    Offset,
    Anchor,
    Move,
    Close,
    Open,
}

#[derive(Default, Model)]
struct Viewport {
    offset: (f32, f32),
    point: (f32, f32),
}

#[derive(Model, Default)]
struct Page {
    #[model]
    viewport: Viewport,
    text: String,
    edits: Option<String>,
    caret: usize,
}

fn scroller<'b>(viewport: &'b ModelHandle<'b, Viewport, Page>) -> Element<'b> {
    column()
        .id(Ids::Scroller)
        .h(px(100.))
        .w(px(140.))
        .scroll_offset(viewport.offset)
        .child(div().h(px(400.)).flex_none())
}

#[test]
fn nested_model_tracks_scroll_clamping_and_anchor_position() {
    let mut a = Harness::rx(500., 420., |cx| {
        let state = cx.model_ref(Page::default());
        cx[state.viewport.point] = (250., 320.);
        column()
            .child(scroller(&state.viewport))
            .child(
                text(move |cx| Text::data(cx[state.viewport.offset].1.to_string())).id(Ids::Offset),
            )
            .child(
                Button::new(Text::untranslated("Jump"))
                    .id(Ids::Jump)
                    .on_click(move |cx| cx[state.viewport.offset] = (0., 900.)),
            )
            .child(
                Button::new(Text::untranslated("Move"))
                    .id(Ids::Move)
                    .on_click(move |cx| cx[state.viewport.point].0 += 60.),
            )
            .child(portal(div().id(Ids::Anchor).w(px(50.)).h(px(20.)).place(
                At::at_point(state.viewport.point, craft_ui::Placement::Top),
            )))
            .into()
    });
    let x = a.bounds(Ids::Anchor).x;
    a.scroll(Ids::Scroller, 35.);
    assert_eq!(a.text(Ids::Offset), "35");
    a.click(Ids::Jump);
    assert_eq!(a.text(Ids::Offset), "300");
    a.click(Ids::Move);
    assert_eq!(a.bounds(Ids::Anchor).x, x + 60.);
}

#[test]
fn keyed_editor_consumes_replacements_and_undo_updates_the_model() {
    let mut a = Harness::rx(540., 450., |cx| {
        let pages = cx.keyed::<u32, Page>();
        cx.insert(
            pages,
            5,
            Page {
                text: "before".into(),
                ..Default::default()
            },
        );
        let page = cx.cells_of(pages, &5);
        column()
            .child(
                CodeEditor::new(page.text)
                    .caret(page.caret)
                    .replacements(page.edits)
                    .id(Ids::Editor),
            )
            .child(
                Button::new(Text::untranslated("Replace"))
                    .id(Ids::Replace)
                    .on_click(move |cx| cx[page.edits] = Some("after 🦀".into())),
            )
            .child(
                text(move |cx| {
                    Text::data(format!("{} {}", cx[page.text], cx[page.edits].is_some()))
                })
                .id(Ids::Source),
            )
            .into()
    });
    for _ in 0..2 {
        a.click(Ids::Replace);
        assert_eq!(a.text(Ids::Source), "after 🦀 false");
        a.click(Ids::Editor)
            .press_with(Key::Char('z'), Modifiers::primary());
        assert_eq!(a.text(Ids::Source), "before false");
    }
}

#[test]
fn a_scope_can_keep_keyed_view_resources_alongside_owned_models() {
    let mut a = Harness::rx(350., 260., |cx| {
        let handles = cx.keyed();
        let page = cx.model_ref(Page::default());
        cx.insert(handles, 1, page);
        column()
            .child(
                Button::new(Text::untranslated("Open"))
                    .id(Ids::Open)
                    .on_click(move |cx| cx.insert(handles, 1, page)),
            )
            .child(
                Button::new(Text::untranslated("Close"))
                    .id(Ids::Close)
                    .on_click(move |cx| {
                        cx.remove(handles, &1);
                    }),
            )
            .child(
                text(move |cx| Text::data(cx.get(handles, &1).is_some().to_string()))
                    .id(Ids::Source),
            )
            .into()
    });
    a.click(Ids::Close);
    assert_eq!(a.text(Ids::Source), "false");
    a.click(Ids::Open);
    assert_eq!(a.text(Ids::Source), "true");
}

#[test]
fn rich_document_binding_observes_edits_and_resets_external_history() {
    use craft_ui::rx::components::{RichDocument, RichEditor, RichMark};
    #[derive(Model)]
    struct Article {
        body: RichDocument,
        changes: usize,
    }
    let mut app = Harness::rx(440., 380., |cx| {
        let a = cx.model(Article {
            body: RichDocument::plain("hello"),
            changes: 0,
        });
        let editor = RichEditor::new(cx, a.body.observed(move |cx, _| cx[a.changes] += 1));
        column()
            .child(editor.field(Text::untranslated("Body"), 3).id(Ids::Editor))
            .child(
                Button::new(Text::untranslated("Format"))
                    .id(Ids::Move)
                    .on_click(move |cx| {
                        assert!(editor.select(cx, 0..5));
                        assert!(editor.toggle(cx, RichMark::Bold));
                    }),
            )
            .child(
                Button::new(Text::untranslated("Load"))
                    .id(Ids::Open)
                    .on_click(move |cx| {
                        cx[a.body] = RichDocument::plain("猫");
                    }),
            )
            .child(
                Button::new(Text::untranslated("Undo"))
                    .id(Ids::Close)
                    .on_click(move |cx| {
                        editor.undo(cx);
                    }),
            )
            .child(
                text(move |cx| {
                    Text::data(format!(
                        "{} {} {}",
                        cx[a.body].text(),
                        cx[a.body].marks().len(),
                        cx[a.changes]
                    ))
                })
                .id(Ids::Source),
            )
            .into()
    });
    app.click(Ids::Move);
    assert_eq!(app.text(Ids::Source), "hello 1 1");
    app.click(Ids::Close);
    assert_eq!(app.text(Ids::Source), "hello 0 2");
    app.click(Ids::Move).click(Ids::Open).click(Ids::Close);
    assert_eq!(app.text(Ids::Source), "猫 0 3");
    app.focus(Ids::Editor);
    assert_eq!(app.text_input_state().unwrap().text, "猫");
    app.type_text("!");
    assert_eq!(app.text(Ids::Source), "猫! 0 4");
}
