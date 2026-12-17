//! The component stories, as Storybook shows them: each component alone on
//! a stage, its arguments as live controls under it, and the code that
//! builds it as the controls set it. A story rebuilds its component when
//! an argument changes (`live`), so what the stage shows is exactly what
//! the code says.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::components::*;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::script::{self, Check as C, Outcome, Playing, Results, Script, Side, Step as ScriptStep};

mod actions;
mod display;
mod inputs;
mod layout;
mod navigation;
mod overlays;
pub(crate) mod unit;
pub use unit::{of as component_tests, patterns as component_test_patterns};

/// The stories, in the explorer's order, each with its spec in the file of
/// its group: one table, so a new story is one line here.
macro_rules! stories {
    ($($story:ident => $file:ident::$spec:ident),* $(,)?) => {
        /// A story: its id is also its link's in the explorer (`Story::Button`).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Story { $($story),* }

        impl Story {
            pub const ALL: &'static [Story] = &[$(Story::$story),*];

            /// Everything about the story: where it is listed, what it
            /// shows, and its tests.
            fn spec(self) -> &'static Spec {
                match self { $(Story::$story => &$file::$spec),* }
            }
        }
    };
}

stories! {
    Button => actions::BUTTON, Tabs => actions::TABS, ToggleGroup => actions::TOGGLE_GROUP, Menu => actions::MENU, Toggle => actions::TOGGLE,
    Switch => inputs::SWITCH, Checkbox => inputs::CHECKBOX, Slider => inputs::SLIDER, Rating => inputs::RATING, TextField => inputs::TEXT_FIELD, Combobox => inputs::COMBOBOX,
    Label => inputs::LABEL, Field => inputs::FIELD, RadioGroup => inputs::RADIO_GROUP, Fieldset => inputs::FIELDSET, Calendar => inputs::CALENDAR,
    Select => inputs::SELECT, NumberInput => inputs::NUMBER_INPUT, OtpInput => inputs::OTP_INPUT, TimeField => inputs::TIME_FIELD, DatePicker => inputs::DATE_PICKER, ColorPicker => inputs::COLOR_PICKER, List => inputs::LIST, CodeEditor => inputs::CODE_EDITOR,
    Tag => display::TAG, Progress => display::PROGRESS, Spinner => display::SPINNER, Alert => display::ALERT, Avatar => display::AVATAR, Kbd => display::KBD, Typography => display::TYPOGRAPHY, Toast => display::TOAST, Table => display::TABLE,
    Badge => display::BADGE, Separator => display::SEPARATOR, Skeleton => display::SKELETON, Empty => display::EMPTY, DescriptionList => display::DESCRIPTION_LIST, Carousel => display::CAROUSEL, Chart => display::CHART, Markdown => display::MARKDOWN,
    Card => layout::CARD, AspectRatio => layout::ASPECT_RATIO, Collapsible => layout::COLLAPSIBLE, ControlSizes => layout::CONTROL_SIZES, Accordion => layout::ACCORDION, GroupBox => layout::GROUP_BOX, Toolbar => layout::TOOLBAR, Resizable => layout::RESIZABLE, ScrollArea => layout::SCROLL_AREA, TitleBar => layout::TITLE_BAR, StatusBar => layout::STATUS_BAR, Header => layout::HEADER,
    Stepper => navigation::STEPPER, Breadcrumb => navigation::BREADCRUMB, Sidebar => navigation::SIDEBAR, Pagination => navigation::PAGINATION, Link => navigation::LINK, MenuBar => navigation::MENU_BAR, Tree => navigation::TREE, Settings => navigation::SETTINGS,
    Dialog => overlays::DIALOG, AlertDialog => overlays::ALERT_DIALOG, Popover => overlays::POPOVER, Tooltip => overlays::TOOLTIP, HoverCard => overlays::HOVER_CARD, Sheet => overlays::SHEET, ContextMenu => overlays::CONTEXT_MENU, CommandPalette => overlays::COMMAND,
}

impl Names<kind::Id> for Story {}

/// The explorer's groups of stories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group { Actions, Inputs, Display, Overlays, Layout, Navigation }

impl Group {
    pub const ALL: [Group; 6] = [Group::Actions, Group::Inputs, Group::Display, Group::Overlays, Group::Layout, Group::Navigation];
    pub fn title(self) -> StoryMsg {
        match self { Group::Actions => StoryMsg::Actions, Group::Inputs => StoryMsg::Inputs, Group::Display => StoryMsg::Display, Group::Overlays => StoryMsg::Overlays, Group::Layout => StoryMsg::Layout, Group::Navigation => StoryMsg::Navigation }
    }

    /// The gradient of its stories' icons in the explorer.
    pub fn colors(self) -> (u32, u32) {
        match self {
            Group::Actions => (0x6366f1, 0x8b5cf6), Group::Inputs => (0x0ea5e9, 0x22d3ee), Group::Display => (0xec4899, 0xf97316),
            Group::Overlays => (0x8b5cf6, 0xec4899), Group::Layout => (0xf59e0b, 0xef4444), Group::Navigation => (0x10b981, 0x84cc16),
        }
    }
}

