//! The gallery's own building blocks: cards, headings and stat tiles.

/// The blocks on the new API (`craft_ui::rx`).
pub mod rx {
    use craft_ui::prelude::*;
    use craft_ui::rx::{Element, div};

    /// A surface: rounded, bordered, raised a little.
    #[view]
    pub fn card() -> Element {
        div().gap_3().p_5().rounded_2xl().border_1().border_color(Sides::ALL, colors().border).bg(colors().background).text_color(colors().foreground).shadow_sm()
    }

    /// A page's title and what it shows.
    #[view]
    pub fn heading(title: impl craft_ui::name::Message, subtitle: impl craft_ui::name::Message) -> Element {
        div().gap_2().min_w(px(240.0))
            .child(div().text_3xl().font_extrabold().tracking_tight().child(label(title)))
            .child(div().text_base().text_color(colors().muted_foreground).child(label(subtitle)))
    }

    /// A card's title row: a label and, on the right, whatever `aside` is.
    #[view]
    pub fn card_title(title: impl craft_ui::name::Message, aside: impl craft_ui::rx::IntoView) -> Element {
        craft_ui::rx::row().items_center().justify_between().gap_2().child(div().text_sm().font_semibold().child(label(title))).child(aside)
    }

    /// Small print under a value.
    #[view]
    pub fn caption(view: impl craft_ui::rx::IntoView) -> Element {
        div().text_xs().text_color(colors().muted_foreground).child(view)
    }
}
