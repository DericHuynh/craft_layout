//! Display: labels, tags, badges, progress, alerts, links, empty states, group boxes, avatars, description lists.

#[allow(unused_imports)]
#[allow(unused_imports)]
use super::{Control, Disable};
use super::*;
#[allow(unused_imports)]
use crate::rx::{IntoView, Sub};

/// A label, with optional muted secondary text, after the kit's `Label`:
/// marked required, dimmed while disabled, and focusing the control it
/// names when pressed (`for_control`).
pub struct Label<'b> {
    metadata: crate::rx::Metadata,
    text: crate::rx::Text,
    secondary: Option<crate::rx::Text>,
    required: bool,
    disabled: Option<Prop<'b, bool>>,
    control: Option<crate::rx::Input<'b, Option<crate::view::ElementRef>>>,
    style: StyleRefinement,
}

impl Styled for Label<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Label<'b> {
    /// A label showing `text`.
    pub fn new(text: impl Into<crate::rx::Text>) -> Self { Label { metadata: Default::default(), text: text.into(), secondary: None, required: false, disabled: None, control: None, style: StyleRefinement::default() } }
    /// Muted text after the label.
    pub fn secondary(mut self, text: impl Into<crate::rx::Text>) -> Self { self.secondary = Some(text.into()); self }
    /// Marks what it names as required: an asterisk in the danger color,
    /// read as "required".
    pub fn required(mut self) -> Self { self.required = true; self }
    /// A press on it focuses the control `slot` holds (filled by the
    /// control's `.node_ref(slot)`), or the first control in it, as an
    /// HTML `<label for>` does.
    pub fn for_control(mut self, slot: crate::rx::Input<'b, Option<crate::view::ElementRef>>) -> Self { self.control = Some(slot); self }
}

accessible!(Label, metadata);

impl<'b> crate::rx::Component<'b> for Label<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        use crate::looks::LabelPart;
        let Label { metadata, text, secondary, required, disabled, control, style } = self;
        let disabled = cx.disabled_flag(disabled);
        let mut row = crate::rx::row().look(&kit::<crate::looks::Label>(&LabelPart::Root)).child(text.element())
            .style_with(move |cx, s| if disabled.holds(cx) { s.opacity(0.5) } else { s });
        if required {
            row = row.child(div().look(&kit::<crate::looks::Label>(&LabelPart::Required)).role(Role::Text).aria_label(crate::strings::KitMessage::Required).child(crate::rx::Text::data("*").element()));
        }
        if let Some(secondary) = secondary {
            row = row.child(div().look(&kit::<crate::looks::Label>(&LabelPart::Secondary)).child(secondary.element()));
        }
        if let Some(slot) = control {
            row = row.cursor_pointer().on(crate::rx::Click, move |cx, _| if !disabled.holds(cx) && let Some(el) = cx[slot] { el.focus_within(); });
        }
        row.style.refine(&style);
        metadata.apply(row)
    }
}

/// A key or shortcut, after the kit's `Kbd`: one cap, or one per key of a
/// combination (`Kbd::combo(["Ctrl", "K"])`).
pub struct Kbd {
    metadata: crate::rx::Metadata, keys: Vec<crate::rx::Text>, size: Option<Size>, style: StyleRefinement }

impl Styled for Kbd {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl Kbd {
    /// A key or shortcut showing `keys`.
    pub fn new(keys: impl Into<crate::rx::Text>) -> Self { Kbd { metadata: Default::default(), keys: alloc::vec![keys.into()], size: None, style: StyleRefinement::default() } }
    /// A combination, a cap for each key in order (`["Ctrl", "Shift", "P"]`).
    pub fn combo(keys: impl IntoIterator<Item = impl Into<crate::rx::Text>>) -> Self { Kbd { metadata: Default::default(), keys: keys.into_iter().map(Into::into).collect(), size: None, style: StyleRefinement::default() } }
}

accessible!(owned Kbd, metadata);

impl<'b> crate::rx::Component<'b> for Kbd {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let size = crate::env::control_size(cx, self.size);
        kbd(self, size)
    }

    fn into_component_view(self) -> View<'b> {
        match self.size {
            Some(size) => kbd(self, Some(size)),
            None => crate::rx::view(move |cx| self.view(cx).into_view()),
        }
    }
}

#[crate::view]
fn kbd<'b>(k: Kbd, size: Option<Size>) {
    // At a size, each cap is that size's height (a cap's own text stays small).
    let cap = |key: crate::rx::Text| sized::maybe(crate::rx::row().items_center().look(&kit::<crate::looks::Kbd>(&())).text_no_wrap(), size, |cap, size| cap.h(crate::style::px(size.height())).min_w(crate::style::px(size.height())).px(crate::style::px(size.padding_x() / 2.0))).child(key.element());
    let mut keys = k.keys;
    let mut row = if keys.len() == 1 { cap(keys.remove(0)) } else { keys.into_iter().fold(crate::rx::row().items_center().gap_1(), |row, key| row.child(cap(key))) };
    row.style.refine(&k.style);
    k.metadata.apply(row)
}

/// A line between content, horizontal unless `vertical`, optionally
/// labeled, after the kit's `Separator`.
pub struct Separator {
    metadata: crate::rx::Metadata, label: Option<crate::rx::Text>, vertical: bool, dashed: bool, decorative: bool, id: Option<crate::name::NameId>, style: StyleRefinement }

impl Styled for Separator {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl Separator {
    /// A horizontal line.
    pub fn horizontal() -> Self { Separator { metadata: Default::default(), label: None, vertical: false, dashed: false, decorative: false, id: None, style: StyleRefinement::default() } }
    /// A vertical line.
    pub fn vertical() -> Self { Separator { vertical: true, ..Self::horizontal() } }
    /// A dashed line instead of a solid one.
    pub fn dashed(mut self) -> Self { self.dashed = true; self }
    /// Only drawn: no separator to assistive technology (ARIA
    /// `presentation`), where the line is decoration.
    pub fn decorative(mut self) -> Self { self.decorative = true; self }
}

accessible!(owned Separator, metadata);

impl<'b> crate::rx::Component<'b> for Separator {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        use crate::looks::SeparatorPart;
        let line = |vertical: bool, dashed: bool| -> Element<'b> {
            let line = if vertical { div().w_px().h_fill().border_l_1() } else { div().h_px().border_t_1() };
            let line = line.look(&kit::<crate::looks::Separator>(&SeparatorPart::Line));
            if dashed { line.border_dashed() } else { line }
        };
        let mut root = match self.label {
            // Its words name it: read once, as the separator's name.
            Some(text) if !self.vertical => crate::rx::row().items_center().aria_label(text.clone())
                .look(&kit::<crate::looks::Separator>(&SeparatorPart::Labeled))
                .child(line(false, self.dashed).flex_1())
                .child(div().text_no_wrap().child(text.element()))
                .child(line(false, self.dashed).flex_1()),
            _ => {
                let line = line(self.vertical, self.dashed);
                if self.vertical { line } else { line.w_full() }
            }
        };
        // A separator to assistive technology (ARIA `separator`, which
        // way it runs), not a stray box; or, decorative, nothing.
        if self.decorative {
            root = root.role(crate::a11y::Role::Presentation);
        } else {
            root = root.role(crate::a11y::Role::Separator);
            if self.vertical { root = root.aria_orientation(crate::a11y::Orientation::Vertical); }
        }
        root.id = self.id;
        root.style.refine(&self.style);
        self.metadata.apply(root).into()
    }
}


/// A short label in a colored pill, after the kit's `Tag`.
pub struct Tag {
    metadata: crate::rx::Metadata, text: crate::rx::Text, variant: ButtonVariant, size: Option<Size>, outline: bool, rounded_full: bool, style: StyleRefinement }