/// What the stories say.
#[messages]
pub enum StoryMsg {
    #[text("Actions")] Actions,
    #[text("Inputs")] Inputs,
    #[text("Display")] Display,
    #[text("Overlays")] Overlays,
    #[text("Layout")] Layout,
    #[text("Navigation")] Navigation,
    #[text("Components")] Components,
    #[text("Button")] Button,
    #[text("Tabs")] Tabs,
    #[text("Toggle group")] ToggleGroup,
    #[text("Switch")] Switch,
    #[text("Checkbox")] Checkbox,
    #[text("Slider")] Slider,
    #[text("Rating")] Rating,
    #[text("Text field")] TextField,
    #[text("Tag")] Tag,
    #[text("Progress")] Progress,
    #[text("Alert")] Alert,
    #[text("Avatar")] Avatar,
    #[text("Keyboard key")] Kbd,
    #[text("Stepper")] Stepper,
    #[text("Card")] Card,
    #[text("Typography")] Typography,
    #[text("Aspect ratio")] AspectRatio,
    #[text("Label")] LabelStory,
    #[text("Field")] FieldStory,
    #[text("A control under its label, with a hint, a required mark, and an error while its value is wrong.")] FieldAbout,
    #[text("Display name")] DisplayName,
    #[text("Shown to the people you work with.")] ShownToOthers,
    #[text("Say what to call you")] SayAName,
    #[text("Radio group")] RadioGroupStory,
    #[text("One of a few choices, all in sight; the arrows move between them, past any that can't be chosen.")] RadioGroupAbout,
    #[text("Free")] Free,
    #[text("Team")] TeamPlan,
    #[text("Enterprise")] Enterprise,
    #[text("Fieldset")] FieldsetStory,
    #[text("Related fields under a legend, with a description and an error for them together.")] FieldsetAbout,
    #[text("Notifications")] Notifications,
    #[text("Where we reach you about your account.")] WhereWeReach,
    #[text("Email")] EmailChannel,
    #[text("Text message")] TextMessage,
    #[text("Choose at least one")] ChooseOne,
    #[text("Collapsible")] CollapsibleStory,
    #[text("Content that opens and closes under a trigger that says whether it is open.")] CollapsibleAbout,
    #[text("Order details")] OrderDetails,
    #[text("Shipped in two boxes; the second leaves on Friday.")] OrderBody,
    #[text("A control's caption: a press on it focuses the control; it can say the control is required.")] LabelAbout,
    #[text("Email")] Email,
    #[text("Spinner")] Spinner,
    #[text("Work under way for a time no one can say: an arc, dots, or text frames.")] SpinnerAbout,
    #[text("Arc")] Arc,
    #[text("Dots")] Dots,
    #[text("Braille")] Braille,
    #[text("Ellipsis")] EllipsisFrames,
    #[text("Breadcrumb")] Breadcrumb,
    #[text("Where a page is, step by step from the top: each step but the last goes back to it.")] BreadcrumbAbout,
    #[text("Home")] Home,
    #[text("Library")] Library,
    #[text("Data")] Data,
    #[text("Back to: {0}")] BackTo(String),
    #[text("Chevron")] Chevron,
    #[text("Slash")] Slash,
    #[text("Arrow")] Arrow,
    #[text("Dot")] DotSep,
    #[text("Neutral")] Neutral,
    #[text("Default")] DefaultTone,
    #[text("Inline code")] CodeKind,
    #[text("A press that does something: a label, an icon, a variant for how much it matters, a size, and a busy state.")] ButtonAbout,
    #[text("One of a few views: underlined, as pills, or as a segmented control.")] TabsAbout,
    #[text("An on and off setting that takes effect at once.")] SwitchAbout,
    #[text("A yes or no that is part of a form, or a mixed state for a group.")] CheckboxAbout,
    #[text("A number in a range, dragged or stepped with the arrow keys.")] SliderAbout,
    #[text("A score out of a number of stars, chosen with a press or the arrow keys.")] RatingAbout,
    #[text("Text typed in a line, with a placeholder while it is empty.")] TextFieldAbout,
    #[text("Combobox")] Combobox,
    #[text("A field that filters a list as you type: arrows to move, Enter to choose.")] ComboboxAbout,
    #[text("Language")] Language,
    #[text("Pick a language")] PickLanguage,
    #[text("Chosen: {0}")] Chosen(String),
    #[text("Chosen: nothing")] NothingChosen,
    #[text("Put back")] PutBack,
    #[text("Keep")] KeepText,
    #[text("Create")] CreateIt,
    #[text("A short label for a status or a category.")] TagAbout,
    #[text("How much of a task is done.")] ProgressAbout,
    #[text("A message that asks for attention, in the tone of what it says.")] AlertAbout,
    #[text("A person, shown by their initials.")] AvatarAbout,
    #[text("Keys to press, as the platform writes them.")] KbdAbout,
    #[text("Where a person is in a sequence of steps.")] StepperAbout,
    #[text("A framed panel with a title, a description, what it holds and actions under it.")] CardAbout,
    #[text("Buttons joined edge to edge that choose one value, or turn any number of them on and off.")] ToggleGroupAbout,
    #[text("Text set as what it is: headings by level, body text, a lead, fine print, a quote.")] TypographyAbout,
    #[text("A box whose height follows its width, for pictures and video.")] AspectRatioAbout,
    #[text("Control sizes")] ControlSizesStory,
    #[text("One size for a row of controls: every button, field, switch and tab on it is that size's height.")] ControlSizesAbout,
    #[text("Controls")] Controls,
    #[text("Code")] Code,
    #[text("Test")] Test,
    #[text("Run")] Run,
    #[text("Run all")] RunAll,
    #[text("Each test acts on the canvas as a person would, then checks what it shows, starting from the story as it opens. The same tests run in the test suite and over the script protocol.")] TestAbout,
    #[text("{0} tests")] Tests(usize),
    #[text("{0} of {1} passed")] PassedOf(usize, usize),
    #[text("After step {0}")] AfterStep(usize),
    #[text("{0} laid out")] LaidOut(u64),
    #[text("Choose the step again to hide it")] ShotHint,
    #[text("Passed")] Passed,
    #[text("Failed")] Failed,
    #[text("Canvas")] Canvas,
    #[text("Full width")] FullWidth,
    #[text("Phone")] Phone,
    #[text("label")] ArgLabel,
    #[text("variant")] ArgVariant,
    #[text("size")] ArgSize,
    #[text("icon")] ArgIcon,
    #[text("loading")] ArgLoading,
    #[text("style")] ArgStyle,
    #[text("checked")] ArgChecked,
    #[text("mixed")] ArgMixed,
    #[text("value")] ArgValue,
    #[text("step")] ArgStep,
    #[text("stars")] ArgStars,
    #[text("placeholder")] ArgPlaceholder,
    #[text("title")] ArgTitle,
    #[text("name")] ArgName,
    #[text("keys")] ArgKeys,
    #[text("vertical")] ArgVertical,
    #[text("description")] ArgDescription,
    #[text("footer")] ArgFooter,
    #[text("ratio")] ArgRatio,
    #[text("choose")] ArgChoose,
    #[text("kind")] ArgKind,
    #[text("tone")] ArgTone,
    #[text("text")] ArgText,
    #[text("truncate")] ArgTruncate,
    #[text("contain")] ArgContain,
    #[text("unmatched")] ArgUnmatched,
    #[text("disabled")] ArgDisabled,
    #[text("dismissible")] ArgDismissible,
    #[text("keys one by one")] ArgCombo,
    #[text("bold")] ArgBold,
    #[text("paused")] ArgPaused,
    #[text("marked required")] ArgRequired,
    #[text("separator")] ArgSeparator,
    #[text("label beside")] ArgBeside,
    #[text("error when empty")] ArgError,
    #[text("read only")] ArgReadOnly,
    #[text("prefix and suffix")] ArgAffixes,
    #[text("several lines")] ArgMultiline,
    #[text("show value")] ArgShowValue,
    #[text("chevron")] ArgIndicator,
    #[text("Primary")] Primary,
    #[text("Secondary")] Secondary,
    #[text("Ghost")] Ghost,
    #[text("Danger")] Danger,
    #[text("Success")] Success,
    #[text("Info")] Info,
    #[text("Warning")] Warning,
    #[text("Error")] Error,
    #[text("Extra small")] XSmall,
    #[text("Small")] Small,
    #[text("Medium")] Medium,
    #[text("Large")] Large,
    #[text("Underline")] Underline,
    #[text("Pill")] Pill,
    #[text("Segmented")] Segmented,
    #[text("Overview")] Overview,
    #[text("Activity")] Activity,
    #[text("Settings")] SettingsTab,
    #[text("Cart")] Cart,
    #[text("Shipping")] Shipping,
    #[text("Payment")] Payment,
    #[text("Done")] DoneStep,
    #[text("Wi-Fi")] Wifi,
    #[text("I agree to the terms")] Agree,
    #[text("Pro plan")] ProPlan,
    #[text("Billed monthly. Cancel at any time.")] BilledMonthly,
    #[text("Unlimited projects, and help within a day.")] ProPerks,
    #[text("You're on Pro.")] OnPro,
    #[text("Upgrade")] Upgrade,
    #[text("Square")] Square,
    #[text("Any number")] AnyNumber,
    #[text("One")] OneOf,
    #[text("Bold")] Bold,
    #[text("Italic")] Italic,
    #[text("H1")] H1,
    #[text("H2")] H2,
    #[text("H3")] H3,
    #[text("H4")] H4,
    #[text("Paragraph")] Paragraph,
    #[text("Lead")] Lead,
    #[text("Quote")] Quote,
    #[text("Plain")] Plain,
    #[text("Muted")] Muted,
    #[text("Accent")] Accent,
    #[text("Standard")] Standard,
    #[text("Video")] Video,
    #[text("Portrait")] Portrait,
    #[text("Ultrawide")] Ultrawide,
    #[text("{0} : {1}")] Ratio(u32, u32),
    #[text("Not now")] NotNow,
    #[text("{0} of {1}")] OutOf(u32, u32),
    #[text("{0}%")] Percent(u32),
    #[text("Volume")] Volume,
    #[text("Your rating")] YourRating,
    #[text("on")] On,
    #[text("off")] Off,
    #[text("Menu")] MenuStory,
    #[text("Actions that open from a button: icons, and a destructive one set apart in red.")] MenuAbout,
    #[text("File")] FileMenu,
    #[text("Rename")] RenameIt,
    #[text("Duplicate")] DuplicateIt,
    #[text("Delete")] DeleteIt,
    #[text("Toast")] ToastStory,
    #[text("A short notice in a corner of the window, with an action to take, that goes by itself.")] ToastAbout,
    #[text("Show toast")] ShowToast,
    #[text("Moved to trash")] MovedToTrash,
    #[text("Undo")] UndoIt,
    #[text("Undone: {0}")] Undone(u32),
    #[text("Top left")] TopLeft,
    #[text("Top right")] TopRight,
    #[text("Bottom left")] BottomLeft,
    #[text("Bottom right")] BottomRight,
    #[text("Calendar")] CalendarStory,
    #[text("A month to pick a day from: its weeks start on the day asked, and today is marked.")] CalendarAbout,
    #[text("Week from Monday")] WeekFromMonday,
    #[text("Week from Sunday")] WeekFromSunday,
    #[text("Picked: {0}")] Picked(String),
    #[text("Picked: nothing")] NothingPicked,
    #[text("Sidebar")] SidebarStory,
    #[text("Navigation docked to an edge: it narrows to its icons, and over a narrow window it is a drawer.")] SidebarAbout,
    #[text("Mailboxes")] Mailboxes,
    #[text("Inbox")] InboxPage,
    #[text("Sent")] SentPage,
    #[text("Drafts")] DraftsPage,
    #[text("Table")] TableStory,
    #[text("Rows in columns: checkboxes to pick rows, a column that takes the width left, and a message while there are none.")] TableAbout,
    #[text("Plans")] Plans,
    #[text("Plan")] PlanCol,
    #[text("Price")] PriceCol,
    #[text("No plans yet")] NoPlans,
    #[text("{0} checked")] CheckedCount(usize),
    #[text("position")] ArgPosition,
    #[text("undo button")] ArgAction,
    #[text("destructive")] ArgDestructive,
    #[text("week starts")] ArgFirstDay,
    #[text("right edge")] ArgEdge,
    #[text("checkboxes")] ArgCheckboxes,
    #[text("Select")] SelectStory,
    #[text("A button that opens a list of options to choose one from.")] SelectAbout,
    #[text("Number input")] NumberInputStory,
    #[text("A field for a number, shown the region's way once you leave it.")] NumberInputAbout,
    #[text("Amount")] Amount,
    #[text("One-time code")] OtpStory,
    #[text("A box per digit of a code sent by text or email; pasting fills them all.")] OtpAbout,
    #[text("Verification code")] VerifyCode,
    #[text("Time field")] TimeFieldStory,
    #[text("A time typed or stepped part by part: hours, minutes and seconds.")] TimeFieldAbout,
    #[text("Start time")] StartTime,
    #[text("Date picker")] DatePickerStory,
    #[text("A field that opens a calendar to pick a day or a range of days.")] DatePickerAbout,
    #[text("Color picker")] ColorPickerStory,
    #[text("A swatch that opens a palette, sliders and a hex field.")] ColorPickerAbout,
    #[text("Minutes")] Minutes,
    #[text("Seconds")] Seconds,
    #[text("12-hour")] Clock12,
    #[text("24-hour")] Clock24,
    #[text("4")] Four,
    #[text("6")] Six,
    #[text("0")] NoDecimals,
    #[text("2")] TwoDecimals,
    #[text("Dialog")] DialogStory,
    #[text("A window over the page for a short task; Escape or a press outside closes it.")] DialogAbout,
    #[text("Edit profile")] EditProfile,
    #[text("Profile")] ProfileTitle,
    #[text("Save")] SaveIt,
    #[text("Saved: {0}")] SavedName(String),
    #[text("Alert dialog")] AlertDialogStory,
    #[text("Asks before something that can't be undone; its buttons answer.")] AlertDialogAbout,
    #[text("Delete project")] DeleteProject,
    #[text("Delete this project?")] DeleteProjectQ,
    #[text("Deleted")] Deleted,
    #[text("Not deleted")] NotDeleted,
    #[text("Cancel")] CancelIt,
    #[text("Popover")] PopoverStory,
    #[text("Content that opens from a button and stays until you close it.")] PopoverAbout,
    #[text("Filters")] Filters,
    #[text("Only unread")] OnlyUnread,
    #[text("Tooltip")] TooltipStory,
    #[text("A short hint shown while the pointer rests on a control.")] TooltipAbout,
    #[text("Copy link")] CopyLink,
    #[text("Copies the page's address")] CopiesAddress,
    #[text("Hover card")] HoverCardStory,
    #[text("A preview card shown while the pointer rests on a name or a link.")] HoverCardAbout,
    #[text("Ada Lovelace")] AdaLovelace,
    #[text("Wrote the first program, in 1843.")] AdaCard,
    #[text("Sheet")] SheetStory,
    #[text("A panel that slides in from an edge of the window.")] SheetAbout,
    #[text("Show cart")] ShowCart,
    #[text("Your cart")] YourCart,
    #[text("Two items, ready to order.")] TwoItems,
    #[text("Left")] LeftEdge,
    #[text("Right")] RightEdge,
    #[text("Bottom")] BottomEdge,
    #[text("Context menu")] ContextMenuStory,
    #[text("A menu opened by a right-click or a long press on an area.")] ContextMenuAbout,
    #[text("Right-click this card")] RightClickHere,
    #[text("Command palette")] CommandStory,
    #[text("Every command in one searchable list, run from the keyboard.")] CommandAbout,
    #[text("Search commands")] SearchCommands,
    #[text("New file")] NewFile,
    #[text("Open recent")] OpenRecent,
    #[text("Toggle theme")] ToggleTheme,
    #[text("Ran: {0}")] Ran(String),
    #[text("Ran: nothing")] RanNothing,
    #[text("Badge")] BadgeStory,
    #[text("A count or a dot over the corner of an icon or a button.")] BadgeAbout,
    #[text("Inbox")] InboxStr,
    #[text("Add a message")] AddMessage,
    #[text("Separator")] SeparatorStory,
    #[text("A thin line between groups of content, across or down.")] SeparatorAbout,
    #[text("Above the line")] Above,
    #[text("Below the line")] Below,
    #[text("Skeleton")] SkeletonStory,
    #[text("Pulsing blocks in the shape of content that is still loading.")] SkeletonAbout,
    #[text("Ada Lovelace, mathematician")] Loaded,
    #[text("Empty")] EmptyStory,
    #[text("What a list or a page shows when it has nothing yet, and what to do about it.")] EmptyAbout,
    #[text("No messages")] NoMessages,
    #[text("When someone writes to you, it shows here.")] NoMessagesYet,
    #[text("Compose")] Compose,
    #[text("Composing")] Composing,
    #[text("Waiting")] Waiting,
    #[text("Description list")] DescriptionListStory,
    #[text("Labels and their values, in columns: a record's details.")] DescriptionListAbout,
    #[text("Name")] NameLabel,
    #[text("Born")] BornLabel,
    #[text("Known for")] KnownFor,
    #[text("The first program")] FirstProgram,
    #[text("1")] One,
    #[text("2")] Two,
    #[text("3")] Three,
    #[text("Accordion")] AccordionStory,
    #[text("Sections whose headers open and close their content.")] AccordionAbout,
    #[text("Shipping")] ShippingQ,
    #[text("We ship within two working days.")] ShippingA,
    #[text("Returns")] ReturnsQ,
    #[text("Send it back within thirty days.")] ReturnsA,
    #[text("Warranty")] WarrantyQ,
    #[text("Group box")] GroupBoxStory,
    #[text("A titled box around related settings.")] GroupBoxAbout,
    #[text("Connectivity")] Connectivity,
    #[text("Normal")] Normal,
    #[text("Fill")] Fill,
    #[text("Outline")] Outline,
    #[text("Toolbar")] ToolbarStory,
    #[text("A row of tools; arrow keys move between them, and Tab leaves.")] ToolbarAbout,
    #[text("Text style")] TextStyle,
    #[text("Undo")] UndoTool,
    #[text("Pagination")] PaginationStory,
    #[text("Moves between the pages of a long list.")] PaginationAbout,
    #[text("Page {0}")] OnPage(usize),
    #[text("10 pages")] Ten,
    #[text("50 pages")] Fifty,
    #[text("Link")] LinkStory,
    #[text("Words that go somewhere: a page, or an action of the app.")] LinkAbout,
    #[text("Read the docs")] ReadDocs,
    #[text("Opened")] Opened,
    #[text("Not opened")] NotOpened,
    #[text("Menu bar")] MenuBarStory,
    #[text("An app's menus in a row: File, Edit and the rest.")] MenuBarAbout,
    #[text("File")] FileStr,
    #[text("Edit")] EditStr,
    #[text("New")] NewStr,
    #[text("Open")] OpenStr,
    #[text("Redo")] RedoStr,
    #[text("Toggle")] ToggleStory,
    #[text("A button that stays pressed until it is pressed again.")] ToggleAbout,
    #[text("Undone")] UndidIt,
    #[text("Carousel")] CarouselStory,
    #[text("Slides shown one at a time: the arrows, the dots, the arrow keys and a drag move between them.")] CarouselAbout,
    #[text("Places")] Places,
    #[text("Mountains")] Mountains,
    #[text("Lakes")] Lakes,
    #[text("Forests")] Forests,
    #[text("Slide {0}")] OnSlide(usize),
    #[text("Chart")] ChartStory,
    #[text("Bars, lines, areas, a pie, a radar or a flow from rows of data, with a tooltip on hover and a summary for screen readers.")] ChartAbout,
    #[text("Mon")] Mon,
    #[text("Tue")] Tue,
    #[text("Wed")] Wed,
    #[text("Thu")] Thu,
    #[text("Fri")] Fri,
    #[text("Visits")] Visits,
    #[text("Sign-ups")] Signups,
    #[text("Left")] Left,
    #[text("Paid")] Paid,
    #[text("Bars")] Bars,
    #[text("Lines")] Lines,
    #[text("Areas")] Areas,
    #[text("Pie")] Pie,
    #[text("Radar")] Radar,
    #[text("Flow")] Flow,
    #[text("List")] ListStory,
    #[text("Items to choose from, in titled sections, moved through with the arrow keys and searched as you type.")] ListAbout,
    #[text("Produce")] Produce,
    #[text("Fruit")] Fruit,
    #[text("Vegetables")] Vegetables,
    #[text("Apple")] Apple,
    #[text("Banana")] Banana,
    #[text("Cherry")] Cherry,
    #[text("Carrot")] Carrot,
    #[text("Pea")] Pea,
    #[text("Nothing confirmed")] NothingConfirmed,
    #[text("Tree")] TreeStory,
    #[text("Nested items that open and close, chosen with a click or the arrow keys, as a file explorer shows them.")] TreeAbout,
    #[text("Files")] Files,
    #[text("Opened {0}")] OpenedFile(String),
    #[text("Nothing opened")] NothingOpened,
    #[text("Settings")] SettingsStory,
    #[text("Pages of settings in groups, with a search that finds a setting on any page by its name or keywords.")] SettingsAbout,
    #[text("Preferences")] Preferences,
    #[text("General")] General,
    #[text("Sounds")] Sounds,
    #[text("Show a banner when a message arrives.")] NotificationsAbout,
    #[text("Appearance")] Appearance,
    #[text("Theme")] Theme,
    #[text("Dark mode")] DarkMode,
    #[text("night")] Night,
    #[text("Density")] Density,
    #[text("Tight spacing")] TightSpacing,
    #[text("Resizable")] ResizableStory,
    #[text("Panels side by side or stacked, with a handle between them to drag or move with the arrow keys, each within its range.")] ResizableAbout,
    #[text("Navigator")] Navigator,
    #[text("Editor")] Editor,
    #[text("Resized {0} times")] Resizes(usize),
    #[text("Scroll area")] ScrollAreaStory,
    #[text("Content that scrolls in a fixed space, with a thin scrollbar shown while it moves or always.")] ScrollAreaAbout,
    #[text("Line {0}")] LineN(usize),
    #[text("Scrolled {0} px")] ScrolledBy(u32),
    #[text("While scrolling")] WhileScrolling,
    #[text("Always")] Always,
    #[text("Title bar")] TitleBarStory,
    #[text("A window's own title bar: it moves the window, maximizes it on a double press, and draws the window's buttons where the system draws none.")] TitleBarAbout,
    #[text("Status bar")] StatusBarStory,
    #[text("A bar at the foot of a window with items at its start and end.")] StatusBarAbout,
    #[text("Ready")] Ready,
    #[text("Ln {0}, Col {1}")] LineCol(u32, u32),
    #[text("Encoding")] Encoding,
    #[text("UTF-8")] Utf8,
    #[text("UTF-16")] Utf16,
    #[text("Header")] HeaderStory,
    #[text("A page's top bar: something at its start, a title, and actions at its end.")] HeaderAbout,
    #[text("Back")] Back,
    #[text("Went back")] WentBack,
    #[text("Component tests")] ComponentTests,
    #[text("craft_ui's own tests of this component, run here in the page. Open one to step through what it did, the window as each action left it, and what it checked.")] ComponentTestsAbout,
    #[text("{0} checks · {1}")] ChecksIn(usize, String),
    #[text("Markdown")] MarkdownStory,
    #[text("No link opened yet")] NoLinkYet,
    #[text("A Markdown document shown as text: CommonMark with tables, task lists, strikethrough, footnotes and GitHub's alerts. Headings, lists and tables are what they are to assistive technology, links are reached by Tab and report their address, code is in its language's colors, images the app has are pictures, a document streaming in rebuilds only the blocks that changed and shows the marks it ends in closed, and its text can be selected across blocks.")] MarkdownAbout,
    #[text("# Release notes\n\nVersion **2.0** brings *faster* layout and ~~some~~ no flicker.\n\n[Read the guide](https://example.com/guide)\n\n![A gradient from blue to violet](gradient.png)\n\n## What is new\n\n- Markdown, with `inline code` and links\n- Tables and task lists\n  - nested lists too\n\n* [x] Write the parser\n* [ ] Color the syntax\n\n> Quotes, set off by a rule.\n\n> [!NOTE]\n> Alerts are quotes with a kind.\n\n> [!WARNING]\n> Old themes need a new token.\n\n> [!CAUTION]\n> Back up before you upgrade.\n\nThe parser follows the spec[^spec], and ~one tilde~ strikes too.\n\n[^spec]: CommonMark 0.31, with GitHub's extensions.\n\n| Part | Size |\n|:--|--:|\n| Parser | 600 lines |\n| View | 200 lines |\n\n---\n\n```rust\nlet doc = Markdown::new(source);\n```")] MarkdownSample,
    #[text("Code editor")] CodeEditorStory,
    #[text("Snippet")] Snippet,
    #[text("A text field for code: its words in a language's colors, each line numbered and not wrapped, the caret's line marked, and a status line with the caret's line and column, what is selected, and the language. Editing is the kit's text field's: keys, pointer, undo, the clipboard and input methods.")] CodeEditorAbout,
    #[text("Rust")] LangRust,
    #[text("Python")] LangPython,
    #[text("JSON")] LangJson,
    #[text("Plain text")] LangPlain,
    #[text("no rows")] ArgEmpty,
    #[text("Language")] ArgLanguage,
    #[text("Markdown")] ArgSource,
    #[text("scrollbar")] ArgScrollbar,
    #[text("looping")] ArgLooping,
    #[text("pages")] ArgPages,
    #[text("compact")] ArgCompact,
    #[text("variant")] ArgGroupVariant,
    #[text("several open")] ArgMultiple,
    #[text("columns")] ArgColumns,
    #[text("bordered")] ArgBordered,
    #[text("dashed")] ArgDashed,
    #[text("dot")] ArgDot,
    #[text("edge")] ArgSheetEdge,
    #[text("danger")] ArgDanger,
    #[text("centered")] ArgCentered,
    #[text("range")] ArgRange,
    #[text("clock")] ArgCycle,
    #[text("precision")] ArgPrecision,
    #[text("masked")] ArgMasked,
    #[text("length")] ArgLength,
    #[text("decimals")] ArgDigits,
    #[text("clearable")] ArgClearable,
    #[text("searchable")] ArgSearchable,
    #[text("close partial marks")] ArgClosePartial,
    #[text("cut mid-way")] ArgCut,
    #[text("wrap")] ArgWrap,
    #[text("Tab types a tab")] ArgTabTypes,
    #[text("rows")] ArgRows,
    #[text("control scale")] ArgScale,
    #[text("Selected: {0}")] SelectedText(String),
    #[text("Nothing selected")] NothingSelected,
    #[text("Showing {0}, turned {1} times")] MonthShown(String, usize),
    #[text("Today")] TodayButton,
    #[text("Best for")] BestForCol,
    #[text("Navigator {0} px wide")] NavigatorWidth(u32),
    #[text("Lines {0} to {1} of {2}")] LinesShown(usize, usize, usize),
    #[text("4 rows")] FourRows,
    #[text("9 rows")] NineRows,
    #[text("Select the title")] SelectTitle,
    #[text("Braille counter")] BrailleCounter,
    #[text("Kit")] KitScale,
    #[text("Roomy")] RoomyScale,
}

