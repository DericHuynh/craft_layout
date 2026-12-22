use crate::ui::rx::{card, card_title, heading};
use craft_ui::{
    prelude::*,
    rx,
    rx::components::{TileGrid, Waterfall, virtual_tiles},
};

#[messages]
pub enum TilesMsg {
    #[text("Virtual layouts")]
    Title,
    #[text("Use the arrow keys, Page Up or Page Down to explore the visible tiles.")]
    Hint,
    #[text("Variable heights")]
    Masonry,
    #[text("Two-axis grid")]
    Matrix,
    #[text("Tile {0}")]
    Tile(usize),
    #[text("{0} × {1}")]
    Position(usize, usize),
}
use TilesMsg as M;
fn tile<'b>(label: M) -> rx::View<'b> {
    rx::div()
        .p_1()
        .size_full()
        .child(
            rx::div()
                .flex_1()
                .rounded_lg()
                .bg(colors().muted)
                .text_color(colors().foreground)
                .items_center()
                .justify_center()
                .text_sm()
                .font_medium()
                .tabular_nums()
                .child(rx::label(label)),
        )
        .into()
}
#[view]
pub fn page(cx: &mut rx::Ui) {
    let a = cx.input((0., 0.));
    let b = cx.input((0., 0.));
    let waterfall = Waterfall::new(6, 128., (0..10_000).map(|i| 56. + (i * 31 % 71) as f32));
    let masonry = virtual_tiles(cx, M::Masonry, waterfall, a, |_, i| tile(M::Tile(i + 1)));
    let grid = virtual_tiles(
        cx,
        M::Matrix,
        TileGrid::new(1000, 1000, 120., 48.),
        b,
        |_, i| tile(M::Position(i / 1000 + 1, i % 1000 + 1)),
    );
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Hint))
        .child(
            card()
                .child(card_title(M::Masonry, rx::div()))
                .child(masonry.h(px(280.0))),
        )
        .child(card().child(card_title(M::Matrix, rx::div())).child(grid.h(px(240.0))))
}