impl Styled for Tag {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl Tag {
    /// A tag showing `text`, secondary and medium-sized.
    pub fn new(text: impl Into<crate::rx::Text>) -> Self { Tag { metadata: Default::default(), text: text.into(), variant: ButtonVariant::Secondary, size: None, outline: false, rounded_full: false, style: StyleRefinement::default() } }
    /// The tag's color variant.
    pub fn with_variant(mut self, variant: ButtonVariant) -> Self { self.variant = variant; self }
    /// The primary color.
    pub fn primary(self) -> Self { self.with_variant(ButtonVariant::Primary) }
    /// The success color.
    pub fn success(self) -> Self { self.with_variant(ButtonVariant::Success) }
    /// The info color.
    pub fn info(self) -> Self { self.with_variant(ButtonVariant::Info) }
    /// The warning color.
    pub fn warning(self) -> Self { self.with_variant(ButtonVariant::Warning) }
    /// The danger color.
    pub fn danger(self) -> Self { self.with_variant(ButtonVariant::Danger) }
    /// An outlined tag instead of a filled one.
    pub fn outline(mut self) -> Self { self.outline = true; self }
    /// Fully rounded ends.
    pub fn rounded_full(mut self) -> Self { self.rounded_full = true; self }
    /// At `size`: that size's height, as the controls of a row
    /// (unsized, its subtree's [`ControlSize`](crate::env::ControlSize),
    /// else a pill as tall as its text).
    pub fn with_size(mut self, size: Size) -> Self { self.size = Some(size); self }
}

accessible!(owned Tag, metadata);

impl<'b> crate::rx::Component<'b> for Tag {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let size = crate::env::control_size(cx, self.size);
        tag(self, size)
    }

    fn into_component_view(self) -> View<'b> {
        match self.size {
            Some(size) => tag(self, Some(size)),
            None => crate::rx::view(move |cx| self.view(cx).into_view()),
        }
    }
}

#[crate::view]
fn tag<'b>(t: Tag, size: Option<Size>) {
    let options = crate::looks::TagOptions { variant: t.variant, size: size.unwrap_or(Size::Medium), outline: t.outline, rounded_full: t.rounded_full };
    let content = t.text.element();
    let mut row = sized::maybe(crate::rx::row().items_center().look(&kit::<crate::looks::Tag>(&options)), size, |tag, size| tag.h(crate::style::px(size.height()))).child(content);
    row.style.refine(&t.style);
    t.metadata.apply(row)
}

/// A count, dot or icon over the top-right corner of a child, after the
/// kit's `Badge`. The count follows cells; zero shows nothing.
pub struct Badge<'b> {
    metadata: crate::rx::Metadata,
    count: Box<dyn Fn(&Ctx<'b>) -> usize + 'b>,
    max: usize,
    dot: bool,
    icon: Option<crate::components::IconName>,
    color: Option<crate::style::Color>,
    child: Option<View<'b>>,
    style: StyleRefinement,
}

impl Styled for Badge<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Badge<'b> {
    /// A badge with no count, mark or child yet.
    pub fn new() -> Self { Badge { metadata: Default::default(), count: Box::new(|_| 0), max: 99, dot: false, icon: None, color: None, child: None, style: StyleRefinement::default() } }
    /// The count, following cells; zero shows nothing.
    pub fn count(mut self, f: impl Fn(&Ctx<'b>) -> usize + 'b) -> Self { self.count = Box::new(f); self }
    /// The largest count shown; above it shows `max+` (default 99).
    pub fn max(mut self, max: usize) -> Self { self.max = max; self }
    /// A dot instead of the count.
    pub fn dot(mut self) -> Self { self.dot = true; self }
    /// An icon instead of the count.
    pub fn icon(mut self, icon: crate::components::IconName) -> Self { self.icon = Some(icon); self }
    /// The mark's color (default the theme's danger color).
    pub fn color(mut self, color: impl Into<crate::style::Color>) -> Self { self.color = Some(color.into()); self }
    /// The view the badge marks.
    pub fn child(mut self, child: impl crate::rx::IntoView<'b>) -> Self { self.child = Some(child.into_view()); self }
}

impl Default for Badge<'_> {
    fn default() -> Self { Self::new() }
}

accessible!(Badge, metadata);

impl<'b> crate::rx::Component<'b> for Badge<'b> {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        use crate::looks::BadgeMark;
        let Badge { metadata, count, max, dot, icon, color, child, style } = self;
        let color = color.unwrap_or(crate::theme::colors().danger);
        let look = move |mark| kit::<crate::looks::Badge>(&crate::looks::BadgeOptions { mark, color });
        let (dot_look, icon_look, count_look) = (look(BadgeMark::Dot), look(BadgeMark::Icon), look(BadgeMark::Count));
        // What the mark shows now: the dot, the icon, or the count's text.
        let shown = move |cx: &Ctx<'b>| -> Option<String> {
            // Zero shows nothing, whichever mark.
            let n = count(cx);
            if n == 0 { return None; }
            if dot || icon.is_some() { return Some(String::new()); }
            Some(if n > max { format!("{max}+") } else { n.to_string() })
        };
        let mark = crate::rx::show(shown).then(move |row| {
            if dot { return div().look(&dot_look).into(); }
            if let Some(icon) = icon { return div().look(&icon_look).child(crate::rx::icon(icon).size_3()).into(); }
            let text = row.item;
            div().look(&count_look).text_center().child(crate::rx::text(move |cx| crate::rx::Text::data(cx[text].clone()))).into()
        }).into();
        // As big as what it marks; the mark over its top-right corner,
        // further out the bigger it is.
        let offset = if dot { -2.0 } else if icon.is_some() { -6.0 } else { -8.0 };
        let mut root = div().w_fit().h_fit();
        if let Some(child) = child { root = root.child(child); }
        // Sized to the mark (the count's look is fit-content), not to what
        // it marks: a count wider than the badge's minimum ("99+") grows it
        // into a pill.
        let mut holder = div().w_fit();
        holder.children.push(mark);
        root = root.child(holder.place(crate::rx::At::overlay(|at| at.top(crate::style::px(offset)).right(crate::style::px(offset)))));
        root.take_app_style(&style);
        metadata.apply(root).into()
    }
}

/// A progress bar, after the kit's `Progress`: a share of 0 to 100 that
/// follows cells, or indeterminate (`None`).
pub struct Progress<'b> {
    caps: crate::rx::Capabilities<'b>,
    value: Rule<'b, Option<f32>>,
    min: f32,
    max: f32,
    value_text: Option<Rule<'b, crate::rx::Text>>,
    label: Option<crate::rx::Text>,
    variant: ProgressVariant,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

/// What a progress bar's fill says by its color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProgressVariant {
    /// The theme's progress color.
    #[default]
    Default,
    /// Done, or going well.
    Success,
    /// Close to a limit.
    Warning,
    /// Over a limit, or failing.
    Danger,
}

impl Styled for Progress<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Progress<'b> {
    /// A bar at `value` percent, 0 to 100 (`None`: indeterminate). For a
    /// share from 0 to 1 use [`fraction`](Self::fraction).
    /// The closure may give a plain number (`cx[done]`) or an `Option`.
    pub fn new<P: Into<Option<f32>>>(value: impl Fn(&Ctx<'b>) -> P + 'b) -> Self { Progress { caps: Default::default(), value: Box::new(move |cx| value(cx).into()), min: 0.0, max: 100.0, value_text: None, label: None, variant: ProgressVariant::Default, id: None, style: StyleRefinement::default() } }
    /// A bar at `share` of the way, 0 to 1 (`None`: indeterminate).
    pub fn fraction(share: impl Fn(&Ctx<'b>) -> Option<f32> + 'b) -> Self { Progress::new(move |cx| share(cx).map(|f| f * 100.0)) }
    /// The measured range (default 0 to 100). A range with equal bounds
    /// has zero completion. Values outside the range are clamped.
    pub fn range(mut self, min: f32, max: f32) -> Self {
        assert!(min.is_finite() && max.is_finite() && min <= max, "invalid progress range");
        self.min = min;
        self.max = max;
        self
    }
    /// The value announced by assistive technology, for example "25 of 40
    /// files". By default a determinate bar announces a percentage.
    pub fn value_text<T: Into<crate::rx::Text>>(mut self, text: impl Fn(&Ctx<'b>) -> T + 'b) -> Self {
        self.value_text = Some(Box::new(move |cx| text(cx).into()));
        self
    }
    /// Its fill's color, by what it says.
    pub fn variant(mut self, variant: ProgressVariant) -> Self { self.variant = variant; self }
}

fn range_value(value: f32, min: f32, max: f32) -> f32 {
    if value.is_nan() { min } else { value.clamp(min, max) }
}

fn range_share(value: f32, min: f32, max: f32) -> f32 {
    if min == max { 0.0 } else { ((f64::from(range_value(value, min, max)) - f64::from(min)) / (f64::from(max) - f64::from(min))) as f32 }
}

capabilities!(Progress, caps => );

impl<'b> crate::rx::Component<'b> for Progress<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        range_bar(cx, self, Role::ProgressBar)
    }
}

