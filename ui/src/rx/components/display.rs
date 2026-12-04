//! Display: labels, tags, badges, progress, alerts, links, empty states, group boxes, avatars, description lists.

#[allow(unused_imports)]
#[allow(unused_imports)]
use super::{Control, Disable};
use super::*;
#[allow(unused_imports)]
use crate::rx::{IntoView, Sub};

/// A label, with optional muted secondary text, after the kit's `Label`.
pub struct Label { text: String, secondary: Option<String>, style: StyleRefinement }

impl Styled for Label {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl Label {
    pub fn new(text: impl Into<crate::rx::Text>) -> Self { Label { text: text.into().into_words(), secondary: None, style: StyleRefinement::default() } }
    pub fn secondary(mut self, text: impl Into<crate::rx::Text>) -> Self { self.secondary = Some(text.into().into_words()); self }
}

impl<'b> From<Label> for View<'b> {
    fn from(l: Label) -> View<'b> {
        use crate::looks::LabelPart;
        let mut row = crate::rx::row().look(&kit::<crate::looks::Label>(&LabelPart::Root)).child(plain(&l.text));
        if let Some(secondary) = l.secondary {
            row = row.child(div().look(&kit::<crate::looks::Label>(&LabelPart::Secondary)).child(plain(&secondary)));
        }
        row.style.refine(&l.style);
        row.into()
    }
}

/// A key or shortcut, after the kit's `Kbd`.
pub struct Kbd { keys: String, style: StyleRefinement }

impl Styled for Kbd {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl Kbd {
    pub fn new(keys: impl Into<crate::rx::Text>) -> Self { Kbd { keys: keys.into().into_words(), style: StyleRefinement::default() } }
}

impl<'b> From<Kbd> for View<'b> {
    fn from(k: Kbd) -> View<'b> {
        let mut row = crate::rx::row().items_center().look(&kit::<crate::looks::Kbd>(&())).text_no_wrap().child(plain(&k.keys));
        row.style.refine(&k.style);
        row.into()
    }
}

/// A line between content, horizontal unless `vertical`, optionally
/// labeled, after the kit's `Separator`.
pub struct Separator { label: Option<String>, vertical: bool, dashed: bool, style: StyleRefinement }

impl Styled for Separator {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl Separator {
    pub fn horizontal() -> Self { Separator { label: None, vertical: false, dashed: false, style: StyleRefinement::default() } }
    pub fn vertical() -> Self { Separator { vertical: true, ..Self::horizontal() } }
    pub fn label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.label = Some(text.into().into_words()); self }
    pub fn dashed(mut self) -> Self { self.dashed = true; self }
}

impl<'b> From<Separator> for View<'b> {
    fn from(s: Separator) -> View<'b> {
        use crate::looks::SeparatorPart;
        let line = |vertical: bool, dashed: bool| -> Element<'b> {
            let line = if vertical { div().w_px().h_fill().border_l_1() } else { div().h_px().border_t_1() };
            let line = line.look(&kit::<crate::looks::Separator>(&SeparatorPart::Line));
            if dashed { line.border_dashed() } else { line }
        };
        let mut root = match s.label {
            Some(text) if !s.vertical => crate::rx::row().items_center()
                .look(&kit::<crate::looks::Separator>(&SeparatorPart::Labeled))
                .item(line(false, s.dashed), |it| it.flex_1())
                .child(div().text_no_wrap().child(plain(&text)))
                .item(line(false, s.dashed), |it| it.flex_1()),
            _ => {
                let line = line(s.vertical, s.dashed);
                if s.vertical { line } else { line.w_full() }
            }
        };
        root.style.refine(&s.style);
        root.into()
    }
}

/// A component's text: plain, or a message (its key recorded, so a
/// control is found by it: `Role::Switch.named(Msg::Airplane)`).
#[derive(Clone)]
pub struct Caption(CaptionText);

#[derive(Clone)]
enum CaptionText { Plain(String), Message(crate::name::NameId, String) }

