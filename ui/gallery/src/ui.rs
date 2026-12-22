//! The gallery's own building blocks: cards, headings and stat tiles.

/// The blocks on the new API (`craft_ui::rx`).
pub mod rx {
    use craft_ui::prelude::*;
    use craft_ui::rx::{Element, div};

    /// A surface: rounded, bordered, raised a little.
    pub fn card<'b>() -> Element<'b> {
        div().gap_3().p_5().rounded_xl().border_1().border_color(Sides::ALL, colors().border).bg(colors().background).text_color(colors().foreground).shadow_sm()
    }

    /// A page's title and what it shows.
    pub fn heading<'b>(title: impl craft_ui::name::Message, subtitle: impl craft_ui::name::Message) -> Element<'b> {
        div().gap_2().min_w(px(240.0))
            .child(div().text_3xl().font_bold().tracking_tight().child(label(title)))
            .child(div().text_sm().text_color(colors().muted_foreground).child(label(subtitle)))
    }

    /// A card's title row: a label and, on the right, whatever `aside` is.
    pub fn card_title<'b>(title: impl craft_ui::name::Message, aside: impl craft_ui::rx::IntoView<'b>) -> Element<'b> {
        craft_ui::rx::row().items_center().justify_between().gap_2().child(div().text_sm().font_semibold().child(label(title))).child(aside)
    }

    /// A label and a prominent value for use inside cards or summary rows.
    pub fn metric<'b>(name: impl craft_ui::name::Message, value: impl craft_ui::rx::IntoView<'b>) -> Element<'b> {
        div().gap_1()
            .child(caption(label(name)).font_medium())
            .child(div().text_xl().font_semibold().tracking_tight().child(value))
    }

    /// Small print under a value.
    pub fn caption<'b>(view: impl craft_ui::rx::IntoView<'b>) -> Element<'b> {
        div().text_xs().text_color(colors().muted_foreground).child(view)
    }
}
