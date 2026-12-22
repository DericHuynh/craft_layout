//! Form controls, navigation and display components, each wired to state.

use craft_ui::components::*;
use craft_ui::prelude::*;
use craft_ui::rx;
use alloc::string::String;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    LabelColor,
    Mail,
    CollapseMail,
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
    NotifyOn,
    OpenCommands,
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
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Action)]
enum EditAction {
    #[action(label = M::Rename, icon = IconName::Pencil, shortcut = "f2")]
    Rename,
    #[action(label = M::EditProfile)]
    EditProfile,
}


/// What the Controls page says.
#[messages]
pub enum ControlsMsg {
    #[text("Controls")] Title,
    #[text("Toolbar & status bar")] Editing,
    #[text("Formatting")] Formatting,
    #[text("History")] History,
    #[text("Bold")] Bold,
    #[text("Italic")] Italic,
    #[text("Underline")] Underline,
    #[text("Undo")] Undo,
    #[text("Redo")] Redo,
    #[text("Plain text")] Plain,
    #[text("{0} edits")] Edits(u32),
    #[text("{0} / {1}")] StarsOf(u32, u32),
    #[text("Ln {0}, Col {1}")] Position(u32, u32),
    #[text("UTF-8")] Utf8,
    #[text("With a toolbar control focused, Left and Right move along it; Tab leaves it. The status bar reads the field's caret, which the field keeps in the page's cell.")] ArrowsNote,
    #[text("The quick brown fox")] Draft,
    #[text("Draft")] DraftLabel,
    #[text("Rating, steps & codes")] Entry,
    #[text("Rate this release")] RateIt,
    #[text("Account")] StepAccount,
    #[text("Your details")] YourDetails,
    #[text("Plan")] StepPlan,
    #[text("Payment")] Payment,
    #[text("Confirm")] Confirm,
    #[text("Back")] Back,
    #[text("Next")] NextStep,
    #[text("Verification code")] VerificationCode,
    #[text("Type or paste the 6-digit code.")] CodeHint,
    #[text("Verified {0}")] CodeDone(String),
    #[text("Checkable controls, ranges, tabs, disclosure, navigation and display — the GPUI-Kit set, keyboard first.")] Subtitle,
    #[text("Choices")] Choices,
    #[text("{0} of 3 on")] OnCount(usize),
    #[text("All notifications")] AllNotifications,
    #[text("Mentions")] Mentions,
    #[text("Direct messages")] DirectMessages,
    #[text("Weekly digest")] WeeklyDigest,
    #[text("Airplane mode")] Airplane,
    #[text("Managed by your organization")] Managed,
    #[text("Small")] Small,
    #[text("Medium")] Medium,
    #[text("Large")] Large,
    #[text("Ranges")] Ranges,
    #[text("{0}%")] Percent(u32),
    #[text("Volume")] Volume,
    #[text("Upload")] Upload,
    #[text("{0} of 100 MB")] Megabytes(u32),
    #[text("Settings are saved as you change them.")] SavedAsYouChange,
    #[text("Saved")] Saved,
    #[text("Your name, email and avatar.")] AccountPanel,
    #[text("Change your password and two-factor settings.")] SecurityPanel,
    #[text("Plans, invoices and payment methods.")] BillingPanel,
    #[text("Invite people and manage roles.")] TeamPanel,
    #[text("Tabs")] Tabs,
    #[text("Account")] Account,
    #[text("Security")] Security,
    #[text("Billing")] Billing,
    #[text("Team")] Team,
    #[text("List")] List,
    #[text("Board")] Board,
    #[text("Timeline")] Timeline,
    #[text("Day")] Day,
    #[text("Week")] Week,
    #[text("Month")] Month,
    #[text("Disclosure")] Disclosure,
    #[text("one open at a time")] OneOpen,
    #[text("Is it accessible?")] Accessible,
    #[text("Yes. Headers are buttons that report whether they are expanded, and Tab, Enter and Space work.")] AccessibleAnswer,
    #[text("Is it styled?")] Styled,
    #[text("With the theme's tokens, so the dark theme restyles it.")] StyledAnswer,
    #[text("Is it animated?")] Animated,
    #[text("Show less")] ShowLess,
    #[text("Show more")] ShowMore,
    #[text("Collapsed content is unmounted, so its state is dropped with it.")] Unmounted,
    #[text("Navigation")] Navigation,
    #[text("page {0} of 24")] PageOf(usize),
    #[text("Home")] Home,
    #[text("Documents")] Documents,
    #[text("Reports")] Reports,
    #[text("Display")] Display,
    #[text("Name")] Name,
    #[text("Role")] Role,
    #[text("Admin")] Admin,
    #[text("Email")] Email,
    #[text("Ada Lovelace")] SampleName,
    #[text("ada@example.com")] SampleEmail,
    #[text("Inbox")] Inbox,
    #[text("Sidebar")] SidebarTitle,
    #[text("Title bar")] TitleBarTitle,
    #[text("Resizable panels")] ResizableTitle,
    #[text("Scroll area")] ScrollTitle,
    #[text("Settings")] PreferencesTitle,
    #[text("Dates & times")] DatesTitle,
    #[text("Color")] ColorTitle,
    #[text("Carousel")] CarouselTitle,
    #[text("Swipe, use the arrows, or focus it and press Left and Right.")] CarouselHint,
    #[text("Highlights")] Highlights,
    #[text("Aurora over the fjord")] SlideAurora,
    #[text("Dunes at first light")] SlideDunes,
    #[text("A reef from above")] SlideReef,
    #[text("The city after rain")] SlideCity,
    #[text("Hover the palette to preview; Enter takes a hex code.")] ColorHint,
    #[text("Label color")] LabelColor,
    /// A color's hex code.
    #[text("{0}")] Code(String),
    #[text("Arrows move by day, Page keys by month.")] DatesHint,
    #[text("Due")] Due,
    #[text("Trip")] Trip,
    #[text("Starts at")] StartsAt,
    #[text("Meeting start")] MeetingStart,
    #[text("Search finds a setting by its name or keywords.")] PreferencesHint,
    #[text("Preferences")] Preferences,
    #[text("General")] General,
    #[text("Appearance")] Appearance,
    #[text("Notifications")] Notifications,
    #[text("On startup")] Startup,
    #[text("Restore open tabs")] RestoreTabs,
    #[text("Reopen what was open when you quit.")] RestoreTabsHint,
    #[text("Check for updates")] CheckUpdates,
    #[text("Theme")] Theme,
    #[text("Dark mode")] DarkMode,
    #[text("Density")] Density,
    #[text("Compact lists")] CompactLists,
    #[text("Compact pagination")] CompactPagination,
    #[text("Less space between rows.")] CompactHint,
    #[text("Weekly digest")] Digest,
    #[text("Its scrollbar shows while it scrolls.")] ScrollHint,
    /// A row of the scrolled list.
    #[text("Build step {0} finished")] LogLine(u32),
    #[text("Drag a handle, or focus it and use the arrows.")] ResizableHint,
    #[text("Explorer")] Explorer,
    #[text("Editor")] Editor,
    #[text("Preview")] Preview,
    /// A panel's width.
    #[text("{0} px")] PanelWidth(u32),
    #[text("Its buttons and dragging act on this window.")] TitleBarHint,
    #[text("Untitled document")] Untitled,
    #[text("Collapsed, it keeps its icons; labels show as tooltips.")] SidebarHint,
    #[text("Mail")] Mail,
    #[text("Mailboxes")] Mailboxes,
    #[text("Drafts")] Drafts,
    #[text("Sent")] Sent,
    #[text("Folders")] Folders,
    #[text("Receipts")] Receipts,
    #[text("Travel")] Travel,
    #[text("Collapse")] Collapse,
    #[text("Expand")] Expand,
    /// The unread count beside a mailbox.
    #[text("{0}")] Unread(u32),
    #[text("No messages")] NoMessages,
    #[text("New messages show up here.")] NewMessagesHere,
    #[text("Compose")] Compose,
    #[text("Low")] Low,
    #[text("Normal")] Normal,
    #[text("High")] High,
    #[text("Urgent")] Urgent,
    #[text("Dialogs, menus and notifications")] Overlays,
    #[text("focus moves in, and back when they close")] FocusMoves,
    #[text("Edit profile")] EditProfile,
    #[text("Delete project")] DeleteProject,
    #[text("Filters")] Filters,
    #[text("More")] More,
    #[text("Project")] Project,
    #[text("Rename")] Rename,
    #[text("Duplicate")] Duplicate,
    #[text("Duplicated")] Duplicated,
    #[text("Archive")] Archive,
    #[text("Pinned")] Pinned,
    #[text("Priority")] Priority,
    #[text("Notify on")] NotifyOn,
    #[text("Commands")] CommandsButton,
    #[text("Settings")] Settings,
    #[text("Notify")] Notify,
    #[text("Your changes were saved.")] ChangesSaved,
    #[text("Paste")] Paste,
    #[text("Pasted")] Pasted,
    #[text("Select all")] SelectAll,
    #[text("Selected all")] SelectedAll,
    #[text("Right-click here")] RightClick,
    #[text("Make changes to your profile. Save when you are done.")] EditDescription,
    #[text("Cancel")] Cancel,
    #[text("Save")] Save,
    #[text("Saved {0}")] SavedName(String),
    #[text("Profile updated")] ProfileUpdated,
    #[text("Delete this project?")] DeleteQuestion,
    #[text("Its tasks and history go with it. This can't be undone.")] DeleteDescription,
    #[text("Delete")] Delete,
    #[text("Project deleted")] ProjectDeleted,
    #[text("Deleted")] Deleted,
    #[text("Narrow the task list.")] NarrowTasks,
    #[text("Only open tasks")] OnlyOpen,
    #[text("Assigned to me")] Mine,
    #[text("Apply")] Apply,
}