impl Caption {
    pub fn message(message: impl crate::name::Message) -> Self { let (k, t) = crate::rx::message_parts(&message); Caption(CaptionText::Message(k, t)) }
    pub(super) fn view<'b>(&self) -> View<'b> {
        match &self.0 {
            CaptionText::Plain(t) => plain(t).into(),
            CaptionText::Message(k, t) => crate::rx::message_view((*k, t.clone())),
        }
    }
}

impl From<crate::rx::Text> for Caption {
    fn from(t: crate::rx::Text) -> Self {
        match t.message_parts() { Some((key, shown)) => Caption(CaptionText::Message(key, shown)), None => Caption(CaptionText::Plain(t.into_words())) }
    }
}

/// A short label in a colored pill, after the kit's `Tag`.
pub struct Tag { text: String, message: Option<(crate::name::NameId, String)>, variant: ButtonVariant, size: Size, outline: bool, rounded_full: bool, style: StyleRefinement }

impl Styled for Tag {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl Tag {
    pub fn new(text: impl Into<crate::rx::Text>) -> Self { Tag { text: text.into().into_words(), message: None, variant: ButtonVariant::Secondary, size: Size::Medium, outline: false, rounded_full: false, style: StyleRefinement::default() } }
    pub fn with_variant(mut self, variant: ButtonVariant) -> Self { self.variant = variant; self }
    pub fn primary(self) -> Self { self.with_variant(ButtonVariant::Primary) }
    /// A tag labelled by a message (found by its key).
    pub fn message(message: impl crate::name::Message) -> Self { let mut t = Tag::new(crate::rx::Text::resolved("")); t.message = Some(crate::rx::message_parts(&message)); t }
    pub fn success(self) -> Self { self.with_variant(ButtonVariant::Success) }
    pub fn info(self) -> Self { self.with_variant(ButtonVariant::Info) }
    pub fn warning(self) -> Self { self.with_variant(ButtonVariant::Warning) }
    pub fn danger(self) -> Self { self.with_variant(ButtonVariant::Danger) }
    pub fn outline(mut self) -> Self { self.outline = true; self }
    pub fn rounded_full(mut self) -> Self { self.rounded_full = true; self }
    pub fn with_size(mut self, size: Size) -> Self { self.size = size; self }
}

impl<'b> From<Tag> for View<'b> {
    fn from(t: Tag) -> View<'b> {
        let options = crate::looks::TagOptions { variant: t.variant, size: t.size, outline: t.outline, rounded_full: t.rounded_full };
        let content = match t.message { Some(parts) => crate::rx::message_view(parts), None => plain(&t.text).into() };
        let mut row = crate::rx::row().items_center().look(&kit::<crate::looks::Tag>(&options)).child(content);
        row.style.refine(&t.style);
        row.into()
    }
}

/// A count, dot or icon over the top-right corner of a child, after the
/// kit's `Badge`. The count follows cells; zero shows nothing.
pub struct Badge<'b> {
    count: Box<dyn Fn(&Ctx) -> usize + 'b>,
    max: usize,
    dot: bool,
    icon: Option<crate::components::IconName>,
    color: Option<crate::style::Color>,
    child: Option<View<'b>>,
    style: StyleRefinement,
}

impl Styled for Badge<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Badge<'b> {
    pub fn new() -> Self { Badge { count: Box::new(|_| 0), max: 99, dot: false, icon: None, color: None, child: None, style: StyleRefinement::default() } }
    pub fn count(mut self, f: impl Fn(&Ctx) -> usize + 'b) -> Self { self.count = Box::new(f); self }
    pub fn max(mut self, max: usize) -> Self { self.max = max; self }
    pub fn dot(mut self) -> Self { self.dot = true; self }
    pub fn icon(mut self, icon: crate::components::IconName) -> Self { self.icon = Some(icon); self }
    pub fn color(mut self, color: impl Into<crate::style::Color>) -> Self { self.color = Some(color.into()); self }
    pub fn child(mut self, child: impl crate::rx::IntoView<'b>) -> Self { self.child = Some(child.into_view()); self }
}

impl Default for Badge<'_> {
    fn default() -> Self { Self::new() }
}

