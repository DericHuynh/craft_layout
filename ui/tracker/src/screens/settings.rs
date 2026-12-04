//! Settings: theme, density and accent color.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use crate::model::Store;
use crate::{Density, Ids};
use craft_ui::rx::components::{Button, Switch};
use craft_ui::prelude::*;
use craft_ui::rx::{dark, pref};
use craft_ui::theme::set_dark;

const ACCENTS: [(&str, u32); 4] = [("Blue", 0x2563eb), ("Green", 0x16a34a), ("Purple", 0x9333ea), ("Orange", 0xea580c)];

pub fn screen<'b>(cx: &mut Ui<'b>, _store: &'b Store<'b>) -> View<'b> {
    let _ = cx;
    let mut accents = row().gap_2();
    for (n, (name, color)) in ACCENTS.into_iter().enumerate() {
        accents = accents.child(Button::new(craft_ui::rx::Text::data(name)).outline().id(Ids::Accent(n as u8)).on_click(move |_| set_theme((*theme()).clone().with_accent(rgb(color).into()))));
    }
    column()
        .gap_6()
        .max_w(px(560.0))
        .child(label(craft_ui::rx::Text::fixed("Settings")).text_xl().font_bold())
        .child(row().items_center().child(column().child(label(craft_ui::rx::Text::fixed("Dark mode")).font_semibold()).child(label(craft_ui::rx::Text::fixed("Follow the theme's dark colors")).text_sm().text_color(ColorToken::MutedForeground))).item(div(), |it| it.flex_1()).child(Switch::new(Binding::split(|cx| dark(cx), |_, on| set_dark(on))).accessibility_label(craft_ui::rx::Text::fixed("Dark mode")).id(Ids::DarkMode)))
        .child(row().items_center().child(column().child(label(craft_ui::rx::Text::fixed("Compact rows")).font_semibold()).child(label(craft_ui::rx::Text::fixed("Tighter lists")).text_sm().text_color(ColorToken::MutedForeground))).item(div(), |it| it.flex_1()).child(Switch::new(Binding::split(|cx| pref(cx, Density::Compact), |_, on| set_pref(Density::Compact, on))).accessibility_label(craft_ui::rx::Text::fixed("Compact rows")).id(Ids::Compact)))
        .child(column().gap_2().child(label(craft_ui::rx::Text::fixed("Accent")).font_semibold()).child(accents))
        .into()
}
