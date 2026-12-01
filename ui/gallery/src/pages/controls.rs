//! Form controls, navigation and display components, each wired to state.

use crate::ui::{caption, card, card_title, heading, t};
use craft_ui::components::*;
use craft_ui::prelude::*;
use alloc::string::String;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    NotifyAll,
    Airplane,
    Locked,
    Volume,
    Upload,
    SettingsTabs,
    ViewTabs,
    PillTabs,
    Faq,
    More,
    MoreMenu,
    Pages,
    PagesCompact,
    Compose,
    OpenEdit,
    OpenDelete,
    OpenFilters,
    MoreTrigger,
    Priority,
    Notify,
    CanvasMenu,
    EditDialog,
    EditName,
    EditCancel,
    EditSave,
    DeleteDialog,
    FiltersSheet,
    OnlyOpen,
    Mine,
    ApplyFilters,
    Size,
}

impl craft_ui::name::IdKey for Ids {}

/// The page's commands, bound to keys in the keymap.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum EditAction {
    Rename,
}

impl Action for EditAction {}


craft_ui::messages! {
/// What the Controls page says.
pub enum ControlsMsg in controls_msg_views {
    Title => "Controls",
    Subtitle => "Checkable controls, ranges, tabs, disclosure, navigation and display — the GPUI-Kit set, keyboard first.",
    Choices => "Choices",
    OnCount(usize) => "{0} of 3 on",
    AllNotifications => "All notifications",
    Mentions => "Mentions",
    DirectMessages => "Direct messages",
    WeeklyDigest => "Weekly digest",
    Airplane => "Airplane mode",
    Managed => "Managed by your organization",
    Small => "Small",
    Medium => "Medium",
    Large => "Large",
    Ranges => "Ranges",
    Percent(u32) => "{0}%",
    Volume => "Volume",
    Upload => "Upload",
    Megabytes(u32) => "{0} of 100 MB",
    SavedAsYouChange => "Settings are saved as you change them.",
    Saved => "Saved",
    AccountPanel => "Your name, email and avatar.",
    SecurityPanel => "Change your password and two-factor settings.",
    BillingPanel => "Plans, invoices and payment methods.",
    TeamPanel => "Invite people and manage roles.",
    Tabs => "Tabs",
    Account => "Account",
    Security => "Security",
    Billing => "Billing",
    Team => "Team",
    List => "List",
    Board => "Board",
    Timeline => "Timeline",
    Day => "Day",
    Week => "Week",
    Month => "Month",
    Disclosure => "Disclosure",
    OneOpen => "one open at a time",
    Accessible => "Is it accessible?",
    AccessibleAnswer => "Yes. Headers are buttons that report whether they are expanded, and Tab, Enter and Space work.",
    Styled => "Is it styled?",
    StyledAnswer => "With the theme's tokens, so the dark theme restyles it.",
    Animated => "Is it animated?",
    ShowLess => "Show less",
    ShowMore => "Show more",
    Unmounted => "Collapsed content is unmounted, so its state is dropped with it.",
    Navigation => "Navigation",
    PageOf(usize) => "page {0} of 24",
    Home => "Home",
    Documents => "Documents",
    Reports => "Reports",
    Display => "Display",
    Name => "Name",
    Role => "Role",
    Admin => "Admin",
    Email => "Email",
    SampleName => "Ada Lovelace",
    SampleEmail => "ada@example.com",
    Inbox => "Inbox",
    NoMessages => "No messages",
    NewMessagesHere => "New messages show up here.",
    Compose => "Compose",
    Low => "Low",
    Normal => "Normal",
    High => "High",
    Urgent => "Urgent",
    Overlays => "Dialogs, menus and notifications",
    FocusMoves => "focus moves in, and back when they close",
    EditProfile => "Edit profile",
    DeleteProject => "Delete project",
    Filters => "Filters",
    More => "More",
    Project => "Project",
    Rename => "Rename",
    Duplicate => "Duplicate",
    Duplicated => "Duplicated",
    Archive => "Archive",
    Pinned => "Pinned",
    Priority => "Priority",
    Notify => "Notify",
    ChangesSaved => "Your changes were saved.",
    Paste => "Paste",
    Pasted => "Pasted",
    SelectAll => "Select all",
    SelectedAll => "Selected all",
    RightClick => "Right-click here",
    EditDescription => "Make changes to your profile. Save when you are done.",
    Cancel => "Cancel",
    Save => "Save",
    SavedName(String) => "Saved {0}",
    ProfileUpdated => "Profile updated",
    DeleteQuestion => "Delete this project?",
    DeleteDescription => "Its tasks and history go with it. This can't be undone.",
    Delete => "Delete",
    ProjectDeleted => "Project deleted",
    Deleted => "Deleted",
    NarrowTasks => "Narrow the task list.",
    OnlyOpen => "Only open tasks",
    Mine => "Assigned to me",
    Apply => "Apply",
}
}

