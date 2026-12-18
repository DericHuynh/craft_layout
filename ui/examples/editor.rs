//! A small method-based app. Run with `cargo run --example editor`.
//! The harness drives real input and writes a snapshot, without an OS window.
use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, TextInput};

#[name(Id)]
enum Ids { Toggle, Title, Preview, Sidebar }

#[view]
struct Editor {
    title: Input<String>,
    visible: Input<bool>,
}

#[view]
impl Editor {
    fn new(cx: &mut Ui) -> Self {
        Self { title: cx.input(String::new()), visible: cx.input(true) }
    }

    fn toolbar(self, _cx: &mut Ui) -> Button {
        Button::new(Text::untranslated("Toggle sidebar"))
            .id(Ids::Toggle)
            .on_click(move |cx| cx[self.visible] = !cx[self.visible])
    }

    fn sidebar(self, _cx: &mut Ui) -> Element {
        column().id(Ids::Sidebar).w(px(180.0)).bg(colors().muted)
            .padding(Sides::ALL, px(12.0)).gap(Axes::BOTH, px(6.0))
            .child(label(Text::untranslated("Open document")))
            .child(text_of(move |cx| &cx[self.title]))
    }

    fn content(self, _cx: &mut Ui) -> Element {
        column().w(px(300.0)).gap(Axes::BOTH, px(12.0))
            .child(TextInput::new(self.title).id(Ids::Title).label(Text::untranslated("Document title")))
            .child(text_of(move |cx| &cx[self.title]).id(Ids::Preview).font_size(px(24.0)))
    }

}

#[view]
impl Component for Editor {
    fn view(self, cx: &mut Ui) -> impl IntoView {
        column().padding(Sides::ALL, px(20.0)).gap(Axes::BOTH, px(18.0))
            .child(self.toolbar(cx))
            .child(row().gap(Axes::BOTH, px(20.0))
                .child(show(move |cx| cx[self.visible])
                    .then(move |row| self.sidebar(row.cx).into()))
                .child(self.content(cx)))
    }
}

#[view]
fn app(cx: &mut Ui) -> View {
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