fn range_bar<'b>(cx: &mut crate::rx::Ui<'b>, p: Progress<'b>, role: Role) -> crate::rx::Element<'b> {
    let Progress { caps, value, min, max, value_text, label, variant, id, style } = p;
    let value = cx.derive(value);
    let mut bar = div().role(role).look(&kit::<crate::looks::Progress>(&false))
        .aria_value(move |cx| cx[value].map(|v| [range_value(v, min, max), min, max]))
        .aria_value_text(move |cx| match cx[value] {
            Some(v) => match &value_text {
                Some(text) => text(cx),
                None => crate::rx::Text::data(alloc::format!("{}%", crate::intl::number(crate::math::round(range_share(v, min, max) * 100.0) as u32))),
            },
            None => crate::rx::Text::data(""),
        })
        .child(div().look(&kit::<crate::looks::Progress>(&true)).style_with(move |cx, s| {
            let c = crate::theme::colors();
            let s = match variant { ProgressVariant::Default => s, ProgressVariant::Success => s.bg(c.success), ProgressVariant::Warning => s.bg(c.warning), ProgressVariant::Danger => s.bg(c.danger) };
            match cx[value] { Some(v) => s.w(crate::style::relative(range_share(v, min, max))), None => s.w(crate::style::relative(1.0 / 3.0)) }
        }));
    // Named by its label, else the kit's "Progress": never a
    // quantity of nothing (`Rule::ProgressBarName`).
    bar = bar.aria_label(label.clone().unwrap_or_else(|| if role == Role::Meter { crate::strings::KitMessage::Meter.into() } else { crate::strings::KitMessage::Progress.into() }));
    bar.take_app_style(&style);
    bar.id = id;
    caps.apply(bar)
}

/// A read-only measurement within a range, such as disk usage or signal
/// strength. Unlike a progress bar it does not describe completion of a
/// task and is never indeterminate. Give it a label describing the quantity.
pub struct Meter<'b>(Progress<'b>);

impl<'b> Meter<'b> {
    /// A measurement in the default range 0 to 100.
    pub fn new(value: impl Fn(&Ctx<'b>) -> f32 + 'b) -> Self { Self(Progress::new(value)) }
    /// Set its minimum and maximum.
    pub fn range(self, min: f32, max: f32) -> Self { Self(self.0.range(min, max)) }
    /// The announced value, when a percentage is not appropriate.
    pub fn value_text<T: Into<crate::rx::Text>>(self, text: impl Fn(&Ctx<'b>) -> T + 'b) -> Self { Self(self.0.value_text(text)) }
    /// Its fill color's meaning.
    pub fn variant(self, variant: ProgressVariant) -> Self { Self(self.0.variant(variant)) }
}

impl Styled for Meter<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.0.style }
}
impl super::Labeled for Meter<'_> {
    fn label_slot(&mut self) -> &mut Option<crate::rx::Text> { &mut self.0.label }
}
impl super::Control for Meter<'_> {
    fn id_slot(&mut self) -> &mut Option<crate::name::NameId> { &mut self.0.id }
}
capabilities!(Meter, 0.caps => );

impl<'b> crate::rx::Component<'b> for Meter<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        range_bar(cx, self.0, Role::Meter)
    }
}

/// A message with an icon by its kind, after the kit's `Alert`: its
/// icon replaced or left out, and a close button when dismissible.
pub struct Alert<'b> {
    caps: crate::rx::Capabilities<'b>,
    variant: crate::components::AlertVariant,
    title: Option<crate::rx::Text>,
    message: crate::rx::Text,
    /// The variant's icon (`None`), another, or none (`Some(None)`).
    icon: Option<Option<crate::components::IconName>>,
    dismissible: bool,
    on_dismiss: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    style: StyleRefinement,
}

impl Styled for Alert<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Alert<'b> {
    /// An alert of `variant` with `message`.
    pub fn new(variant: crate::components::AlertVariant, message: impl Into<crate::rx::Text>) -> Self { Alert { caps: Default::default(), variant, title: None, message: message.into(), icon: None, dismissible: false, on_dismiss: None, style: StyleRefinement::default() } }
    /// A bold title above the message.
    pub fn title(mut self, text: impl Into<crate::rx::Text>) -> Self { self.title = Some(text.into()); self }
    /// `icon` in place of the variant's.
    pub fn icon(mut self, icon: crate::components::IconName) -> Self { self.icon = Some(Some(icon)); self }
    /// No icon.
    pub fn no_icon(mut self) -> Self { self.icon = Some(None); self }
    /// A close button that hides it.
    pub fn dismissible(mut self) -> Self { self.dismissible = true; self }
    /// A close button that hides it and runs `f`.
    pub fn on_dismiss(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.dismissible = true; self.on_dismiss = Some(Box::new(f)); self }
}

capabilities!(Alert, caps => );

impl<'b> crate::rx::Component<'b> for Alert<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Alert { caps, variant, title, message, icon, dismissible, on_dismiss, style } = self;
        let look = |icon| kit::<crate::looks::Alert>(&crate::looks::AlertOptions { variant, icon });
        let mut text_column = div().gap_1();
        if let Some(title) = &title { text_column = text_column.child(div().text_sm().font_semibold().child(title.element())); }
        text_column = text_column.child(div().text_sm().child(message.element()));
        let mut root = crate::rx::row().items_center().role(Role::Alert).look(&look(false));
        if let Some(icon) = icon.unwrap_or(Some(variant.icon())) { root = root.child(div().look(&look(true)).child(crate::rx::icon(icon))); }
        root = root.child(text_column.flex_1());
        if dismissible {
            let gone = cx.input(false);
            let on_dismiss: Option<&'b dyn Fn(&mut Ui<'b>)> = match on_dismiss { Some(f) => { let f: &'b Box<dyn Fn(&mut Ui<'b>) + 'b> = cx.alloc(f); Some(&**f) } None => None };
            root = root.style_with(move |cx, s| if cx[gone] { s.hidden() } else { s })
                .child(div().role(Role::Button).focusable().cursor_pointer().rounded_sm().p_0p5().self_start().text_color(crate::theme::colors().muted_foreground)
                    .aria_label(crate::strings::KitMessage::Dismiss)
                    .on(crate::rx::Click, move |cx, _| { cx[gone] = true; if let Some(f) = on_dismiss { f(cx) } })
                    .on(crate::rx::KeyDown, move |cx, event| if matches!(event.key, crate::events::Key::Enter | crate::events::Key::Space) { cx[gone] = true; if let Some(f) = on_dismiss { f(cx) } event.stop_propagation(); })
                    .child(crate::rx::icon(crate::components::IconName::Close)));
        }
        root.style.refine(&style);
        caps.apply(root)
    }
}

/// A link, after the kit's `Link`: opens its address (a checked
/// [`crate::url::Url`]), or runs a handler.
pub struct Link<'b> {
    caps: crate::rx::Capabilities<'b>,
    text: crate::rx::Text,
    href: Option<crate::url::Url<'b>>,
    on_click: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    /// Disabled while it holds: shown dimmed, out of Tab's order, and a
    /// press does nothing.
    disabled: Option<Prop<'b, bool>>,
    /// The current page's link while it holds (`aria-current="page"`).
    current: Option<Box<dyn Fn(&Ctx<'b>) -> bool + 'b>>,
    style: StyleRefinement,
}