use StoryMsg as M;

impl Story {
    pub fn group(self) -> Group { self.spec().group }
    pub fn title(self) -> StoryMsg { self.spec().title.clone() }
    /// Its name, which is its test suite's (`Toggle group`).
    pub fn name(self) -> &'static str { self.spec().name }
    /// The story whose suite is `name`.
    pub fn named(name: &str) -> Option<Story> { Story::ALL.iter().copied().find(|s| s.name() == name) }
    /// What the explorer's search matches.
    pub fn key(self) -> &'static str { self.spec().key }
    pub fn icon(self) -> IconName { self.spec().icon }
    fn about(self) -> StoryMsg { self.spec().about.clone() }
}

/// A story, as one of the files beside this one defines it.
struct Spec {
    group: Group,
    title: StoryMsg,
    /// Its name in English: its test suite's.
    name: &'static str,
    /// What the explorer's search matches.
    key: &'static str,
    icon: IconName,
    about: StoryMsg,
    /// The canvas, its controls and its code.
    parts: for<'b> fn(&mut rx::Ui<'b>) -> Parts<'b>,
    /// Its tests, each from the story as it opens.
    cases: &'static [Case],
}

/// One test of a story: its name (unique in the story) and its steps.
struct Case {
    name: &'static str,
    steps: fn() -> Vec<ScriptStep>,
}

