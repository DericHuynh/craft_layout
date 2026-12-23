//! The actions stories.

use crate::icons::GalleryIcon;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::{IconName, Size};
use super::{Spec, Group, Parts, ArgControl, Ids, Arg, M, choice, text_arg, bool_arg, quoted};


pub(super) const BUTTON: Spec = Spec {
    group: Group::Actions, title: M::Button, name: "Button", key: "button", icon: GalleryIcon::Button, about: M::ButtonAbout,
    parts: button,
};

fn button<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (label, label_text) = cx.translated_draft(M::SaveChanges);
    let variant = cx.input(0u8);
    let size = cx.input(1u8);
    let icon = cx.input(true);
    let loading = cx.input(false);
    let disabled = cx.input(false);
    let current = cx.input(false);
    let long = cx.input(0u8);
    let keeps = cx.input(false);
    let cancel = cx.input(false);
    let (once, auto) = (cx.input(false), cx.input(false));
    // What the presses did: how many, Shift on the last, and long ones.
    let presses = cx.input(0u64);
    let shift = cx.input(false);
    let long_presses = cx.input(0u64);
    let args = move |cx: &rx::Ctx<'b>| (cx[variant], cx[size], cx[icon], cx[loading], cx[long], cx[keeps], cx[cancel], cx[auto]);
    let canvas = rx::column().gap_3().items_center().id(Ids::Group)
        .child(dynamic(args, move |_, (variant, size, icon, loading, long, keeps, cancel, auto)| {
            let mut b = Button::blank().label_with(move |cx| cx[label_text].clone()).with_size([Size::Small, Size::Medium, Size::Large][size as usize])
                .disabled_by(disabled).current(current.read())
                .on_click_event(move |cx, e| { cx[presses] += 1; cx[shift] = e.modifiers.shift; if cx[once] { cx[disabled] = true; } });
            b = match variant { 0 => b.primary(), 2 => b.ghost(), 3 => b.danger(), _ => b };
            if icon { b = b.icon(IconName::Check); }
            if loading { b = b.loading_by(true); }
            if long > 0 { b = b.on_long_press(move |cx| cx[long_presses] += 1).long_press_threshold([0.0, 500.0, 1000.0][long as usize]).long_press_description(M::LongPressHint); }
            if keeps { b = b.keeps_focus(); }
            if cancel { b = b.cancel_press_on_exit(); }
            if auto { b = b.auto_focus(); }
            b.into()
        }))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| if cx[shift] { M::PressedWithShift(cx[presses]) } else { M::PressedTimes(cx[presses]) })))
        .child(rx::div().id(Ids::Count).text_sm().child(rx::text(move |cx| M::LongPressedTimes(cx[long_presses]))))
        .into();
    let code = cx.derive(move |cx| {
        let (variant, size, icon, loading, long, keeps, cancel, auto) = args(cx);
        let mut s = format!("Button::new({})", quoted(&cx[label]));
        s += [".primary()", "", ".ghost()", ".danger()"][variant as usize];
        if size != 1 { s += [".with_size(Size::Small)", "", ".with_size(Size::Large)"][size as usize]; }
        if icon { s += "\n    .icon(IconName::Check)"; }
        if loading { s += "\n    .loading(|cx| cx[saving])"; }
        if cx[disabled] { s += "\n    .disabled(|_| true)"; }
        if cx[current] { s += "\n    .current(|_| true)"; }
        if long > 0 { s += &format!("\n    .on_long_press(move |cx| more(cx))\n    .long_press_threshold({}.0)\n    .long_press_description(\"Long press for more ways to save\")", [0, 500, 1000][long as usize]); }
        if keeps { s += "\n    .keeps_focus()"; }
        if cancel { s += "\n    .cancel_press_on_exit()"; }
        if auto { s += "\n    .auto_focus()"; }
        s + if cx[once] { "\n    .on_click(move |cx| { save(cx); cx[disabled] = true; })" } else { "\n    .on_click(move |cx| save(cx))" }
    });
    Parts { canvas, code, controls: alloc::vec![
        text_arg(label, Arg::Label),
        choice(variant, Arg::Variant, &[M::Primary, M::Secondary, M::Ghost, M::Danger]),
        choice(size, Arg::Size, &[M::Small, M::Medium, M::Large]),
        bool_arg(icon, Arg::Icon),
        bool_arg(loading, Arg::Loading),
        bool_arg(disabled, Arg::Disabled),
        bool_arg(current, Arg::Current),
        choice(long, Arg::LongPress, &[M::Off, M::HalfSecond, M::OneSecond]),
        bool_arg(keeps, Arg::KeepsFocus),
        bool_arg(cancel, Arg::CancelOnExit),
        bool_arg(once, Arg::DisableOnPress),
        bool_arg(auto, Arg::AutoFocus),
    ] }
}

pub(super) const SHORTCUTS: Spec = Spec {
    group: Group::Actions, title: M::ShortcutsStory, name: "Keyboard shortcuts", key: "keyboard shortcut keys keymap mod command repeat compose", icon: GalleryIcon::Shortcuts, about: M::ShortcutsAbout,
    parts: shortcuts,
};

/// What the story's shortcut runs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Run { It }
impl craft_ui::keymap::Action for Run {}

fn shortcuts<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let keys = cx.input(String::from("mod-s"));
    let (mac, repeats, composing) = (super::mac_keys(cx), cx.input(false), cx.input(false));
    let ran = cx.input(0u64);
    let canvas = rx::column().gap_3().items_start()
        .child(dynamic(move |cx| (cx[keys].clone(), cx[repeats], cx[composing]), move |_, (keys, repeats, composing)| {
            let mut area = rx::div().max_w_full().id(Ids::Subject).role(craft_ui::a11y::Role::Region).aria_label(M::KeyArea).focusable()
                .p_4().rounded_lg().border_1().border_dashed().text_sm().child(rx::label(M::FocusAndPress))
                .on(Run::It, move |cx, _| cx[ran] += 1);
            if let Ok(shortcut) = craft_ui::keymap::Shortcut::parse(&keys) {
                let shortcut = if repeats { shortcut.repeating() } else { shortcut };
                area = area.shortcut(if composing { shortcut.while_composing() } else { shortcut }, Run::It);
            }
            area.into()
        }))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| M::RanTimes(cx[ran]))))
        .into();
    let code = cx.derive(move |cx| format!("div().focusable()\n    .shortcut(shortcut!({}){}{}, Run::It)\n    .on(Run::It, |cx, _| run(cx))",
        quoted(&cx[keys]), if cx[repeats] { ".repeating()" } else { "" }, if cx[composing] { ".while_composing()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![
        text_arg(keys, Arg::Keys),
        bool_arg(mac, Arg::Mac),
        bool_arg(repeats, Arg::Repeats),
        bool_arg(composing, Arg::Composing),
    ] }
}

pub(super) const TABS: Spec = Spec {
    group: Group::Actions, title: M::Tabs, name: "Tabs", key: "tabs", icon: GalleryIcon::Tabs, about: M::TabsAbout,
    parts: tabs,
};