impl<'b> From<Badge<'b>> for View<'b> {
    fn from(b: Badge<'b>) -> View<'b> {
        use crate::looks::BadgeMark;
        let Badge { count, max, dot, icon, color, child, style } = b;
        let color = color.unwrap_or(crate::theme::colors().danger);
        let look = move |mark| kit::<crate::looks::Badge>(&crate::looks::BadgeOptions { mark, color });
        let (dot_look, icon_look, count_look) = (look(BadgeMark::Dot), look(BadgeMark::Icon), look(BadgeMark::Count));
        // What the mark shows now: the dot, the icon, or the count's text.
        let shown = move |cx: &Ctx| -> Option<String> {
            if dot || icon.is_some() { return Some(String::new()); }
            let n = count(cx);
            (n > 0).then(|| if n > max { format!("{max}+") } else { n.to_string() })
        };
        let mark = crate::rx::when(shown, move |row| {
            if dot { return div().look(&dot_look).into(); }
            if let Some(icon) = icon { return div().look(&icon_look).child(crate::rx::icon(icon).size_3()).into(); }
            let text = row.item;
            div().look(&count_look).text_center().child(crate::rx::text(move |cx| cx[text].clone())).into()
        });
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
        root = root.overlay(holder, |at| at.top(crate::style::px(offset)).right(crate::style::px(offset)));
        root.style.refine(&style);
        root.into()
    }
}

/// A progress bar, after the kit's `Progress`: a share of 0 to 100 that
/// follows cells, or indeterminate (`None`).
pub struct Progress<'b> { value: Rule<'b, Option<f32>>, label: Option<String>, style: StyleRefinement }

impl Styled for Progress<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Progress<'b> {
    /// A bar at `value` percent, 0 to 100 (`None`: indeterminate). For a
    /// share from 0 to 1 use [`fraction`](Self::fraction).
    pub fn new(value: impl Fn(&Ctx) -> Option<f32> + 'b) -> Self { Progress { value: Box::new(value), label: None, style: StyleRefinement::default() } }
    /// A bar at `share` of the way, 0 to 1 (`None`: indeterminate).
    pub fn fraction(share: impl Fn(&Ctx) -> Option<f32> + 'b) -> Self { Progress::new(move |cx| share(cx).map(|f| f * 100.0)) }
    pub fn label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.label = Some(text.into().into_words()); self }
}

fn share(value: f32) -> f32 { if value.is_nan() { 0.0 } else { value.clamp(0.0, 100.0) / 100.0 } }

impl<'b> From<Progress<'b>> for View<'b> {
    fn from(p: Progress<'b>) -> View<'b> {
        let Progress { value, label, style } = p;
        crate::rx::view(move |cx| {
            let value = cx.derive(value);
            let mut bar = div().role(Role::ProgressBar).look(&kit::<crate::looks::Progress>(&false))
                .aria_value(move |cx| cx[value].map(|v| [share(v) * 100.0, 0.0, 100.0]))
                .child(div().look(&kit::<crate::looks::Progress>(&true)).style_with(move |cx, s| match cx[value] {
                    Some(v) => s.w(crate::style::relative(share(v))),
                    None => s.w(crate::style::relative(1.0 / 3.0)),
                }));
            if let Some(label) = label { bar = bar.aria_label(crate::rx::Text::resolved(&label)); }
            bar.style.refine(&style);
            bar.into()
        })
    }
}

/// A message with an icon by its kind, after the kit's `Alert`.
pub struct Alert { variant: crate::components::AlertVariant, title: Option<String>, message: String, style: StyleRefinement }

impl Styled for Alert {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl Alert {
    pub fn new(variant: crate::components::AlertVariant, message: impl Into<crate::rx::Text>) -> Self { Alert { variant, title: None, message: message.into().into_words(), style: StyleRefinement::default() } }
    pub fn title(mut self, text: impl Into<crate::rx::Text>) -> Self { self.title = Some(text.into().into_words()); self }
}

impl<'b> From<Alert> for View<'b> {
    fn from(a: Alert) -> View<'b> {
        let look = |icon| kit::<crate::looks::Alert>(&crate::looks::AlertOptions { variant: a.variant, icon });
        let mut text_column = div().gap_1();
        if let Some(title) = &a.title { text_column = text_column.child(div().text_sm().font_semibold().child(plain(title))); }
        text_column = text_column.child(div().text_sm().child(plain(&a.message)));
        let mut root = crate::rx::row().items_center().role(Role::Alert).look(&look(false))
            .child(div().look(&look(true)).child(crate::rx::icon(a.variant.icon())))
            .item(text_column, |it| it.flex_1());
        root.style.refine(&a.style);
        root.into()
    }
}

