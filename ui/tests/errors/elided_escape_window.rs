#![deny(mismatched_lifetime_syntaxes, elided_lifetimes_in_paths)]
use craft_ui::prelude::*;
#[view]
struct Editor { title: Input<String> }
#[view]
impl Editor {
    fn new(cx: &mut Ui) -> Self { Self { title: cx.input(String::from("A")) } }
    fn text(self) -> Element { text_of(move |cx| &cx[self.title]) }
}

fn main() {
    let _ = Harness::rx(300.,200.,|cx| {
        let editor = Editor::new(cx);
        let _ = Harness::rx(300.,200.,move |inner| {
            inner[editor.title].push('!');
            column().into()
        });
        editor.text().into()
    });
}
