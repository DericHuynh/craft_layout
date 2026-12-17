use super::{Binding, Bound, Ctx, IntoBinding, IntoView, ScrollArea, View, div};
use crate::style::{StyleRefinement, Styled};
use crate::a11y::{Role, State};
use crate::rx::Text;
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::string::String;
use alloc::vec::Vec;

/// One setting: its label (and a line about it), and the control that
/// sets it.
pub struct SettingsItem<'b> {
    label: Text,
    description: Option<Text>,
    keywords: Vec<Text>,
    control: View<'b>,
}

impl<'b> SettingsItem<'b> {
    /// A setting labeled `label`, set by `control`.
    pub fn new(label: impl Into<Text>, control: impl IntoView<'b>) -> Self {
        SettingsItem { label: label.into(), description: None, keywords: Vec::new(), control: control.into_view() }
    }
    /// A line under its label.
    pub fn description(mut self, text: impl Into<Text>) -> Self { self.description = Some(text.into()); self }
    /// More words a search finds it by.
    pub fn keywords(mut self, words: impl IntoIterator<Item = impl Into<Text>>) -> Self { self.keywords.extend(words.into_iter().map(Into::into)); self }
}

/// Settings together, under a title or none.
pub struct SettingsGroup<'b> {
    title: Option<Text>,
    items: Vec<SettingsItem<'b>>,
}

impl<'b> SettingsGroup<'b> {
    /// An empty group with no title.
    pub fn new() -> Self { SettingsGroup { title: None, items: Vec::new() } }
    /// The group's title, above its settings.
    pub fn title(mut self, text: impl Into<Text>) -> Self { self.title = Some(text.into()); self }
    /// Adds a setting.
    pub fn item(mut self, item: SettingsItem<'b>) -> Self { self.items.push(item); self }
    /// Adds settings.
    pub fn items(mut self, items: impl IntoIterator<Item = SettingsItem<'b>>) -> Self { self.items.extend(items); self }
}

impl Default for SettingsGroup<'_> {
    fn default() -> Self { SettingsGroup::new() }
}

/// A page of settings.
pub struct SettingsPage<'b> {
    title: Text,
    icon: Option<crate::components::IconName>,
    groups: Vec<SettingsGroup<'b>>,
}