use ControlsMsg as M;

const NOTIFY: [ControlsMsg; 3] = [M::Mentions, M::DirectMessages, M::WeeklyDigest];

pub fn page<'a>(cx: Cx<'a>) -> View<'a> {
    column()
        .gap_6()
        .child(heading(msg(M::Title), msg(M::Subtitle)))
        // As many lanes as fit at 420 px each (two on a wide window, one on
        // a narrow one), each card under the one that ends highest.
        .child(
            grid()
                .grid_cols(GridTemplate::auto_fill(420.0))
                .grid_lanes()
                .gap_4()
                .child(choices(cx))
                .child(ranges(cx))
                .child(tabs(cx))
                .child(disclosure())
                .child(navigation(cx))
                .child(display()),
        )
        .child(cx.with_scoped::<Toasts, _>(|notifications| overlays(cx, notifications).into_view()).unwrap_or_else(View::empty))
        .into_view()
}

/// Checkboxes with a "select all" over them, a switch and radios.
fn choices<'a>(cx: Cx<'a>) -> Div<'a> {
    let picked = cx.signal([true, false, true]);
    let all = move || picked.with(|p| p.iter().all(|&on| on));
    let some = move || picked.with(|p| p.iter().any(|&on| on)) && !all();
    let airplane = cx.signal(false);
    let size = cx.signal(Some(1usize));
    card()
        .child(card_title(msg(M::Choices), caption(move || t(M::OnCount(picked.with(|p| p.iter().filter(|&&on| on).count()))))))
        .child(Checkbox::new().id(Ids::NotifyAll).label(msg(M::AllNotifications)).checked(controlled(all, move |on| picked.set([on; 3]))).indeterminate(some))
        .child(column().pl_6().gap_2().children(NOTIFY.into_iter().enumerate().map(move |(i, label)| {
            Checkbox::new().label(msg(label)).checked(controlled(move || picked.with(|p| p[i]), move |on| picked.update(|p| p[i] = on)))
        })))
        .child(Separator::horizontal())
        .child(Switch::new().id(Ids::Airplane).label(msg(M::Airplane)).checked(airplane))
        .child(Switch::new().id(Ids::Locked).label(msg(M::Managed)).checked(true).disabled(true))
        .child(Separator::horizontal())
        .child(RadioGroup::horizontal().id(Ids::Size).option(0, msg(M::Small)).option(1, msg(M::Medium)).option(2, msg(M::Large)).value(size))
}

/// A slider driving a progress bar.
fn ranges<'a>(cx: Cx<'a>) -> Div<'a> {
    let volume = cx.signal(40.0f32);
    let upload = cx.signal(64.0f32);
    card()
        .child(card_title(msg(M::Ranges), caption(move || t(M::Percent((volume.get() + 0.5) as u32)))))
        .child(Slider::new(volume).id(Ids::Volume).step(5.0))
        .child(Progress::new().value(volume).accessibility_label(t(M::Volume)))
        .child(Separator::horizontal())
        .child(row().items_center().justify_between().child(caption(msg(M::Upload))).child(caption(move || t(M::Megabytes((upload.get() + 0.5) as u32)))))
        .child(Progress::new().value(upload).accessibility_label(t(M::Upload)))
        .child(Slider::new(upload).id(Ids::Upload).step(1.0))
        .child(Alert::success(t(M::SavedAsYouChange)).title(t(M::Saved)))
}

/// The settings page's tabs: the app's own enum, matched exhaustively by
/// the panel it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsTab {
    Account,
    Security,
    Billing,
    Team,
}

fn panel(tab: SettingsTab) -> ControlsMsg {
    match tab {
        SettingsTab::Account => M::AccountPanel,
        SettingsTab::Security => M::SecurityPanel,
        SettingsTab::Billing => M::BillingPanel,
        SettingsTab::Team => M::TeamPanel,
    }
}