fn tabs<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let style = cx.input(0u8);
    let tab = cx.input(u8::MAX);
    let vertical = cx.input(false);
    let manual = cx.input(false);
    let wrap = cx.input(true);
    let rtl = cx.input(false);
    let disabled = cx.input(false);
    let (availability, panels) = (cx.input(0u8), cx.input(false));
    let links = cx.input(false);
    let nested = cx.input(0u8);
    let (selection, suggestion) = (cx.input(None::<usize>), cx.input(None::<usize>));
    let args = move |cx: &rx::Ctx<'b>| (cx[style], cx[vertical], cx[manual], cx[wrap], cx[rtl], cx[disabled], cx[availability], cx[panels], cx[links]);
    let canvas = dynamic(args, move |_, (style, vertical, manual, wrap, rtl, disabled, availability, panels, links)| {
        use craft_ui::url::Url;
        let mut t = TabBar::new(tab).disabled(move |_| availability == 2);
        for (value, label, off, href) in [
            (0, M::Overview, availability == 1, Url::from_static("https://example.com/overview")),
            (1, M::Activity, disabled, Url::from_static("https://example.com/activity")),
            (2, M::SettingsTab, false, Url::from_static("https://example.com/settings")),
        ] {
            t = if off { t.disabled_tab(value, label) }
                else if links { t.link_tab(value, label, href) }
                else { t.tab(value, label) };
        }
        if panels {
            let filters = rx::column().gap_2()
                .child(DropdownMenu::new().trigger(Button::new(M::FileMenu).outline())
                    .menu(|menu| menu.item(M::RenameIt, |_| {}).item(M::DuplicateIt, |_| {})))
                .child(Select::labeled(selection, |_, item: &usize| [M::Apple, M::Banana, M::Cherry][*item].clone()).items(0..3)
                    .accessibility_label(M::Fruit).placeholder(M::PickFruit))
                .child(Combobox::labeled(suggestion, |_, item: &usize| [M::Carrot, M::Pea, M::Broccoli][*item].clone()).items(0..3)
                    .accessibility_label(M::Vegetables).placeholder(M::PickVegetable));
            let options = Popover::new().dialog().trigger(Button::new(M::FilterBy).outline())
                .content_element(|_| rx::column().gap_1().child(Button::new(M::CancelIt)).child(Button::new(M::SaveIt)));
            t = t.tab_tooltip(M::SettingsTabHint)
                .panel(0, TabBar::new(nested).tab(0, M::SummaryTab).tab(1, M::DetailsTab))
                .named_panel(1, M::ActivityPanel, filters)
                .panel(2, options);
        }
        t = match style { 1 => t.pill(), 2 => t.segmented(), _ => t };
        if vertical { t = t.vertical(); }
        if manual { t = t.activation(Activation::Manual); }
        if !wrap { t = t.no_wrap(); }
        super::directed(rtl, t.into())
    });
    let code = cx.derive(move |cx| {
        let (style, vertical, manual, wrap, rtl, disabled, availability, panels, links) = args(cx);
        let tabs = [("Overview", "overview", availability == 1), ("Activity", "activity", disabled), ("Settings", "settings", false)]
            .into_iter().enumerate().map(|(i, (label, path, off))| {
                if off { format!("\n    .disabled_tab({i}, {label:?})") }
                else if links { format!("\n    .link_tab({i}, {label:?}, Url::from_static(\"https://example.com/{path}\"))") }
                else { format!("\n    .tab({i}, {label:?})") }
            }).collect::<String>();
        super::directed_code(rtl, format!("TabBar::new(tab){}{}{}{}{}{tabs}{}",
            ["", ".pill()", ".segmented()"][style as usize],
            if vertical { ".vertical()" } else { "" },
            if manual { ".activation(Activation::Manual)" } else { "" },
            if wrap { "" } else { ".no_wrap()" },
            if availability == 2 { ".disabled(|_| true)" } else { "" },
            if panels { "\n    .tab_tooltip(\"Settings for this workspace\")\n    .panel(0, TabBar::new(nested).tab(0, \"Summary\").tab(1, \"Details\"))\n    .named_panel(1, \"Activity log\", activity)\n    .panel(2, settings)" } else { "" }))
    });
    Parts { canvas, code, controls: alloc::vec![
        choice(style, Arg::Style, &[M::Underline, M::Pill, M::Segmented]),
        bool_arg(vertical, Arg::Vertical),
        // Which tab the keys reach: with one to reach.
        bool_arg(manual, Arg::Manual).when(move |cx| cx[availability] != 2),
        bool_arg(wrap, Arg::FocusWrap).when(move |cx| cx[availability] != 2),
        bool_arg(rtl, Arg::Rtl),
        bool_arg(disabled, Arg::Disabled),
        choice(availability, Arg::TabAvailability, &[M::AllTabsEnabled, M::FirstTabDisabled, M::AllTabsDisabled]),
        bool_arg(panels, Arg::Panels),
        bool_arg(links, Arg::LinkedTabs),
    ] }
}

pub(super) const TOGGLE_GROUP: Spec = Spec {
    group: Group::Actions, title: M::ToggleGroup, name: "Toggle group", key: "toggle group button group segmented", icon: GalleryIcon::ToggleGroup, about: M::ToggleGroupAbout,
    parts: toggle_group,
};

/// A format the toggle group turns on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Format { Bold, Italic, Underline }

impl Format {
    fn label(self) -> M {
        match self { Self::Bold => M::Bold, Self::Italic => M::Italic, Self::Underline => M::Underline }
    }
}

#[messages]
pub enum FormatSummary {
    #[text("{0}, {1}")] Pair(M, M),
    #[text("{0}, {1}, {2}")] Triple(M, M, M),
}

fn toggle_group<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let many = cx.input(Vec::<Format>::new());
    let one = cx.input(Format::Bold);
    let choose = cx.input(0u8);
    let vertical = cx.input(false);
    let disabled = cx.input(false);
    let args = move |cx: &rx::Ctx<'b>| (cx[choose], cx[vertical]);
    let group = dynamic(args, move |_, (choose, vertical)| {
        let mut g = ButtonGroup::new().outline().label(M::TextStyle).disabled_by(disabled)
            .option(Format::Bold, Button::blank().icon(IconName::Bold).tooltip(M::Bold))
            .option(Format::Italic, Button::blank().icon(IconName::Italic).tooltip(M::Italic))
            .option(Format::Underline, Button::blank().icon(IconName::Underline).tooltip(M::Underline));
        g = if choose == 0 { g.selected_all(many) } else { g.selected(one) };
        if vertical { g.vertical().into() } else { g.into() }
    });
    let chosen = move |cx: &rx::Ctx<'b>| -> Text {
        if cx[choose] != 0 { return cx[one].label().into(); }
        match cx[many].as_slice() {
            [] => M::Plain.into(),
            [a] => a.label().into(),
            [a, b] => FormatSummary::Pair(a.label(), b.label()).into(),
            [a, b, c, ..] => FormatSummary::Triple(a.label(), b.label(), c.label()).into(),
        }
    };
    let canvas = rx::div().items_center().gap_4()
        .child(group)
        .child(rx::div().id(Ids::Subject).text_sm().text_color(colors().muted_foreground).child(rx::text(chosen)))
        .into();
    let code = cx.derive(move |cx| {
        let (choose, vertical) = args(cx);
        format!("ButtonGroup::new().outline().label(\"Text style\"){}{}{}\n    .option(Format::Bold, Button::blank().icon(IconName::Bold).tooltip(\"Bold\"))\n    .option(Format::Italic, Button::blank().icon(IconName::Italic).tooltip(\"Italic\"))\n    .option(Format::Underline, Button::blank().icon(IconName::Underline).tooltip(\"Underline\"))",
            if choose == 0 { "\n    .selected_all(formats)" } else { "\n    .selected(format)" }, if vertical { "\n    .vertical()" } else { "" }, if cx[disabled] { "\n    .disabled(|_| true)" } else { "" })
    });
    Parts { canvas, code, controls: alloc::vec![
        choice(choose, Arg::Choose, &[M::AnyNumber, M::OneOf]),
        bool_arg(vertical, Arg::Vertical),
        bool_arg(disabled, Arg::Disabled),
    ] }
}