/// The ids this file names. In a story's canvas: `Subject`, the component;
/// `Value`, what it reports; `Count`, a second thing it reports; `Control`, one control inside the component a
/// test acts on where its name would match more than it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ids { Stage, Panel, Width, CodeBlock, Subject, ControlsTab, CodeTab, RunAll, Run(u8), Case(u8), Step(u8, u8), Shot, Value, Count, Control, Unit(u16), UnitRun(u16), UnitRunAll, UnitStep(u16, u16), UnitCode }

impl Names<kind::Id> for Ids {}

/// A story's argument: what its control is labelled, and the control's id
/// (`click:#Arg::Label`), so a test finds it whatever else the page holds.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Arg { Label, Variant, Size, Icon, Loading, Style, Checked, Mixed, Value, Step, Stars, Placeholder, Title, Name, Keys, Vertical, Description, Footer, Ratio, Choose, Kind, Tone, Text, Truncate, Contain, Unmatched, Disabled, Dismissible, Combo, Bold, Paused, Required, Separator, Beside, Error, ReadOnly, Affixes, ShowValue, Indicator, Position, Action, Destructive, FirstDay, Edge, Checkboxes, Empty, Language, Source, Scrollbar, Looping, Pages, Compact, GroupVariant, Multiple, Columns, Bordered, Dashed, Dot, SheetEdge, Danger, Centered, Range, Cycle, Precision, Masked, Length, Digits, Clearable, Searchable, Multiline, ClosePartial, Cut, Wrap, TabTypes, Rows, Scale }

