#![deny(mismatched_lifetime_syntaxes, elided_lifetimes_in_paths)]
use craft_ui::prelude::*;
#[derive(Clone, Copy)]
struct Editor<'b> { title: Input<'b, String> }
impl<'b> Editor<'b> {
    fn new(cx: &mut Ui<'b>) -> Self { Self { title: cx.input(String::from("A")) } }
    fn text(self) -> Element<'b> { text_of(move |cx| &cx[self.title]) }
}

fn main() {
    let _ = Harness::rx(300.,200.,|cx| {
        let parent = cx.input(None);
        show(|_| true).then_element(move |row| {
            let child = Editor::new(row.cx);
            row.cx[parent] = Some(child);
            child.text()
        }).into()
    });
}