use ControlsMsg as M;

const NOTIFY: [ControlsMsg; 3] = [M::Mentions, M::DirectMessages, M::WeeklyDigest];

/// The page on the new API (`craft_ui::rx`).
#[view]
pub fn page<'b, 'p: 'b>(cx: &mut rx::Ui<'b>, toasts: &'p rx::components::Toasts<'p>) {
    use crate::ui::rx::heading;
    // Keep the reading order aligned with Tab. Packing a shorter card
    // into the next free lane could put a later button left of the
    // current one on the same line. Group demos of similar height.
    // Each pair sizes itself independently. The calendar should not
    // force a short group of switches to grow to the same height.
    let pair = |a: rx::Element<'b>, b: rx::Element<'b>| {
        let cell = |card: rx::Element<'b>| card.flex_1().flex_basis(px(420.0)).min_w_0();
        rx::row().gap_4().flex_wrap().child(cell(a)).child(cell(b))
    };
    let examples = rx::column().gap_4()
        .child(pair(choices(cx), ranges(cx)))
        .child(pair(tabs(cx), navigation(cx)))
        .child(pair(disclosure(cx), preferences(cx)))
        .child(pair(panels(cx), scrolled()))
        .child(pair(mail_sidebar(cx), dates(cx)))
        .child(pair(title_bar(), color(cx)))
        .child(pair(editing(cx), entry(cx)))
        .child(pair(slides(cx), display()));
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Subtitle))
        .child(examples)
        .child(overlays(cx, toasts))
}