impl Names<kind::Id> for Arg {}

impl Arg {
    fn label(self) -> StoryMsg {
        match self {
            Arg::Label => M::ArgLabel, Arg::Variant => M::ArgVariant, Arg::Size => M::ArgSize, Arg::Icon => M::ArgIcon, Arg::Loading => M::ArgLoading,
            Arg::Style => M::ArgStyle, Arg::Checked => M::ArgChecked, Arg::Mixed => M::ArgMixed, Arg::Value => M::ArgValue, Arg::Step => M::ArgStep,
            Arg::Stars => M::ArgStars, Arg::Placeholder => M::ArgPlaceholder, Arg::Title => M::ArgTitle, Arg::Name => M::ArgName, Arg::Keys => M::ArgKeys,
            Arg::Vertical => M::ArgVertical, Arg::Description => M::ArgDescription, Arg::Footer => M::ArgFooter, Arg::Ratio => M::ArgRatio,
            Arg::Choose => M::ArgChoose, Arg::Kind => M::ArgKind, Arg::Tone => M::ArgTone, Arg::Text => M::ArgText, Arg::Truncate => M::ArgTruncate,
            Arg::Contain => M::ArgContain, Arg::Unmatched => M::ArgUnmatched, Arg::Disabled => M::ArgDisabled,
            Arg::Dismissible => M::ArgDismissible, Arg::Combo => M::ArgCombo, Arg::Bold => M::ArgBold, Arg::Paused => M::ArgPaused,
            Arg::Required => M::ArgRequired, Arg::Separator => M::ArgSeparator,
            Arg::Beside => M::ArgBeside, Arg::Error => M::ArgError, Arg::ReadOnly => M::ArgReadOnly, Arg::Affixes => M::ArgAffixes, Arg::Multiline => M::ArgMultiline,
            Arg::ShowValue => M::ArgShowValue, Arg::Indicator => M::ArgIndicator,
            Arg::Position => M::ArgPosition, Arg::Action => M::ArgAction, Arg::Destructive => M::ArgDestructive, Arg::FirstDay => M::ArgFirstDay,
            Arg::Edge => M::ArgEdge, Arg::Checkboxes => M::ArgCheckboxes, Arg::Empty => M::ArgEmpty, Arg::Language => M::ArgLanguage, Arg::Source => M::ArgSource, Arg::Scrollbar => M::ArgScrollbar, Arg::Looping => M::ArgLooping, Arg::Pages => M::ArgPages, Arg::Compact => M::ArgCompact, Arg::GroupVariant => M::ArgGroupVariant, Arg::Multiple => M::ArgMultiple, Arg::Columns => M::ArgColumns, Arg::Bordered => M::ArgBordered, Arg::Dashed => M::ArgDashed, Arg::Dot => M::ArgDot, Arg::SheetEdge => M::ArgSheetEdge, Arg::Danger => M::ArgDanger, Arg::Centered => M::ArgCentered, Arg::Range => M::ArgRange, Arg::Cycle => M::ArgCycle, Arg::Precision => M::ArgPrecision, Arg::Masked => M::ArgMasked, Arg::Length => M::ArgLength, Arg::Digits => M::ArgDigits, Arg::Clearable => M::ArgClearable, Arg::Searchable => M::ArgSearchable,
            Arg::ClosePartial => M::ArgClosePartial, Arg::Cut => M::ArgCut, Arg::Wrap => M::ArgWrap, Arg::TabTypes => M::ArgTabTypes, Arg::Rows => M::ArgRows, Arg::Scale => M::ArgScale,
        }
    }
}