pub(super) const MENU: Spec = Spec {
    group: Group::Actions, title: M::MenuStory, name: "Menu", key: "menu dropdown actions destructive", icon: GalleryIcon::Menu, about: M::MenuAbout,
    parts: menu,
};

#[craft_ui::messages]
pub enum SearchMenuMsg {
    #[text("Action menu")] Standard,
    #[text("Autocomplete menu")] Autocomplete,
    #[text("Search actions")] Search,
    #[text("Search with submenus")] Submenus,
    #[text("Search with subdialogs")] Subdialogs,
    #[text("Search with both panel types")] Mixed,
    #[text("Search after dialog buttons")] AfterButtons,
    #[text("Search before dialog buttons")] BeforeButtons,
    #[text("Outside actions")] Outside,
    #[text("After actions")] After,
    #[text("Search branch")] SearchBranch,
    #[text("Search deeper")] SearchDeeper,
    #[text("Foo")] Foo,
    #[text("Bar")] Bar,
    #[text("Baz")] Baz,
    #[text("First entry")] FirstEntry,
    #[text("More entries")] MoreEntries,
    #[text("Last entry")] LastEntry,
    #[text("Isolated menu")] IsolatedMenu,
    #[text("Bottom tray menu")] BottomTray,
    #[text("File operations")] FileOperations,
    #[text("Additional actions")] AdditionalActions,
    #[text("Deep details")] DeepDetails,
    #[text("Open search menu")] Open,
    #[text("Search menu dialog")] Dialog,
    #[text("First action")] First,
    #[text("Second action")] Second,
    #[text("Parent keys: {0}")] ParentKeys(usize),
}

fn plain_searched_menu<'b>() -> PopupMenu<'b> {
    use SearchMenuMsg as S;
    PopupMenu::new().searchable(S::Search).item(S::Foo, |_| {}).disabled_item(S::Bar).item(S::Baz, |_| {})
}

fn searched_menu_demo<'b>(cx: &mut rx::Ui<'b>, kind: u8) -> rx::View<'b> {
    use SearchMenuMsg as S;
    if kind >= 5 {
        let opened = cx.input(false);
        let dialog = Dialog::new(opened).title(S::Dialog).not_closable().content_element(move |_| {
            let buttons = rx::row().gap_2().child(Button::new(S::First)).child(Button::new(S::Second));
            let searched = plain_searched_menu().auto_focus_search();
            if kind == 5 { rx::column().gap_3().child(buttons).child(searched) }
            else { rx::column().gap_3().child(searched).child(buttons) }
        });
        return rx::column().child(Button::new(S::Open).on_click(move |cx| cx[opened] = true)).child(dialog).into();
    }
    let menu = match kind {
        1 => plain_searched_menu(),
        2 => PopupMenu::new().searchable(S::Search).item(S::Foo, |_| {})
            .submenu(S::Bar, |menu| menu.item(S::FirstEntry, |_| {})
                .submenu(S::MoreEntries, |menu| menu.item(S::LastEntry, |_| {})))
            .item(S::Baz, |_| {}),
        3 => PopupMenu::new().searchable(S::Search).item(S::Foo, |_| {})
            .subdialog(S::Bar, S::SearchBranch, |menu| menu.item(S::FirstEntry, |_| {})
                .subdialog(S::MoreEntries, S::SearchDeeper, |menu| menu.item(S::LastEntry, |_| {})))
            .item(S::Baz, |_| {}),
        _ => PopupMenu::new().searchable(S::Search).item(S::Foo, |_| {})
            .subdialog(S::Bar, S::SearchBranch, |menu| menu.item(S::FirstEntry, |_| {})
                .submenu(S::MoreEntries, |menu| menu.item(S::LastEntry, |_| {})
                    .subdialog(S::DeepDetails, S::SearchDeeper, |menu| menu.item(S::Foo, |_| {}))))
            .item(S::Baz, |_| {}),
    };
    let keys = cx.input(0usize);
    rx::column().items_start().gap_3()
        .child(Button::new(S::Outside)).child(menu).child(Button::new(S::After))
        .child(rx::text(move |cx| S::ParentKeys(cx[keys])).id(Ids::Count))
        .on(rx::KeyDown, move |cx, _| cx[keys] += 1)
        .into()
}

#[craft_ui::messages]
pub enum MenuDialogMsg {
    #[text("Menu form dialog")] Form,
    #[text("Nested menu dialogs")] Nested,
    #[text("Menu information dialog")] Information,
    #[text("Menu button")] Trigger,
    #[text("Outside menu")] Outside,
    #[text("Open")] Open,
    #[text("Rename…")] Rename,
    #[text("Duplicate")] Duplicate,
    #[text("Share…")] Share,
    #[text("Delete…")] Delete,
    #[text("Delete permissions")] Permissions,
    #[text("Contact your administrator for permissions to delete.")] PermissionMessage,
    #[text("Sign up")] SignUp,
    #[text("First name")] FirstName,
    #[text("Last name")] LastName,
    #[text("Share options")] ShareOptions,
    #[text("Nested subdialog")] NestedSubdialog,
    #[text("Contact")] Contact,
    #[text("Email")] Email,
    #[text("Contact number")] ContactNumber,
    #[text("Submit")] Submit,
    #[text("B")] B,
    #[text("C")] C,
    #[text("Test")] Test,
    #[text("Actions: {0}")] Actions(usize),
}

fn ordinary_menu_dialog_demo<'b>(cx: &mut rx::Ui<'b>, kind: u8) -> rx::View<'b> {
    use MenuDialogMsg as D;
    let actions = cx.input(0usize);
    let count = move |cx: &mut rx::Ui<'b>| cx[actions] += 1;
    let menu = DropdownMenu::new().trigger(Button::new(D::Trigger).outline()).menu(move |menu| {
        if kind == 9 {
            return menu.dialog_item(D::Delete, D::Permissions, |_| rx::div().w(px(178.0))
                .child(rx::label(D::PermissionMessage)).into()).item(D::Open, count);
        }
        let mut menu = menu.item(D::Open, count).item(D::Rename, count).item(D::Duplicate, count);
        menu = if kind == 7 {
            menu.dialog_item(D::Share, D::SignUp, |cx| {
                let first = cx.input(String::new());
                let last = cx.input(String::new());
                rx::column().w(px(178.0)).gap_2().child(rx::div().font_semibold().child(rx::label(D::SignUp)))
                    .child(TextInput::new(first).label(D::FirstName)).child(TextInput::new(last).label(D::LastName)).into()
            })
        } else {
            menu.dialog_item(D::Share, D::ShareOptions, |_| {
                let submenu = PopupMenu::new().dialog_item(D::NestedSubdialog, D::Contact, |cx| {
                    let email = cx.input(String::new());
                    let number = cx.input(String::new());
                    rx::column().w(px(178.0)).gap_2().child(rx::div().font_semibold().child(rx::label(D::Contact)))
                        .child(TextInput::new(email).label(D::Email).auto_focus())
                        .child(TextInput::new(number).label(D::ContactNumber)).child(Button::new(D::Submit)).into()
                }).item(D::B, |_| {}).item(D::C, |_| {});
                rx::column().gap_2().child(submenu).child(Button::new(D::Test)).into()
            })
        };
        menu.item(D::Delete, count)
    });
    rx::column().items_start().gap_3().child(Button::new(D::Outside)).child(menu)
        .child(rx::text(move |cx| D::Actions(cx[actions])).id(Ids::Count)).into()
}