impl Styled for Link<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Link<'b> {
    /// A link showing `text`.
    pub fn new(text: impl Into<crate::rx::Text>) -> Self { Link { caps: Default::default(), text: text.into(), href: None, on_click: None, disabled: None, current: None, style: StyleRefinement::default() } }
    /// The address the link opens.
    pub fn href(mut self, href: crate::url::Url<'b>) -> Self { self.href = Some(href); self }
    /// Runs `f` when the link is clicked.
    pub fn on_click(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_click = Some(Box::new(f)); self }
    /// Disabled while `f` holds: dimmed, skipped by Tab, and it neither
    /// opens nor runs anything.
    pub fn disabled(self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { super::Disable::disabled(self, f) }
    /// The link to the page shown while `f` holds (`aria-current="page"`).
    pub fn current(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.current = Some(Box::new(f)); self }
}

capabilities!(Link, caps => Focusable, Pressable);

impl<'b> crate::rx::Component<'b> for Link<'b> {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        let Link { caps, text, href, on_click, disabled, current, style } = self;
        let disabled = disabled.map(|rule| -> alloc::rc::Rc<dyn Fn(&Ctx<'b>) -> bool + 'b> {
            match rule {
                Prop::Const(off) => alloc::rc::Rc::new(move |_| off),
                Prop::Rule(rule) => alloc::rc::Rc::from(rule),
            }
        });
        let mut root = div().role(Role::Link).focusable().w_fit().h_fit().look(&kit::<crate::looks::Link>(&())).child(text.element());
        if let Some(href) = &href { root = root.href(&href.text()); }
        if let Some(off) = disabled.clone() {
            let dim = off.clone();
            root = root.state(crate::a11y::State::Disabled, move |cx| off(cx)).style_with(move |cx, s| if dim(cx) { s.opacity(0.5) } else { s });
        }
        if let Some(current) = current { root = root.state(crate::a11y::State::Current, move |cx| current(cx)); }
        let blocked = disabled.clone();
        root = root.on(crate::rx::Click, move |cx, _| {
            if disabled.as_ref().is_some_and(|off| off(cx)) { return; }
            if let Some(href) = &href { crate::platform::platform().open_url(href); }
            if let Some(f) = &on_click { f(cx); }
        });
        root.take_app_style(&style);
        caps.apply_when(root, move |cx| !blocked.as_ref().is_some_and(|f| f(cx))).into()
    }
}

/// An empty state: media, title, description and actions, after the kit's
/// `Empty`.
pub struct Empty<'b> {
    metadata: crate::rx::Metadata, media: Option<View<'b>>, title: Option<crate::rx::Text>, description: Option<crate::rx::Text>, actions: Vec<View<'b>>, style: StyleRefinement }

impl Styled for Empty<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Empty<'b> {
    /// An empty state with nothing in it yet.
    pub fn new() -> Self { Empty { metadata: Default::default(), media: None, title: None, description: None, actions: Vec::new(), style: StyleRefinement::default() } }
    /// A picture or icon at the top.
    pub fn media(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.media = Some(view.into_view()); self }
    /// The title.
    pub fn title(mut self, text: impl Into<crate::rx::Text>) -> Self { self.title = Some(text.into()); self }
    /// Adds an action, such as a button, below the text.
    pub fn action(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.actions.push(view.into_view()); self }
}

impl Default for Empty<'_> {
    fn default() -> Self { Self::new() }
}

accessible!(Empty, metadata);

impl<'b> crate::rx::Component<'b> for Empty<'b> {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        use crate::looks::EmptyPart;
        let look = |part| kit::<crate::looks::Empty>(&part);
        let mut root = div().look(&look(EmptyPart::Root));
        if let Some(media) = self.media { root = root.child(media); }
        let mut header = div().look(&look(EmptyPart::Header));
        if let Some(t) = &self.title { header = header.child(div().look(&look(EmptyPart::Title)).child(t.element())); }
        if let Some(d) = &self.description { header = header.child(div().look(&look(EmptyPart::Description)).child(d.element())); }
        root = root.child(header);
        if !self.actions.is_empty() {
            let mut actions = crate::rx::row().items_center().look(&look(EmptyPart::Actions));
            for a in self.actions { actions = actions.child(a); }
            root = root.child(actions);
        }
        root.style.refine(&self.style);
        self.metadata.apply(root).into()
    }
}

/// A titled group of content, after the kit's `GroupBox`.
pub struct GroupBox<'b> {
    caps: crate::rx::Capabilities<'b>, variant: crate::components::GroupBoxVariant, title: Option<crate::rx::Text>, children: Vec<View<'b>>, style: StyleRefinement }

impl Styled for GroupBox<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> GroupBox<'b> {
    /// An empty group box of the normal variant.
    pub fn new() -> Self { GroupBox { caps: Default::default(), variant: crate::components::GroupBoxVariant::Normal, title: None, children: Vec::new(), style: StyleRefinement::default() } }
    /// The group box's variant.
    pub fn with_variant(mut self, variant: crate::components::GroupBoxVariant) -> Self { self.variant = variant; self }
    /// The title above the content.
    pub fn title(mut self, text: impl Into<crate::rx::Text>) -> Self { self.title = Some(text.into()); self }
    /// Adds a child to the content.
    pub fn child(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.children.push(view.into_view()); self }
}

impl Default for GroupBox<'_> {
    fn default() -> Self { Self::new() }
}

capabilities!(GroupBox, caps => );

impl<'b> crate::rx::Component<'b> for GroupBox<'b> {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        use crate::looks::GroupBoxPart;
        let look = |part| kit::<crate::looks::GroupBox>(&crate::looks::GroupBoxOptions { variant: self.variant, part });
        let mut root = div().role(Role::Group).look(&look(GroupBoxPart::Root));
        if let Some(t) = &self.title { root = root.child(div().look(&look(GroupBoxPart::Title)).child(t.element())); }
        root = root.child(div().look(&look(GroupBoxPart::Body)).children(self.children));
        root.style.refine(&self.style);
        self.caps.apply(root).into()
    }
}

/// A framed panel: an optional header, a title and description, a body and
/// a footer, after GPUI-Kit's `Card`. The parts it is not given are left
/// out; the title names it for assistive technology.
pub struct Card<'b> {
    caps: crate::rx::Capabilities<'b>,
    header: Option<View<'b>>,
    title: Option<crate::rx::Text>,
    description: Option<crate::rx::Text>,
    body: Vec<View<'b>>,
    footer: Option<View<'b>>,
    style: StyleRefinement,
}

impl Styled for Card<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Card<'b> {
    /// An empty card.
    pub fn new() -> Self { Card { caps: Default::default(), header: None, title: None, description: None, body: Vec::new(), footer: None, style: StyleRefinement::default() } }
    /// What goes above the title, set off by a line.
    pub fn header(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.header = Some(view.into_view()); self }
    /// The title, which also names the card.
    pub fn title(mut self, text: impl Into<crate::rx::Text>) -> Self { self.title = Some(text.into()); self }
    /// The text under the title.
    pub fn description(mut self, text: impl Into<crate::rx::Text>) -> Self { self.description = Some(text.into()); self }
    /// Adds a child to the body.
    pub fn child(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.body.push(view.into_view()); self }
    /// What goes below the body, set off by a line: actions, most often.
    pub fn footer(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.footer = Some(view.into_view()); self }
}

impl Default for Card<'_> {
    fn default() -> Self { Self::new() }
}

capabilities!(Card, caps => );

impl<'b> crate::rx::Component<'b> for Card<'b> {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        use crate::looks::CardPart;
        let look = |part| kit::<crate::looks::Card>(&part);
        let mut root = div().role(Role::Group).look(&look(CardPart::Root));
        if let Some(t) = &self.title { root = root.aria_label(t.clone()); }
        if let Some(h) = self.header { root = root.child(div().look(&look(CardPart::Header)).child(h)); }
        // The title and the body share one padded column, so the space
        // between them is the column's gap whichever is left out.
        let titled = self.title.is_some() || self.description.is_some();
        if titled || !self.body.is_empty() {
            let mut content = div().look(&look(CardPart::Content));
            if titled {
                let mut heading = div().look(&look(CardPart::Heading));
                if let Some(t) = &self.title { heading = heading.child(div().look(&look(CardPart::Title)).child(t.element())); }
                if let Some(d) = &self.description { heading = heading.child(div().look(&look(CardPart::Description)).child(d.element())); }
                content = content.child(heading);
            }
            if !self.body.is_empty() {
                content = content.child(div().look(&look(CardPart::Body)).children(self.body));
            }
            root = root.child(content);
        }
        if let Some(f) = self.footer { root = root.child(crate::rx::row().items_center().look(&look(CardPart::Footer)).child(f)); }
        root.take_app_style(&self.style);
        self.caps.apply(root).into()
    }
}

