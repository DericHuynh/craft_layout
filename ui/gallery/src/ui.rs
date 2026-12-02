//! The gallery's own building blocks: cards, headings and stat tiles.

use craft_ui::prelude::*;

/// A message's text in the active strings (its key in the identity
/// locale): for builders that take plain text.
pub fn t(message: impl Message) -> alloc::string::String {
    craft_ui::strings::text(&message)
}

/// The blocks on the new API (`craft_ui::rx`).
pub mod rx {
    use craft_ui::prelude::*;
    use craft_ui::rx::{Element, View, div, msg};

    /// A surface: rounded, bordered, raised a little.
    pub fn card<'b>() -> Element<'b> {
        div().gap_3().p_5().rounded_xl().border_1().border_color(colors().border).bg(colors().background).text_color(colors().foreground).shadow_sm()
    }

    /// A page's title and what it shows.
    pub fn heading<'b>(title: impl craft_ui::name::Message, subtitle: impl craft_ui::name::Message) -> Element<'b> {
        div().gap_1()
            .child(div().text_2xl().font_bold().tracking_tight().child(msg(title)))
            .child(div().text_sm().text_color(colors().muted_foreground).child(msg(subtitle)))
    }

    /// A card's title row: a label and, on the right, whatever `aside` is.
    pub fn card_title<'b>(title: impl craft_ui::name::Message, aside: impl craft_ui::rx::IntoView<'b>) -> Element<'b> {
        craft_ui::rx::row().items_center().justify_between().gap_2().child(div().text_sm().font_semibold().child(msg(title))).child(aside)
    }

    /// Small print under a value.
    pub fn caption<'b>(view: impl craft_ui::rx::IntoView<'b>) -> Element<'b> {
        div().text_xs().text_color(colors().muted_foreground).child(view)
    }
}