/// A link, after the kit's `Link`: opens its address (a checked
/// [`crate::url::Url`]), or runs a handler.
pub struct Link<'b> { text: String, href: Option<crate::url::Url<'b>>, on_click: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>, style: StyleRefinement }

impl Styled for Link<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Link<'b> {
    pub fn new(text: impl Into<crate::rx::Text>) -> Self { Link { text: text.into().into_words(), href: None, on_click: None, style: StyleRefinement::default() } }
    pub fn href(mut self, href: crate::url::Url<'b>) -> Self { self.href = Some(href); self }
    pub fn on_click(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_click = Some(Box::new(f)); self }
}

impl<'b> From<Link<'b>> for View<'b> {
    fn from(l: Link<'b>) -> View<'b> {
        let Link { text, href, on_click, style } = l;
        let mut root = div().role(Role::Link).focusable().w_fit().h_fit().look(&kit::<crate::looks::Link>(&())).child(plain(&text));
        if let Some(href) = &href { root = root.href(&href.text()); }
        root = root.on_click(move |cx| {
            if let Some(href) = &href { crate::platform::platform().open_url(href); }
            if let Some(f) = &on_click { f(cx); }
        });
        root.style.refine(&style);
        root.into()
    }
}

/// An empty state: media, title, description and actions, after the kit's
/// `Empty`.
pub struct Empty<'b> { media: Option<View<'b>>, title: Option<String>, description: Option<String>, actions: Vec<View<'b>>, style: StyleRefinement }

impl Styled for Empty<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Empty<'b> {
    pub fn new() -> Self { Empty { media: None, title: None, description: None, actions: Vec::new(), style: StyleRefinement::default() } }
    pub fn media(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.media = Some(view.into_view()); self }
    pub fn title(mut self, text: impl Into<crate::rx::Text>) -> Self { self.title = Some(text.into().into_words()); self }
    pub fn description(mut self, text: impl Into<crate::rx::Text>) -> Self { self.description = Some(text.into().into_words()); self }
    pub fn action(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.actions.push(view.into_view()); self }
}

impl Default for Empty<'_> {
    fn default() -> Self { Self::new() }
}

impl<'b> From<Empty<'b>> for View<'b> {
    fn from(e: Empty<'b>) -> View<'b> {
        use crate::looks::EmptyPart;
        let look = |part| kit::<crate::looks::Empty>(&part);
        let mut root = div().look(&look(EmptyPart::Root));
        if let Some(media) = e.media { root = root.child(media); }
        let mut header = div().look(&look(EmptyPart::Header));
        if let Some(t) = &e.title { header = header.child(div().look(&look(EmptyPart::Title)).child(plain(t))); }
        if let Some(d) = &e.description { header = header.child(div().look(&look(EmptyPart::Description)).child(plain(d))); }
        root = root.child(header);
        if !e.actions.is_empty() {
            let mut actions = crate::rx::row().items_center().look(&look(EmptyPart::Actions));
            for a in e.actions { actions = actions.child(a); }
            root = root.child(actions);
        }
        root.style.refine(&e.style);
        root.into()
    }
}

/// A titled group of content, after the kit's `GroupBox`.
pub struct GroupBox<'b> { variant: crate::components::GroupBoxVariant, title: Option<String>, children: Vec<View<'b>>, style: StyleRefinement }

impl Styled for GroupBox<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> GroupBox<'b> {
    pub fn new() -> Self { GroupBox { variant: crate::components::GroupBoxVariant::Normal, title: None, children: Vec::new(), style: StyleRefinement::default() } }
    pub fn with_variant(mut self, variant: crate::components::GroupBoxVariant) -> Self { self.variant = variant; self }
    pub fn title(mut self, text: impl Into<crate::rx::Text>) -> Self { self.title = Some(text.into().into_words()); self }
    pub fn child(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.children.push(view.into_view()); self }
}