impl<'b> SettingsPage<'b> {
    /// An empty page titled `title`.
    pub fn new(title: impl Into<Text>) -> Self { SettingsPage { title: title.into(), icon: None, groups: Vec::new() } }
    /// An icon beside the page's title in the list.
    pub fn icon(mut self, icon: crate::components::IconName) -> Self { self.icon = Some(icon); self }
    /// Adds a group of settings.
    pub fn group(mut self, group: SettingsGroup<'b>) -> Self { self.groups.push(group); self }
    /// Adds groups of settings.
    pub fn groups(mut self, groups: impl IntoIterator<Item = SettingsGroup<'b>>) -> Self { self.groups.extend(groups); self }
}

/// The width (logical pixels) under which the pages' list stacks above
/// the settings.
const STACKED: f32 = 520.0;

/// A settings screen.
///
/// A settings screen, after the kit's `Settings`: pages in a list down
/// its side, the chosen page's groups of settings beside it, and a search
/// over every setting's label and keywords.
///
/// The list shows the chosen page's titled groups under it: choosing one
/// scrolls to it, and while the settings scroll the group at the top is
/// marked. A search shows the matching settings of the chosen page, keeps
/// the page while it has some, and else moves to the first page that does;
/// the list then shows only pages with matches. Escape in the search field
/// clears it, and when it is empty passes on (to a dialog around it).
///
/// Narrower than 520 pixels (a phone), the list goes above the settings,
/// as wide as they are.
pub struct Settings<'b> {
    pages: Vec<SettingsPage<'b>>,
    page: Option<Binding<'b, usize>>,
    query: Option<Binding<'b, String>>,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b> Styled for Settings<'b> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Settings<'b> {
    /// A settings screen with no pages yet.
    pub fn new() -> Self { Settings { pages: Vec::new(), page: None, query: None, name: None, id: None, style: StyleRefinement::default() } }
    /// Adds a page.
    pub fn page(mut self, page: SettingsPage<'b>) -> Self { self.pages.push(page); self }
    /// Adds pages.
    pub fn pages(mut self, pages: impl IntoIterator<Item = SettingsPage<'b>>) -> Self { self.pages.extend(pages); self }
    /// The chosen page's index, kept where the app says.
    pub fn selected(mut self, page: impl IntoBinding<'b, usize>) -> Self { self.page = Some(page.into_binding()); self }
    /// The search text, kept where the app says.
    pub fn query(mut self, query: impl IntoBinding<'b, String>) -> Self { self.query = Some(query.into_binding()); self }
}

impl Default for Settings<'_> {
    fn default() -> Self { Settings::new() }
}

/// Whether a setting with these words matches `query` (lowercased,
/// trimmed; empty matches everything).
pub(crate) fn matches(words: &[String], query: &str) -> bool {
    query.is_empty() || words.iter().any(|w| w.to_lowercase().contains(query))
}

/// The page to show for a search: the chosen one while it has matches,
/// else the first that does, else the chosen one.
pub(crate) fn page_for(chosen: usize, has: &[bool]) -> usize {
    if has.get(chosen).copied().unwrap_or(false) { chosen } else { has.iter().position(|&h| h).unwrap_or(chosen) }
}

impl<'b> From<Settings<'b>> for View<'b> {
    fn from(mut settings: Settings<'b>) -> View<'b> {
        let style = core::mem::take(&mut settings.style);
        super::restyle(crate::rx::view(move |cx| {
            let Settings { pages, page, query, name, id, style: _ } = settings;
            let page: Bound<'b, usize> = cx.place(page.unwrap_or_else(|| Binding::own(0)));
            let query: Bound<'b, String> = cx.place(query.unwrap_or_else(|| Binding::own(String::new())));
            // Each setting's words, by page, group and item: its label, its
            // description and its keywords.
            let words: Vec<Vec<Vec<Vec<String>>>> = pages.iter().map(|p| p.groups.iter().map(|g| g.items.iter().map(|i| {
                let mut w = alloc::vec![i.label.words()];
                w.extend(i.description.iter().map(|d| d.words()));
                w.extend(i.keywords.iter().map(|k| k.words()));
                w
            }).collect()).collect()).collect();
            let words: &'b [Vec<Vec<Vec<String>>>] = cx.alloc(words);
            let needle = move |cx: &Ctx<'b>| cx[query].trim().to_lowercase();
            let hit = cx.derive(move |cx| {
                let q = needle(cx);
                words.iter().map(|p| p.iter().map(|g| g.iter().map(|w| matches(w, &q)).collect::<Vec<_>>()).collect::<Vec<_>>()).collect::<Vec<_>>()
            });
            let page_has = move |cx: &Ctx<'b>| cx[hit].iter().map(|p| p.iter().flatten().any(|&m| m)).collect::<Vec<_>>();
            // A search that leaves the chosen page with nothing moves to the
            // first page that has matches.
            cx.effect(move |cx| page_for(cx[page], &page_has(cx)), move |cx, to| if cx[page] != to { cx[page] = to });
            let offset = cx.input((0.0f32, 0.0f32));
            let colors = crate::theme::colors();
            // Where each group starts in what scrolls.
            let group_tops: Vec<Vec<crate::rx::Derived<'b, crate::paint::Bounds>>> = pages.iter().map(|p| p.groups.iter().map(|_| cx.bounds_cell()).collect()).collect();
            let group_tops: &'b [Vec<crate::rx::Derived<'b, crate::paint::Bounds>>] = cx.alloc(group_tops);
            // The group at the top of what shows: the last titled group of
            // the page that starts above the top (a little below it counts).
            // A group chosen in the list stays marked (the content may not
            // scroll far enough to bring it to the top) until the user
            // scrolls.
            let clicked = cx.input(None::<usize>);
            let at_top = move |cx: &Ctx<'b>| -> Option<usize> {
                if let Some(g) = cx[clicked] { return Some(g); }
                let p = cx[page];
                let top = cx[offset].1 + 8.0;
                let mut found = None;
                for (g, cell) in group_tops.get(p)?.iter().enumerate() {
                    if cx[*cell].y <= top && cx[*cell].height > 0.0 { found = Some(g); }
                }
                found
            };
            // The list of pages, and under the chosen one its titled groups.
            let search = div().part(crate::name::Part::Search).on(crate::rx::KeyDown, move |cx, event| {
                if event.key == crate::events::Key::Escape && !cx[query].is_empty() {
                    cx[query].clear();
                    event.stop_propagation();
                }
            }).child(crate::rx::text_input::TextInput::new(query).placeholder(crate::strings::KitMessage::Search).input_kind(crate::editing::InputKind::Search));
            // Narrower than `STACKED` (a phone), the pages' list goes above
            // what they hold, full width, so neither is squeezed.
            let frame = cx.bounds_cell();
            let stacked = move |cx: &Ctx<'b>| { let w = cx[frame].width; w > 0.0 && w < STACKED };
            let mut nav = crate::rx::column().gap_1().role(Role::Navigation).p_3().flex_shrink_0()
                .border_color(crate::style::Sides::ALL, colors.border)
                .style_with(move |cx, s| if stacked(cx) { s.w_full().border_b_1() } else { s.w(crate::style::px(220.0)).border_r_1() })
                .child(search);
            if let Some(name) = name.clone() { nav = nav.aria_label(name); }
            let mut content = crate::rx::column().gap_6().p_6();
            for (p, settings_page) in pages.into_iter().enumerate() {
                let SettingsPage { title, icon, groups } = settings_page;
                let chosen = move |cx: &Ctx<'b>| cx[page] == p;
                let listed = move |cx: &Ctx<'b>| cx[query].trim().is_empty() || page_has(cx).get(p).copied().unwrap_or(false);
                let mut entry = crate::rx::row().items_center().gap_2().h_8().px_2().rounded_md().text_sm()
                    .role(Role::Button).focusable().cursor_pointer().aria_label(title.clone())
                    .state(State::Selected, chosen)
                    .when(State::Hover, move |s| s.bg(colors.accent))
                    .style_with(move |cx, s| {
                        let s = if listed(cx) { s } else { s.hidden() };
                        if chosen(cx) { s.bg(colors.accent).font_medium() } else { s }
                    })
                    .on(crate::rx::Click, move |cx, _| { cx[page] = p; cx[clicked] = None; cx[offset] = (0.0, 0.0); });
                if let Some(icon) = icon { entry = entry.child(div().size_4().child(crate::rx::icon(icon))); }
                nav = nav.child(entry.child(title.element()));
                // Its titled groups, under it while it is the chosen page.
                for (g, group) in groups.iter().enumerate() {
                    let Some(group_title) = group.title.clone() else { continue };
                    let group_listed = move |cx: &Ctx<'b>| chosen(cx) && cx[hit][p][g].iter().any(|&m| m);
                    let marked = move |cx: &Ctx<'b>| at_top(cx) == Some(g);
                    let cell = group_tops[p][g];
                    nav = nav.child(crate::rx::row().items_center().h_7().pl_8().pr_2().rounded_md().text_sm()
                        .role(Role::Button).focusable().cursor_pointer().aria_label(group_title.clone())
                        .state(State::Selected, move |cx| group_listed(cx) && marked(cx))
                        .when(State::Hover, move |s| s.bg(colors.accent))
                        .style_with(move |cx, s| {
                            let s = if group_listed(cx) { s } else { s.hidden() };
                            if marked(cx) { s.text_color(colors.foreground).font_medium() } else { s.text_color(colors.muted_foreground) }
                        })
                        .on(crate::rx::Click, move |cx, _| { let y = cx[cell].y; cx[clicked] = Some(g); cx[offset] = (0.0, y); })
                        .child(group_title.element()));
                }
                // The page: its groups of settings, shown while it is chosen.
                let mut body = crate::rx::column().gap_6().style_with(move |cx, s| if chosen(cx) { s } else { s.hidden() })
                    .child(div().text_xl().font_semibold().child(title.element()));
                for (g, group) in groups.into_iter().enumerate() {
                    let SettingsGroup { title, items } = group;
                    let shows = move |cx: &Ctx<'b>| cx[hit][p][g].iter().any(|&m| m);
                    let mut card = crate::rx::column().gap_3().bounds_in_content(group_tops[p][g])
                        .style_with(move |cx, s| if shows(cx) { s } else { s.hidden() });
                    if let Some(title) = title { card = card.child(div().text_sm().font_semibold().text_color(colors.muted_foreground).child(title.element())); }
                    let mut rows = crate::rx::column().rounded_lg().border_1().border_color(crate::style::Sides::ALL, colors.border);
                    for (i, item) in items.into_iter().enumerate() {
                        let SettingsItem { label, description, control, .. } = item;
                        let mut text = crate::rx::column().gap_0p5().child(div().text_sm().font_medium().child(label.element()));
                        if let Some(d) = description { text = text.child(div().text_xs().text_color(colors.muted_foreground).child(d.element())); }
                        let mut row = crate::rx::row().items_center().gap_4().p_4()
                            .style_with(move |cx, s| if cx[hit][p][g][i] { s } else { s.hidden() })
                            .child(text.min_w_0().flex_1())
                            .child(control);
                        if i > 0 { row = row.border_t_1().border_color(crate::style::Sides::ALL, colors.border); }
                        rows = rows.child(row);
                    }
                    body = body.child(card.child(rows));
                }
                content = content.child(body);
            }
            let nothing = move |cx: &Ctx<'b>| !cx[query].trim().is_empty() && !page_has(cx).iter().any(|&h| h);
            content = content.child(crate::rx::show(nothing).then(|_| div().text_sm().text_color(crate::theme::colors().muted_foreground).child(crate::rx::label(crate::strings::KitMessage::NoMatches)).into()));
            let mut root = crate::rx::row().size_full().bounds(frame)
                .style_with(move |cx, s| if stacked(cx) { s.flex_col() } else { s })
                .child(nav)
                .child(div().min_w_0().min_h_0().on(crate::rx::Wheel, move |cx, _| if cx[clicked].is_some() { cx[clicked] = None })
                    .style_with(move |cx, s| if stacked(cx) { s.w_full() } else { s.h_full() })
                    .child(ScrollArea::new(content).offset(offset)).flex_1());
            if let Some(name) = name { root = root.aria_label(name); }
            root.id = id;
            root
        }), style)
    }
}

impl<'b> IntoView<'b> for Settings<'b> { fn into_view(self) -> View<'b> { self.into() } }

controls! {
    { ['b] Settings<'b> => id: id; label: name }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_matches_any_word_ignoring_case() {
        let words = [String::from("Theme"), String::from("colors")];
        assert!(matches(&words, "theme"));
        assert!(matches(&words, "olo"));
        assert!(!matches(&words, "font"));
        assert!(matches(&words, ""));
    }

    /// GPUI's `search_preserves_the_page_and_clicks_use_original_indices`:
    /// the page stays while it matches, else the first that does.
    #[test]
    fn a_search_keeps_the_page_while_it_matches() {
        assert_eq!(page_for(1, &[false, true, true]), 1);
        assert_eq!(page_for(2, &[false, true, false]), 1);
        assert_eq!(page_for(1, &[false, false, false]), 1, "nothing matches: the page stays");
    }
}
