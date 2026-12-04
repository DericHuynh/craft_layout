//! Form controls, navigation and display components, each wired to state.

use crate::ui::t;
use craft_ui::components::*;
use craft_ui::prelude::*;
use craft_ui::rx;
use alloc::string::String;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Bold,
    Italic,
    Underline,
    Undo,
    Redo,
    Editor,
    Draft,
    Stars,
    Steps,
    StepBack,
    StepNext,
    Code,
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

impl Names<kind::Id> for Ids {}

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
    Editing => "Toolbar & status bar",
    Formatting => "Formatting",
    History => "History",
    Bold => "Bold",
    Italic => "Italic",
    Underline => "Underline",
    Undo => "Undo",
    Redo => "Redo",
    Plain => "Plain text",
    Edits(u32) => "{0} edits",
    Position(u32, u32) => "Ln {0}, Col {1}",
    Utf8 => "UTF-8",
    ArrowsNote => "With a toolbar control focused, Left and Right move along it; Tab leaves it. The status bar reads the field's caret, which the field keeps in the page's cell.",
    Draft => "The quick brown fox",
    DraftLabel => "Draft",
    Entry => "Rating, steps & codes",
    RateIt => "Rate this release",
    StepAccount => "Account",
    YourDetails => "Your details",
    StepPlan => "Plan",
    Payment => "Payment",
    Confirm => "Confirm",
    Back => "Back",
    NextStep => "Next",
    VerificationCode => "Verification code",
    CodeHint => "Type or paste the 6-digit code.",
    CodeDone(String) => "Verified {0}",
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

/// The page on the new API (`craft_ui::rx`).
pub fn page<'b>(cx: &mut rx::Ui<'b>, toasts: &'b rx::components::Toasts<'b>) -> rx::View<'b> {
    use crate::ui::rx::heading;
    let lanes = rx::grid()
        .grid_cols(GridTemplate::auto_fill(Lu::px(420)))
        .grid_lanes()
        .gap_4()
        .child(choices(cx))
        .child(ranges(cx))
        .child(tabs(cx))
        .child(disclosure(cx))
        .child(navigation(cx))
        .child(editing(cx))
        .child(entry(cx))
        .child(display());
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Subtitle))
        // As many lanes as fit at 420 px each (two on a wide window, one on
        // a narrow one), each card under the one that ends highest.
        .child(lanes)
        .child(overlays(cx, toasts))
        .into()
}

/// Checkboxes with a "select all" over them, a switch and radios.
fn choices<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Checkbox, RadioGroup, Separator, Switch};
    let picked = cx.input([true, false, true]);
    let all = move |cx: &rx::Ctx| cx[picked].iter().all(|&on| on);
    let airplane = cx.input(false);
    let locked = cx.input(true);
    let size = cx.input(Some(1usize));
    let mut group = rx::div().pl_6().gap_2();
    for (i, label) in NOTIFY.into_iter().enumerate() {
        group = group.child(Checkbox::new(Binding::split(move |cx| cx[picked][i], move |cx, on| cx[picked][i] = on)).message(label));
    }
    card()
        .child(card_title(M::Choices, caption(rx::text(move |cx| t(M::OnCount(cx[picked].iter().filter(|&&on| on).count()))))))
        .child(Checkbox::new(Binding::split(all, move |cx, on| cx[picked] = [on; 3])).id(Ids::NotifyAll).message(M::AllNotifications)
            .indeterminate(move |cx| cx[picked].iter().any(|&on| on) && !all(cx)))
        .child(group)
        .child(Separator::horizontal())
        .child(Switch::new(airplane).id(Ids::Airplane).message(M::Airplane))
        .child(Switch::new(locked).id(Ids::Locked).message(M::Managed).disabled(|_| true))
        .child(Separator::horizontal())
        .child(RadioGroup::new(size).horizontal().id(Ids::Size).option(0, &t(M::Small)).option(1, &t(M::Medium)).option(2, &t(M::Large)))
}

/// A slider driving a progress bar.
fn ranges<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Alert, Progress, Separator, Slider};
    let volume = cx.input(40.0f32);
    let upload = cx.input(64.0f32);
    card()
        .child(card_title(M::Ranges, caption(rx::text(move |cx| t(M::Percent((cx[volume] + 0.5) as u32))))))
        .child(Slider::new(volume).id(Ids::Volume).step(5.0))
        .child(Progress::new(move |cx| Some(cx[volume])).label(&t(M::Volume)))
        .child(Separator::horizontal())
        .child(rx::row().items_center().justify_between().child(caption(rx::msg(M::Upload))).child(caption(rx::text(move |cx| t(M::Megabytes((cx[upload] + 0.5) as u32))))))
        .child(Progress::new(move |cx| Some(cx[upload])).label(&t(M::Upload)))
        .child(Slider::new(upload).id(Ids::Upload).step(1.0))
        .child(Alert::new(AlertVariant::Success, &t(M::SavedAsYouChange)).title(&t(M::Saved)))
}