impl Default for GroupBox<'_> {
    fn default() -> Self { Self::new() }
}

impl<'b> From<GroupBox<'b>> for View<'b> {
    fn from(g: GroupBox<'b>) -> View<'b> {
        use crate::looks::GroupBoxPart;
        let look = |part| kit::<crate::looks::GroupBox>(&crate::looks::GroupBoxOptions { variant: g.variant, part });
        let mut root = div().role(Role::Group).look(&look(GroupBoxPart::Root));
        if let Some(t) = &g.title { root = root.child(div().look(&look(GroupBoxPart::Title)).child(plain(t))); }
        let mut body = div().look(&look(GroupBoxPart::Body));
        for c in g.children { body = body.child(c); }
        root = root.child(body);
        root.style.refine(&g.style);
        root.into()
    }
}

/// A person's initials on a color their name picks, or a person icon, after
/// the kit's `Avatar`.
pub struct Avatar { name: Option<String>, size: Size, style: StyleRefinement }

impl Styled for Avatar {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl Avatar {
    pub fn new() -> Self { Avatar { name: None, size: Size::Medium, style: StyleRefinement::default() } }
    pub fn name(mut self, name: impl Into<crate::rx::Text>) -> Self { self.name = Some(name.into().into_words()); self }
    pub fn with_size(mut self, size: Size) -> Self { self.size = size; self }
}

impl Default for Avatar {
    fn default() -> Self { Self::new() }
}

impl<'b> From<Avatar> for View<'b> {
    fn from(a: Avatar) -> View<'b> {
        use crate::looks::{AvatarKind, AvatarOptions};
        let side = crate::looks::avatar_side(a.size);
        let name = a.name.unwrap_or_default();
        let hash = name.bytes().fold(7u32, |hash, byte| hash.wrapping_mul(31).wrapping_add(u32::from(byte)));
        let kind = if name.is_empty() { AvatarKind::Placeholder } else { AvatarKind::Initials };
        let mut root = crate::rx::row().look(&kit::<crate::looks::Avatar>(&AvatarOptions { kind, size: a.size, tint: (hash % 8) as u8 }));
        root = if name.is_empty() {
            root.child(crate::rx::icon(crate::components::IconName::User).size(crate::style::px(side * 0.55)))
        } else {
            root.child(crate::rx::msg(crate::strings::KitMessage::Initials(crate::components::avatar::initials(&name))))
        };
        root.style.refine(&a.style);
        root.into()
    }
}

/// `element` with a tooltip: `tip` in a bubble above it, shown a moment
/// after the pointer enters it and hidden when it leaves, after the kit's
/// `.tooltip(..)`.
pub fn with_tooltip<'b>(element: Element<'b>, tip: impl Into<crate::rx::Text>) -> View<'b> {
    let tip = tip.into().into_words();
    crate::rx::view(move |cx| {
        let hovered = cx.input(false);
        let open = cx.input(false);
        // Anchored to the element through its own slot, if it has one.
        let anchor = match element.node_ref { Some(slot) => slot, None => cx.node_ref() };
        let element = element.node_ref(anchor).on_hover(move |cx, on| {
            cx[hovered] = on;
            if !on { cx[open] = false; return; }
            // Shown after the delay if the pointer is still there; the
            // wait is the element's, cancelled with it.
            cx.task(crate::tasks::sleep(crate::components::tooltip::tooltip_delay()), move |cx, ()| if cx[hovered] { cx[open] = true });
        });
        let tip = cx.alloc(tip);
        let surface = cx.alloc(kit::<crate::looks::Surface>(&crate::looks::SurfaceKind::Tooltip));
        div().child(element).child(crate::rx::show(move |cx| cx[open], move |_| {
            crate::rx::portal(div().pointer_events_none().anchored(anchor, crate::graph::Placement::Top, 6.0)
                .child(crate::rx::row().items_center().gap_2().look(surface).px_2().py_1().text_xs().text_no_wrap().child(plain(tip))))
        })).into()
    })
}

