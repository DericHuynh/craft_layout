use super::{Binding, Changes, Control, IntoBinding, Labeled, Listbox, div};
use crate::a11y::{Orientation, Role};
use crate::rx::collection::Behavior;
use crate::rx::{Input, Text, Ui};
use crate::style::{Rgba, Sides, StyleRefinement, Styled};
use crate::style::tailwind::*;

use alloc::vec::Vec;

use super::color_name::{ColorNameMessage, color_name};

/// A swatch announced as an image with a perceptual color name.
pub struct ColorSwatch<'b> {
    caps: crate::rx::Capabilities<'b>,
    color: Rgba,
    color_name: Option<Text>,
    name: Option<Text>,
    labelled_by: Option<Input<'b, Option<crate::view::ElementRef>>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b> ColorSwatch<'b> {
    /// A sample of `color`.
    pub fn new(color: Rgba) -> Self {
        Self { caps: Default::default(), color, color_name: None, name: None, labelled_by: None, id: None, style: StyleRefinement::default() }
    }

    /// An app-supplied name for the color (for example, a brand color).
    pub fn color_name(mut self, name: impl Into<Text>) -> Self { self.color_name = Some(name.into()); self }

    /// Append the referenced element's name to the swatch's own color name.
    pub fn labelled_by_ref(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.labelled_by = Some(target);
        self
    }
}

impl Styled for ColorSwatch<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl Labeled for ColorSwatch<'_> {
    fn label_slot(&mut self) -> &mut Option<Text> { &mut self.name }
}

impl Control for ColorSwatch<'_> {
    fn id_slot(&mut self) -> &mut Option<crate::name::NameId> { &mut self.id }
}

capabilities!(ColorSwatch, caps => );

impl<'b> crate::rx::Component<'b> for ColorSwatch<'b> {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let ColorSwatch { caps, color, color_name: custom, name, labelled_by, id, style } = self;
        let color_name = custom.map_or_else(|| color_name(color), |name| name.words());
        let name = name.map_or_else(|| color_name.clone(), |name| alloc::format!("{color_name}, {}", name.words()));
        let mut swatch = div().size_6().rounded_sm().border_1().border_color(Sides::ALL, crate::theme::colors().border)
            .bg(color).role(Role::Image).aria_label(Text::data(name));
        if let Some(target) = labelled_by { swatch = swatch.aria_labelled_by_ref_with_own(target); }
        swatch.take_app_style(&style);
        swatch.id = id;
        caps.apply(swatch)
    }
}

/// A named listbox of color samples, with one tab stop. Move between samples
/// with the arrows and choose one with Enter, Space or a pointer press.
pub struct ColorSwatchPicker<'b> {
    caps: crate::rx::Capabilities<'b>,
    value: Binding<'b, Option<Rgba>>,
    colors: Vec<Rgba>,
    name: Option<Text>,
    labelled_by: Option<Input<'b, Option<crate::view::ElementRef>>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b> ColorSwatchPicker<'b> {
    /// The colors offered, bound to the current choice.
    pub fn new(value: impl IntoBinding<'b, Option<Rgba>>, colors: impl IntoIterator<Item = Rgba>) -> Self {
        Self { caps: Default::default(), value: value.into_binding(), colors: colors.into_iter().collect(), name: None, labelled_by: None,
            id: None, style: StyleRefinement::default() }
    }

    /// The visible element that labels the listbox.
    pub fn labelled_by_ref(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self { self.labelled_by = Some(target); self }
}

impl Styled for ColorSwatchPicker<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl Labeled for ColorSwatchPicker<'_> {
    fn label_slot(&mut self) -> &mut Option<Text> { &mut self.name }
}

impl Control for ColorSwatchPicker<'_> {
    fn id_slot(&mut self) -> &mut Option<crate::name::NameId> { &mut self.id }
}

impl<'b> Changes<'b> for ColorSwatchPicker<'b> {
    type Value = Option<Rgba>;
    fn value_slot(&mut self) -> &mut Binding<'b, Self::Value> { &mut self.value }
}

capabilities!(ColorSwatchPicker, caps => Scrollable);

impl<'b> crate::rx::Component<'b> for ColorSwatchPicker<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let ColorSwatchPicker { caps, value, colors, name, labelled_by, id, style } = self;
        let value = cx.place(value);
        let colors: &'b [Rgba] = cx.alloc(colors);
        let selected = Binding::split(
            move |cx| colors.iter().position(|color| Some(*color) == cx[value]),
            move |cx: &mut Ui<'b>, key: Option<usize>| {
                let color = key.and_then(|i| colors.get(i).copied());
                if cx[value] != color { cx[value] = color; }
            },
        );
        let mut palette = Listbox::labeled(move |_, &i: &usize| Text::data(color_name(colors[i])))
            .items(0..colors.len()).selection(selected).behavior(Behavior::Replace).disallow_empty()
            .select_on_focus(false).orientation(Orientation::Horizontal)
            .label(name.unwrap_or_else(|| ColorNameMessage::Palette.into()))
            .option(move |row| ColorSwatch::new(colors[row.key]).into());
        if let Some(source) = labelled_by { palette = palette.labelled_by_ref(source); }
        *palette.id_slot() = id;
        palette.style_mut().refine(&style);
        caps.forward(palette)
    }
}