/// A story's parts: the component, its controls (each with its argument),
/// and the code that builds it now.
struct Parts<'b> {
    canvas: rx::View<'b>,
    controls: Vec<(Arg, rx::View<'b>)>,
    code: rx::Derived<'b, String>,
}

/// The component built by `build` from the arguments `args` reads, built
/// again whenever they change.
fn live<'b, A: Ord + Clone + 'static>(args: impl Fn(&rx::Ctx<'b>) -> A + 'b, build: impl for<'a, 'c> Fn(&'a mut rx::Sub<'c, 'b>, A) -> rx::View<'c> + 'b) -> rx::View<'b> {
    rx::for_each(move |cx| [args(cx)]).key(|a: &A| a.clone()).row(move |rx::Row { cx, item, .. }| {
        let a = cx.untracked(item).clone();
        build(cx, a)
    })
}

/// A choice among `options`, as pills, going on to more lines on a
/// narrow screen.
fn choice<'b>(value: rx::Input<'b, u8>, arg: Arg, options: &[StoryMsg]) -> (Arg, rx::View<'b>) {
    let mut tabs = rx::components::TabBar::new(value).pill().wrap().id(arg);
    for (i, option) in options.iter().enumerate() { tabs = tabs.tab(i as u8, option.clone()); }
    (arg, tabs.into())
}

fn text_arg<'b>(value: rx::Input<'b, String>, arg: Arg) -> (Arg, rx::View<'b>) {
    (arg, rx::components::TextInput::new(value).label(arg.label()).id(arg).into())
}

fn bool_arg<'b>(value: rx::Input<'b, bool>, arg: Arg) -> (Arg, rx::View<'b>) {
    (arg, rx::components::Switch::new(value).accessibility_label(arg.label()).id(arg).into())
}

fn quoted(s: &str) -> String { format!("{s:?}") }


/// A story's page: where it is, its title and what it is for, the stage
/// with the component, and the panel of its controls and code.
pub fn view<'b>(cx: &mut rx::Ui<'b>, story: Story, narrow: rx::Derived<'b, bool>, themes: crate::themes::Themes<'b>) -> rx::View<'b> {
    use rx::components::TabBar;
    let Parts { canvas, controls, code } = (story.spec().parts)(cx);
    // The stage's width: the page's, or a phone's.
    let width = cx.input(0u8);
    let panel = cx.input(0u8);
    let stage = rx::div().id(Ids::Stage)
        .rounded_2xl().border_1().border_color(Sides::ALL, colors().border).overflow_hidden().shadow_sm()
        .bg(colors().background)
        .child(rx::row().items_center().justify_between().gap_2().px_4().py_2().border_b_1().border_color(Sides::ALL, colors().border).bg(colors().muted)
            .child(rx::row().items_center().gap_2().text_xs().font_semibold().text_color(colors().muted_foreground)
                .child(rx::div().size_2p5().rounded_full().bg(rgb(0xf87171)))
                .child(rx::div().size_2p5().rounded_full().bg(rgb(0xfbbf24)))
                .child(rx::div().size_2p5().rounded_full().bg(rgb(0x34d399)))
                .child(rx::div().pl_2().child(rx::label(M::Canvas))))
            .child(rx::div().style_with(move |cx, s| if cx[narrow] { s.hidden() } else { s })
                .child(TabBar::new(width).id(Ids::Width).segmented().icon_tab(0u8, IconName::Maximize, M::FullWidth).icon_tab(1, IconName::Minimize, M::Phone))))
        // The canvas is in the components' theme; the rest, the storybook's.
        .child(themes.components(move |_| rx::row().justify_center().px_6().py_12().min_h(px(240.0))
            .bg(colors().muted)
            .child(rx::row().w_full().items_center().justify_center().p_6().rounded_xl().bg(colors().background).text_color(colors().foreground).shadow_md()
                .style_with(move |cx, s| if cx[width] == 1 && !cx[narrow] { s.max_w(px(375.0)) } else { s })
                .child(canvas))));
    let mut rows = rx::div();
    for (i, (arg, control)) in controls.into_iter().enumerate() {
        rows = rows.child(rx::row().items_center().gap_4().flex_wrap().py_3().px_4()
            .style_with(move |_, s| if i > 0 { s.border_t_1().border_color(Sides::ALL, colors().border) } else { s })
            .child(rx::div().w(px(110.0)).text_sm().font_mono().text_color(colors().muted_foreground).child(rx::label(arg.label())).flex_shrink_0())
            .child(rx::div().min_w(px(180.0)).child(control).flex_1()));
    }
    let code_block = env::provide(env::Theme, Theme::dark().into(), move |_| rx::div().id(Ids::CodeBlock).p_4().bg(rgb(0x0f172a)).text_color(rgb(0xe2e8f0)).font_mono().text_sm()
        .child(rx::text(move |cx| Text::data(cx[code].clone()))));
    let addons = rx::div().id(Ids::Panel).rounded_2xl().border_1().border_color(Sides::ALL, colors().border).overflow_hidden().bg(colors().background).shadow_sm()
        .child(rx::div().px_2().pt_1().border_b_1().border_color(Sides::ALL, colors().border)
            .child(TabBar::new(panel).tab(0u8, M::Controls).tab_id(Ids::ControlsTab).tab(1, M::Code).tab_id(Ids::CodeTab)))
        .child(rx::div().style_with(move |cx, s| if cx[panel] == 0 { s } else { s.hidden() }).child(rows))
        .child(rx::div().style_with(move |cx, s| if cx[panel] == 1 { s } else { s.hidden() }).child(code_block));
    let test = rx::div().rounded_2xl().border_1().border_color(Sides::ALL, colors().border).overflow_hidden().bg(colors().background).shadow_sm()
        .child(rx::div().px_4().py_3().border_b_1().border_color(Sides::ALL, colors().border).text_sm().font_semibold().child(rx::label(M::Test)))
        .child(test_panel(story));
    // craft_ui's own tests of the component, where it has some.
    let unit = rx::div().rounded_2xl().border_1().border_color(Sides::ALL, colors().border).overflow_hidden().bg(colors().background).shadow_sm()
        .style_with(move |_, s| if unit::of(story).is_empty() { s.hidden() } else { s })
        .child(rx::div().px_4().py_3().border_b_1().border_color(Sides::ALL, colors().border).text_sm().font_semibold().child(rx::label(M::ComponentTests)))
        .child(unit::card(story));
    rx::div().gap_5()
        .child(rx::div().gap_2()
            .child(rx::row().items_center().gap_1p5().text_xs().font_semibold().tracking_wide().text_color(colors().muted_foreground)
                .child(rx::label(M::Components))
                .child(rx::icon(IconName::ChevronRight).size(Axes::BOTH, px(12.0)))
                .child(rx::label(story.group().title())))
            .child(rx::row().items_center().gap_3()
                .child(rx::row().size_10().rounded_xl().items_center().justify_center().bg(linear_gradient(135.0, rgb(0x6366f1), rgb(0xec4899))).shadow_md()
                    .child(rx::icon(story.icon()).size(Axes::BOTH, px(20.0)).text_color(rgb(0xffffff))))
                .child(rx::div().text_3xl().font_extrabold().tracking_tight().child(rx::label(story.title()))))
            .child(rx::div().text_base().text_color(colors().muted_foreground).child(rx::label(story.about()))))
        .child(stage)
        .child(addons)
        .child(test)
        .child(unit)
        .into()
}