/// The tab bar variants, each switching a panel.
fn tabs<'a>(cx: Cx<'a>) -> Div<'a> {
    let tab = cx.signal(SettingsTab::Account);
    let segment = cx.signal(1usize);
    card()
        .child(card_title(msg(M::Tabs), Kbd::label("←→")))
        .child(
            TabBar::new().id(Ids::SettingsTabs)
                .selected(tab)
                .child(Tab::new(SettingsTab::Account).label(msg(M::Account)))
                .child(Tab::new(SettingsTab::Security).label(msg(M::Security)))
                .child(Tab::new(SettingsTab::Billing).label(msg(M::Billing)))
                .child(Tab::new(SettingsTab::Team).label(msg(M::Team)).disabled(true)),
        )
        .child(column().text_sm().text_color(colors().muted_foreground).min_h(px(40.0)).child(text(move || t(panel(tab.get())))))
        .child(
            // Two bars side by side while they fit (longer translations
            // put the second under the first).
            row().items_center()
                .flex_wrap()
                .gap_3()
                .child(TabBar::new().id(Ids::ViewTabs).segmented().selected(segment).child(Tab::new(0).icon(IconName::Menu).accessibility_label(t(M::List))).child(Tab::new(1).label(msg(M::Board))).child(Tab::new(2).label(msg(M::Timeline))))
                .child(TabBar::new().id(Ids::PillTabs).pill().selected(segment).child(Tab::new(0).label(msg(M::Day))).child(Tab::new(1).label(msg(M::Week))).child(Tab::new(2).label(msg(M::Month)))),
        )
}

/// An accordion and a collapsible.
fn disclosure<'a>() -> View<'a> {
    scoped(|cx| {
        let more = cx.signal(false);
        card()
            .child(card_title(msg(M::Disclosure), caption(msg(M::OneOpen))))
            .child(
                Accordion::new().id(Ids::Faq)
                    .open(Model::local(alloc::vec![0]))
                    .item(0, |item| item.title(msg(M::Accessible)).content(|_| text(msg(M::AccessibleAnswer)).into_view()))
                    .item(1, |item| item.title(msg(M::Styled)).content(|_| text(msg(M::StyledAnswer)).into_view()))
                    .item(2, |item| item.title(msg(M::Animated)).disabled(true)),
            )
            .child(
                Collapsible::new()
                    .open(more)
                    .trigger(Button::new().id(Ids::More).ghost().label(move || t(if more.get() { M::ShowLess } else { M::ShowMore })).on_click(move |_| more.update(|m| *m = !*m)))
                    .content(|_| caption(msg(M::Unmounted)).into_view()),
            )
            .into_view()
    })
}

/// A breadcrumb over a paginated list.
fn navigation<'a>(cx: Cx<'a>) -> Div<'a> {
    let page = cx.signal(4usize);
    let folder = cx.signal(M::Reports);
    card()
        .child(card_title(msg(M::Navigation), caption(move || t(M::PageOf(page.get())))))
        .child(
            Breadcrumb::new()
                .child(BreadcrumbItem::new(msg(M::Home)).icon(IconName::House).on_click(move |_| folder.set(M::Home)))
                .child(BreadcrumbItem::new(msg(M::Documents)).on_click(move |_| folder.set(M::Documents)))
                .child(BreadcrumbItem::new(move || t(folder.get()))),
        )
        .child(Pagination::new().id(Ids::Pages).page(page).total_pages(24))
        .child(Pagination::new().id(Ids::PagesCompact).compact().page(page).total_pages(24))
}

/// A description list, a group box and an empty state.
fn display<'a>() -> Div<'a> {
    card()
        .child(card_title(msg(M::Display), caption("")))
        .child(
            DescriptionList::new()
                .columns(2)
                .item(t(M::Name), t(M::SampleName), 1)
                .item(t(M::Role), Badge::new().child(text(msg(M::Admin))), 1)
                .item(t(M::Email), t(M::SampleEmail), 2),
        )
        .child(GroupBox::new().title(msg(M::Inbox)).fill().child(Empty::new().icon(IconName::Inbox).title(msg(M::NoMessages)).description(msg(M::NewMessagesHere)).child(Button::new().id(Ids::Compose).label(msg(M::Compose)).outline().compact())))
}

/// A task's priority, as the select lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Priority {
    Low,
    Normal,
    High,
    Urgent,
}

impl core::fmt::Display for Priority {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&t(match self {
            Priority::Low => M::Low,
            Priority::Normal => M::Normal,
            Priority::High => M::High,
            Priority::Urgent => M::Urgent,
        }))
    }
}

const PRIORITIES: [Priority; 4] = [Priority::Low, Priority::Normal, Priority::High, Priority::Urgent];