fn isolated_menu_demo<'b>(tray: bool) -> rx::View<'b> {
    use SearchMenuMsg as S;
    let menu = DropdownMenu::new().trigger(Button::new(S::FileOperations).outline())
        .menu(|menu| menu.accessibility_label(S::AdditionalActions).section(S::FirstEntry, |group| {
            group.item(S::Foo, |_| {}).item(S::Bar, |_| {}).item(S::Baz, |_| {})
        }));
    let menu = if tray { menu.tray() } else { menu.isolate_accessibility() };
    rx::column().items_start().gap_3()
        .child(menu).child(rx::div().role(Role::Separator).aria_label(S::Outside).w_full().h(px(1.0)).bg(colors().border)).into()
}

#[craft_ui::messages]
pub enum VirtualMenuMsg {
    #[text("Virtual menu")] Long,
    #[text("Virtual menu with three items")] Short,
    #[text("Virtual menu with two sections")] Sections,
    #[text("Virtual menu with long sections")] LongSections,
    #[text("Actions")] Trigger,
    #[text("First section")] First,
    #[text("Second section")] Second,
    #[text("Object {0}")] Item(usize),
    #[text("Chosen: {0}")] Chosen(usize),
}

fn virtual_menu_demo<'b>(cx: &mut rx::Ui<'b>, kind: u8) -> rx::View<'b> {
    use VirtualMenuMsg as V;
    let chosen = cx.input(None);
    let add_items = move |menu: PopupMenu<'b>, indexes: core::ops::RangeInclusive<usize>| {
        indexes.fold(menu, |menu, index| menu.item(V::Item(index), move |cx| cx[chosen] = Some(index)))
    };
    let menu = DropdownMenu::new().trigger(Button::new(V::Trigger).outline()).menu(move |menu| {
        let height = if kind == 14 { 240.0 } else { 100.0 };
        let menu = menu.virtualized(32.0, px(height));
        match kind {
            13 => add_items(menu, 1..=3),
            14 => menu.section(V::First, |section| add_items(section, 1..=2))
                .named_section(V::Second, |section| add_items(section, 3..=4)),
            15 => menu.section(V::First, |section| add_items(section, 1..=25))
                .named_section(V::Second, |section| add_items(section, 26..=50)),
            _ => add_items(menu, 1..=50),
        }
    });
    rx::column().items_start().gap_3().child(menu)
        .child(rx::text(move |cx| match cx[chosen] { Some(item) => V::Chosen(item).into(), None => Text::from(M::NothingChosen) }).id(Ids::Count)).into()
}