/// Checkboxes with a "select all" over them, a switch and radios.
fn choices<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Checkbox, RadioGroup, Separator, Switch};
    let picked = cx.input([true, false, true]);
    let all = move |cx: &rx::Ctx<'b>| cx[picked].iter().all(|&on| on);
    let airplane = cx.input(false);
    let locked = cx.input(true);
    let size = cx.input(Some(1usize));
    let mut group = rx::div().px_6().gap_2();
    for (i, label) in NOTIFY.into_iter().enumerate() {
        group = group.child(Checkbox::new(Binding::split(move |cx| cx[picked][i], move |cx, on| cx[picked][i] = on)).label(label));
    }
    card()
        .child(card_title(M::Choices, caption(rx::text(move |cx| M::OnCount(cx[picked].iter().filter(|&&on| on).count()))).tabular_nums()))
        .child(Checkbox::new(Binding::split(all, move |cx, on| cx[picked] = [on; 3])).id(Ids::NotifyAll).label(M::AllNotifications)
            .font_medium()
            .indeterminate(move |cx| cx[picked].iter().any(|&on| on) && !all(cx)))
        .child(group)
        .child(Separator::horizontal())
        .child(Switch::new(airplane).id(Ids::Airplane).label(M::Airplane))
        .child(Switch::new(locked).id(Ids::Locked).label(M::Managed).disabled(|_| true))
        .child(Separator::horizontal())
        .child(RadioGroup::new(size).horizontal().id(Ids::Size).option(0, M::Small).option(1, M::Medium).option(2, M::Large))
}

