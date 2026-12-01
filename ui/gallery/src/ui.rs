//! The gallery's own building blocks: cards, headings and stat tiles.

use craft_ui::prelude::*;

/// A surface: rounded, bordered, raised a little.
pub fn card<'a>() -> Div<'a> {
    column().gap_3().p_5().rounded_xl().border_1().border_color(colors().border).bg(colors().background).text_color(colors().foreground).shadow_sm()
}

/// A page's title and what it shows.
pub fn heading<'a>(title: impl IntoText<'a>, subtitle: impl IntoText<'a>) -> Div<'a> {
    column()
        .gap_1()
        .child(column().text_2xl().font_bold().tracking_tight().child(text(title)))
        .child(column().text_sm().text_color(colors().muted_foreground).child(text(subtitle)))
}

/// A card's title row: a label and, on the right, whatever `aside` is.
pub fn card_title<'a>(title: impl IntoText<'a>, aside: impl IntoView<'a>) -> Div<'a> {
    row().items_center().justify_between().gap_2().child(column().text_sm().font_semibold().child(text(title))).child(aside)
}

/// Small print under a value.
pub fn caption<'a>(text: impl IntoText<'a>) -> Div<'a> {
    craft_ui::view::text(text).text_xs().text_color(colors().muted_foreground)
}

/// A message's text in the active strings (its key in the identity
/// locale): for builders that take plain text.
pub fn t(message: impl Message) -> alloc::string::String {
    craft_ui::strings::text(&message)
}