/// A story's tests, each a script in the story's suite (its name): the
/// suite runs them (`tests/stories.rs`), and the Test card plays them live,
/// the window following each step (`craft_ui::script::follow`).
pub fn scripts(story: Story) -> Vec<Script> {
    story.spec().cases.iter().map(|case| Script::new(case.name, (case.steps)()).in_suite(story.name())).collect()
}

/// Every story's tests, in the explorer's order: what Run all plays, and
/// what the script protocol lists (`tests.list`).
pub fn all_scripts() -> Vec<Script> { Story::ALL.iter().copied().flat_map(scripts).collect() }

/// A step that acts on the canvas: an input in the harness's text form,
/// and what it does in words.
fn s(input: &'static str, say: &'static str) -> ScriptStep { ScriptStep::new(input, say) }

/// A step that only looks.
fn see(say: &'static str) -> ScriptStep { ScriptStep::see(say) }

/// Opens the code, checks that it says each of `says`, and goes back to
/// the controls: the end of a test that changed an argument.
fn code_says(says: &[&'static str]) -> Vec<ScriptStep> {
    let mut open = s("click:#Ids::CodeTab", "Open the code");
    for say in says { open = open.check(C::contains("#Ids::CodeBlock", say)); }
    alloc::vec![open, s("click:#Ids::ControlsTab", "Back to the controls").check(C::selected("#Ids::ControlsTab"))]
}

/// How a test went: live while it plays, else as the last run left it.
fn outcome<'b>(cx: &rx::Ctx<'b>, suite: &'static str, name: &'static str) -> Outcome {
    if let Some(p) = env::get(cx, Playing).filter(|p| p.suite == suite && p.name == name) {
        if !p.done { return Outcome::Running; }
    }
    ran(cx, suite, name).map(|r| r.outcome).unwrap_or(Outcome::Waiting)
}

/// The last run's record of a test, if it was in it.
fn ran<'b>(cx: &rx::Ctx<'b>, suite: &'static str, name: &'static str) -> Option<script::Ran> {
    env::get(cx, Results).into_iter().find(|r| r.suite == suite && r.name == name)
}

/// How a story's tests went in the last run, as the explorer marks it:
/// `Running` while one plays, `Failed` if any failed, `Passed` if all
/// ran and passed, else `Waiting` (none ran).
pub fn status<'b>(cx: &rx::Ctx<'b>, story: Story) -> Outcome {
    let suite = story.name();
    if env::get(cx, Playing).is_some_and(|p| p.suite == suite && !p.done) { return Outcome::Running; }
    let ran: Vec<Outcome> = env::get(cx, Results).into_iter().filter(|r| r.suite == suite).map(|r| r.outcome).collect();
    if let Some(why) = ran.iter().find_map(|o| match o { Outcome::Failed(why) => Some(why.clone()), _ => None }) { return Outcome::Failed(why); }
    if !ran.is_empty() && ran.iter().all(|o| *o == Outcome::Passed) { return Outcome::Passed; }
    if ran.iter().any(|o| *o == Outcome::Running) { return Outcome::Running; }
    Outcome::Waiting
}

/// A step's or a test's mark: its number while waiting, ✓ or ✗.
pub fn mark<'b>(label: String, outcome: impl Fn(&rx::Ctx<'b>) -> Outcome + Copy + 'b) -> rx::Element<'b> {
    rx::div().size_5().rounded_full().items_center().justify_center().text_xs().font_semibold().flex_shrink_0()
        .style_with(move |cx, s| match outcome(cx) {
            Outcome::Passed => s.bg(rgb(0x15803d)).text_color(rgb(0xffffff)),
            Outcome::Failed(_) => s.bg(rgb(0xdc2626)).text_color(rgb(0xffffff)),
            Outcome::Running => s.bg(colors().primary).text_color(colors().primary_foreground),
            Outcome::Waiting => s.bg(colors().muted).text_color(colors().muted_foreground),
        })
        .child(rx::text(move |cx| Text::data(match outcome(cx) { Outcome::Passed => "✓".into(), Outcome::Failed(_) => "✗".into(), _ => label.clone() })))
}

/// A duration as a test runner says it: `850 ms`, `2.4 s`.
pub fn duration(ms: f64) -> String {
    if ms < 1000.0 { format!("{} ms", ms as u32) } else { format!("{:.1} s", ms / 1000.0) }
}

/// What a step does, as an action list shows it: its input, then each
/// check (`expect #Ids::Count has text "1"`).
fn action(step: &ScriptStep) -> String {
    let mut lines: Vec<String> = step.input.map(|i| i.replacen(':', " ", 1)).into_iter().collect();
    lines.extend(step.checks.iter().map(|c| format!("expect {c}")));
    lines.join("\n")
}