/// A slider driving a progress bar.
fn ranges<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{card, card_title};
    use rx::components::{Alert, Label, Progress, Separator, Slider};
    let volume = cx.input(40.0f32);
    let upload = cx.input(64.0f32);
    // Keep both tracks aligned as the readout changes width. The label
    // also gives keyboard and pointer users a second way onto the thumb.
    let mut range = |value: rx::Input<'b, f32>, id: Ids, name: M, icon: IconName, step, format: fn(u32) -> M| {
        let slider = cx.node_ref();
        let display = move |v: f32| format((v + 0.5) as u32);
        rx::column().gap_2()
            .child(rx::row().items_center().gap_2()
                .child(rx::icon(icon).size_4().text_color(colors().muted_foreground))
                .child(Label::new(name.clone()).for_control(slider).flex_1())
                .child(rx::text(move |cx| display(cx[value])).text_sm().font_medium().tabular_nums()))
            .child(Slider::new(value).id(id).step(step).node_ref(slider).accessibility_label(name.clone()).format_value(display))
            .child(Progress::new(move |cx| cx[value]).label(name).value_text(move |cx| display(cx[value])).h_1())
    };
    card()
        .child(card_title(M::Ranges, rx::View::empty()))
        .child(range(volume, Ids::Volume, M::Volume, IconName::Volume, 5.0, M::Percent))
        .child(Separator::horizontal())
        .child(range(upload, Ids::Upload, M::Upload, IconName::Upload, 1.0, M::Megabytes))
        .child(Alert::new(AlertVariant::Success, M::SavedAsYouChange).title(M::Saved))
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
    let draft = cx.translated_input(M::Draft);
    let caret = cx.input(0usize);
    // The styles on, each its own message (a sentence is never built
    // from translated words).
    let mut styles = rx::row().gap_2();
    for (cell, name) in [(bold, M::Bold), (italic, M::Italic), (underline, M::Underline)] {
        styles = styles.child(rx::show(move |cx| cx[cell]).then_element(move |_| rx::label(name.clone())));
    }
    let styles = styles.child(rx::show(move |cx| !cx[bold] && !cx[italic] && !cx[underline]).then_element(|_| rx::label(M::Plain)));
    let bar = Toolbar::new().label(M::Formatting).id(Ids::Editor)
        .child(ToolbarGroup::new(M::Formatting)
            .child(Toggle::new(bold).label(M::Bold).id(Ids::Bold))
            .child(Toggle::new(italic).label(M::Italic).id(Ids::Italic))
            .child(Toggle::new(underline).label(M::Underline).id(Ids::Underline)))
        .child(Separator::vertical())
        .child(ToolbarGroup::new(M::History)
            .child(Button::new(M::Undo).id(Ids::Undo).ghost().with_size(Size::Small).disabled(move |cx| cx[edits] == 0).on_click(move |cx| cx[edits] = cx[edits].saturating_sub(1)))
            .child(Button::new(M::Redo).id(Ids::Redo).ghost().with_size(Size::Small).on_click(move |cx| cx[edits] += 1)));
    card()
        .child(card_title(M::Editing, rx::View::empty()))
        .child(rx::div().rounded_md().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
            .child(rx::div().bg(colors().muted).p_1().child(bar))
            .child(rx::div().p_2().border_t_1().border_color(Sides::ALL, colors().border)
                .child(rx::components::TextInput::new(draft).caret(caret).multiline(4).label(M::DraftLabel).id(Ids::Draft)))
            .child(StatusBar::new()
                .left(rx::text(move |cx| {
                    // Lines and columns count from 1, columns in characters.
                    let text = &cx[draft];
                    let before = text.get(..cx[caret].min(text.len())).unwrap_or("");
                    let line = before.matches('\n').count() as u32 + 1;
                    let col = before.rsplit('\n').next().map_or(0, |s| s.chars().count()) as u32 + 1;
                    Text::from(M::Position(line, col))
                }))
                .child(styles)
                .right(rx::text(move |cx| M::Edits(cx[edits])))
                .right(rx::label(M::Utf8))))
        .child(caption(rx::label(M::ArrowsNote)))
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
        .child(card_title(M::Entry, caption(rx::text(move |cx| M::StarsOf(cx[stars] as u32, 5)))))
        .child(rx::row().items_center().flex_wrap().gap_3().child(caption(rx::label(M::RateIt))).child(Rating::new(stars).label(M::RateIt).id(Ids::Stars)))
        .child(Separator::horizontal())
        .child(Stepper::new(step).id(Ids::Steps)
            .step(Step::new(M::StepAccount).description(M::YourDetails))
            .step(Step::new(M::StepPlan))
            .step(Step::new(M::Payment))
            .step(Step::new(M::Confirm)))
        .child(rx::row().gap_2().justify_end()
            .child(Button::new(M::Back).id(Ids::StepBack).outline().with_size(Size::Small).disabled(move |cx| cx[step] == 0).on_click(move |cx| cx[step] = cx[step].saturating_sub(1)))
            .child(Button::new(M::NextStep).id(Ids::StepNext).with_size(Size::Small).disabled(move |cx| cx[step] + 1 >= STEPS).on_click(move |cx| cx[step] = (cx[step] + 1).min(STEPS - 1))))
        .child(Separator::horizontal())
        .child(rx::div().gap_2()
            .child(rx::div().text_sm().font_medium().child(rx::label(M::VerificationCode)))
            .child(OtpInput::new(code).length(6).label(M::VerificationCode).id(Ids::Code).on_complete(move |cx, c| cx[verified] = Some(String::from(c))))
            .child(caption(rx::text(move |cx| match (&cx[verified], cx[code].len()) {
                (Some(c), 6) => Text::from(M::CodeDone(c.clone())),
                _ => Text::from(M::CodeHint),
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
        .child(card_title(M::Tabs, Kbd::new(Text::data("←→"))))
        .child(TabBar::new(tab).id(Ids::SettingsTabs)
            .tab(SettingsTab::Account, M::Account)
            .tab(SettingsTab::Security, M::Security)
            .tab(SettingsTab::Billing, M::Billing)
            .disabled_tab(SettingsTab::Team, M::Team))
        .child(rx::div().text_sm().min_h(px(40.0)).justify_center().child(rx::text(move |cx| panel(cx[tab]))))
        .child(
            // Two bars side by side while they fit (longer translations
            // put the second under the first).
            rx::row().items_center()
                .flex_wrap()
                .gap_3()
                .child(TabBar::new(segment).id(Ids::ViewTabs).segmented().icon_tab(0, IconName::Menu, M::List).tab(1, M::Board).tab(2, M::Timeline))
                .child(TabBar::new(segment).id(Ids::PillTabs).pill().tab(0, M::Day).tab(1, M::Week).tab(2, M::Month)),
        )
}

/// An accordion and a collapsible.
fn disclosure<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Accordion, Button, Collapsible};
    let open = cx.input(alloc::vec![0u32]);
    let more = cx.input(false);
    card()
        .child(card_title(M::Disclosure, caption(rx::label(M::OneOpen))))
        .child(Accordion::new(open)
            .section(0, M::Accessible, |_| rx::label(M::AccessibleAnswer).into())
            .section(1, M::Styled, |_| rx::label(M::StyledAnswer).into())
            .disabled_section(2, M::Animated))
        .child(Collapsible::new(more)
            .trigger(Button::blank().id(Ids::More).ghost().label_with(move |cx| if cx[more] { M::ShowLess } else { M::ShowMore }).on_click(move |cx| cx[more] = !cx[more]))
            .content(|_| crate::ui::rx::caption(rx::label(M::Unmounted)).into()))
}

/// A carousel of four slides.
fn slides<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::Carousel;
    let at = cx.input(0usize);
    let slide = |from: u32, to: u32, title: M| rx::column().size_full().justify_end().p_4()
        .bg(linear_gradient(135.0, rgb(from), rgb(to)))
        .child(rx::div().text_lg().font_semibold().text_color(rgb(0xffffff)).child(rx::label(title)));
    card()
        .child(card_title(M::CarouselTitle, caption(rx::label(M::CarouselHint))))
        .child(rx::div().h(px(240.0)).rounded_lg().overflow_hidden()
            .child(Carousel::new(at).label(M::Highlights).looping()
                .slide(slide(0x0f766e, 0x065f46, M::SlideAurora))
                .slide(slide(0xb45309, 0x9a3412, M::SlideDunes))
                .slide(slide(0x1e40af, 0x3730a3, M::SlideReef))
                .slide(slide(0x475569, 0x0f172a, M::SlideCity))))
}

/// A color picker beside the color it holds.
fn color<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{ColorPicker, hex_code};
    let picked = cx.input(Some(rgb(0x6366f1)));
    card()
        .child(card_title(M::ColorTitle, caption(rx::label(M::ColorHint))))
        .child(rx::row().items_center().gap_3()
            .child(ColorPicker::new(picked).label(M::LabelColor).id(Ids::LabelColor))
            .child(rx::div().text_sm().font_mono().child(rx::text(move |cx| M::Code(cx[picked].map(hex_code).unwrap_or_default())))))
}