/// A run of text set as what it is: a heading of a level, body text, a
/// lead, fine print or a quote; after GPUI-Kit's typography. Headings are
/// headings for assistive technology too. Align it as any element
/// (`.text_center()`).
pub struct Typography {
    metadata: crate::rx::Metadata, kind: crate::components::TextKind, tone: Option<crate::components::TextTone>, text: crate::rx::Text, truncate: bool, bold: bool, style: StyleRefinement }

impl Styled for Typography {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl Typography {
    /// `text`, set as `kind`.
    pub fn new(kind: crate::components::TextKind, text: impl Into<crate::rx::Text>) -> Self { Typography { metadata: Default::default(), kind, tone: None, text: text.into(), truncate: false, bold: false, style: StyleRefinement::default() } }
    /// The page's title.
    pub fn h1(text: impl Into<crate::rx::Text>) -> Self { Self::new(crate::components::TextKind::H1, text) }
    /// A section's title.
    pub fn h2(text: impl Into<crate::rx::Text>) -> Self { Self::new(crate::components::TextKind::H2, text) }
    /// A subsection's title.
    pub fn h3(text: impl Into<crate::rx::Text>) -> Self { Self::new(crate::components::TextKind::H3, text) }
    /// The smallest heading.
    pub fn h4(text: impl Into<crate::rx::Text>) -> Self { Self::new(crate::components::TextKind::H4, text) }
    /// Body text.
    pub fn paragraph(text: impl Into<crate::rx::Text>) -> Self { Self::new(crate::components::TextKind::Paragraph, text) }
    /// The larger, muted text under a page's title.
    pub fn lead(text: impl Into<crate::rx::Text>) -> Self { Self::new(crate::components::TextKind::Lead, text) }
    /// Fine print.
    pub fn small(text: impl Into<crate::rx::Text>) -> Self { Self::new(crate::components::TextKind::Small, text) }
    /// A quote, set off by a rule.
    pub fn blockquote(text: impl Into<crate::rx::Text>) -> Self { Self::new(crate::components::TextKind::Blockquote, text) }
    /// Code in a line of text: monospaced, on a muted chip.
    pub fn code(text: impl Into<crate::rx::Text>) -> Self { Self::new(crate::components::TextKind::Code, text) }
    /// Heavier than its kind's weight.
    pub fn bold(mut self) -> Self { self.bold = true; self }
    /// Its color, by what it says; a lead is muted, the rest take the
    /// color around them, unless given one.
    pub fn tone(mut self, tone: crate::components::TextTone) -> Self { self.tone = Some(tone); self }
    /// Less important than the text around it.
    pub fn muted(self) -> Self { self.tone(crate::components::TextTone::Muted) }
    /// About something that went wrong.
    pub fn danger(self) -> Self { self.tone(crate::components::TextTone::Danger) }
    /// In the primary color.
    pub fn accent(self) -> Self { self.tone(crate::components::TextTone::Accent) }
    /// On one line, cut off with an ellipsis where it does not fit.
    pub fn truncate(mut self) -> Self { self.truncate = true; self }
}

accessible!(owned Typography, metadata);

impl<'b> crate::rx::Component<'b> for Typography {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        use crate::components::{TextKind, TextTone};
        let tone = self.tone.unwrap_or(if self.kind == TextKind::Lead { TextTone::Muted } else { TextTone::Default });
        let mut root = div().look(&kit::<crate::looks::Typography>(&crate::looks::TypographyOptions { kind: self.kind, tone }));
        if let Some(level) = self.kind.heading_level() { root = root.role(Role::Heading(level)); }
        if self.truncate { root = root.truncate(); }
        if self.bold { root = root.font_bold(); }
        root = root.child(self.text.element());
        root.take_app_style(&self.style);
        self.metadata.apply(root).into()
    }
}

/// A person's initials on a color their name picks, or a person icon, after
/// the kit's `Avatar`.
pub struct Avatar {
    metadata: crate::rx::Metadata, name: Option<crate::rx::Text>, image: Option<crate::image::ImageId>, size: Size, style: StyleRefinement }

impl Styled for Avatar {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl Avatar {
    /// An avatar with no name: a person icon, medium-sized.
    pub fn new() -> Self { Avatar { metadata: Default::default(), name: None, image: None, size: Size::Medium, style: StyleRefinement::default() } }
    /// A picture of the person (`crate::image`), cut to the avatar's
    /// shape; their initials show while it has not loaded.
    pub fn image(mut self, image: crate::image::ImageId) -> Self { self.image = Some(image); self }
    /// The person's name, whose initials it shows.
    pub fn name(mut self, name: impl Into<crate::rx::Text>) -> Self { self.name = Some(name.into()); self }
    /// The avatar's size.
    pub fn with_size(mut self, size: Size) -> Self { self.size = size; self }
}

impl Default for Avatar {
    fn default() -> Self { Self::new() }
}

accessible!(owned Avatar, metadata);

impl<'b> crate::rx::Component<'b> for Avatar {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        use crate::looks::{AvatarKind, AvatarOptions};
        let side = crate::looks::avatar_side(self.size);
        let name = self.name.unwrap_or_default();
        let hash = name.bytes().fold(7u32, |hash, byte| hash.wrapping_mul(31).wrapping_add(u32::from(byte)));
        let kind = if name.is_empty() { AvatarKind::Placeholder } else { AvatarKind::Initials };
        let mut root = crate::rx::row().look(&kit::<crate::looks::Avatar>(&AvatarOptions { kind, size: self.size, tint: (hash % 8) as u8 }));
        let picture = self.image.filter(|&image| crate::image::size(image).is_some());
        if !name.is_empty() { root = root.role(Role::Image).aria_label(name.clone()); }
        root = if let Some(image) = picture {
            root.child(div().size_full().image(image).role(Role::Presentation))
        } else if name.is_empty() {
            root.child(crate::rx::icon(crate::components::IconName::User).size(crate::style::Axes::BOTH, crate::style::px(side * 0.55)))
        } else {
            root.child(crate::rx::label(crate::strings::KitMessage::Initials(crate::components::avatar::initials(&name))))
        };
        root.style.refine(&self.style);
        self.metadata.apply(root).into()
    }
}

