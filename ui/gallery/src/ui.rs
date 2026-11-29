//! The gallery's own building blocks: cards, headings and stat tiles.

use craft_ui::prelude::*;

/// A surface: rounded, bordered, raised a little.
pub fn card<'a>() -> Div<'a> {
    v_flex().gap_3().p_5().rounded_xl().border_1().border_color(colors().border).bg(colors().background).text_color(colors().foreground).shadow_sm()
}

/// A page's title and what it shows.
pub fn heading<'a>(title: &'a str, subtitle: &'a str) -> Div<'a> {
    v_flex()
        .gap_1()
        .child(div().text_2xl().font_bold().tracking_tight().child(title))
        .child(div().text_sm().text_color(colors().muted_foreground).child(subtitle))
}

/// A card's title row: a label and, on the right, whatever `aside` is.
pub fn card_title<'a>(title: &'a str, aside: impl IntoView<'a>) -> Div<'a> {
    h_flex().justify_between().gap_2().child(div().text_sm().font_semibold().child(title)).child(aside)
}

/// Small print under a value.
pub fn caption<'a>(text: impl IntoText<'a>) -> Div<'a> {
    craft_ui::view::text(text).text_xs().text_color(colors().muted_foreground)
}
