//! Every kit component takes the style helpers (`Styled`), applied to its
//! root over the component's own: here a width, read from where the next
//! sibling starts (or, for those that open as overlays, from their card).

use craft_ui::prelude::*;
use craft_ui::rx::components::*;
use craft_ui::rx::View;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { After, Card }
impl Names<kind::Id> for Ids {}

const W: f32 = 123.0;

/// Where a marker after `make`'s view starts in a row: its width.
fn width_of(make: impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b> + 'static) -> f32 {
    let app = Harness::rx(800.0, 600.0, move |cx| {
        let view = make(cx);
        row().items_start().child(view).child(div().id(Ids::After).w(px(1.0)).h(px(1.0))).into()
    });
    app.bounds(Ids::After).x
}

/// The width of an overlay component's card, opened.
fn card_width(make: impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b> + 'static) -> f32 {
    let app = Harness::rx(800.0, 600.0, move |cx| column().child(make(cx)).into());
    app.bounds(Ids::Card).width
}

macro_rules! in_flow {
    ($($name:ident: |$cx:ident| $make:expr;)*) => {$(
        #[test]
        fn $name() {
            let x = width_of(|$cx| $make.w(px(W)).into());
            assert!((x - W).abs() < 0.5, "{} is {x} wide, not {W}", stringify!($name));
        }
    )*};
}

in_flow! {
    calendar: |cx| Calendar::new(cx.input(None::<craft_ui::intl::Date>));
    date_picker: |cx| DatePicker::new(cx.input(None::<craft_ui::intl::Date>));
    carousel: |cx| Carousel::new(cx.input(0usize)).slide(label(Text::untranslated("One")));
    chart: |_cx| Chart::bars(|_| vec![("a", 1.0f32), ("b", 2.0)]);
    sankey: |_cx| Sankey::new(|_| vec![("a", "b", 1.0f32)], |_, n: &&str| Text::data(*n));
    color_picker: |cx| ColorPicker::new(cx.input(None));
    dropdown_menu: |_cx| DropdownMenu::new().trigger(Button::new(Text::untranslated("Menu")));
    menu_bar: |_cx| MenuBar::new();
    field: |cx| Field::new(Text::untranslated("Name"), TextInput::new(cx.input(String::new())));
    number_input: |cx| NumberInput::new(cx.input(1.0f32));
    list: |cx| List::new(cx.input(None::<u32>)).items([1u32, 2, 3]);
    resizable: |_cx| Resizable::horizontal().panel(ResizablePanel::new(div())).panel(ResizablePanel::new(div()));
    scroll_area: |_cx| ScrollArea::new(label(Text::untranslated("Body")));
    settings: |_cx| Settings::new();
    sidebar: |_cx| Sidebar::new();
    table: |cx| { let rows = cx.keyed::<u32, String>(); Table::new(rows).column(|c| c.text(Text::untranslated("Name"), |_, s: &String| Text::data(s.clone()))) };
    time_field: |cx| TimeField::new(cx.input(None));
    title_bar: |_cx| TitleBar::new();
    toggle: |cx| Toggle::new(cx.input(false)).icon(craft_ui::components::IconName::Check);
}

#[test]
fn overlays_style_their_card() {
    let dialog = card_width(|cx| AlertDialog::new(cx.input(true)).title(Text::untranslated("Sure?")).id(Ids::Card).w(px(W)).into());
    assert!((dialog - W).abs() < 0.5, "alert dialog card {dialog}");
    let sheet = card_width(|cx| Sheet::new(cx.input(true)).id(Ids::Card).w(px(W)).into());
    assert!((sheet - W).abs() < 0.5, "sheet panel {sheet}");
    let palette = card_width(|cx| CommandPalette::new(cx.input(true)).id(Ids::Card).w(px(W)).into());
    assert!((palette - W).abs() < 0.5, "command palette card {palette}");
}