/// A calendar, date pickers for a day and a range, and a time field.
fn dates<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use craft_ui::intl::Date;
    use rx::components::{Calendar, DatePicker, DateRange, Label, Time, TimeField};
    let opens = Date::new(2026, 12, 1).unwrap_or_else(|| unreachable!());
    let day = cx.input(Date::new(2026, 12, 4));
    let due = cx.input(None::<Date>);
    let trip = cx.input(None::<DateRange>);
    let at = cx.input(Time::new(9, 30));
    card()
        .child(card_title(M::DatesTitle, caption(rx::label(M::DatesHint))))
        .child(rx::row().gap_6().flex_wrap().items_start()
            .child(rx::div().rounded_md().border_1().border_color(Sides::ALL, colors().border).child(Calendar::new(day).month(opens)))
            .child(rx::column().gap_3()
                .child(rx::column().gap_1().child(Label::new(M::Due)).child(DatePicker::new(due).month(opens)))
                .child(rx::column().gap_1().child(Label::new(M::Trip)).child(DatePicker::new(trip).month(opens)))
                .child(rx::column().gap_1().child(Label::new(M::StartsAt)).child(TimeField::new(at).label(M::MeetingStart)))))
}

/// A settings screen with pages, groups and a search.
fn preferences<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Settings, SettingsGroup, SettingsItem, SettingsPage, Switch};
    // Each named as its setting: a switch shows no words of its own.
    let switch = |cx: &mut rx::Ui<'b>, on: bool, name: M| Switch::new(cx.input(on)).accessibility_label(name);
    let restore = switch(cx, true, M::RestoreTabs);
    let updates = switch(cx, true, M::CheckUpdates);
    let dark = switch(cx, false, M::DarkMode);
    let compact = switch(cx, false, M::CompactLists);
    let digest = switch(cx, true, M::Digest);
    let mentions = switch(cx, true, M::Mentions);
    card()
        .child(card_title(M::PreferencesTitle, caption(rx::label(M::PreferencesHint))))
        .child(rx::div().h(px(380.0)).rounded_md().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
            .child(Settings::new().label(M::Preferences)
                .page(SettingsPage::new(M::General).icon(IconName::Settings).group(SettingsGroup::new().title(M::Startup)
                    .item(SettingsItem::new(M::RestoreTabs, restore).description(M::RestoreTabsHint))
                    .item(SettingsItem::new(M::CheckUpdates, updates))))
                .page(SettingsPage::new(M::Appearance).icon(IconName::Palette).groups([
                    SettingsGroup::new().title(M::Theme).item(SettingsItem::new(M::DarkMode, dark)),
                    SettingsGroup::new().title(M::Density).item(SettingsItem::new(M::CompactLists, compact).description(M::CompactHint)),
                ]))
                .page(SettingsPage::new(M::Notifications).icon(IconName::Bell).group(SettingsGroup::new().title(M::Email)
                    .item(SettingsItem::new(M::Digest, digest))
                    .item(SettingsItem::new(M::Mentions, mentions))))))
}