fn menu<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::rx::collection::Mode;
    let destructive = cx.input(true);
    let icons = cx.input(true);
    let submenu = cx.input(false);
    let rtl = cx.input(false);
    let chosen = cx.input(None::<M>);
    let wrap = cx.input(false);
    let by_date = cx.input(false);
    let sections = cx.input(false);
    let links = cx.input(false);
    let contain = cx.input(false);
    let searched = cx.input(0u8);
    let (disabled, nested, skip, second, empty, loading) = (cx.input(false), cx.input(false), cx.input(false), cx.input(false), cx.input(false), cx.input(false));
    let (selection, closing) = (cx.input(0u8), cx.input(0u8));
    let radio = cx.input(None::<usize>);
    let checks = cx.input([false; 3]);
    let args = move |cx: &rx::Ctx<'b>| ((
        cx[destructive], cx[icons], cx[submenu], cx[rtl], cx[nested], cx[skip],
        cx[empty], cx[selection], cx[closing], cx[sections], cx[links], cx[contain],
    ), cx[searched]);
    let menus = rx::row().gap_3().items_start()
        .child(dynamic(args, move |_, ((destructive, icons, submenu, rtl, nested, skip, empty, selection, closing, sections, links, contain), searched)| {
            if searched >= 12 { return rx::view(move |cx| virtual_menu_demo(cx, searched)); }
            if searched >= 10 { return isolated_menu_demo(searched == 11); }
            if searched >= 7 { return rx::view(move |cx| ordinary_menu_dialog_demo(cx, searched)); }
            if searched != 0 { return rx::view(move |cx| searched_menu_demo(cx, searched)); }
            let item = move |label: M, icon: IconName| {
                let pick = label.clone();
                let item = MenuItem::new(label).on_click(move |cx| cx[chosen] = Some(pick.clone()));
                if icons { item.icon(icon) } else { item }
            };
            let delete = item(M::DeleteIt, IconName::Trash);
            let delete = if destructive { delete.destructive() } else { delete };
            // Each menu owns its content while the previous panel fades out.
            super::directed(rtl, DropdownMenu::new().id(Ids::Control).disabled(move |cx| cx[disabled]).trigger(Button::new(M::FileMenu).outline())
                .menu(move |menu| {
                    let mut menu = menu.loading(move |cx| cx[loading]);
                    if contain { menu = menu.contain_focus(); }
                    if empty { return menu.empty(M::NoMenuItems); }
                    if links {
                        let mode = match selection { 1 => Mode::Single, 2 => Mode::Multiple, _ => Mode::None };
                        return menu.selection_mode(mode)
                            .entry(item(M::ReadDocs, IconName::File).href(craft_ui::url::Url::from_static("https://example.com/docs")))
                            .entry(item(M::MenuExamples, IconName::File).href(craft_ui::url::Url::from_static("https://example.com/examples")));
                    }
                    if sections {
                        return menu.section(M::Preferences, |group| group.selection_mode(Mode::Multiple)
                                .check_item(M::WordWrap, move |cx| cx[wrap], move |cx| cx[wrap] = !cx[wrap])
                                .check_item(M::OnlyUnread, move |cx| cx[checks][0], move |cx| cx[checks][0] = !cx[checks][0]))
                            .section(M::MenuOrder, |group| {
                                let group = sort_options(group.selection_mode(Mode::Single), by_date.within(), false);
                                if submenu {
                                    group.submenu(M::SortBy, |sub| sub.section(M::MenuSortDirections, |part| {
                                        part.item(M::MenuAscending, |_| {}).item(M::MenuDescending, |_| {})
                                    }))
                                } else {
                                    group
                                }
                            })
                            .named_section(M::MenuFileActions, |group| group.close_on_select(false)
                                .entry(item(M::RenameIt, IconName::Pencil)).entry(item(M::DuplicateIt, IconName::Copy)))
                            .separator().entry(delete);
                    }
                    if selection > 0 {
                        menu = menu.selection_mode(if selection == 1 { Mode::Single } else { Mode::Multiple });
                        for (i, text) in [M::SortName, M::SortDate, M::MenuOrderSize].into_iter().enumerate() {
                            menu = if selection == 1 {
                                menu.radio_item(text, move |cx| cx[radio] == Some(i), move |cx| cx[radio] = Some(i))
                            } else {
                                menu.check_item(text, move |cx| cx[checks][i], move |cx| cx[checks][i] = !cx[checks][i])
                            };
                        }
                        return menu;
                    }
                    if closing == 1 { menu = menu.close_on_select(false); }
                    let rename = item(M::RenameIt, IconName::Pencil);
                    let rename = if closing == 2 { rename.close_on_select(false) } else { rename };
                    menu = menu.entry(rename).entry(item(M::DuplicateIt, IconName::Copy));
                    let menu = if submenu {
                        let options = move |sort| sort_options(sort, by_date.within(), nested);
                        let menu = menu.separator()
                            .check_item(M::WordWrap, move |cx| cx[wrap], move |cx| { let on = !cx[wrap]; cx[wrap] = on; });
                        if skip { menu.disabled_submenu(M::SortBy, options) } else { menu.submenu(M::SortBy, options) }
                    } else { menu };
                    menu.separator().entry(delete)
                })
                .into())
        }))
        .child(rx::show(move |cx| cx[second] && cx[searched] == 0).then(|_| {
            DropdownMenu::new().id(Ids::Beside).trigger(Button::new(M::FilterBy).outline()).menu(|menu| menu.item(M::OnlyUnread, |_| {})).into()
        }));
    // Leave room below the trigger for the standard five-row File menu.
    // Opening a submenu should not cover the tabs below the preview.
    let canvas = rx::column().gap_3().items_center().min_h(px(216.0))
        .child(rx::show(move |cx| cx[second] && cx[searched] == 0).then(|_| Button::new(M::BeforeMenu).outline().into()))
        .child(menus)
        .child(rx::div().id(Ids::Subject).text_sm().child(rx::text(move |cx| match &cx[chosen] {
            Some(m) => M::Chosen(craft_ui::strings::text(m)),
            None => M::NothingChosen,
        })))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| M::MenuState(
            String::from(if cx[wrap] { "on" } else { "off" }),
            String::from(if cx[by_date] { "date" } else { "name" }),
        ))))
        .into();
    let code = cx.derive(move |cx| {
        let found = "PopupMenu::new().searchable(\"Search actions\")\n    .item(\"Foo\", |_| {})";
        let dialog = |inside: &str| format!("Dialog::new(open).title(\"Search menu dialog\").not_closable()\n    .content_element(|_| column(){inside})");
        let buttons = "\n        .child(row().child(Button::new(\"First action\")).child(Button::new(\"Second action\")))";
        let focused = "\n        .child(PopupMenu::new().searchable(\"Search actions\").auto_focus_search()\n            .item(\"Foo\", |_| {}).disabled_item(\"Bar\").item(\"Baz\", |_| {}))";
        match cx[searched] {
            0 => {}
            1 => return format!("{found}\n    .disabled_item(\"Bar\")\n    .item(\"Baz\", |_| {{}})"),
            2 => return format!("{found}\n    .submenu(\"Bar\", |menu| menu.item(\"First entry\", |_| {{}})\n        .submenu(\"More entries\", |menu| menu.item(\"Last entry\", |_| {{}})))\n    .item(\"Baz\", |_| {{}})"),
            3 => return format!("{found}\n    .subdialog(\"Bar\", \"Search branch\", |menu| menu.item(\"First entry\", |_| {{}})\n        .subdialog(\"More entries\", \"Search deeper\", |menu| menu.item(\"Last entry\", |_| {{}})))\n    .item(\"Baz\", |_| {{}})"),
            4 => return format!("{found}\n    .subdialog(\"Bar\", \"Search branch\", |menu| menu.item(\"First entry\", |_| {{}})\n        .submenu(\"More entries\", |menu| menu.item(\"Last entry\", |_| {{}})\n            .subdialog(\"Deep details\", \"Search deeper\", |menu| menu.item(\"Foo\", |_| {{}}))))\n    .item(\"Baz\", |_| {{}})"),
            5 => return dialog(&format!("{buttons}{focused}")),
            6 => return dialog(&format!("{focused}{buttons}")),
            kind @ 7..=9 => {
                let menu = "DropdownMenu::new()\n    .trigger(Button::new(\"Menu button\").outline())\n    .menu(|menu| menu";
                let count = "|cx| cx[actions] += 1";
                if kind == 9 { return format!("{menu}\n        .dialog_item(\"Delete…\", \"Delete permissions\", |_| permission_message())\n        .item(\"Open\", {count}))"); }
                let share = if kind == 7 { "\"Sign up\", |cx| sign_up_form(cx)" } else { "\"Share options\", |_| column()\n            .child(PopupMenu::new()\n                .dialog_item(\"Nested subdialog\", \"Contact\", |cx| contact_form(cx))\n                .item(\"B\", |_| {}).item(\"C\", |_| {}))\n            .child(Button::new(\"Test\")).into()" };
                return format!("{menu}\n        .item(\"Open\", {count})\n        .item(\"Rename…\", {count})\n        .item(\"Duplicate\", {count})\n        .dialog_item(\"Share…\", {share})\n        .item(\"Delete…\", {count}))");
            }
            kind @ 10..=11 => return format!("DropdownMenu::new(){}\n    .trigger(Button::new(\"File operations\").outline())\n    .menu(|menu| menu.accessibility_label(\"Additional actions\")\n        .section(\"First entry\", |group| group.item(\"Foo\", |_| {{}}).item(\"Bar\", |_| {{}}).item(\"Baz\", |_| {{}})))", if kind == 11 { ".tray()" } else { ".isolate_accessibility()" }),
            kind => {
                let items = match kind {
                    13 => ".virtualized(32.0, px(100.0)), 1..=3)",
                    14 => ".virtualized(32.0, px(240.0))\n        .section(\"First section\", |group| add_items(group, 1..=2))\n        .named_section(\"Second section\", |group| add_items(group, 3..=4))",
                    15 => ".virtualized(32.0, px(100.0))\n        .section(\"First section\", |group| add_items(group, 1..=25))\n        .named_section(\"Second section\", |group| add_items(group, 26..=50))",
                    _ => ".virtualized(32.0, px(100.0)), 1..=50)",
                };
                let menu = if matches!(kind, 12 | 13) { "add_items(menu" } else { "menu" };
                return format!("DropdownMenu::new()\n    .trigger(Button::new(\"Actions\").outline())\n    .menu(|menu| {menu}{items})");
            }
        }
        let beside = if cx[second] { "\nDropdownMenu::new()\n    .trigger(Button::new(\"Filter by\").outline())\n    .menu(|menu| menu.item(\"Only unread\", |_| {}))" } else { "" };
        let shown = |menu: String| super::directed_code(cx[rtl], menu) + beside;
        let disabled = if cx[disabled] { "\n    .disabled(|_| true)" } else { "" };
        let loading = if cx[loading] { "\n        .loading(|_| true)" } else { "" };
        let contain = if cx[contain] { "\n        .contain_focus()" } else { "" };
        let trigger = format!("DropdownMenu::new(){disabled}\n    .trigger(Button::new(\"File\").outline())\n    .menu(|menu| menu{loading}{contain}");
        let icon = |name: &str| if cx[icons] { format!(".icon(IconName::{name})") } else { String::new() };
        let danger = if cx[destructive] { ".destructive()" } else { "" };
        if cx[empty] {
            return shown(format!("{trigger}\n        .empty(\"No actions available\"))"));
        }
        if cx[links] {
            let mode = match cx[selection] { 1 => "Single", 2 => "Multiple", _ => "None" };
            return shown(format!("{trigger}\n        .selection_mode(Mode::{mode})\n        .entry(MenuItem::new(\"Read the docs\"){0}\n            .href(Url::from_static(\"https://example.com/docs\")))\n        .entry(MenuItem::new(\"Examples\"){0}\n            .href(Url::from_static(\"https://example.com/examples\"))))", icon("File")));
        }
        if cx[sections] {
            let submenu = if cx[submenu] { "\n            .submenu(\"Sort by\", |menu| menu.section(\"Directions\", |group| group\n                .item(\"Ascending\", |_| {}).item(\"Descending\", |_| {})))" } else { "" };
            return shown(format!("{trigger}\n        .section(\"Preferences\", |group| group.selection_mode(Mode::Multiple)\n            .check_item(\"Word wrap\", |cx| cx[wrap], |cx| cx[wrap] = !cx[wrap])\n            .check_item(\"Only unread\", |cx| cx[unread], |cx| cx[unread] = !cx[unread]))\n        .section(\"Order\", |group| group.selection_mode(Mode::Single)\n            .radio_item(\"Name\", |cx| !cx[by_date], |cx| cx[by_date] = false)\n            .radio_item(\"Date\", |cx| cx[by_date], |cx| cx[by_date] = true){submenu})\n        .named_section(\"File actions\", |group| group.close_on_select(false)\n            .entry(MenuItem::new(\"Rename\"){}).entry(MenuItem::new(\"Duplicate\"){}))\n        .separator()\n        .entry(MenuItem::new(\"Delete\"){}{}))", icon("Pencil"), icon("Copy"), icon("Trash"), danger));
        }
        if cx[selection] != 0 {
            let (mode, method) = if cx[selection] == 1 { ("Single", "radio_item") } else { ("Multiple", "check_item") };
            let option = |i: usize| if cx[selection] == 1 { format!("|cx| cx[order] == Some({i}), |cx| cx[order] = Some({i})") } else { format!("|cx| cx[shown][{i}], |cx| cx[shown][{i}] = !cx[shown][{i}]") };
            return shown(format!(
                "{trigger}\n        .selection_mode(Mode::{mode})\n        .{method}(\"Name\", {})\n        .{method}(\"Date\", {})\n        .{method}(\"Size\", {}))", option(0), option(1), option(2),
            ));
        }
        let more = if cx[submenu] {
            let method = if cx[skip] { "disabled_submenu" } else { "submenu" };
            let nested = if cx[nested] { "\n            .submenu(\"Order\", |order| order\n                .item(\"Ascending\", |_| {}).item(\"Descending\", |_| {}))" } else { "" };
            format!("\n        .separator()\n        .check_item(\"Word wrap\", |cx| cx[wrap], |cx| cx[wrap] = !cx[wrap])\n        .{method}(\"Sort by\", |sort| sort\n            .radio_item(\"Name\", |cx| !cx[by_date], |cx| cx[by_date] = false)\n            .radio_item(\"Date\", |cx| cx[by_date], |cx| cx[by_date] = true){nested})")
        } else { String::new() };
        let keep_menu = if cx[closing] == 1 { "\n        .close_on_select(false)" } else { "" };
        let keep_rename = if cx[closing] == 2 { ".close_on_select(false)" } else { "" };
        shown(format!(
            "{trigger}{keep_menu}\n        .entry(MenuItem::new(\"Rename\"){}{keep_rename})\n        .entry(MenuItem::new(\"Duplicate\"){}){more}\n        .separator()\n        .entry(MenuItem::new(\"Delete\"){}{}))",
            icon("Pencil"), icon("Copy"), icon("Trash"), danger,
        ))
    });
    let file = move |cx: &rx::Ctx<'b>| cx[searched] == 0;
    // Its items: links, sections or choices, or the plain actions.
    let filled = move |cx: &rx::Ctx<'b>| file(cx) && !cx[empty];
    let grouped = move |cx: &rx::Ctx<'b>| filled(cx) && !cx[links];
    let chooses = move |cx: &rx::Ctx<'b>| filled(cx) && (cx[links] || !cx[sections]);
    let acts = move |cx: &rx::Ctx<'b>| grouped(cx) && !cx[sections] && cx[selection] == 0;
    Parts { canvas, code, controls: alloc::vec![
        ArgControl::new(Arg::Searchable, TabBar::new(searched).pill().wrap().id(Arg::Searchable)
            .tab(0, SearchMenuMsg::Standard).tab(1, SearchMenuMsg::Autocomplete).tab(2, SearchMenuMsg::Submenus)
            .tab(3, SearchMenuMsg::Subdialogs).tab(4, SearchMenuMsg::Mixed)
            .tab(5, SearchMenuMsg::AfterButtons).tab(6, SearchMenuMsg::BeforeButtons)
            .tab(7, MenuDialogMsg::Form).tab(8, MenuDialogMsg::Nested).tab(9, MenuDialogMsg::Information)
            .tab(10, SearchMenuMsg::IsolatedMenu).tab(11, SearchMenuMsg::BottomTray)
            .tab(12, VirtualMenuMsg::Long).tab(13, VirtualMenuMsg::Short).tab(14, VirtualMenuMsg::Sections)
            .tab(15, VirtualMenuMsg::LongSections)),
        bool_arg(destructive, Arg::Destructive).when(move |cx| grouped(cx) && (cx[sections] || cx[selection] == 0)),
        bool_arg(icons, Arg::Icon).when(move |cx| filled(cx) && (cx[links] || cx[sections] || cx[selection] == 0)),
        bool_arg(submenu, Arg::Submenu).when(move |cx| grouped(cx) && (cx[sections] || cx[selection] == 0)), bool_arg(rtl, Arg::Rtl).when(file),
        bool_arg(nested, Arg::Nested).when(move |cx| acts(cx) && cx[submenu]), bool_arg(skip, Arg::Skip).when(move |cx| acts(cx) && cx[submenu]), bool_arg(disabled, Arg::Disabled).when(file),
        bool_arg(sections, Arg::Sections).when(grouped),
        bool_arg(links, Arg::Links).when(filled), bool_arg(contain, Arg::Contain).when(file),
        bool_arg(second, Arg::SecondMenu).when(file), bool_arg(empty, Arg::Empty).when(file), bool_arg(loading, Arg::Loading).when(file),
        choice(selection, Arg::SelectionMode, &[M::ModeNone, M::ModeSingle, M::ModeMultiple]).when(chooses),
        choice(closing, Arg::Closing, &[M::MenuClose, M::MenuKeepOpen, M::MenuKeepRenameOpen]).when(acts),
    ] }
}