/// A text editor's toolbar (toggles in a named group, then undo and redo)
/// above a status bar that follows them.
fn editing<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Button, Separator, StatusBar, Toggle, Toolbar, ToolbarGroup};
    let (bold, italic, underline) = (cx.input(true), cx.input(false), cx.input(false));
    let edits = cx.input(3u32);
    // The field's text and caret live here: the status bar reads the
    // caret, as an editor's does.
    let draft = cx.input(t(M::Draft));
    let caret = cx.input(0usize);
    // The styles on, each its own message (a sentence is never built
    // from translated words).
    let mut styles = rx::row().gap_2();
    for (cell, name) in [(bold, M::Bold), (italic, M::Italic), (underline, M::Underline)] {
        styles = styles.child(rx::show(move |cx| cx[cell], move |_| rx::msg(name.clone()).into()));
    }
    let styles = styles.child(rx::show(move |cx| !cx[bold] && !cx[italic] && !cx[underline], |_| rx::msg(M::Plain).into()));
    let bar = Toolbar::new().label(&t(M::Formatting)).id(Ids::Editor)
        .child(ToolbarGroup::new(&t(M::Formatting))
            .child(Toggle::new(bold).message(M::Bold).id(Ids::Bold))
            .child(Toggle::new(italic).message(M::Italic).id(Ids::Italic))
            .child(Toggle::new(underline).message(M::Underline).id(Ids::Underline)))
        .child(Separator::vertical())
        .child(ToolbarGroup::new(&t(M::History))
            .child(Button::message(M::Undo).id(Ids::Undo).ghost().with_size(Size::Small).disabled(move |cx| cx[edits] == 0).on_click(move |cx| cx[edits] = cx[edits].saturating_sub(1)))
            .child(Button::message(M::Redo).id(Ids::Redo).ghost().with_size(Size::Small).on_click(move |cx| cx[edits] += 1)));
    card()
        .child(card_title(M::Editing, rx::div()))
        .child(rx::div().rounded_md().border_1().border_color(colors().border).overflow_hidden()
            .child(rx::div().p_1().child(bar))
            .child(rx::div().p_2().border_t_1().border_color(colors().border)
                .child(rx::components::TextInput::new(draft).caret(caret).label(&t(M::DraftLabel)).id(Ids::Draft)))
            .child(StatusBar::new()
                .left(rx::text(move |cx| {
                    // Columns count characters, from 1.
                    let text = &cx[draft];
                    let at = cx[caret].min(text.len());
                    let col = text.get(..at).map_or(0, |s| s.chars().count()) as u32 + 1;
                    t(M::Position(1, col))
                }))
                .child(styles)
                .right(rx::text(move |cx| t(M::Edits(cx[edits]))))
                .right(rx::msg(M::Utf8))))
        .child(caption(rx::msg(M::ArrowsNote)))
}