/// A list taller than its box, with a scrollbar.
fn scrolled<'b>() -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::ScrollArea;
    let mut lines = rx::column().py_1().text_sm().font_mono().tabular_nums();
    for n in 1..=40 {
        let line = rx::div().px_3().py_1().child(rx::label(M::LogLine(n)));
        lines = lines.child(if n % 2 == 0 { line.bg(colors().list_even) } else { line });
    }
    card()
        .child(card_title(M::ScrollTitle, caption(rx::label(M::ScrollHint))))
        .child(rx::div().h(px(180.0)).rounded_md().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
            .child(ScrollArea::new(lines)))
}

/// Three panels with handles between them; the first keeps its width.
fn panels<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Resizable, ResizablePanel};
    let sizes = cx.input(alloc::vec::Vec::<f32>::new());
    let panel = move |name: M, i: usize| rx::column().size_full().p_2().gap_1()
        .items_center().justify_center().bg(if i == 1 { colors().background } else { colors().muted })
        .child(rx::div().text_sm().font_medium().child(rx::label(name)))
        .child(caption(rx::text(move |cx| M::PanelWidth(cx[sizes].get(i).copied().unwrap_or(0.0) as u32))).tabular_nums());
    card()
        .child(card_title(M::ResizableTitle, caption(rx::label(M::ResizableHint))))
        .child(rx::div().h(px(160.0)).rounded_md().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
            .child(Resizable::horizontal().sizes(sizes)
                .panel(ResizablePanel::new(panel(M::Explorer, 0)).size(px(140.0)).range(100.0, 220.0).fixed())
                .panel(ResizablePanel::new(panel(M::Editor, 1)).range(120.0, f32::INFINITY))
                .panel(ResizablePanel::new(panel(M::Preview, 2)).range(80.0, f32::INFINITY))))
}

/// A window's own title bar, over a page of the window.
fn title_bar<'b>() -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::TitleBar;
    card()
        .child(card_title(M::TitleBarTitle, caption(rx::label(M::TitleBarHint))))
        .child(rx::column().rounded_md().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
            .child(TitleBar::new().child(rx::div().text_sm().font_medium().child(rx::label(M::Untitled))))
            .child(rx::div().h(px(80.0)).bg(colors().background)))
}