/// How step `i` of a test went: live while it plays, else as the last run
/// left it (the steps it took passed but its last, which went as the test
/// did).
fn step_outcome(cx: &rx::Ctx<'_>, suite: &'static str, name: &'static str, i: usize) -> Outcome {
    match env::get(cx, Playing).filter(|p| p.suite == suite && p.name == name) {
        Some(p) => p.steps[i].1.clone(),
        None => match ran(cx, suite, name) {
            Some(r) if i < r.shots.len() => if i + 1 == r.shots.len() { r.outcome } else { Outcome::Passed },
            _ => Outcome::Waiting,
        },
    }
}

/// The picture step `i` of a test left, if the last run took it.
fn shot(cx: &rx::Ctx<'_>, suite: &'static str, name: &'static str, i: usize) -> Option<script::Shot> {
    ran(cx, suite, name).and_then(|r| r.shots.get(i).cloned())
}

/// The Test card: Run all, then each test with its own Run, its outcome
/// and time, and its steps, each marked as it goes with what it does and
/// checks. A step that ran opens the canvas as it left it.
fn test_panel<'b>(story: Story) -> rx::View<'b> {
    rx::view(move |cx| test_card(cx, story))
}

fn test_card<'b>(cx: &mut rx::Ui<'b>, story: Story) -> rx::Element<'b> {
    use rx::components::Button;
    let suite = story.name();
    let all = scripts(story);
    // The step whose picture shows: (test, step).
    let shown = cx.input(None::<(u8, u8)>);
    let mut list = rx::div().gap_3();
    for (n, script) in all.iter().enumerate() {
        let name = script.name;
        let mut steps = rx::div().gap_0p5();
        for (i, st) in script.steps.iter().enumerate() {
            let say = st.say;
            let here = (n as u8, i as u8);
            steps = steps.child(rx::button().id(Ids::Step(here.0, here.1)).role(craft_ui::a11y::Role::Button).focusable()
                .aria_label(Text::data(format!("{}. {say}", i + 1)))
                .flex_row().items_start().gap_3().px_2().py_1p5().rounded_md().text_left()
                .style_with(move |cx, s| {
                    let s = match step_outcome(cx, suite, name, i) { Outcome::Running => s.bg(colors().accent), _ if cx[shown] == Some(here) => s.bg(colors().muted), _ => s };
                    if shot(cx, suite, name, i).is_some() { s.cursor_pointer() } else { s }
                })
                .when(State::Hover, |s| s.bg(colors().muted))
                .on(Click, move |cx, _| if shot(cx, suite, name, i).is_some() { cx[shown] = if cx[shown] == Some(here) { None } else { Some(here) } })
                .child(mark(format!("{}", i + 1), move |cx| step_outcome(cx, suite, name, i)))
                .child(rx::div().gap_0p5().min_w_0().flex_1()
                    .child(rx::div().text_sm().child(rx::label(Text::data(say))))
                    .child(rx::div().text_xs().font_mono().text_color(colors().muted_foreground).child(rx::label(Text::data(action(st)))))
                    .child(rx::div().text_xs().text_color(rgb(0xef4444))
                        .style_with(move |cx, s| if matches!(step_outcome(cx, suite, name, i), Outcome::Failed(_)) { s } else { s.hidden() })
                        .child(rx::text(move |cx| match step_outcome(cx, suite, name, i) { Outcome::Failed(why) => Text::data(why), _ => Text::default() })))));
        }
        // The picture of this test's step that is shown, if one is.
        let picture = rx::show(move |cx| cx[shown].filter(|(t, _)| *t == n as u8).map(|(_, i)| i))
            .then(move |rx::Row { item, .. }| shot_view(suite, name, item).into());
        let one = script.clone();
        list = list.child(rx::div().id(Ids::Case(n as u8)).gap_1().rounded_lg().border_1().border_color(Sides::ALL, colors().border).p_2()
            .style_with(move |cx, s| match outcome(cx, suite, name) { Outcome::Failed(_) => s.border_color(Sides::ALL, rgb(0xef4444)), _ => s })
            .child(rx::row().items_center().gap_3().px_1()
                .child(mark(String::from("·"), move |cx| outcome(cx, suite, name)))
                .child(rx::div().text_sm().font_semibold().min_w_0().flex_1().child(rx::label(Text::data(name))))
                .child(rx::div().text_xs().text_color(colors().muted_foreground).child(rx::text(move |cx| match (outcome(cx, suite, name), ran(cx, suite, name)) {
                    (Outcome::Passed | Outcome::Failed(_), Some(r)) => Text::data(duration(r.ms)),
                    _ => Text::default(),
                })))
                .child(Button::new(M::Run).ghost().with_size(craft_ui::components::Size::Small).icon(IconName::Play).id(Ids::Run(n as u8))
                    .on_click(move |_| script::play(one.clone()))))
            .child(steps)
            .child(picture));
    }
    let count = all.len();
    rx::div().p_4().gap_4()
        .child(rx::row().items_center().justify_between().gap_4().flex_wrap()
            .child(rx::div().text_sm().text_color(colors().muted_foreground).min_w(px(200.0)).max_w(px(560.0)).flex_1().child(rx::label(M::TestAbout)))
            .child(rx::row().items_center().gap_3()
                .child(rx::div().text_sm().font_semibold().child(rx::text(move |cx| {
                    let ran: Vec<Outcome> = all_names(story).map(|n| outcome(cx, suite, n)).collect();
                    let passed = ran.iter().filter(|o| **o == Outcome::Passed).count();
                    if ran.iter().any(|o| matches!(o, Outcome::Passed | Outcome::Failed(_))) { Text::from(M::PassedOf(passed, count)) } else { Text::from(M::Tests(count)) }
                })))
                .child(Button::new(M::RunAll).primary().icon(IconName::Play).id(Ids::RunAll).on_click(move |_| script::play_all(scripts(story))))))
        .child(list)
}

/// The canvas as step `step` of test `name` left it, drawn again at the
/// card's width: what a person steps back through.
fn shot_view<'c>(suite: &'static str, name: &'static str, step: rx::Input<'c, u8>) -> rx::Element<'c> {
    rx::div().gap_2().mt_1().p_2().rounded_md().bg(colors().muted)
        .child(rx::row().items_center().gap_2()
            .child(rx::icon(IconName::Image).size(Axes::BOTH, px(14.0)).text_color(colors().muted_foreground))
            .child(rx::div().text_xs().font_semibold().flex_1().child(rx::text(move |cx| Text::from(M::AfterStep(cx[step] as usize + 1)))))
            .child(rx::div().text_xs().text_color(colors().muted_foreground).child(rx::label(M::ShotHint))))
        .child(rx::div().id(Ids::Shot).w_full().overflow_hidden().rounded_md().border_1().border_color(Sides::ALL, colors().border)
            .role(craft_ui::a11y::Role::Image)
            .aria_label_with(move |cx| Text::from(M::AfterStep(cx[step] as usize + 1)))
            .style_with(move |cx, s| match shot(cx, suite, name, cx[step] as usize) { Some(shot) => s.aspect_ratio(shot.size.0 / shot.size.1.max(1.0)), None => s.h(px(0.0)) })
            .paint(move |cx, canvas, bounds| if let Some(shot) = shot(cx, suite, name, cx[step] as usize) {
                canvas.rect(bounds.x, bounds.y, bounds.width, bounds.height).fill(shot.background);
                canvas.scene(shot.scene.clone(), bounds.x, bounds.y, bounds.width / shot.size.0.max(1.0));
            }))
}

/// The names of `story`'s tests.
fn all_names(story: Story) -> impl Iterator<Item = &'static str> { story.spec().cases.iter().map(|c| c.name) }