/// A star rating, a checkout's steps, and a one-time code.
fn entry<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Button, OtpInput, Rating, Separator, Step, Stepper};
    let stars = cx.input(4usize);
    let step = cx.input(1usize);
    let code = cx.input(String::new());
    let verified = cx.input(None::<String>);
    const STEPS: usize = 4;
    card()
        .child(card_title(M::Entry, caption(rx::text(move |cx| alloc::format!("{} / 5", cx[stars])))))
        .child(rx::row().items_center().gap_3().child(caption(rx::msg(M::RateIt))).child(Rating::new(stars).label(&t(M::RateIt)).id(Ids::Stars)))
        .child(Separator::horizontal())
        .child(Stepper::new(step).id(Ids::Steps)
            .step(Step::new(&t(M::StepAccount)).description(&t(M::YourDetails)))
            .step(Step::new(&t(M::StepPlan)))
            .step(Step::new(&t(M::Payment)))
            .step(Step::new(&t(M::Confirm))))
        .child(rx::row().gap_2().justify_end()
            .child(Button::message(M::Back).id(Ids::StepBack).outline().with_size(Size::Small).disabled(move |cx| cx[step] == 0).on_click(move |cx| cx[step] = cx[step].saturating_sub(1)))
            .child(Button::message(M::NextStep).id(Ids::StepNext).with_size(Size::Small).disabled(move |cx| cx[step] + 1 >= STEPS).on_click(move |cx| cx[step] = (cx[step] + 1).min(STEPS - 1))))
        .child(Separator::horizontal())
        .child(rx::div().gap_2()
            .child(rx::div().text_sm().font_medium().child(rx::msg(M::VerificationCode)))
            .child(OtpInput::new(code).length(6).label(&t(M::VerificationCode)).id(Ids::Code).on_complete(move |cx, c| cx[verified] = Some(String::from(c))))
            .child(caption(rx::text(move |cx| match (&cx[verified], cx[code].len()) {
                (Some(c), 6) => t(M::CodeDone(c.clone())),
                _ => t(M::CodeHint),
            }))))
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
fn tabs<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{card, card_title};
    use rx::components::{Kbd, TabBar};
    let tab = cx.input(SettingsTab::Account);
    let segment = cx.input(1usize);
    card()
        .child(card_title(M::Tabs, Kbd::new("←→")))
        .child(TabBar::new(tab).id(Ids::SettingsTabs)
            .message_tab(SettingsTab::Account, M::Account)
            .message_tab(SettingsTab::Security, M::Security)
            .message_tab(SettingsTab::Billing, M::Billing)
            .disabled_message_tab(SettingsTab::Team, M::Team))
        .child(rx::div().text_sm().text_color(colors().muted_foreground).min_h(px(40.0)).child(rx::text(move |cx| t(panel(cx[tab])))))
        .child(
            // Two bars side by side while they fit (longer translations
            // put the second under the first).
            rx::row().items_center()
                .flex_wrap()
                .gap_3()
                .child(TabBar::new(segment).id(Ids::ViewTabs).segmented().icon_tab(0, IconName::Menu, &t(M::List)).message_tab(1, M::Board).message_tab(2, M::Timeline))
                .child(TabBar::new(segment).id(Ids::PillTabs).pill().message_tab(0, M::Day).message_tab(1, M::Week).message_tab(2, M::Month)),
        )
}

/// An accordion and a collapsible.
fn disclosure<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Accordion, Button, Collapsible};
    let open = cx.input(alloc::vec![0u32]);
    let more = cx.input(false);
    card()
        .child(card_title(M::Disclosure, caption(rx::msg(M::OneOpen))))
        .child(Accordion::new(open)
            .section(0, &t(M::Accessible), |_| rx::msg(M::AccessibleAnswer).into())
            .section(1, &t(M::Styled), |_| rx::msg(M::StyledAnswer).into())
            .disabled_section(2, &t(M::Animated)))
        .child(Collapsible::new(more)
            .trigger(Button::new("").id(Ids::More).ghost().label_with(move |cx| t(if cx[more] { M::ShowLess } else { M::ShowMore })).on_click(move |cx| cx[more] = !cx[more]))
            .content(|_| crate::ui::rx::caption(rx::msg(M::Unmounted)).into()))
}

/// A breadcrumb over a paginated list.
fn navigation<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Breadcrumb, Caption, Pagination};
    let page = cx.input(4usize);
    let folder = cx.input(M::Reports);
    card()
        .child(card_title(M::Navigation, caption(rx::text(move |cx| t(M::PageOf(cx[page]))))))
        .child(Breadcrumb::new()
            .icon_step(IconName::House, Caption::message(M::Home), move |cx| cx[folder] = M::Home)
            .step(Caption::message(M::Documents), move |cx| cx[folder] = M::Documents)
            .current_with(move |cx| t(cx[folder].clone())))
        .child(Pagination::new(page, 24).id(Ids::Pages))
        .child(Pagination::new(page, 24).id(Ids::PagesCompact).compact())
}