/// A mail app's sidebar beside what it shows.
fn mail_sidebar<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Button, Sidebar, SidebarGroup, SidebarItem};
    let shown = cx.input(M::Inbox);
    let collapsed = cx.input(false);
    let item = move |label: M, icon: IconName| {
        SidebarItem::new(label.clone()).value(label).icon(icon)
    };
    // The toggle stays reachable even if the sidebar fills the whole sample.
    let toggle = Button::new(M::Collapse).id(Ids::CollapseMail).outline().with_size(Size::Small)
        .icon(IconName::PanelLeft)
        .label_with(move |cx| if cx[collapsed] { M::Expand } else { M::Collapse })
        .on_click(move |cx| cx[collapsed] = !cx[collapsed]);
    card()
        .child(card_title(M::SidebarTitle, toggle))
        .child(rx::row().h(px(300.0)).rounded_md().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
            .child(Sidebar::new().selection(shown).label(M::Mail).id(Ids::Mail).rail(collapsed).resizable(256.0)
                .group(SidebarGroup::new(M::Mailboxes)
                    .child(item(M::Inbox, IconName::Inbox).suffix(rx::text(|_| M::Unread(12))))
                    .child(item(M::Drafts, IconName::File))
                    .child(item(M::Sent, IconName::Send))
                    .child(SidebarItem::new(M::Folders).icon(IconName::Folder).children([item(M::Receipts, IconName::File), item(M::Travel, IconName::File)]))
                    .child(item(M::Archive, IconName::Trash).disabled())))
            .child(rx::column().p_3().gap_2().min_w_0().flex_1()
                .child(rx::text(move |cx| cx[shown].clone()).text_sm().font_semibold().text_ellipsis())))
        .child(caption(rx::label(M::SidebarHint)))
}

/// A breadcrumb over a paginated list.
fn navigation<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Breadcrumb, Pagination};
    let page = cx.input(4usize);
    let folder = cx.input(M::Reports);
    card()
        .child(card_title(M::Navigation, caption(rx::text(move |cx| M::PageOf(cx[page])))))
        .child(Breadcrumb::new()
            .icon_step(IconName::House, M::Home, move |cx| cx[folder] = M::Home)
            .step(M::Documents, move |cx| cx[folder] = M::Documents)
            .current_with(move |cx| cx[folder].clone()))
        .child(Pagination::new(page, 24).id(Ids::Pages))
        .child(Pagination::new(page, 24).id(Ids::PagesCompact).compact().label(M::CompactPagination))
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
                .item(M::Name, rx::label(M::SampleName), 1)
                .item(M::Role, Badge::new().child(rx::label(M::Admin)), 1)
                .item(M::Email, rx::label(M::SampleEmail), 2),
        )
        .child(GroupBox::new().title(M::Inbox).with_variant(GroupBoxVariant::Fill)
            .child(Empty::new().media(rx::icon(IconName::Inbox)).title(M::NoMessages).description(M::NewMessagesHere)
                .action(Button::new(M::Compose).id(Ids::Compose).outline().compact())))
}

/// A task's priority, as the select lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Priority {
    Low,
    Normal,
    High,
    Urgent,
}

impl rx::ItemText for Priority {
    fn item_text(&self) -> Text {
        Text::from(match self {
            Priority::Low => M::Low,
            Priority::Normal => M::Normal,
            Priority::High => M::High,
            Priority::Urgent => M::Urgent,
        })
    }
}

const PRIORITIES: [Priority; 4] = [Priority::Low, Priority::Normal, Priority::High, Priority::Urgent];