/// `element` with a tooltip: `tip` in a bubble above it, shown a moment
/// after the pointer enters it (or at once when the keyboard focuses it)
/// and hidden when the pointer leaves both, after the kit's `.tooltip(..)`.
pub fn with_tooltip(element: Element<'_>, tip: impl Into<crate::rx::Text>) -> crate::rx::View<'_> {
    Tooltip::new(tip).on(element)
}

/// [`with_tooltip`], shown only while `when` holds (a collapsed sidebar's
/// items, whose labels are hidden).
#[crate::view]
pub(crate) fn tooltip_if<'b>(element: Element<'b>, tip: impl Into<crate::rx::Text>, when: impl Fn(&Ctx<'b>) -> bool + 'b) {
    tooltip_view(element, Tooltip::new(tip), when, true)
}

/// A tooltip and its timing, after React Aria's `TooltipTrigger`: it shows
/// `delay` after the pointer enters its element (the theme's tooltip delay
/// by default; at once while another tooltip shows or just did: warm), at
/// once when the keyboard focuses the element, and goes `close_delay` after
/// the pointer leaves both the element and the bubble (which it may move
/// onto), when the element loses focus, or when a scroll moves the element.
/// The first tooltip fades in and the last fades out. Warm tooltips replace
/// each other instantly. While shown, the bubble describes its element.
pub struct Tooltip { pub(super) tip: crate::rx::Text, delay: Option<f64>, close_delay: f64 }

impl Tooltip {
    /// A tooltip saying `tip`.
    pub fn new(tip: impl Into<crate::rx::Text>) -> Self { Tooltip { tip: tip.into(), delay: None, close_delay: 0.0 } }
    /// How long the pointer rests on its element before it shows, in
    /// milliseconds (0: at once).
    pub fn delay(mut self, ms: f64) -> Self { self.delay = Some(ms); self }
    /// How long it stays after the pointer leaves, in milliseconds (0, or
    /// less: it goes at once).
    pub fn close_delay(mut self, ms: f64) -> Self { self.close_delay = ms; self }
    /// `element` with this tooltip.
    pub fn on(self, element: Element<'_>) -> crate::rx::View<'_> { tooltip_view(element, self, |_| true, false) }
}

/// How long after the last tooltip goes the next one still shows at once.
const TOOLTIP_COOLDOWN_MS: f64 = 500.0;

#[derive(Clone, Copy)]
struct TooltipSequence {
    /// Cancels the current wait or dismisses the most recently shown tooltip.
    owner: Option<crate::rx::HandlerId<()>>,
    /// Infinite while a tooltip is open, then the end of its cooldown.
    warm_until: f64,
}

crate::local::window_local! {
    static TOOLTIPS: core::cell::Cell<TooltipSequence> = const {
        core::cell::Cell::new(TooltipSequence { owner: None, warm_until: f64::NEG_INFINITY })
    };
}

#[crate::view]
fn tooltip_view<'b>(element: Element<'b>, t: Tooltip, when: impl Fn(&Ctx<'b>) -> bool + 'b, inline_trigger: bool) {
    use crate::motion::Motion;
    let Tooltip { tip, delay, close_delay } = t;
    crate::rx::view(move |cx| {
        let (hovered, over_tip, focused, open) = (cx.input(false), cx.input(false), cx.input(false), cx.input(false));
        // Each enter or leave starts a new wait: an older one does nothing.
        let wait: &'b core::cell::Cell<u64> = cx.alloc(core::cell::Cell::new(0));
        let leaving = cx.input(false);
        let duration = cx.alloc(core::cell::Cell::new(0.0));
        let opacity = cx.animated_from(None, move |cx| if cx[open] { 1.0 } else { 0.0 }, move |_| duration.get());
        let dismiss_on_swap = cx.handler(move |cx, _: &()| {
            wait.set(wait.get() + 1);
            duration.set(0.0);
            cx[over_tip] = false;
            cx[leaving] = false;
            cx[open] = false;
        });
        cx.on_cleanup(move |_| TOOLTIPS.with(|slot| {
            let current = slot.get();
            if current.owner == Some(dismiss_on_swap) {
                let warm_until = current.warm_until.min(crate::tasks::now() + TOOLTIP_COOLDOWN_MS);
                slot.set(TooltipSequence { owner: None, warm_until });
            }
        }));
        let claim = move |cx: &mut Ui<'b>, warm_until| {
            let previous = TOOLTIPS.with(|slot| slot.replace(TooltipSequence { owner: Some(dismiss_on_swap), warm_until }));
            if let Some(other) = previous.owner.filter(|id| *id != dismiss_on_swap) {
                cx.call(crate::rx::local(other), &());
            }
            previous.warm_until
        };
        let show: &'b dyn Fn(&mut Ui<'b>) = cx.alloc(move |cx: &mut Ui<'b>| {
            if cx[open] { return; }
            let warmed_until = claim(cx, f64::INFINITY);
            let instant = crate::tasks::now() < warmed_until;
            duration.set(if instant { 0.0 } else { Motion::Fast.ms() });
            cx[leaving] = false;
            cx[open] = true;
        });
        let hide: &'b dyn Fn(&mut Ui<'b>, Motion) = cx.alloc(move |cx: &mut Ui<'b>, motion: Motion| {
            if !cx[open] { return; }
            TOOLTIPS.with(|slot| if slot.get().owner == Some(dismiss_on_swap) {
                slot.set(TooltipSequence { owner: Some(dismiss_on_swap), warm_until: crate::tasks::now() + TOOLTIP_COOLDOWN_MS });
            });
            let fade = motion.ms();
            duration.set(fade);
            cx[over_tip] = false;
            cx[leaving] = fade > 0.0;
            cx[open] = false;
        });
        let wanted = move |cx: &Ctx<'b>| cx[hovered] || cx[over_tip] || cx[focused];
        let when: &'b dyn Fn(&Ctx<'b>) -> bool = cx.alloc(when);
        let delay = delay.unwrap_or_else(crate::components::tooltip::tooltip_delay);
        // The pointer came: at once if warm, else after the delay, if it
        // is still wanted then.
        let enter: &'b dyn Fn(&mut Ui<'b>) = cx.alloc(move |cx: &mut Ui<'b>| {
            let run = wait.get() + 1;
            wait.set(run);
            if cx[open] || !when(cx) { return; }
            let warm = TOOLTIPS.with(|slot| crate::tasks::now() < slot.get().warm_until);
            if warm || delay <= 0.0 { show(cx); return; }
            // A different trigger may open before this wait expires, for
            // example when Tab moves focus while the pointer stays still.
            claim(cx, f64::NEG_INFINITY);
            cx.task(crate::tasks::sleep(delay), move |cx, ()| if wait.get() == run && wanted(cx) && when(cx) { show(cx) });
        });
        // Something let go: it goes once nothing holds it, after the
        // close delay.
        let leave: &'b dyn Fn(&mut Ui<'b>) = cx.alloc(move |cx: &mut Ui<'b>| {
            let run = wait.get() + 1;
            wait.set(run);
            if close_delay <= 0.0 { cx.on_settled(move |cx| if wait.get() == run && !wanted(cx) { hide(cx, Motion::Fast) }); }
            else { cx.task(crate::tasks::sleep(close_delay), move |cx, ()| if wait.get() == run && !wanted(cx) { hide(cx, Motion::Fast) }); }
        });
        // Anchored to the element through its own slot, if it has one.
        let anchor = match element.node_ref { Some(slot) => slot, None => cx.node_ref() };
        let tip = cx.alloc(tip);
        let mut element = element.node_ref(anchor)
            .on(crate::rx::Hover, move |cx, &on| { cx[hovered] = on; if on { enter(cx) } else { leave(cx) } })
            // Keyboard focus shows it at once; a pointer's does not.
            .on(crate::rx::Focus, move |cx, &on| {
                if on && crate::events::focus_is_visible() && when(cx) { cx[focused] = true; wait.set(wait.get() + 1); show(cx); }
                else if !on && cx[focused] { cx[focused] = false; leave(cx); }
            });
        // An inline trigger is an action that can host its own portal.
        // Activating it also cancels a pending hover, even when the
        // pointer stays over the row after navigation.
        if inline_trigger {
            element = element.on(crate::rx::Click, move |cx, _| {
                wait.set(wait.get() + 1);
                hide(cx, Motion::Instant);
            });
        }
        // While shown, it describes its element.
        let described = element.semantics.as_ref().is_some_and(|s| s.description.is_some() || s.description_rule.is_some());
        let described_by_ref = element.semantics.as_ref().is_some_and(|s| s.description_source.is_some());
        let tooltip = cx.node_ref();
        if described_by_ref {
            element = element.aria_also_described_by_ref(tooltip);
        } else if !described {
            element = element.aria_described_by_ref(tooltip);
        }
        let surface = cx.alloc(kit::<crate::looks::Surface>(&crate::looks::SurfaceKind::Tooltip));
        let this = cx.this();
        let host = if inline_trigger { element } else { div().child(element) };
        host.child(crate::rx::show(move |cx| cx[open] || (cx[leaving] && cx[opacity] > 0.0)).then(move |_| {
            let open = open.within();
            let opacity = opacity.within();
            crate::rx::portal(div().role(Role::Tooltip).node_ref(tooltip.within())
                .inert(move |cx| !cx[open]).style_with(move |cx, s| s.opacity(cx[opacity]))
                .closes_on_scroll().place(crate::rx::At::anchored(anchor, crate::graph::Placement::Top).gap(crate::style::px(6.0)))
                .on(crate::rx::Hover, move |cx, &on| { cx[over_tip] = on; if !on { crate::rx::enter(cx, this, |cx| leave(cx)); } })
                .on(crate::rx::Dismiss, move |cx, _| { crate::rx::enter(cx, this, |cx| hide(cx, Motion::Instant)); })
                .child(crate::rx::row().items_center().gap_2().look(surface).px_2().py_1().text_xs().text_no_wrap().child(tip.element())))
        }))
    })
}