/// Modal dialogs, a sheet, menus, a select and notifications.
fn overlays<'a>(cx: Cx<'a>, notifications: &'a Notifications<'_>) -> Div<'a> {
    let edit = cx.signal(false);
    let confirm = cx.signal(false);
    let filters = cx.signal(false);
    let priority = cx.signal(Some(Priority::Normal));
    let name = cx.signal(t(M::SampleName));
    let pinned = cx.signal(true);
    let notify = move |n: Notification| notifications.push(n);
    // F2 renames: bound in the keymap, shown by the menu item.
    craft_ui::keymap::rebind(EditAction::Rename, [craft_ui::shortcut!("f2")]);
    card()
        .child(card_title(msg(M::Overlays), caption(msg(M::FocusMoves))))
        .child(
            row().items_center()
                .gap_3()
                .flex_wrap()
                .items_center()
                .child(Button::new().id(Ids::OpenEdit).label(msg(M::EditProfile)).outline().on_click(move |_| edit.set(true)))
                .child(Button::new().id(Ids::OpenDelete).label(msg(M::DeleteProject)).danger().on_click(move |_| confirm.set(true)))
                .child(Button::new().id(Ids::OpenFilters).label(msg(M::Filters)).icon(IconName::Filter).outline().on_click(move |_| filters.set(true)))
                .child(
                    DropdownMenu::new().id(Ids::MoreMenu).trigger(Button::new().id(Ids::MoreTrigger).label(msg(M::More)).dropdown_caret(true).outline()).menu(move |menu| {
                        menu.label(t(M::Project))
                            .item(MenuItem::new(t(M::Rename)).icon(IconName::Pencil).action(EditAction::Rename))
                            .item(MenuItem::new(t(M::Duplicate)).icon(IconName::Copy).on_click(move |_| notify(Notification::info(t(M::Duplicated)))))
                            .item(MenuItem::new(t(M::Archive)).disabled(true))
                            .separator()
                            .menu_with_check(t(M::Pinned), pinned, move |_| pinned.update(|p| *p = !*p))
                    }),
                )
                .child(Select::new(priority).id(Ids::Priority).items(PRIORITIES.to_vec()).placeholder(t(M::Priority)).w(px(160.0)))
                .child(Button::new().id(Ids::Notify).label(msg(M::Notify)).ghost().on_click(move |_| notify(Notification::success(t(M::ChangesSaved)).title(t(M::Saved))))),
        )
        .child(
            ContextMenu::new().id(Ids::CanvasMenu)
                .menu(move |menu| menu.menu(t(M::Paste), move |_| notify(Notification::info(t(M::Pasted)))).menu(t(M::SelectAll), move |_| notify(Notification::info(t(M::SelectedAll)))))
                .child(row().h(px(72.0)).rounded_lg().border_1().border_dashed().border_color(colors().border).items_center().justify_center().child(caption(msg(M::RightClick)))),
        )
        .child(
            Dialog::new(edit).id(Ids::EditDialog)
                .title(t(M::EditProfile))
                .description(t(M::EditDescription))
                .content(move |_| column().gap_2().child(Label::new(t(M::Name))).child(TextInput::new(name).id(Ids::EditName)).into_view())
                .footer(move |_| {
                    row().items_center()
                        .gap_2()
                        .child(Button::new().id(Ids::EditCancel).label(msg(M::Cancel)).outline().on_click(move |_| edit.set(false)))
                        .child(Button::new().id(Ids::EditSave).label(msg(M::Save)).primary().on_click(move |_| {
                            edit.set(false);
                            notify(Notification::success(t(M::SavedName(name.get()))).title(t(M::ProfileUpdated)));
                        }))
                        .into_view()
                }),
        )
        .child(
            AlertDialog::new(confirm).id(Ids::DeleteDialog)
                .title(t(M::DeleteQuestion))
                .description(t(M::DeleteDescription))
                .ok_text(t(M::Delete))
                .danger()
                .on_ok(move || {
                    notify(Notification::error(t(M::ProjectDeleted)).title(t(M::Deleted)));
                    true
                }),
        )
        .child(
            Sheet::new(filters).id(Ids::FiltersSheet)
                .title(t(M::Filters))
                .description(t(M::NarrowTasks))
                .content(|_| column().gap_3().child(Checkbox::new().id(Ids::OnlyOpen).label(msg(M::OnlyOpen)).checked(true)).child(Checkbox::new().id(Ids::Mine).label(msg(M::Mine))).into_view())
                .footer(move |_| Button::new().id(Ids::ApplyFilters).label(msg(M::Apply)).primary().on_click(move |_| filters.set(false)).into_view()),
        )
}