/// Modal dialogs, a sheet, menus, a select and notifications.
fn overlays<'b, 'p: 'b>(cx: &mut rx::Ui<'b>, toasts: &'p rx::components::Toasts<'p>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{AlertDialog, Button, Checkbox, Command, CommandPalette, ContextMenu, Dialog, DropdownMenu, Field, Select, Sheet};
    let edit = cx.input(false);
    let confirm = cx.input(false);
    let filters = cx.input(false);
    let priority = cx.input(Some(Priority::Normal));
    // Several priorities: a select bound to a list.
    let notify_on = cx.input(alloc::vec![Priority::High, Priority::Urgent]);
    let name = cx.translated_input(M::SampleName);
    let pinned = cx.input(true);
    let commands = cx.input(false);
    let only_open = cx.input(true);
    let mine = cx.input(false);
    // Menu, palette, button and F2 dispatch through the same scope.
    card()
        .on(EditAction::Rename, move |cx, _| cx[edit] = true)
        .on(EditAction::EditProfile, move |cx, _| cx[edit] = true)
        .child(card_title(M::Overlays, caption(rx::label(M::FocusMoves))))
        .child(
            rx::row().items_center()
                .gap_3()
                .flex_wrap()
                .items_center()
                .child(Button::of(EditAction::EditProfile).id(Ids::OpenEdit).outline())
                .child(Button::new(M::DeleteProject).id(Ids::OpenDelete).danger().on_click(move |cx| cx[confirm] = true))
                .child(Button::new(M::Filters).id(Ids::OpenFilters).icon(IconName::Filter).outline().on_click(move |cx| cx[filters] = true))
                .child(DropdownMenu::new().id(Ids::MoreMenu).trigger(Button::new(M::More).id(Ids::MoreTrigger).dropdown_caret().outline()).menu(move |menu| {
                    menu.label(M::Project)
                        .action_of(EditAction::Rename)
                        .item(M::Duplicate, move |cx| { toasts.push(cx, Notification::info(Text::from(M::Duplicated))); })
                        .disabled_item(M::Archive)
                        .separator()
                        .check_item(M::Pinned, move |cx| cx[pinned], move |cx| cx[pinned] = !cx[pinned])
                }))
                .child(Select::new(priority).id(Ids::Priority).items(PRIORITIES).placeholder(M::Priority).w(px(160.0))
                    // This select only: its chosen option in semibold.
                    .style_part(craft_ui::looks::SelectPart::Option, |l| l.when(State::Selected, |s| s.font_semibold())))
                .child(Button::new(M::CommandsButton).id(Ids::OpenCommands).outline().on_click(move |cx| cx[commands] = true))
                .child(CommandPalette::new(commands)
                    .group(M::Project, [
                        Command::of(EditAction::Rename),
                        Command::new(M::Duplicate, move |cx| { toasts.push(cx, Notification::info(Text::from(M::Duplicated))); }),
                        Command::new(M::Archive, |_| {}).disabled(),
                        Command::new(M::Pinned, move |cx| cx[pinned] = !cx[pinned]).checked(move |cx| cx[pinned]),
                    ])
                    .group(M::Settings, [
                        Command::of(EditAction::EditProfile),
                        Command::new(M::Filters, move |cx| cx[filters] = true),
                        Command::new(M::Notify, move |cx| { toasts.push(cx, Notification::success(Text::from(M::ChangesSaved)).title(Text::from(M::Saved))); }),
                    ]))
                .child(Select::new(notify_on).id(Ids::NotifyOn).items(PRIORITIES).searchable(true).clearable().placeholder(M::NotifyOn).w(px(260.0)))
                .child(Button::new(M::Notify).id(Ids::Notify).ghost().on_click(move |cx| { toasts.push(cx, Notification::success(Text::from(M::ChangesSaved)).title(Text::from(M::Saved))); })),
        )
        .child(
            ContextMenu::new().id(Ids::CanvasMenu)
                .menu(move |menu| menu
                    .item(M::Paste, move |cx| { toasts.push(cx, Notification::info(Text::from(M::Pasted))); })
                    .item(M::SelectAll, move |cx| { toasts.push(cx, Notification::info(Text::from(M::SelectedAll))); }))
                .child(rx::row().h(px(72.0)).rounded_lg().border_1().border_dashed().border_color(Sides::ALL, colors().border).items_center().justify_center().child(caption(rx::label(M::RightClick)))),
        )
        .child(
            Dialog::new(edit).id(Ids::EditDialog)
                .title(M::EditProfile)
                .description(M::EditDescription)
                .initial_focus(Ids::EditName)
                .content(move |_| Field::labelled(M::Name)
                    .control(rx::components::TextInput::new(name).id(Ids::EditName)).into())
                .footer(move |_| {
                    rx::row().items_center()
                        .gap_2()
                        .child(Button::new(M::Cancel).id(Ids::EditCancel).outline().on_click(move |cx| cx[edit] = false))
                        .child(Button::new(M::Save).id(Ids::EditSave).primary().on_click(move |cx| {
                            cx[edit] = false;
                            let saved = Text::from(M::SavedName(cx[name].clone()));
                            toasts.push(cx, Notification::success(saved).title(Text::from(M::ProfileUpdated)));
                        }))
                        .into()
                }),
        )
        .child(
            AlertDialog::new(confirm).id(Ids::DeleteDialog)
                .title(M::DeleteQuestion)
                .description(M::DeleteDescription)
                .ok_text(M::Delete)
                .danger()
                .on_ok(move |cx| {
                    toasts.push(cx, Notification::error(Text::from(M::ProjectDeleted)).title(Text::from(M::Deleted)));
                    true
                }),
        )
        .child(
            Sheet::new(filters).id(Ids::FiltersSheet)
                .title(M::Filters)
                .description(M::NarrowTasks)
                .content_element(move |_| rx::div().gap_3().child(Checkbox::new(only_open).id(Ids::OnlyOpen).label(M::OnlyOpen)).child(Checkbox::new(mine).id(Ids::Mine).label(M::Mine)))
                .footer(move |_| Button::new(M::Apply).id(Ids::ApplyFilters).primary().on_click(move |cx| cx[filters] = false).into()),
        )
}