fn sort_options<'b>(menu: PopupMenu<'b>, by_date: rx::Input<'b, bool>, nested: bool) -> PopupMenu<'b> {
    let menu = menu
        .radio_item(M::SortName, move |cx| !cx[by_date], move |cx| cx[by_date] = false)
        .radio_item(M::SortDate, move |cx| cx[by_date], move |cx| cx[by_date] = true);
    if nested {
        menu.submenu(M::MenuOrder, |order| order.item(M::MenuAscending, |_| {}).item(M::MenuDescending, |_| {}))
    } else {
        menu
    }
}

pub(super) const CLIPBOARD: Spec = Spec {
    group: Group::Actions, title: M::ClipboardStory, name: "Clipboard", key: "clipboard copy cut paste", icon: GalleryIcon::Clipboard, about: M::ClipboardAbout,
    parts: clipboard,
};

fn clipboard<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (copy, cut, paste) = (cx.input(true), cx.input(true), cx.input(true));
    let (value, value_text) = cx.translated_draft(M::SampleItem);
    let cuts = cx.input(0usize);
    let canvas = rx::column().items_start().gap_3()
        .child(Button::new(M::ClipboardOther).outline())
        .child(dynamic(move |cx| (cx[copy], cx[cut], cx[paste]), move |_, (copy, cut, paste)| {
            let mut clipboard = rx::Clipboard::new();
            if copy { clipboard = clipboard.text(move |cx| Some(cx[value].clone())); }
            if cut { clipboard = clipboard.on_cut(move |cx| { cx[value] = String::new(); cx[cuts] += 1; }); }
            if paste { clipboard = clipboard.on_paste(move |cx, text| cx[value] = String::from(text)); }
            rx::button().px_3().py_2().border_1().rounded_md().text_sm()
                .when(craft_ui::a11y::State::FocusVisible, |style| style.outline(2.0, craft_ui::theme::colors().ring))
                .clipboard(clipboard).child(rx::label(M::ClipboardItem)).into()
        }))
        .child(rx::div().id(Ids::Value).child(rx::text(move |cx| cx[value_text].clone())))
        .child(rx::div().id(Ids::Count).child(rx::text(move |cx| M::ClipboardCuts(cx[cuts]))))
        .into();
    let code = cx.derive(move |cx| {
        let copy = if cx[copy] { "\n    .text(|cx| Some(cx[value].clone()))" } else { "" };
        let cut = if cx[cut] { "\n    .on_cut(|cx| cx[value] = String::new())" } else { "" };
        let paste = if cx[paste] { "\n    .on_paste(|cx, text| cx[value] = text.into())" } else { "" };
        format!("button().clipboard(Clipboard::new(){copy}{cut}{paste})")
    });
    Parts { canvas, code, controls: alloc::vec![bool_arg(copy, Arg::CopyText), ArgControl::new(Arg::Cut, Switch::new(cut).accessibility_label(M::ArgCutText).id(Arg::Cut)).when(move |cx| cx[copy]), bool_arg(paste, Arg::PasteText)] }
}

