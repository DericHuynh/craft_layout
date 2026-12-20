use super::{Binding, Changes, ColorChannel, Control, Disable, IntoBinding, Labeled, Prop, Slider};
use crate::a11y::Orientation;
use crate::rx::Text;
use crate::style::{Hsla, StyleRefinement, Styled};

/// A slider for one channel of a color. The track previews that channel's
/// range while the other color channels remain fixed.
pub struct ColorSlider<'b> {
    caps: crate::rx::Capabilities<'b>,
    value: Binding<'b, Hsla>,
    channel: ColorChannel,
    orientation: Orientation,
    label: Option<Text>,
    disabled: Option<Prop<'b, bool>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b> ColorSlider<'b> {
    /// Bind a horizontal slider to one channel of a color.
    pub fn new(value: impl IntoBinding<'b, Hsla>, channel: ColorChannel) -> Self {
        Self {
            caps: Default::default(),
            value: value.into_binding(), channel, orientation: Orientation::Horizontal,
            label: None, disabled: None, id: None, style: StyleRefinement::default(),
        }
    }

    /// Which way the color track runs. Vertical sliders increase upward.
    pub fn orientation(mut self, orientation: Orientation) -> Self { self.orientation = orientation; self }
}

impl Styled for ColorSlider<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Changes<'b> for ColorSlider<'b> {
    type Value = Hsla;
    fn value_slot(&mut self) -> &mut Binding<'b, Hsla> { &mut self.value }
}

impl Labeled for ColorSlider<'_> {
    fn label_slot(&mut self) -> &mut Option<Text> { &mut self.label }
}

impl<'b> Disable<'b> for ColorSlider<'b> {
    fn disabled_slot(&mut self) -> &mut Option<Prop<'b, bool>> { &mut self.disabled }
}

impl Control for ColorSlider<'_> {
    fn id_slot(&mut self) -> &mut Option<crate::name::NameId> { &mut self.id }
}

capabilities!(ColorSlider, caps => Focusable);

impl<'b> crate::rx::Component<'b> for ColorSlider<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let ColorSlider { caps, value, channel, orientation, label, disabled, id, style } = self;
        let value = cx.place(value);
        let channel_value = Binding::split(move |cx| channel.get(cx[value]), move |cx, next| {
            let previous = cx[value];
            let current = channel.set(previous, next);
            if previous != current { cx[value] = current; }
        });
        let mut slider = Slider::new(channel_value).range(0.0, channel.max())
            .orientation(orientation).color_track(value, channel)
            .visible_label(label.unwrap_or_else(|| channel.name().into()));
        *slider.disabled_slot() = disabled;
        *slider.id_slot() = id;
        *slider.style_mut() = style;
        caps.forward(slider)
    }
}