/// Labeled values in columns, after the kit's `DescriptionList`: rows take
/// items until the next would pass `columns`; a separator is a line across.
pub struct DescriptionList<'b> {
    metadata: crate::rx::Metadata,
    items: Vec<(Option<crate::rx::Text>, Option<View<'b>>, Option<usize>)>,
    columns: usize,
    vertical: bool,
    bordered: bool,
    label_width: f32,
    style: StyleRefinement,
}

impl Styled for DescriptionList<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> DescriptionList<'b> {
    /// An empty list of three columns, bordered.
    pub fn new() -> Self { DescriptionList { metadata: Default::default(), items: Vec::new(), columns: 3, vertical: false, bordered: true, label_width: 96.0, style: StyleRefinement::default() } }
    /// A label and its value taking `span` columns.
    pub fn item(mut self, label: impl Into<crate::rx::Text>, value: impl crate::rx::IntoView<'b>, span: usize) -> Self { self.items.push((Some(label.into()), Some(value.into_view()), Some(span))); self }
    /// A line across the list.
    pub fn separator(mut self) -> Self { self.items.push((None, None, None)); self }
    /// How many columns a row holds (at least one; default 3).
    pub fn columns(mut self, columns: usize) -> Self { self.columns = columns.max(1); self }
    /// Labels above their values instead of beside them.
    pub fn vertical(mut self) -> Self { self.vertical = true; self }
    /// Whether the list has borders between rows.
    pub fn bordered(mut self, bordered: bool) -> Self { self.bordered = bordered; self }
    /// The width of labels beside their values (default 96 pixels).
    pub fn label_width(mut self, width: crate::style::Px) -> Self { self.label_width = width.0; self }
}

impl Default for DescriptionList<'_> {
    fn default() -> Self { Self::new() }
}

accessible!(DescriptionList, metadata);

impl<'b> crate::rx::Component<'b> for DescriptionList<'b> {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        use crate::looks::{DescriptionListOptions, DescriptionListPart};
        let DescriptionList { metadata, items, columns, vertical, bordered, label_width, style } = self;
        let look = |part| kit::<crate::looks::DescriptionList>(&DescriptionListOptions { part, bordered });
        // Rows: items until the next would pass `columns`.
        let mut rows: Vec<Vec<_>> = Vec::new();
        let mut used = 0;
        for item in items {
            let span = item.2.unwrap_or(columns);
            if rows.is_empty() || used + span > columns { rows.push(Vec::new()); used = 0; }
            rows.last_mut().expect("a row").push(item);
            used += span;
        }
        let count = rows.len();
        let mut root = div().look(&look(DescriptionListPart::Root));
        for (index, cells) in rows.into_iter().enumerate() {
            // Cells wrap when a row has no room for them side by side (a
            // phone): each keeps its label and a readable value, and a cell
            // on a line of its own fills it.
            let mut row = crate::rx::row().items_start().flex_wrap();
            if index + 1 < count { row = row.look(&look(DescriptionListPart::Row)); }
            for (text, value, span) in cells {
                let Some(text) = text else {
                    row = row.child(div().w_full().look(&look(DescriptionListPart::Divider)).my_1());
                    continue;
                };
                let span = span.unwrap_or(columns).min(columns);
                let name = div().look(&look(DescriptionListPart::Label)).child(text.element());
                // A value wraps between words, never inside one.
                let mut shown = div().min_w_content().look(&look(DescriptionListPart::Value));
                if let Some(v) = value { shown = shown.child(v); }
                let cell = if vertical {
                    div().gap_1().child(name).child(shown.flex_1())
                } else {
                    crate::rx::row().items_start().gap_3().child(name.w(crate::style::px(label_width)).flex_shrink_0()).child(shown.flex_1())
                };
                // At least its label and its value's longest word, so a
                // row that cannot hold its cells side by side wraps them.
                let cell = div().min_w_content().look(&look(DescriptionListPart::Cell)).child(cell);
                row = row.child(cell.grow(span as f32).flex_basis(crate::style::relative(span as f32 / columns as f32)));
            }
            root = root.child(row);
        }
        root.take_app_style(&style);
        metadata.apply(root).into()
    }
}

/// A turning arc, after the kit's `Spinner`, painted from the clock.
pub fn spinner<'b>() -> Element<'b> {
    spinner_arc(crate::rx::loop_time)
}

fn spinner_arc<'b>(now: impl Fn(&Ctx<'b>) -> f64 + 'b) -> Element<'b> {
    div().size_4().paint(move |cx, canvas, bounds| {
        let theme = crate::theme::theme();
        let color = crate::theme::colors().muted_foreground.resolve(&theme);
        let r = (bounds.width.min(bounds.height) / 2.0 - 1.5).max(1.0);
        let (x, y) = (bounds.width / 2.0, bounds.height / 2.0);
        let start = (now(cx) / 1000.0 * core::f64::consts::TAU) as f32;
        let end = start + 1.5 * core::f32::consts::PI;
        canvas.circle(x, y, r).stroke(color.with_alpha(0.2), 2.0);
        canvas.move_to(x + r * crate::math::cos(start), y + r * crate::math::sin(start))
            .arc_to(r, r, true, true, x + r * crate::math::cos(end), y + r * crate::math::sin(end))
            .stroke(color, 2.0);
    })
}

/// How a [`Spinner`] turns.
///
/// [`Arc`](Self::Arc) and [`Dots`](Self::Dots) move smoothly, so they draw
/// every display frame. The others step through [`frames`](Self::frames):
/// each wakes the window only when its frame changes, a few times a second
/// rather than at the display's rate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpinnerVariant {
    /// An arc going round a faint ring.
    #[default]
    Arc,
    /// Three dots that brighten in turn.
    Dots,
    /// A braille cell with one dark dot walking round its ring, as a
    /// terminal draws `⣾⣽⣻⢿⡿⣟⣯⣷`: drawn as dots, so it needs no font with
    /// braille in it.
    Braille,
    /// A braille cell counting through all 255 of its lit patterns, drawn
    /// as dots.
    BrailleCounter,
    /// An ellipsis that fills and empties (never blank).
    Ellipsis,
}

/// One frame of a stepped [`SpinnerVariant`]: characters, or lit dots on a
/// grid. Text frames are ASCII, which every font has; a shape another
/// script would type (braille) is drawn instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpinnerFrame {
    /// ASCII characters, in the monospace font.
    Text(&'static str),
    /// Lit dots on a `cols` by `rows` grid, one bit per cell, row-major from
    /// the top left: bit `row * cols + col`.
    Dots {
        /// Columns of the grid.
        cols: u16,
        /// Rows of the grid.
        rows: u16,
        /// The lit cells.
        mask: u16,
    },
}

/// A braille pattern's byte (U+2800 plus it) as lit cells of the 2 by 4
/// grid it is drawn on, row-major ([`SpinnerFrame::Dots`]). Braille numbers
/// its dots down the left column (bits 0–2), down the right (bits 3–5),
/// then the bottom pair (bits 6, 7), so the byte is not itself row-major.
pub const fn braille(byte: u8) -> u16 {
    // (bit of the byte, cell of the grid).
    const CELLS: [(u8, u16); 8] = [(0, 0), (1, 2), (2, 4), (3, 1), (4, 3), (5, 5), (6, 6), (7, 7)];
    let mut mask = 0;
    let mut i = 0;
    while i < CELLS.len() {
        if byte & (1 << CELLS[i].0) != 0 { mask |= 1 << CELLS[i].1; }
        i += 1;
    }
    mask
}

/// A 2 by 4 dot frame from a braille byte.
const fn braille_frame(byte: u8) -> SpinnerFrame { SpinnerFrame::Dots { cols: 2, rows: 4, mask: braille(byte) } }

/// Seven of eight dots lit, the dark one walking round the cell.
const BRAILLE_SPINNER: [SpinnerFrame; 8] = [
    braille_frame(0xFE), braille_frame(0xFD), braille_frame(0xFB), braille_frame(0xBF),
    braille_frame(0x7F), braille_frame(0xDF), braille_frame(0xEF), braille_frame(0xF7),
];

/// Every lit braille pattern in order: 255, since the empty one would read
/// as a dropped frame.
const BRAILLE_COUNTER: [SpinnerFrame; 255] = {
    let mut frames = [braille_frame(1); 255];
    let mut i = 0;
    while i < frames.len() {
        frames[i] = braille_frame(i as u8 + 1);
        i += 1;
    }
    frames
};