/// A description list, a group box and an empty state.
fn display<'b>() -> rx::Element<'b> {
    use crate::ui::rx::{card, card_title};
    use rx::components::{Badge, Button, DescriptionList, Empty, GroupBox};
    card()
        .child(card_title(M::Display, rx::View::empty()))
        .child(
            DescriptionList::new()
                .columns(2)
                .item(&t(M::Name), rx::msg(M::SampleName), 1)
                .item(&t(M::Role), Badge::new().child(rx::msg(M::Admin)), 1)
                .item(&t(M::Email), rx::msg(M::SampleEmail), 2),
        )
        .child(GroupBox::new().title(&t(M::Inbox)).with_variant(GroupBoxVariant::Fill)
            .child(Empty::new().media(rx::icon(IconName::Inbox)).title(&t(M::NoMessages)).description(&t(M::NewMessagesHere))
                .action(Button::message(M::Compose).id(Ids::Compose).outline().compact())))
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
fn overlays<'b>(cx: &mut rx::Ui<'b>, toasts: &'b rx::components::Toasts<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{AlertDialog, Button, Checkbox, ContextMenu, Dialog, DropdownMenu, Label, Select, Sheet};
    let edit = cx.input(false);
    let confirm = cx.input(false);
    let filters = cx.input(false);
    let priority = cx.input(Some(Priority::Normal));
    let name = cx.input(t(M::SampleName));
    let pinned = cx.input(true);
    let only_open = cx.input(true);
    let mine = cx.input(false);
    // F2 renames: bound in the keymap, shown by the menu item.
    craft_ui::keymap::rebind(EditAction::Rename, [craft_ui::shortcut!("f2")]);
    card()
        .child(card_title(M::Overlays, caption(rx::msg(M::FocusMoves))))
        .child(
            rx::row().items_center()
                .gap_3()
                .flex_wrap()
                .items_center()
                .child(Button::message(M::EditProfile).id(Ids::OpenEdit).outline().on_click(move |cx| cx[edit] = true))
                .child(Button::message(M::DeleteProject).id(Ids::OpenDelete).danger().on_click(move |cx| cx[confirm] = true))
                .child(Button::message(M::Filters).id(Ids::OpenFilters).icon(IconName::Filter).outline().on_click(move |cx| cx[filters] = true))
                .child(DropdownMenu::new().id(Ids::MoreMenu).trigger(Button::message(M::More).id(Ids::MoreTrigger).dropdown_caret().outline()).menu(move |menu| {
                    menu.label(&t(M::Project))
                        .action_item(&t(M::Rename), EditAction::Rename)
                        .item(&t(M::Duplicate), move |cx| { toasts.push(cx.ctx(), Notification::info(t(M::Duplicated))); })
                        .disabled_item(&t(M::Archive))
                        .separator()
                        .check_item(&t(M::Pinned), move |cx| cx[pinned], move |cx| cx[pinned] = !cx[pinned])
                }))
                .child(Select::new(priority).id(Ids::Priority).items(PRIORITIES).placeholder(&t(M::Priority)).w(px(160.0)))
                .child(Button::message(M::Notify).id(Ids::Notify).ghost().on_click(move |cx| { toasts.push(cx.ctx(), Notification::success(t(M::ChangesSaved)).title(t(M::Saved))); })),
        )
        .child(
            ContextMenu::new().id(Ids::CanvasMenu)
                .menu(move |menu| menu
                    .item(&t(M::Paste), move |cx| { toasts.push(cx.ctx(), Notification::info(t(M::Pasted))); })
                    .item(&t(M::SelectAll), move |cx| { toasts.push(cx.ctx(), Notification::info(t(M::SelectedAll))); }))
                .child(rx::row().h(px(72.0)).rounded_lg().border_1().border_dashed().border_color(colors().border).items_center().justify_center().child(caption(rx::msg(M::RightClick)))),
        )
        .child(
            Dialog::new(edit).id(Ids::EditDialog)
                .title(&t(M::EditProfile))
                .description(&t(M::EditDescription))
                .content(move |_| rx::div().gap_2().child(Label::new(&t(M::Name))).child(rx::components::TextInput::new(name).id(Ids::EditName)).into())
                .footer(move |_| {
                    rx::row().items_center()
                        .gap_2()
                        .child(Button::message(M::Cancel).id(Ids::EditCancel).outline().on_click(move |cx| cx[edit] = false))
                        .child(Button::message(M::Save).id(Ids::EditSave).primary().on_click(move |cx| {
                            cx[edit] = false;
                            let saved = t(M::SavedName(cx[name].clone()));
                            toasts.push(cx.ctx(), Notification::success(saved).title(t(M::ProfileUpdated)));
                        }))
                        .into()
                }),
        )
        .child(
            AlertDialog::new(confirm).id(Ids::DeleteDialog)
                .title(&t(M::DeleteQuestion))
                .description(&t(M::DeleteDescription))
                .ok_text(&t(M::Delete))
                .danger()
                .on_ok(move |cx| {
                    toasts.push(cx.ctx(), Notification::error(t(M::ProjectDeleted)).title(t(M::Deleted)));
                    true
                }),
        )
        .child(
            Sheet::new(filters).id(Ids::FiltersSheet)
                .title(&t(M::Filters))
                .description(&t(M::NarrowTasks))
                .content(move |_| rx::div().gap_3().child(Checkbox::new(only_open).id(Ids::OnlyOpen).message(M::OnlyOpen)).child(Checkbox::new(mine).id(Ids::Mine).message(M::Mine)).into())
                .footer(move |_| Button::message(M::Apply).id(Ids::ApplyFilters).primary().on_click(move |cx| cx[filters] = false).into()),
        )
}