/// Labeled values in columns, after the kit's `DescriptionList`: rows take
/// items until the next would pass `columns`; a separator is a line across.
pub struct DescriptionList<'b> {
    items: Vec<(Option<String>, Option<View<'b>>, Option<usize>)>,
    columns: usize,
    vertical: bool,
    bordered: bool,
    label_width: f32,
    style: StyleRefinement,
}

impl Styled for DescriptionList<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> DescriptionList<'b> {
    pub fn new() -> Self { DescriptionList { items: Vec::new(), columns: 3, vertical: false, bordered: true, label_width: 96.0, style: StyleRefinement::default() } }
    /// A label and its value taking `span` columns.
    pub fn item(mut self, label: impl Into<crate::rx::Text>, value: impl crate::rx::IntoView<'b>, span: usize) -> Self { self.items.push((Some(label.into().into_words()), Some(value.into_view()), Some(span))); self }
    pub fn separator(mut self) -> Self { self.items.push((None, None, None)); self }
    pub fn columns(mut self, columns: usize) -> Self { self.columns = columns.max(1); self }
    pub fn vertical(mut self) -> Self { self.vertical = true; self }
    pub fn bordered(mut self, bordered: bool) -> Self { self.bordered = bordered; self }
    pub fn label_width(mut self, width: f32) -> Self { self.label_width = width; self }
}

impl Default for DescriptionList<'_> {
    fn default() -> Self { Self::new() }
}

impl<'b> From<DescriptionList<'b>> for View<'b> {
    fn from(d: DescriptionList<'b>) -> View<'b> {
        use crate::looks::{DescriptionListOptions, DescriptionListPart};
        let DescriptionList { items, columns, vertical, bordered, label_width, style } = d;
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
                    row = row.item(div().w_full().look(&look(DescriptionListPart::Divider)), |it| it.my_1());
                    continue;
                };
                let span = span.unwrap_or(columns).min(columns);
                let name = div().look(&look(DescriptionListPart::Label)).child(plain(&text));
                // A value wraps between words, never inside one.
                let mut shown = div().min_w_content().look(&look(DescriptionListPart::Value));
                if let Some(v) = value { shown = shown.child(v); }
                let cell = if vertical {
                    div().gap_1().child(name).item(shown, |it| it.flex_1())
                } else {
                    crate::rx::row().items_start().gap_3().item(name.w(crate::style::px(label_width)), |it| it.flex_shrink_0()).item(shown, |it| it.flex_1())
                };
                // At least its label and its value's longest word, so a
                // row that cannot hold its cells side by side wraps them.
                let cell = div().min_w_content().look(&look(DescriptionListPart::Cell)).child(cell);
                row = row.item(cell, |it| it.grow(span as f32).flex_basis(crate::style::relative(span as f32 / columns as f32)));
            }
            root = root.child(row);
        }
        root.style.refine(&style);
        root.into()
    }
}

/// A turning arc, after the kit's `Spinner`, painted from the clock.
pub fn spinner<'b>() -> Element<'b> {
    div().size_4().paint(|cx, canvas, bounds| {
        let theme = crate::theme::theme();
        let color = crate::theme::colors().muted_foreground.resolve(&theme);
        let r = (bounds.width.min(bounds.height) / 2.0 - 1.5).max(1.0);
        let (x, y) = (bounds.width / 2.0, bounds.height / 2.0);
        let start = (crate::rx::time(cx) / 1000.0 * core::f64::consts::TAU) as f32;
        let end = start + 1.5 * core::f32::consts::PI;
        canvas.circle(x, y, r).stroke(color.with_alpha(0.2), 2.0);
        canvas.move_to(x + r * crate::math::cos(start), y + r * crate::math::sin(start))
            .arc_to(r, r, true, true, x + r * crate::math::cos(end), y + r * crate::math::sin(end))
            .stroke(color, 2.0);
    })
}

/// A placeholder block that pulses while content loads, after the kit's
/// `Skeleton`, from the clock.
pub fn skeleton<'b>() -> Element<'b> {
    div().look(&kit::<crate::looks::Skeleton>(&())).style_with(|cx, s| {
        let phase = crate::math::cos64(crate::rx::time(cx) / 2000.0 * core::f64::consts::TAU) as f32;
        s.opacity(0.75 + 0.25 * phase)
    })
}
