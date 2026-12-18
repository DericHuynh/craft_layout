//! A small method-based app. Run with `cargo run --example editor`.
//! The harness drives real input and writes a snapshot, without an OS window.
use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, TextInput};

#[name(Id)]
enum Ids { Toggle, Title, Preview, Sidebar }

#[derive(Clone, Copy)]
struct Editor<'b> {
    title: Input<'b, String>,
    visible: Input<'b, bool>,
}

impl<'b> Editor<'b> {
    fn new(cx: &mut Ui<'b>) -> Self {
        Self { title: cx.input(String::new()), visible: cx.input(true) }
    }

    fn toolbar(self, _cx: &mut Ui<'b>) -> Button<'b> {
        Button::new(Text::untranslated("Toggle sidebar"))
            .id(Ids::Toggle)
            .on_click(move |cx| cx[self.visible] = !cx[self.visible])
    }

    fn sidebar(self, _cx: &mut Ui<'b>) -> Element<'b> {
        column().id(Ids::Sidebar).w(px(180.0)).bg(colors().muted)
            .padding(Sides::ALL, px(12.0)).gap(Axes::BOTH, px(6.0))
            .child(label(Text::untranslated("Open document")))
            .child(text_of(move |cx| &cx[self.title]))
    }

    fn content(self, _cx: &mut Ui<'b>) -> Element<'b> {
        column().w(px(300.0)).gap(Axes::BOTH, px(12.0))
            .child(TextInput::new(self.title).id(Ids::Title).label(Text::untranslated("Document title")))
            .child(text_of(move |cx| &cx[self.title]).id(Ids::Preview).font_size(px(24.0)))
    }

}

impl<'b> Component<'b> for Editor<'b> {
    fn view(self, cx: &mut Ui<'b>) -> impl IntoView<'b> {
        column().padding(Sides::ALL, px(20.0)).gap(Axes::BOTH, px(18.0))
            .child(self.toolbar(cx))
            .child(row().gap(Axes::BOTH, px(20.0))
                .child(show(move |cx| cx[self.visible])
                    .then(move |row| self.sidebar(row.cx).into()))
                .child(self.content(cx)))
    }
}

fn app<'b>(cx: &mut Ui<'b>) -> View<'b> {
    Editor::new(cx).into()
}

fn main() {
    #[cfg(not(feature = "inspector"))]
    let mut window = Harness::rx(560.0, 240.0, app);
    #[cfg(feature = "inspector")]
    let mut window = Harness::instrumented(560.0, 240.0, app);
    window.click(Ids::Title).type_text("Untitled");
    window.click(Ids::Toggle);
    assert!(!window.exists(Ids::Sidebar));
    #[cfg(feature = "inspector")]
    {
        window.frame();
        window.work();
    }
    window.click(Ids::Toggle);
    assert!(window.exists(Ids::Sidebar));
    assert_eq!(window.text(Ids::Preview), "Untitled");
    #[cfg(feature = "inspector")]
    {
        std::fs::create_dir_all("target").unwrap();
        std::fs::write("target/editor.html", window.inspector_html()).unwrap();
    }
    window.save_svg("target/frames/editor.svg");
}