impl SpinnerVariant {
    /// The frames it steps through, in order; empty for the smooth
    /// variants. None is blank.
    pub fn frames(self) -> &'static [SpinnerFrame] {
        match self {
            SpinnerVariant::Arc | SpinnerVariant::Dots => &[],
            SpinnerVariant::Braille => &BRAILLE_SPINNER,
            SpinnerVariant::BrailleCounter => &BRAILLE_COUNTER,
            SpinnerVariant::Ellipsis => &[SpinnerFrame::Text("."), SpinnerFrame::Text(".."), SpinnerFrame::Text("..."), SpinnerFrame::Text("..")],
        }
    }

    /// How long each frame shows, in milliseconds: how often a spinner of
    /// this variant wakes its window. `None` for the smooth variants, which
    /// draw every display frame.
    pub fn frame_period(self) -> Option<f64> {
        match self {
            SpinnerVariant::Arc | SpinnerVariant::Dots => None,
            SpinnerVariant::Braille => Some(125.0),
            SpinnerVariant::BrailleCounter => Some(100.0),
            SpinnerVariant::Ellipsis => Some(300.0),
        }
    }
}

/// Something going on for an unknown time, after the kit's
/// `LoadingIndicator`: one of several animations, from the clock, that
/// stops (on a still frame, and asks for no more frames) while paused.
/// Assistive technology reads it as a busy progress bar, named "Loading"
/// unless given a label.
pub struct Spinner<'b> {
    metadata: crate::rx::Metadata, variant: SpinnerVariant, paused: Option<Prop<'b, bool>>, label: Option<crate::rx::Text>, style: StyleRefinement }

impl Styled for Spinner<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Spinner<'b> {
    /// An arc spinner.
    pub fn new() -> Self { Spinner { metadata: Default::default(), variant: SpinnerVariant::Arc, paused: None, label: None, style: StyleRefinement::default() } }
    /// How it turns.
    pub fn variant(mut self, variant: SpinnerVariant) -> Self { self.variant = variant; self }
    /// Still while `f` holds (the kit's `playing(false)`).
    pub fn paused(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.paused = Some(Prop::Rule(Box::new(f))); self }
}

impl Default for Spinner<'_> {
    fn default() -> Self { Self::new() }
}

/// The frame a stepped spinner shows at `ms` on the UI clock.
fn frame_at(ms: f64, period: f64) -> u64 {
    // At a boundary, the frame that starts there (the clock lands on it
    // within rounding).
    libm::floor(ms / period + 1e-6).max(0.0) as u64
}

/// Moves `frame` on at each of its boundaries, from a timer due at the
/// next one, while `generation` is still `run`: a spinner's only wakeups.
fn step_frames<'b>(cx: &mut crate::rx::Ui<'b>, frame: crate::rx::Input<'b, u64>, generation: &'b core::cell::Cell<u64>, run: u64, period: f64) {
    let now = crate::tasks::now();
    let next = (frame_at(now, period) + 1) as f64 * period;
    cx.task(crate::tasks::sleep(next - now), move |cx, ()| if generation.get() == run {
        cx[frame] = frame_at(crate::tasks::now(), period);
        step_frames(cx, frame, generation, run, period);
    });
}

accessible!(@impl ['p: 'b, 'b] Spinner<'p>, 'b, metadata);

impl<'p: 'b, 'b> crate::rx::Component<'b> for Spinner<'p> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Spinner { metadata, variant, paused, label, style } = self;
        let paused = paused.map(|prop| match prop {
            Prop::Const(value) => Prop::Const(value),
            Prop::Rule(rule) => Prop::Rule(Box::new(move |cx| rule(crate::rx::outer(cx)))),
        });
        let paused = cx.flag(paused);
        // The clock, or a still frame while paused.
        let now = move |cx: &Ctx<'b>| if paused.holds(cx) { 0.0 } else { crate::rx::loop_time(cx) };
        let mut root = match (variant, variant.frame_period()) {
            (SpinnerVariant::Arc, _) => spinner_arc(now),
            (_, None) => {
                let dot = move |i: u32| div().size_1p5().rounded_full().bg(crate::theme::colors().muted_foreground).style_with(move |cx, s| {
                    // Each dot brightens a third of a cycle after the one before.
                    let x = now(cx) / 900.0 - f64::from(i) / 3.0;
                    let phase = x - libm::floor(x);
                    s.opacity(0.3 + 0.7 * (1.0 - crate::math::cos64(phase * core::f64::consts::TAU) as f32) / 2.0)
                });
                crate::rx::row().items_center().gap_1().h_4().child(dot(0)).child(dot(1)).child(dot(2))
            }
            (_, Some(period)) => {
                // Not the clock, which would draw every display frame:
                // a frame number a timer moves on at each boundary,
                // held while paused or while the window is inactive.
                let frame = cx.input(frame_at(crate::tasks::now(), period));
                let generation: &'b core::cell::Cell<u64> = cx.alloc(core::cell::Cell::new(0));
                cx.effect(move |cx| !paused.holds(cx) && crate::env::get(cx, crate::env::WindowActive), move |cx, running| {
                    generation.set(generation.get() + 1);
                    if running {
                        cx[frame] = frame_at(crate::tasks::now(), period);
                        step_frames(cx, frame, generation, generation.get(), period);
                    }
                });
                let frames = variant.frames();
                let shown = move |cx: &Ctx<'b>| frames[if paused.holds(cx) { 0 } else { (cx[frame] % frames.len() as u64) as usize }];
                match frames[0] {
                    SpinnerFrame::Text(_) => {
                        let widest = frames.iter().map(|f| if let SpinnerFrame::Text(t) = f { t.len() } else { 1 }).max().unwrap_or(1);
                        crate::rx::row().items_center().h_4().font_mono().text_sm().text_color(crate::theme::colors().muted_foreground)
                            .min_w(crate::style::px(widest as f32 * 8.0))
                            .child(crate::rx::text(move |cx| crate::rx::Text::data(String::from(match shown(cx) { SpinnerFrame::Text(t) => t, SpinnerFrame::Dots { .. } => "" }))))
                    }
                    SpinnerFrame::Dots { cols, rows, .. } => {
                        // As wide as its columns are tall, in a 16px row.
                        div().h_4().w(crate::style::px(16.0 * f32::from(cols) / f32::from(rows))).paint(move |cx, canvas, bounds| {
                            let SpinnerFrame::Dots { cols, rows, mask } = shown(cx) else { return };
                            let theme = crate::theme::theme();
                            let color = crate::theme::colors().muted_foreground.resolve(&theme);
                            let cell = (bounds.width / f32::from(cols)).min(bounds.height / f32::from(rows));
                            let (left, top) = ((bounds.width - cell * f32::from(cols)) / 2.0, (bounds.height - cell * f32::from(rows)) / 2.0);
                            for index in 0..cols * rows {
                                let (x, y) = (left + (f32::from(index % cols) + 0.5) * cell, top + (f32::from(index / cols) + 0.5) * cell);
                                let lit = mask & (1 << index) != 0;
                                // Dark dots stay faintly, so the cell keeps its shape.
                                canvas.circle(x, y, cell * 0.35).fill(if lit { color } else { color.with_alpha(0.15) });
                            }
                        })
                    }
                }
            }
        };
        root = root.role(Role::ProgressBar).aria_label(label.clone().unwrap_or_else(|| crate::strings::KitMessage::Loading.into()));
        root.take_app_style(&style);
        metadata.apply(root)
    }
}

/// A placeholder block that pulses while content loads, after the kit's
/// `Skeleton`, from the clock.
pub fn skeleton<'b>() -> Element<'b> {
    div().look(&kit::<crate::looks::Skeleton>(&())).style_with(|cx, s| {
        let phase = crate::math::cos64(crate::rx::loop_time(cx) / 2000.0 * core::f64::consts::TAU) as f32;
        s.opacity(0.75 + 0.25 * phase)
    })
}

controls! {
    { owned Kbd => size: size }
    { owned Separator => label: label; id: id }
    { Label => disabled: disabled }
    { Link => disabled: disabled }
    { Spinner => label: label }
    { Progress => id: id; label: label }
    { Empty => description: description }
}