pub(super) const DROP_ZONE: Spec = Spec {
    group: Group::Actions, title: M::DropZoneStory, name: "Drop zone", key: "drop zone keyboard drag paste file", icon: GalleryIcon::DropZone, about: M::DropZoneAbout,
    parts: drop_zone,
};

#[messages]
pub enum DropZoneMsg {
    #[text("Two available destinations")] BothTargets,
    #[text("Add a destination during the drag")] AddTarget,
    #[text("Add an unrelated control during the drag")] AddOther,
    #[text("New unrelated control")] NewOther,
    #[text("Use touch instructions")] TouchInstructions,
    #[text("Move plain-text files")] MovePlainFiles,
}

fn drop_zone<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::rx::collection::{DropOperation, Mode, Operations};
    let (disabled, named) = (cx.input(false), cx.input(false));
    let drag_enabled = cx.input(true);
    let copy_only = cx.input(false);
    let preferred = cx.input(0u8);
    let formats = cx.input(0u8);
    let remove_target = cx.input(false);
    let removed = cx.input(false);
    let visibility = cx.input(0u8);
    let nests = move |cx: &rx::Ctx<'b>| matches!(cx[visibility], 4 | 5);
    let hidden = cx.input(false);
    cx.effect(move |cx| cx[visibility], move |cx, _| cx[hidden] = false);
    let received = cx.input(Text::from(M::DropNothing));
    let operation = cx.input(None::<DropOperation>);
    let ended = cx.input(None::<DropOperation>);
    let starts = cx.input(0u32);
    let nested = dynamic(move |cx| cx[visibility], move |_, sample| {
        let source = Listbox::labeled(|_, _: &u8| M::DropNote).label(M::DropSource).items([0]).mode(Mode::None)
            .drag_and_drop(rx::drag::DragAndDrop::new().draggable(|_, _| true));
        let parent = DropZone::new(M::DropParentTarget).on_drop(move |cx, _| cx[received] = M::DropParentTarget.into());
        let child = DropZone::new(M::DropChildTarget).on_drop(move |cx, _| cx[received] = M::DropChildTarget.into());
        match sample {
            4 => rx::column().items_start().gap_3().child(parent.child(child)).child(source).into(),
            5 => rx::column().items_start().gap_3().child(parent.child(rx::div().h(px(100.0))).child(source)).child(child).into(),
            _ => rx::View::empty(),
        }
    });
    let canvas = rx::column().items_start().gap_3()
        .child(nested)
        .child(rx::show(move |cx| !nests(cx)).then(move |_| rx::column().items_start().gap_3()
        .child(rx::div().inert(move |cx| cx[visibility] == 3 && cx[hidden])
            .child(dynamic(move |cx| (cx[copy_only], cx[formats]), move |_, (copy, format)| {
            let mut drag = rx::drag::DragAndDrop::new().draggable(move |cx, _| cx[drag_enabled])
                .allowed_operations(if copy { Operations::COPY } else { Operations::ALL })
                .on_drag_start(move |cx, _| {
                    cx[starts] += 1;
                    if cx[remove_target] && !cx[removed] {
                        cx.task(craft_ui::tasks::sleep(1400.0), move |cx, ()| cx[removed] = true);
                    }
                    if cx[visibility] == 3 {
                        cx[hidden] = true;
                    } else if matches!(cx[visibility], 2 | 7 | 8) {
                        let sample = cx[visibility];
                        cx.task(craft_ui::tasks::sleep(1400.0), move |cx, ()| {
                            if cx[visibility] == sample { cx[hidden] = true; }
                        });
                    }
                })
                .on_drag_end(move |cx, event| cx[ended] = Some(event.operation));
            if format != 0 {
                drag = drag.drag_items(move |_, _| {
                    let item = |custom, plain| {
                        let item = rx::drag::DragItem::text("test", custom);
                        if format >= 3 { item.with_text("text/plain", plain) } else { item }
                    };
                    if format % 2 == 0 { alloc::vec![item("first custom", "first text"), item("second custom", "second text")] }
                    else { alloc::vec![item("only custom", "only text")] }
                });
            }
            Listbox::labeled(|_, _: &u8| M::DropNote).label(M::DropSource).items([0]).mode(Mode::None)
                .drag_and_drop(drag).into()
        })))
        .child(rx::div().inert(move |cx| cx[visibility] == 1)
            .child(rx::show(move |cx| !cx[removed]).then(move |_| dynamic(move |cx| cx[named], move |_, named| {
            let zone = DropZone::new(M::DropNotesHere).id(Ids::DropTarget).disabled(move |cx| cx[disabled])
                .drop_operation(move |cx, offer| match cx[preferred] {
                    1 => DropOperation::Copy,
                    2 => DropOperation::Move,
                    3 => DropOperation::Cancel,
                    4 if offer.has_text && offer.operations == Operations::COPY => DropOperation::Copy,
                    4 => DropOperation::Cancel,
                    5 if offer.has_files && offer.file_types.iter().map(String::as_str).eq(["text/plain"]) => DropOperation::Move,
                    5 => DropOperation::Cancel,
                    _ => offer.operations.first(),
                })
                .child(Button::new(M::DropUseSample).outline().on_click(move |cx| cx[received] = M::DropNote.into()))
                .on_drop(move |cx, drop| {
                    let received_text = if cx[formats] != 0 && !drop.items.data.is_empty() {
                        drop.items.data.iter().map(|item| item.formats()
                            .map(|(format, value)| format!("{format}={value}")).collect::<Vec<_>>().join(", "))
                            .collect::<Vec<_>>().join("; ")
                    } else if drop.items.texts.is_empty() { drop.items.files.join(", ") }
                    else { drop.items.texts.join(", ") };
                    cx[received] = Text::data(received_text);
                    cx[operation] = Some(drop.operation);
                });
            let zone = if named { zone.accessibility_label(M::DropImport) } else { zone };
            zone.into()
        }))))
        .child(rx::div().inert(move |cx| cx[visibility] == 2 && cx[hidden]).child(
            rx::show(move |cx| cx[remove_target] || match cx[visibility] {
                0 => false,
                7 => cx[hidden],
                _ => true,
            }).then(move |_| DropZone::new(M::DropBackupTarget)
                .on_drop(move |cx, drop| {
                    cx[received] = Text::data(drop.items.texts.join(", "));
                    cx[operation] = Some(drop.operation);
                }).into())))
        .child(Button::new(M::ClipboardOther).outline().id(Ids::Control))
        .child(rx::show(move |cx| cx[visibility] == 8 && cx[hidden])
            .then(move |_| Button::new(DropZoneMsg::NewOther).id(Ids::Beside).into()))
        .into()))
        .child(rx::div().id(Ids::Value).child(rx::text(move |cx| cx[received].clone())))
        .child(rx::div().id(Ids::Count).child(rx::text(move |cx| match cx[operation] {
            Some(DropOperation::Copy) => M::DropCopied,
            Some(DropOperation::Move) => M::DropMoved,
            Some(DropOperation::Link) => M::DropLinked,
            _ => M::DropNothing,
        })))
        .child(rx::div().id(Ids::Inner).child(rx::text(move |cx| match cx[ended] {
            Some(DropOperation::Move) => M::DropMoved,
            Some(DropOperation::Copy) => M::DropCopied,
            Some(DropOperation::Link) => M::DropLinked,
            Some(DropOperation::Cancel) => M::DropCanceled,
            _ => M::DropNothing,
        })))
        .child(rx::div().id(Ids::Group).child(rx::text(move |cx| rx::Text::data(format!("{}", cx[starts])))));
    let canvas = rx::View::from(canvas).provide_rule(craft_ui::env::Pref(craft_ui::condition::Pref::CoarsePointer),
        move |cx| cx[visibility] == 9 || craft_ui::env::get(cx, craft_ui::env::Pref(craft_ui::condition::Pref::CoarsePointer)));
    let code = cx.derive(move |cx| {
        let source = "Listbox::labeled(|_, _: &u8| \"Drag this note\").label(\"Notes\").items([0])\n    .mode(Mode::None)";
        if nests(cx) {
            let (parent, child) = ("DropZone::new(\"Parent destination\").on_drop(on_parent)", "DropZone::new(\"Child destination\").on_drop(on_child)");
            let source = format!("{source}\n    .drag_and_drop(DragAndDrop::new().draggable(|_, _| true))");
            return if cx[visibility] == 4 { format!("{parent}\n    .child({child})\n{source}") } else { format!("{parent}\n    .child({})\n{child}", source.replace('\n', "\n    ")) };
        }
        let items = ["", "\n        .drag_items(|_, _| vec![DragItem::text(\"test\", \"only custom\")])",
            "\n        .drag_items(|_, _| vec![\n            DragItem::text(\"test\", \"first custom\"),\n            DragItem::text(\"test\", \"second custom\"),\n        ])",
            "\n        .drag_items(|_, _| vec![\n            DragItem::text(\"test\", \"only custom\").with_text(\"text/plain\", \"only text\"),\n        ])",
            "\n        .drag_items(|_, _| vec![\n            DragItem::text(\"test\", \"first custom\").with_text(\"text/plain\", \"first text\"),\n            DragItem::text(\"test\", \"second custom\").with_text(\"text/plain\", \"second text\"),\n        ])"][cx[formats] as usize];
        let policy = match cx[preferred] {
            1 => "\n    .drop_operation(|_, _| DropOperation::Copy)",
            2 => "\n    .drop_operation(|_, _| DropOperation::Move)",
            3 => "\n    .drop_operation(|_, _| DropOperation::Cancel)",
            4 => "\n    .drop_operation(|_, offer| if offer.has_text && offer.operations == Operations::COPY {\n        DropOperation::Copy\n    } else { DropOperation::Cancel })",
            5 => "\n    .drop_operation(|_, offer| if offer.has_files && offer.file_types.iter().map(String::as_str).eq([\"text/plain\"]) {\n        DropOperation::Move\n    } else { DropOperation::Cancel })",
            _ => "\n    .drop_operation(|_, offer| offer.operations.first())",
        };
        let while_dragged = if cx[remove_target] { "\n// Goes while the note is dragged." } else { "" };
        let backup = if cx[remove_target] || !matches!(cx[visibility], 0 | 7) { "\nDropZone::new(\"Backup target\")\n    .on_drop(|cx, drop| cx[received] = drop.items.texts.join(\", \"))" } else { "" };
        let shown = match cx[visibility] {
            1 => "\n// The first zone is inert: div().inert(|_| true)",
            2 => "\n// The second zone turns inert during the drag:\n// div().inert(|cx| cx[hidden])",
            3 => "\n// The source turns inert as its drag starts:\n// div().inert(|cx| cx[hidden])",
            7 => "\n// During the drag, one more zone:\nDropZone::new(\"Backup target\")\n    .on_drop(|cx, drop| cx[received] = drop.items.texts.join(\", \"))",
            8 => "\n// During the drag, one more control:\nButton::new(\"New unrelated control\")",
            9 => "\n// On a touch device: env::Pref(Pref::CoarsePointer)",
            _ => "",
        };
        format!("{source}\n    .drag_and_drop(DragAndDrop::new()\n        .draggable(|_, _| {})\n        .allowed_operations(Operations::{}){items}\n        .on_drag_end(|cx, e| cx[ended] = Some(e.operation))){while_dragged}\nDropZone::new(\"Drop notes here\"){}{}{policy}\n    .on_drop(|cx, drop| cx[received] = drop.items.texts.join(\", \")){backup}{shown}",
            cx[drag_enabled], if cx[copy_only] { "COPY" } else { "ALL" },
            if cx[named] { "\n    .accessibility_label(\"Import notes\")" } else { "" }, if cx[disabled] { "\n    .disabled(|_| true)" } else { "" })
    });
    let alone = move |cx: &rx::Ctx<'b>| !nests(cx);
    // What the zone takes the note, and not only files, for.
    let taken = move |cx: &rx::Ctx<'b>| alone(cx) && !matches!(cx[preferred], 3 | 5);
    Parts { canvas, code, controls: alloc::vec![
        ArgControl::new(Arg::DropVisibility, TabBar::new(visibility).pill().wrap().id(Arg::DropVisibility)
            .tab(0, M::DropShowAll).tab(1, M::DropFirstHidden).tab(2, M::DropHideBackup).tab(3, M::DropHideSource)
            .tab(4, M::DropNestedTargets).tab(5, M::DropContainingTarget).tab(6, DropZoneMsg::BothTargets)
            .tab(7, DropZoneMsg::AddTarget).tab(8, DropZoneMsg::AddOther).tab(9, DropZoneMsg::TouchInstructions)),
        bool_arg(disabled, Arg::Disabled).when(alone), bool_arg(named, Arg::Label).when(move |cx| alone(cx) && cx[visibility] != 1), bool_arg(drag_enabled, Arg::Drag).when(alone),
        bool_arg(copy_only, Arg::CopyText).when(move |cx| taken(cx) && cx[drag_enabled] && cx[preferred] != 1), choice(preferred, Arg::Kind, &[Text::from(M::DropDefaultOperation), M::DropCopyOperation.into(), M::DropMoveOperation.into(),
            M::DropRefuseOperation.into(), M::DropCopyOnlyOffer.into(), DropZoneMsg::MovePlainFiles.into()]).when(move |cx| alone(cx) && cx[drag_enabled]),
        choice(formats, Arg::Sample, &[M::DropPlainNote, M::DropOneCustomItem, M::DropTwoCustomItems, M::DropOneMultiFormatItem, M::DropTwoMultiFormatItems]).when(move |cx| taken(cx) && (cx[preferred] != 4 || cx[copy_only])),
        bool_arg(remove_target, Arg::Removable).when(alone),
    ] }
}

pub(super) const TOGGLE: Spec = Spec {
    group: Group::Actions, title: M::ToggleStory, name: "Toggle", key: "toggle pressed button", icon: GalleryIcon::Toggle, about: M::ToggleAbout,
    parts: toggle,
};

fn toggle<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let on = cx.input(false);
    let outline = cx.input(false);
    let disabled = cx.input(false);
    let canvas = rx::column().gap_3().items_start()
        .child(dynamic(move |cx| cx[outline], move |_, outline| {
            let t = Toggle::new(on).icon(IconName::Bold).label(M::Bold).disabled_by(disabled);
            if outline { t.outline().into() } else { t.into() }
        }))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| if cx[on] { M::On } else { M::Off })))
        .into();
    let code = cx.derive(move |cx| format!("Toggle::new(bold).icon(IconName::Bold).label(\"Bold\"){}{}", if cx[outline] { ".outline()" } else { "" }, if cx[disabled] { ".disabled(|_| true)" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(outline, Arg::Bordered), bool_arg(disabled, Arg::Disabled)] }
}

