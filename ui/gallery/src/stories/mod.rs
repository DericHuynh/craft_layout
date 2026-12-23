//! The component stories, as Storybook shows them: each component alone on
//! a stage, its arguments as live controls under it, and code
//! summarizing the current configuration. Source code shows a standalone
//! starter compiled and mounted by the gallery tests. A story uses `dynamic`
//! to rebuild when its structural arguments change.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::icons::{self, GalleryIcon};
use craft_ui::components::*;
use craft_ui::prelude::*;
use craft_ui::rx;

include!(concat!(env!("OUT_DIR"), "/starters.rs"));

mod actions;
mod display;
mod inputs;
mod layout;
mod navigation;
mod overlays;

/// Message types for the individual story examples, available to translations and scripts.
pub mod story_messages {
    pub use super::actions::{FormatSummary, SearchMenuMsg, MenuDialogMsg, VirtualMenuMsg, DropZoneMsg};
    pub use super::inputs::{SliderSample, ComboboxSample, CalendarSample, NumberSample, TimeLocaleMsg, ZonedDateCopy, ListboxMsg, GridListMsg};
    pub use super::display::{Announcement, TableSample, FileKind};
    pub use super::layout::ToolbarExample;
    pub use super::navigation::WizardMessage;
    pub use super::overlays::{DialogCopy, FocusCopy, SheetExample};
}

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
    Button => actions::BUTTON, Shortcuts => actions::SHORTCUTS, Tabs => actions::TABS, ToggleGroup => actions::TOGGLE_GROUP, Menu => actions::MENU, Toggle => actions::TOGGLE, Clipboard => actions::CLIPBOARD, DropZone => actions::DROP_ZONE,
    Switch => inputs::SWITCH, Checkbox => inputs::CHECKBOX, Slider => inputs::SLIDER, Rating => inputs::RATING, TextField => inputs::TEXT_FIELD, Combobox => inputs::COMBOBOX,
    Label => inputs::LABEL, Field => inputs::FIELD, RadioGroup => inputs::RADIO_GROUP, Fieldset => inputs::FIELDSET, Form => inputs::FORM, Calendar => inputs::CALENDAR,
    SearchField => inputs::SEARCH_FIELD, TokenField => inputs::TOKEN_FIELD, Select => inputs::SELECT, NumberInput => inputs::NUMBER_INPUT, OtpInput => inputs::OTP_INPUT, TimeField => inputs::TIME_FIELD, DateField => inputs::DATE_FIELD, DatePicker => inputs::DATE_PICKER, ColorPicker => inputs::COLOR_PICKER, List => inputs::LIST, Listbox => inputs::LISTBOX, GridList => inputs::GRID_LIST, CodeEditor => inputs::CODE_EDITOR,
    DiffView => display::DIFF_VIEW,
    Tag => display::TAG, TagGroup => display::TAG_GROUP, Progress => display::PROGRESS, Spinner => display::SPINNER, Alert => display::ALERT, Avatar => display::AVATAR, Kbd => display::KBD, Typography => display::TYPOGRAPHY, Toast => display::TOAST, LiveAnnouncer => display::LIVE_ANNOUNCER, Table => display::TABLE,
    Badge => display::BADGE, Separator => display::SEPARATOR, Skeleton => display::SKELETON, Empty => display::EMPTY, DescriptionList => display::DESCRIPTION_LIST, Carousel => display::CAROUSEL, Chart => display::CHART, Markdown => display::MARKDOWN,
    Card => layout::CARD, AspectRatio => layout::ASPECT_RATIO, Collapsible => layout::COLLAPSIBLE, ControlSizes => layout::CONTROL_SIZES, Accordion => layout::ACCORDION, GroupBox => layout::GROUP_BOX, Toolbar => layout::TOOLBAR, Resizable => layout::RESIZABLE, ScrollArea => layout::SCROLL_AREA, TitleBar => layout::TITLE_BAR, StatusBar => layout::STATUS_BAR, Header => layout::HEADER, FocusGroup => layout::FOCUS_GROUP,
    Stepper => navigation::STEPPER, Breadcrumb => navigation::BREADCRUMB, Sidebar => navigation::SIDEBAR, Pagination => navigation::PAGINATION, Link => navigation::LINK, MenuBar => navigation::MENU_BAR, Tree => navigation::TREE, Settings => navigation::SETTINGS, Landmarks => navigation::LANDMARKS,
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
    #[text("Text input")] TextInputStory,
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
    #[text("Boxes")] BoxesInOrder,
    #[text("A notebook and a pen in one, a lamp in the other.")] BoxesBody,
    #[text("Copy order number")] CopyOrderNumber,
    #[text("Order number copied {0} times")] CopiedTimes(u64),
    #[text("By mail")] ReturnsByMail,
    #[text("Print the label and drop the box at any post office.")] ByMailA,
    #[text("In a store")] ReturnsInStore,
    #[text("Bring it to any of our stores with the receipt.")] InStoreA,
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
    #[text("How much of a task is done, or a measurement within a known range.")] ProgressAbout,
    #[text("Meter")] Meter,
    #[text("0–100")] RangeDefault,
    #[text("20–60")] RangeCustom,
    #[text("0–0")] RangeZero,
    #[text("20–20")] RangeEqual,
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
    #[text("This example has no adjustable properties.")] NoAdjustableProperties,
    #[text("Code")] Code,
    #[text("Tests")] Test,
    #[text("{0} laid out")] LaidOut(u64),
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
    #[text("Summary")] SummaryTab,
    #[text("Details")] DetailsTab,
    #[text("Activity log")] ActivityPanel,
    #[text("Settings for this workspace")] SettingsTabHint,
    #[text("Pick a fruit")] PickFruit,
    #[text("Pick a vegetable")] PickVegetable,
    #[text("Minimum volume")] MinVolume,
    #[text("Middle volume")] MidVolume,
    #[text("Maximum volume")] MaxVolume,
    #[text("One thumb")] OneThumb,
    #[text("Two thumbs")] TwoThumbs,
    #[text("Three thumbs")] ThreeThumbs,
    #[text("Stack at 25")] StackLow,
    #[text("Stack at 75")] StackHigh,
    #[text("All tabs enabled")] AllTabsEnabled,
    #[text("First tab disabled")] FirstTabDisabled,
    #[text("All tabs disabled")] AllTabsDisabled,
    #[text("tab availability")] ArgTabAvailability,
    #[text("tabs are links")] ArgLinkedTabs,
    #[text("panels")] ArgPanels,
    #[text("Activity")] Activity,
    #[text("Settings")] SettingsTab,
    #[text("Cart")] Cart,
    #[text("Shipping")] Shipping,
    #[text("Payment")] Payment,
    #[text("Done")] DoneStep,
    #[text("Wi-Fi")] Wifi,
    #[text("I agree to the terms")] Agree,
    #[text("Save changes")] SaveChanges,
    #[text("Untitled")] Untitled,
    #[text("Beta")] Beta,
    #[text("Heads up")] HeadsUp,
    #[text("Site")] Site,
    #[text("The quick brown fox jumps over the lazy dog")] Pangram,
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
    #[text("Clipboard")] ClipboardStory,
    #[text("Copy, cut, and paste text through a focused control.")] ClipboardAbout,
    #[text("Clipboard item")] ClipboardItem,
    #[text("Other control")] ClipboardOther,
    #[text("Cuts: {0}")] ClipboardCuts(usize),
    #[text("Drop zone")] DropZoneStory,
    #[text("Drop files or text by pointer or keyboard, or paste text into the focused target.")] DropZoneAbout,
    #[text("Notes")] DropSource,
    #[text("Drag this note")] DropNote,
    #[text("Drop notes here")] DropNotesHere,
    #[text("Import notes")] DropImport,
    #[text("Use sample")] DropUseSample,
    #[text("Nothing dropped")] DropNothing,
    #[text("Copied")] DropCopied,
    #[text("Moved")] DropMoved,
    #[text("Canceled")] DropCanceled,
    #[text("Linked")] DropLinked,
    #[text("Choose from the offer")] DropDefaultOperation,
    #[text("Request copy")] DropCopyOperation,
    #[text("Request move")] DropMoveOperation,
    #[text("Refuse the drop")] DropRefuseOperation,
    #[text("Require a copy-only offer")] DropCopyOnlyOffer,
    #[text("Plain note")] DropPlainNote,
    #[text("One custom item")] DropOneCustomItem,
    #[text("Two custom items")] DropTwoCustomItems,
    #[text("One multi-format item")] DropOneMultiFormatItem,
    #[text("Two multi-format items")] DropTwoMultiFormatItems,
    #[text("Backup target")] DropBackupTarget,
    #[text("drop target visibility")] ArgDropVisibility,
    #[text("All targets available")] DropShowAll,
    #[text("First target hidden")] DropFirstHidden,
    #[text("Hide the backup after starting")] DropHideBackup,
    #[text("Hide the source after starting")] DropHideSource,
    #[text("Nest one destination in another")] DropNestedTargets,
    #[text("Put the source inside a destination")] DropContainingTarget,
    #[text("Parent destination")] DropParentTarget,
    #[text("Child destination")] DropChildTarget,
    #[text("copy enabled")] ArgCopyText,
    #[text("paste enabled")] ArgPasteText,
    #[text("Actions that open from a button: icons, and a destructive one set apart in red.")] MenuAbout,
    #[text("File")] FileMenu,
    #[text("Before the menu")] BeforeMenu,
    #[text("nested submenu")] ArgNested,
    #[text("second menu")] ArgSecondMenu,
    #[text("No actions available")] NoMenuItems,
    #[text("Size")] MenuOrderSize,
    #[text("Order")] MenuOrder,
    #[text("File actions")] MenuFileActions,
    #[text("Directions")] MenuSortDirections,
    #[text("Examples")] MenuExamples,
    #[text("Ascending")] MenuAscending,
    #[text("Descending")] MenuDescending,
    #[text("Close the menu")] MenuClose,
    #[text("Keep the menu open")] MenuKeepOpen,
    #[text("Keep open after Rename")] MenuKeepRenameOpen,
    #[text("Rename")] RenameIt,
    #[text("Duplicate")] DuplicateIt,
    #[text("Delete")] DeleteIt,
    #[text("Toast")] ToastStory,
    #[text("Live announcements")] LiveAnnouncerStory,
    #[text("Send or clear announcements by priority.")] LiveAnnouncerAbout,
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
    #[text("Full month")] CalendarMonth,
    #[text("Two days")] CalendarTwoDays,
    #[text("Three days")] CalendarThreeDays,
    #[text("One week")] CalendarOneWeek,
    #[text("Two weeks")] CalendarTwoWeeks,
    #[text("September calendar")] CalendarSeptember,
    #[text("June 2019 calendar")] CalendarJune,
    #[text("April 2026 calendar")] CalendarApril,
    #[text("Week-limited range calendar")] CalendarLimitedRange,
    #[text("One month")] CalendarSingleMonth,
    #[text("Two named months")] CalendarNamedMonths,
    #[text("Selected month first")] CalendarSelectedFirst,
    #[text("Selected month centered")] CalendarSelectedCenter,
    #[text("Selected month last")] CalendarSelectedLast,
    #[text("Appointment date")] CalendarAppointmentDate,
    #[text("Trip dates")] CalendarTripDates,
    #[text("Picked: {0}")] Picked(String),
    #[text("Picked: nothing")] NothingPicked,
    #[text("Sidebar")] SidebarStory,
    #[text("Drag the edge to adjust the width. Collapse to an icon rail, or open the drawer on a narrow screen.")] SidebarAbout,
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
    #[text("Enter a valid value.")] InvalidValue,
    #[text("Focus outside")] FocusOutside,
    #[text("Profile note")] ProfileNote,
    #[text("First permission")] FirstPermission,
    #[text("Second permission")] SecondPermission,
    #[text("Advanced settings")] AdvancedSettings,
    #[text("Disabled control")] DisabledControl,
    #[text("Programmatic focus only")] ProgrammaticFocusOnly,
    #[text("Remove restoration target")] RemoveRestorationTarget,
    #[text("Hidden control")] HiddenControl,
    #[text("Radio group in a form")] DialogRadioForm,
    #[text("Radio group outside a form")] DialogRadioStandalone,
    #[text("Unselected radio group")] DialogRadioUnselected,
    #[text("Plan details")] RadioPlanDetails,
    #[text("Shared access for a team.")] RadioTeamDescription,
    #[text("Contact details")] RadioContactDetails,
    #[text("Phone call")] RadioPhone,
    #[text("Remove focused button")] RemoveFocused,
    #[text("Remove opener")] RemoveOpener,
    #[text("One-time code")] OtpStory,
    #[text("A box per digit of a code sent by text or email; pasting fills them all.")] OtpAbout,
    #[text("Verification code")] VerifyCode,
    #[text("Time field")] TimeFieldStory,
    #[text("A time typed or stepped part by part: hours, minutes and seconds.")] TimeFieldAbout,
    #[text("Start time")] StartTime,
    #[text("Times: {0} – {1}")] PickerTimes(String, String),
    #[text("unset")] TimeNotSet,
    #[text("Date and time range")] ArgDateAndTime,
    #[text("Set midnight")] SetMidnight,
    #[text("Chinese (Taiwan)")] TimeChinese,
    #[text("Korean (South Korea)")] TimeKorean,
    #[text("System language preview")] TimeLocalePreview,
    #[text("Date field")] DateFieldStory,
    #[text("Enter the day, month and year separately, in the region’s date order.")] DateFieldAbout,
    #[text("Birth date")] BirthDate,
    #[text("Set example date")] SetExampleDate,
    #[text("Submissions: {0}")] DateSubmissions(usize),
    #[text("English (United States)")] DateEnglish,
    #[text("French (France)")] DateFrench,
    #[text("German (Germany)")] DateGerman,
    #[text("Japanese (Japan)")] DateJapanese,
    #[text("Arabic (Egypt)")] DateArabic,
    #[text("Spanish (Spain)")] DateSpanish,
    #[text("Thai (Thailand)")] DateThai,
    #[text("Date picker")] DatePickerStory,
    #[text("A field that opens a calendar to pick a day or a range of days.")] DatePickerAbout,
    #[text("Color picker")] ColorPickerStory,
    #[text("A swatch that opens a palette, sliders and a hex field.")] ColorPickerAbout,
    #[text("Palette and sliders")] ColorPickerExample,
    #[text("Hue wheel")] ColorWheelExample,
    #[text("Reset wheel")] ResetColorWheel,
    #[text("Rotate hue by 90°")] RotateHue,
    #[text("Color changes: {0}")] ColorChangeCount(u64),
    #[text("Hex color field")] ColorFieldExample,
    #[text("Hue channel field")] ColorChannelExample,
    #[text("Set sample color")] SetSampleColor,
    #[text("Single swatch")] ColorSwatchExample,
    #[text("Swatch palette")] ColorSwatchPickerExample,
    #[text("Color area")] ColorAreaExample,
    #[text("Channel slider")] ColorSliderExample,
    #[text("Reset color")] ResetColor,
    #[text("Available colors")] AvailableColors,
    #[text("Background")] SwatchBackground,
    #[text("Fire truck red")] SwatchFireTruckRed,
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
    #[text("No detail")] AlertNoDetail,
    #[text("Standard detail")] AlertStandardDetail,
    #[text("Alternate detail")] AlertAlternateDetail,
    #[text("The project will move to the trash.")] AlertStandardText,
    #[text("The project and its shared links will be removed.")] AlertAlternateText,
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
    #[text("Share")] SharePage,
    #[text("Sends the page to someone")] SendsPage,
    #[text("Theme's delay")] ThemeDelay,
    #[text("No delay")] NoDelay,
    #[text("Waits a second")] WaitsASecond,
    #[text("Closes at once")] ClosesAtOnce,
    #[text("Closes after 450 ms")] ClosesSoon,
    #[text("Closes after 1.5 s")] ClosesLate,
    #[text("delay")] ArgTipDelay,
    #[text("close delay")] ArgCloseDelay,
    #[text("named by")] ArgNamedBy,
    #[text("dismiss button's name")] ArgDismissName,
    #[text("Previous")] PreviousPerson,
    #[text("Next")] NextPerson,
    #[text("Follow")] FollowPerson,
    #[text("Countess of Lovelace")] AdaHeading,
    #[text("Profile preview")] ProfilePreview,
    #[text("By its trigger")] ByTrigger,
    #[text("By a label")] ByLabel,
    #[text("By its heading")] ByHeading,
    #[text("Filter by")] FilterBy,
    #[text("Filter options")] FilterOptions,
    #[text("Kit's Dismiss")] KitDismiss,
    #[text("Close filters")] CloseFilters,
    #[text("By the heading")] DismissByHeading,
    #[text("Folder {0}")] FolderN(u64),
    #[text("File {0}.{1}")] FileN(u64, u64),
    #[text("Manual")] Manual,
    #[text("Documents")] Documents,
    #[text("License")] License,
    #[text("Activity {0}")] ActivityN(u64),
    #[text("Label {0}")] LabelN(u64),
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
    #[text("Apricot")] Apricot,
    #[text("Avocado")] Avocado,
    #[text("Sample item")] SampleItem,
    #[text("Banana")] Banana,
    #[text("Cherry")] Cherry,
    #[text("Carrot")] Carrot,
    #[text("Pea")] Pea,
    #[text("Broccoli")] Broccoli,
    #[text("Nothing confirmed")] NothingConfirmed,
    #[text("Listbox")] ListboxStory,
    #[text("Grid list")] GridListStory,
    #[text("Rows to select one or several of, each holding controls of its own: the arrows move between rows and go round a row's controls, or Tab goes into them.")] GridListAbout,
    #[text("Tab reaches controls")] ArgTabKeys,
    #[text("focus goes to")] ArgChildFocus,
    #[text("rows")] FocusRows,
    #[text("first control")] FocusControls,
    #[text("first control, arrows move rows")] FocusControlsArrows,
    #[text("grid layout")] ArgGridLayout,
    #[text("sections")] ArgSections,
    #[text("off")] EmptyOff,
    #[text("a message")] EmptyText,
    #[text("controls of its own")] EmptyControls,
    #[text("Options to select one or several of, moved through with the arrow keys, Home, End and the page keys, and found by typing their first letters.")] ListboxAbout,
    #[text("none")] ModeNone,
    #[text("single")] ModeSingle,
    #[text("multiple")] ModeMultiple,
    #[text("platform's")] PlatformKeys,
    #[text("Mac")] MacKeys,
    #[text("Windows")] WindowsKeys,
    #[text("selection")] ArgSelectionMode,
    #[text("replace")] ArgReplace,
    #[text("horizontal")] ArgHorizontal,
    #[text("modifier keys")] ArgKeysOf,
    #[text("Escape keeps")] ArgEscapeKeeps,
    #[text("actions")] ArgActions,
    #[text("long")] ArgLong,
    #[text("manual")] ArgManual,
    #[text("right to left")] ArgRtl,
    #[text("arrows go round")] ArgFocusWrap,
    #[text("submenu")] ArgSubmenu,
    #[text("one or many")] ArgPickMany,
    #[text("chosen at the start")] ArgPreselected,
    #[text("cell focus")] ArgCellFocus,
    #[text("drag and drop")] ArgDrag,
    #[text("drop on options")] DropOnOptions,
    #[text("drop by position")] DropByPosition,
    #[text("drop on a list")] DropOnList,
    #[text("drop into a loading list")] DropOnLoadingList,
    #[text("page through insertion targets")] DropPageTargets,
    #[text("page past unavailable options")] DropPageUnavailable,
    #[text("page past unavailable ends")] DropPageUnavailableEnds,
    #[text("scroll while dragging")] DropScrollLongList,
    #[text("insert around selected options")] DropAfterSelection,
    #[text("drop on selected options")] DropOnSelection,
    #[text("off")] DragOff,
    #[text("reorder")] DragReorder,
    #[text("two lists")] DragTwoLists,
    #[text("loads in pages")] ArgInPages,
    #[text("lazy children")] ArgLazy,
    #[text("loads as you type")] ArgAsync,
    #[text("drag to reorder")] ArgReorder,
    #[text("drag into folders")] ArgMoveInto,
    #[text("On {0}")] OnRow(String),
    #[text("On no row")] OnNoRow,
    #[text("Notes")] NotesCol,
    #[text("{0} notes")] NotesFor(String),
    #[text("Details for {0}")] DetailsFor(String),
    #[text("Edit {0}")] EditFor(String),
    #[text("shown")] DetailsShown,
    #[text("cell controls")] ArgCellControls,
    #[text("none")] ControlsNone,
    #[text("arrows go in")] ControlsArrows,
    #[text("cells keep focus")] ControlsCell,
    #[text("Tab goes in")] ControlsTab,
    #[text("Tab, straight to them")] ControlsTabChild,
    #[text("Tab, arrows move rows")] ControlsTabArrows,
    #[text("straight to them")] ControlsChild,
    #[text("row controls")] ArgRowControls,
    #[text("rows are links")] ArgLinks,
    #[text("Source code")] SourceCode,
    #[text("2 items")] FolderOfTwo,
    #[text("Read me first")] ReadMeFirst,
    #[text("Word wrap")] WordWrap,
    #[text("Sort by")] SortBy,
    #[text("Name")] SortName,
    #[text("Date")] SortDate,
    #[text("Wrap: {0}, sort by {1}")] MenuState(String, String),
    #[text("Tree")] TreeStory,
    #[text("Nested items that open and close, chosen with a click or the arrow keys, as a file explorer shows them.")] TreeAbout,
    #[text("Files")] Files,
    #[text("Opened {0}")] OpenedFile(String),
    #[text("Nothing opened")] NothingOpened,
    #[text("Selected: {0}")] TreeSelected(usize),
    #[text("Selected: all")] TreeSelectedAll,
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
    #[text("Drag the divider or use the arrow keys. Hold Shift with an arrow to move one pixel at a time.")] ResizableAbout,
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
    #[text("{0} checks · {1}")] ChecksIn(usize, String),
    #[text("Markdown")] MarkdownStory,
    #[text("No link opened yet")] NoLinkYet,
    #[text("A Markdown document shown as text: CommonMark with tables, task lists, strikethrough, footnotes and GitHub's alerts. Headings, lists and tables are what they are to assistive technology, links are reached by Tab and report their address, code is in its language's colors, images the app has are pictures, a document streaming in rebuilds only the blocks that changed and shows the marks it ends in closed, and its text can be selected across blocks.")] MarkdownAbout,
    #[text("# Release notes\n\nVersion **2.0** brings *faster* layout and ~~some~~ no flicker.\n\n[Read the guide](https://example.com/guide)\n\n![A gradient from blue to violet](gradient.png)\n\n## What is new\n\n- Markdown, with `inline code` and links\n- Tables and task lists\n  - nested lists too\n\n* [x] Write the parser\n* [ ] Color the syntax\n\n> Quotes, set off by a rule.\n\n> [!NOTE]\n> Alerts are quotes with a kind.\n\n> [!WARNING]\n> Old themes need a new token.\n\n> [!CAUTION]\n> Back up before you upgrade.\n\nThe parser follows the spec[^spec], and ~one tilde~ strikes too.\n\nעברית נקראת מימין לשמאל, וכל פסקה בכיוון שלה.\n\n- רשימה: הסימן בצד ימין\n\n> ציטוט: הקו בצד ימין\n\n[^spec]: CommonMark 0.31, with GitHub's extensions.\n\n| Part | Size |\n|:--|--:|\n| Parser | 600 lines |\n| View | 200 lines |\n\n---\n\n```rust\nlet doc = Markdown::new(source);\n```")] MarkdownSample,
    #[text("Code editor")] CodeEditorStory,
    #[text("Snippet")] Snippet,
    #[text("A text field for code: its words in a language's colors, each line numbered and not wrapped, the caret's line marked, and a status line with the caret's line and column, what is selected, and the language. Rust and JSON are parsed by craft_syntax and kept parsed as you type: a keystroke colors again only the part of the tree it touched. Editing is the kit's text field's: keys, pointer, undo, the clipboard and input methods.")] CodeEditorAbout,
    #[text("Diff view")] DiffViewStory,
    #[text("Two texts compared, on craft_diff: unified or side by side, numbered, the words that changed marked in each changed line, moved lines set apart and unchanged stretches folded. With syntax on, Rust and JSON are compared by their syntax trees. Live, the after text is an editor and the diff follows each keystroke, running again only the rows it changed. To assistive technology it is a table whose row headers are the line numbers, its changes insertions and deletions; n and F7 go to the next change, p and Shift+F7 back.")] DiffViewAbout,
    #[text("Layout")] ArgDiffLayout,
    #[text("syntax")] ArgStructural,
    #[text("Change")] ArgSample,
    #[text("live editing")] ArgLiveEdit,
    #[text("Unified")] DiffUnified,
    #[text("Side by side")] DiffSideBySide,
    #[text("Rust change")] SampleRust,
    #[text("JSON change")] SampleJson,
    #[text("The change's")] LangOfSample,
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
    #[text("search")] ArgSearch,
    #[text("Token field")] TokenFieldStory,
    #[text("Text with tokens in it, each edited as one: mentions in a message.")] TokenFieldAbout,
    #[text("Message")] MessageLabel,
    #[text("Write a message; @ mentions someone")] WriteMessage,
    #[text("A mention")] SampleMention,
    #[text("Side by side")] SampleAdjacent,
    #[text("Hebrew")] SampleHebrew,
    #[text("Nothing yet")] SampleEmpty,
    #[text("Wrapping tags")] SampleWrappingTags,
    #[text("Type @ and a name, then a space.")] MentionHint,
    #[text("Other field")] OtherField,
    #[text("Tag group")] TagGroupStory,
    #[text("Tags to move through with the arrow keys, select, act on and remove.")] TagGroupAbout,
    #[text("Animals")] SampleAnimals,
    #[text("Reset the tags")] ResetTags,
    #[text("Fruits")] SampleFruits,
    #[text("Links")] SampleLinks,
    #[text("Nothing")] SampleNothing,
    #[text("Tags")] TagsLabel,
    #[text("Press a tag to choose it.")] TagsHint,
    #[text("Keep two at most.")] TagsError,
    #[text("Selected: {0}")] TagsSelected(String),
    #[text("Removed: {0}")] TagsRemoved(String),
    #[text("{0} actions, the last on {1}")] TagActions(usize, String),
    #[text("Sleeps all day")] CatHint,
    #[text("Rare")] KangarooDetail,
    #[text("Over 25 MB")] NotesDetail,
    #[text("Upload status")] NotesLabel,
    #[text("removable")] ArgRemovable,
    #[text("select on release")] ArgOnRelease,
    #[text("stays open empty")] ArgAllowsEmpty,
    #[text("choosing")] ArgClosing,
    #[text("as usual")] ClosingUsual,
    #[text("keeps it open")] ClosingStays,
    #[text("no field")] SearchNone,
    #[text("a search field")] SearchField,
    #[text("one starting with a")] SearchStarted,
    #[text("closes it")] ClosingCloses,
    #[text("Search field")] SearchFieldStory,
    #[text("A field for a search: Escape empties it, and so does its clear button.")] SearchFieldAbout,
    #[text("Find a contact")] FindContact,
    #[text("Name or email")] NameOrEmail,
    #[text("Cleared {0} times")] ClearedTimes(usize),
    #[text("Searched for: {0}")] SearchedFor(String),
    #[text("close partial marks")] ArgClosePartial,
    #[text("cut mid-way")] ArgCut,
    #[text("cut enabled")] ArgCutText,
    #[text("wrap")] ArgWrap,
    #[text("Tab types a tab")] ArgTabTypes,
    #[text("rows")] ArgRows,
    #[text("control scale")] ArgScale,
    #[text("Selected: {0}")] SelectedText(String),
    #[text("Nothing selected")] NothingSelected,
    #[text("Showing {0}, turned {1} times")] MonthShown(String, usize),
    #[text("Today")] TodayButton,
    #[text("Reset dates")] ResetDates,
    #[text("close on selection")] ArgCloseOnSelect,
    #[text("Best for")] BestForCol,
    #[text("Navigator {0} px wide")] NavigatorWidth(u32),
    #[text("Lines {0} to {1} of {2}")] LinesShown(usize, usize, usize),
    #[text("4 rows")] FourRows,
    #[text("9 rows")] NineRows,
    #[text("Select the title")] SelectTitle,
    #[text("Braille counter")] BrailleCounter,
    #[text("Kit")] KitScale,
    #[text("Roomy")] RoomyScale,
    // Interactions, focus and landmarks.
    #[text("current")] ArgCurrent,
    #[text("long press")] ArgLongPress,
    #[text("keeps focus")] ArgKeepsFocus,
    #[text("cancel on exit")] ArgCancelOnExit,
    #[text("Presses: {0}")] PressedTimes(u64),
    #[text("Keyboard shortcuts")] ShortcutsStory,
    #[text("Keys bound in one part of the app: while focus is inside it, the shortcut runs its action. The primary modifier is Command on a Mac and Control elsewhere; a held key repeats only a shortcut that asks, and an input method's keys run only those that ask.")] ShortcutsAbout,
    #[text("Keyboard area")] KeyArea,
    #[text("Focus here and press the keys")] FocusAndPress,
    #[text("Ran {0} times")] RanTimes(u64),
    #[text("Submitted {0} times")] Submitted(u64),
    #[text("Mac keys")] ArgMac,
    #[text("repeats")] ArgRepeats,
    #[text("while composing")] ArgComposing,
    #[text("disable once pressed")] ArgDisableOnPress,
    #[text("auto focus")] ArgAutoFocus,
    #[text("restoring focus scope")] ArgRestoringScope,
    #[text("scope before the next control")] ArgScopeBetween,
    #[text("Before scope")] ScopeBefore,
    #[text("Open scope")] ScopeTrigger,
    #[text("After scope")] ScopeAfter,
    #[text("First scope action")] ScopeFirst,
    #[text("Middle scope action")] ScopeMiddle,
    #[text("Last scope action")] ScopeLast,
    #[text("Scope default")] ScopeDefaultFocus,
    #[text("First child")] ScopeFocusFirst,
    #[text("Last child")] ScopeFocusLast,
    #[text("Stay on trigger")] ScopeFocusOutside,
    #[text("Enter with last child focused")] ScopeEnterWithFocusedChild,
    #[text("Show tag tooltips")] ArgTagTooltips,
    #[text("Read only the open popup")] ArgIsolateAccessibility,
    #[text("Language help")] SelectLanguageHelp,
    #[text("Feed in the morning")] CatTooltip,
    #[text("Vet appointment on Friday")] DogTooltip,
    #[text("Add dialog content")] AddDialogContent,
    #[text("Added inside dialog")] AddedInsideDialog,
    #[text("Added outside dialog")] AddedOutsideDialog,
    #[text("Update from above the dialog")] DialogTopLayerUpdate,
    #[text("Open lower dialog")] OpenLowerDialog,
    #[text("Lower dialog")] LowerDialog,
    #[text("Open upper dialog")] OpenUpperDialog,
    #[text("Upper dialog")] UpperDialog,
    #[text("Close lower dialog")] CloseLowerDialog,
    #[text("Scroll position: {0}")] DialogScrollPosition(u64),
    #[text("Focus the dialog title")] ArgFocusTitle,
    #[text("Filter backdrop clicks")] ArgBackdropFilter,
    #[text("Allow backdrop dismissal")] AllowBackdropClose,
    #[text("Profile actions")] ProfileActions,
    #[text("Change display name")] ChangeDisplayName,
    #[text("Keep open when clicking Activity")] ArgOutsideFilter,
    #[text("First action in second scope")] SecondScopeFirst,
    #[text("Second action in second scope")] SecondScopeSecond,
    #[text("Last action in second scope")] SecondScopeLast,
    #[text("Default restoration")] ScopeRestoreNormal,
    #[text("Return to the first control")] ScopeRestoreFirst,
    #[text("Return the default target")] ScopeRestoreDefault,
    #[text("Let the scope choose")] ScopeRestoreAutomatic,
    #[text("Leave focus unset")] ScopeRestoreSkip,
    #[text("Use the first control if the opener is gone")] ScopeRestoreFallback,
    #[text("Restoration {0}: {1}, {2}")] ScopeRestoreReport(u64, String, String),
    #[text("newest toast first")] ArgNewestFirst,
    #[text("Show archived notice")] ToastShowArchived,
    #[text("Archived")] ToastArchived,
    #[text("Dismiss archived notice")] ToastDismissArchived,
    #[text("Show persistent notice")] ToastShowPersistent,
    #[text("Persistent notice")] ToastPersistent,
    #[text("Files and folders")] TreeDefault,
    #[text("Empty tree")] TreeEmpty,
    #[text("Empty tree with links")] TreeEmptyLinks,
    #[text("Load files after a delay")] TreeDeferred,
    #[text("Load folders on expansion")] TreeExpandLoads,
    #[text("Rows disabled for selection")] TreeSelectionDisabled,
    #[text("Loading more tree rows")] TreeLoadingMore,
    #[text("Loading an empty tree")] TreeLoadingEmpty,
    #[text("Loading more files")] TreeRootLoading,
    #[text("Loading more examples")] TreeBranchLoading,
    #[text("Finish loading files")] TreeFinishLoading,
    #[text("Links without selection")] TreeLinksOnly,
    #[text("Toggle single link selection")] TreeToggleOneLink,
    #[text("Toggle multiple link selection")] TreeToggleManyLinks,
    #[text("Replace single link selection")] TreeReplaceOneLink,
    #[text("Replace multiple link selection")] TreeReplaceManyLinks,
    #[text("Folder row actions")] TreeFolderActions,
    #[text("Current route path")] TreeCurrentRoutePath,
    #[text("{0} contains the current page")] TreeRouteAncestor(String),
    #[text("Named tree sections")] TreeNamedSections,
    #[text("Drag across tree sections")] TreeSectionDrops,
    #[text("Reordered {0} after {1}")] TreeReorderedAfter(String, String),
    #[text("Moved {0} onto {1}")] TreeMovedOnto(String, String),
    #[text("No tree drop yet")] TreeNoDrop,
    #[text("Tree drop indicators")] TreeDragIndicators,
    #[text("Drag a tree by its handle")] TreeHandleOnly,
    #[text("Tree drops beside a disabled row")] TreeDropNextToDisabled,
    #[text("Drop on a tree root")] TreeRootDrops,
    #[text("Copy branches between trees")] TreeTransfers,
    #[text("Drag {0}")] TreeDragItem(String),
    #[text("Tree insertion marker")] TreeInsertionMarker,
    #[text("Tree order: {0}")] TreeDropOrder(String),
    #[text("Tree drag starts: {0}")] TreeDragStarts(usize),
    #[text("Drag selected folders")] ArgTreeDragSelection,
    #[text("Disable drag and drop")] TreeDragDisabled,
    #[text("Select folders and children")] TreeSelectDragBranches,
    #[text("Payload requests: {0}")] TreeDragItemRequests(usize),
    #[text("Drag payload: {0}")] TreeDragPayload(String),
    #[text("Tree drag ends: {0}")] TreeDragEnds(usize),
    #[text("Media")] TreeMedia,
    #[text("Photos")] TreePhotos,
    #[text("Work files")] TreeWorkFiles,
    #[text("Projects")] TreeProjects,
    #[text("Planning")] TreePlanning,
    #[text("Milestones")] TreeMilestones,
    #[text("Designs")] TreeDesigns,
    #[text("Reports")] TreeReports,
    #[text("No files")] TreeNoFiles,
    #[text("Before files")] TreeBefore,
    #[text("After files")] TreeAfter,
    #[text("Source files")] TreeTransferSource,
    #[text("Destination files")] TreeTransferDestination,
    #[text("Archive")] TreeTransferArchive,
    #[text("Project 1")] TreeProjectOne,
    #[text("Project 2")] TreeProjectTwo,
    #[text("Brief")] TreeProjectBrief,
    #[text("Timeline")] TreeProjectTimeline,
    #[text("Notes")] TreeProjectNotes,
    #[text("Root drops: {0}")] TreeRootDropCount(usize),
    #[text("only the main landmark")] ArgOnlyMain,
    #[text("decorative")] ArgDecorative,
    #[text("invalid")] ArgInvalid,
    #[text("named by a heading too")] ArgLabelledBy,
    #[text("Form")] FormStory,
    #[text("Fields that submit together. Natively, what is wrong shows once the form is submitted, and a submit with a field wrong focuses it instead of running; what the server says shows on its field at once (this one turns down the name admin).")] FormAbout,
    #[text("Username")] Username,
    #[text("Shown on your profile.")] UsernameHint,
    #[text("Enter a username.")] EnterUsername,
    #[text("That username is taken.")] NameTaken,
    #[text("I accept the terms")] AcceptTerms,
    #[text("Plan")] PlanField,
    #[text("Contact")] ContactBy,
    #[text("Choose at least one way to reach you.")] ReachOne,
    #[text("Submit")] SubmitForm,
    #[text("Only when something is urgent.")] OnlyUrgent,
    #[text("Native")] NativeMode,
    #[text("ARIA")] AriaMode,
    #[text("Group inherits")] GroupInherits,
    #[text("Group native")] GroupNative,
    #[text("Group ARIA")] GroupAria,
    #[text("Email inherits")] BoxInherits,
    #[text("Email native")] BoxNative,
    #[text("Email ARIA")] BoxAria,
    #[text("validation")] ArgValidation,
    #[text("contact validation")] ArgGroupValidation,
    #[text("email box validation")] ArgBoxValidation,
    #[text("Billing")] Billing,
    #[text("Uses more battery.")] WifiHint,
    #[text("You can read them any time.")] AgreeHint,
    #[text("You can change plans later.")] PlanHint,
    #[text("Presses: {0}, Shift held")] PressedWithShift(u64),
    #[text("Long presses: {0}")] LongPressedTimes(u64),
    #[text("Long press for more ways to save")] LongPressHint,
    #[text("Half a second")] HalfSecond,
    #[text("A second")] OneSecond,
    #[text("Landmarks")] LandmarksStory,
    #[text("The regions of a page a screen reader lists and F6 moves between: navigation, main content and the rest, each named.")] LandmarksAbout,
    #[text("About")] AboutPage,
    #[text("Contact")] ContactPage,
    #[text("Content")] ContentLandmark,
    #[text("Details")] DetailsLandmark,
    #[text("Related")] RelatedLandmark,
    #[text("Find")] FindLandmark,
    #[text("Footer")] FooterLandmark,
    #[text("First name")] FirstName,
    #[text("Subscribe")] Subscribe,
    #[text("Read more")] ReadMore,
    #[text("Terms")] TermsPage,
    #[text("Open the dialog")] OpenDialog,
    #[text("Dialog options")] DialogOptions,
    #[text("Choices")] DialogChoices,
    #[text("Next landmark")] NextLandmark,
    #[text("Previous landmark")] PreviousLandmark,
    #[text("Main landmark")] MainLandmark,
    #[text("Skip to content")] SkipToContent,
    #[text("Focus group")] FocusGroupStory,
    #[text("Controls the arrow keys move focus between, by the app's own keys: on, back, to the first and the last, round or not, past what Tab skips or not.")] FocusGroupAbout,
    #[text("One")] ItemOne,
    #[text("Two")] ItemTwo,
    #[text("Three")] ItemThree,
    #[text("Four")] ItemFour,
    #[text("Five")] ItemFive,
    #[text("Tab stops only")] ArgTabbable,
    #[text("skip Two")] ArgSkip,
    #[text("main")] ArgMain,
    #[text("aside")] ArgAside,
    #[text("second navigation")] ArgSecondNav,
    #[text("None")] NoneOf,
    #[text("Named")] NamedOne,
    #[text("Unnamed")] UnnamedOne,
    #[text("Same name")] SameName,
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
    pub fn icon(self) -> IconName { self.gallery_icon().kit() }
    pub(crate) fn gallery_icon(self) -> GalleryIcon { self.spec().icon }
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
    icon: GalleryIcon,
    about: StoryMsg,
    /// The canvas, its controls and its code.
    parts: for<'b> fn(&mut rx::Ui<'b>) -> Parts<'b>,
}

/// The ids this file names. In a story's canvas: `Subject`, the component;
/// `Value`, what it reports; `Count`, a second thing it reports; `Control`, one control inside the component a
/// test acts on where its name would match more than it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ids { Stage, Panel, Arguments, Width, CodeBlock, Subject, ControlsTab, CodeTab, SourceTab, Value, Count, Control, Group, Scroller, Beside, Inner, Heading, DropTarget }

impl Names<kind::Id> for Ids {}

/// A story's argument: what its control is labelled, and the control's id
/// (`click:#Arg::Label`), so a test finds it whatever else the page holds.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Arg { Label, Variant, Size, Icon, Loading, Style, Checked, Mixed, Value, Step, Stars, Placeholder, Title, Name, Keys, Vertical, Description, Footer, Ratio, Choose, Kind, Tone, Text, Truncate, Contain, Unmatched, Disabled, Dismissible, Combo, Bold, Paused, Required, Separator, Beside, Error, ReadOnly, Affixes, Multiline, ShowValue, Indicator, Position, Action, Destructive, FirstDay, Edge, Checkboxes, Empty, Language, Source, Scrollbar, Looping, Pages, Compact, GroupVariant, Multiple, Columns, Bordered, Dashed, Dot, SheetEdge, Danger, Centered, Range, Cycle, Precision, Masked, Length, Digits, Clearable, Searchable, ClosePartial, Cut, Wrap, TabTypes, Rows, Scale, SelectionMode, Replace, Horizontal, KeysOf, EscapeKeeps, Actions, Long, Manual, Rtl, FocusWrap, Submenu, PickMany, Preselected, CellFocus, DiffLayout, Structural, Sample, LiveEdit, Drag, InPages, Lazy, Async, Reorder, MoveInto, Search, Removable, OnRelease, AllowsEmpty, Closing, Current, LongPress, KeepsFocus, CancelOnExit, Main, Aside, SecondNav, Tabbable, Skip, TabKeys, ChildFocus, GridLayout, Sections, Mac, Repeats, Composing, DisableOnPress, AutoFocus, FocusTitle, OutsideFilter, BackdropFilter, OnlyMain, IsolateAccessibility, Decorative, Invalid, LabelledBy, CellControls, TagTooltips, TipDelay, CloseDelay, NamedBy, DismissName, Validation, GroupValidation, BoxValidation, RowControls, Links, Meter, CloseOnSelect, TabAvailability, Panels, Nested, SecondMenu, CopyText, PasteText, LinkedTabs, RestoringScope, ScopeBetween, NewestFirst, DropVisibility, DateAndTime, TreeDragSelection }

impl Names<kind::Id> for Arg {}

impl Arg {
    fn label(self) -> StoryMsg {
        match self {
            Arg::CopyText => M::ArgCopyText, Arg::PasteText => M::ArgPasteText,
            Arg::Label => M::ArgLabel, Arg::Variant => M::ArgVariant, Arg::Size => M::ArgSize, Arg::Icon => M::ArgIcon, Arg::Loading => M::ArgLoading,
            Arg::Style => M::ArgStyle, Arg::Checked => M::ArgChecked, Arg::Mixed => M::ArgMixed, Arg::Value => M::ArgValue, Arg::Step => M::ArgStep,
            Arg::Stars => M::ArgStars, Arg::Placeholder => M::ArgPlaceholder, Arg::Title => M::ArgTitle, Arg::Name => M::ArgName, Arg::Keys => M::ArgKeys,
            Arg::Meter => M::Meter, Arg::Vertical => M::ArgVertical, Arg::Description => M::ArgDescription, Arg::Footer => M::ArgFooter, Arg::Ratio => M::ArgRatio,
            Arg::Choose => M::ArgChoose, Arg::Kind => M::ArgKind, Arg::Tone => M::ArgTone, Arg::Text => M::ArgText, Arg::Truncate => M::ArgTruncate,
            Arg::Contain => M::ArgContain, Arg::Unmatched => M::ArgUnmatched, Arg::Disabled => M::ArgDisabled,
            Arg::Dismissible => M::ArgDismissible, Arg::Combo => M::ArgCombo, Arg::Bold => M::ArgBold, Arg::Paused => M::ArgPaused,
            Arg::Required => M::ArgRequired, Arg::Separator => M::ArgSeparator,
            Arg::Beside => M::ArgBeside, Arg::Error => M::ArgError, Arg::ReadOnly => M::ArgReadOnly, Arg::Affixes => M::ArgAffixes, Arg::Multiline => M::ArgMultiline,
            Arg::ShowValue => M::ArgShowValue, Arg::Indicator => M::ArgIndicator,
            Arg::Position => M::ArgPosition, Arg::Action => M::ArgAction, Arg::Destructive => M::ArgDestructive, Arg::FirstDay => M::ArgFirstDay,
            Arg::Edge => M::ArgEdge, Arg::Checkboxes => M::ArgCheckboxes, Arg::Empty => M::ArgEmpty, Arg::Language => M::ArgLanguage, Arg::Source => M::ArgSource, Arg::Scrollbar => M::ArgScrollbar, Arg::Looping => M::ArgLooping, Arg::Pages => M::ArgPages, Arg::Compact => M::ArgCompact, Arg::GroupVariant => M::ArgGroupVariant, Arg::Multiple => M::ArgMultiple, Arg::Columns => M::ArgColumns, Arg::Bordered => M::ArgBordered, Arg::Dashed => M::ArgDashed, Arg::Dot => M::ArgDot, Arg::SheetEdge => M::ArgSheetEdge, Arg::Danger => M::ArgDanger, Arg::Centered => M::ArgCentered, Arg::Range => M::ArgRange, Arg::Cycle => M::ArgCycle, Arg::Precision => M::ArgPrecision, Arg::Masked => M::ArgMasked, Arg::Length => M::ArgLength, Arg::Digits => M::ArgDigits, Arg::Clearable => M::ArgClearable, Arg::Searchable => M::ArgSearchable,
            Arg::ClosePartial => M::ArgClosePartial, Arg::CloseOnSelect => M::ArgCloseOnSelect, Arg::TabAvailability => M::ArgTabAvailability, Arg::Panels => M::ArgPanels, Arg::Nested => M::ArgNested, Arg::SecondMenu => M::ArgSecondMenu, Arg::Cut => M::ArgCut, Arg::Wrap => M::ArgWrap, Arg::TabTypes => M::ArgTabTypes, Arg::Rows => M::ArgRows, Arg::Scale => M::ArgScale,
            Arg::SelectionMode => M::ArgSelectionMode, Arg::Replace => M::ArgReplace, Arg::Horizontal => M::ArgHorizontal, Arg::KeysOf => M::ArgKeysOf, Arg::EscapeKeeps => M::ArgEscapeKeeps, Arg::Actions => M::ArgActions, Arg::Long => M::ArgLong,
            Arg::Manual => M::ArgManual, Arg::Rtl => M::ArgRtl, Arg::FocusWrap => M::ArgFocusWrap, Arg::Submenu => M::ArgSubmenu, Arg::PickMany => M::ArgPickMany, Arg::Preselected => M::ArgPreselected, Arg::CellFocus => M::ArgCellFocus,
            Arg::DiffLayout => M::ArgDiffLayout, Arg::Structural => M::ArgStructural, Arg::Sample => M::ArgSample, Arg::LiveEdit => M::ArgLiveEdit,
            Arg::DropVisibility => M::ArgDropVisibility, Arg::TreeDragSelection => M::ArgTreeDragSelection, Arg::DateAndTime => M::ArgDateAndTime,
            Arg::FocusTitle => M::ArgFocusTitle, Arg::OutsideFilter => M::ArgOutsideFilter,
            Arg::BackdropFilter => M::ArgBackdropFilter,
            Arg::Drag => M::ArgDrag, Arg::InPages => M::ArgInPages, Arg::Lazy => M::ArgLazy, Arg::Async => M::ArgAsync, Arg::Reorder => M::ArgReorder, Arg::MoveInto => M::ArgMoveInto, Arg::Search => M::ArgSearch, Arg::Removable => M::ArgRemovable, Arg::OnRelease => M::ArgOnRelease, Arg::AllowsEmpty => M::ArgAllowsEmpty, Arg::Closing => M::ArgClosing,
            Arg::Current => M::ArgCurrent, Arg::LongPress => M::ArgLongPress, Arg::KeepsFocus => M::ArgKeepsFocus, Arg::CancelOnExit => M::ArgCancelOnExit, Arg::Main => M::ArgMain, Arg::Aside => M::ArgAside, Arg::SecondNav => M::ArgSecondNav, Arg::Tabbable => M::ArgTabbable, Arg::Skip => M::ArgSkip,
            Arg::TabKeys => M::ArgTabKeys, Arg::ChildFocus => M::ArgChildFocus, Arg::GridLayout => M::ArgGridLayout, Arg::Sections => M::ArgSections,
            Arg::Mac => M::ArgMac, Arg::Repeats => M::ArgRepeats, Arg::Composing => M::ArgComposing, Arg::DisableOnPress => M::ArgDisableOnPress, Arg::AutoFocus => M::ArgAutoFocus, Arg::RestoringScope => M::ArgRestoringScope, Arg::ScopeBetween => M::ArgScopeBetween, Arg::NewestFirst => M::ArgNewestFirst, Arg::OnlyMain => M::ArgOnlyMain, Arg::Decorative => M::ArgDecorative, Arg::Invalid => M::ArgInvalid, Arg::LabelledBy => M::ArgLabelledBy,
            Arg::CellControls => M::ArgCellControls,
            Arg::TipDelay => M::ArgTipDelay, Arg::CloseDelay => M::ArgCloseDelay, Arg::NamedBy => M::ArgNamedBy, Arg::DismissName => M::ArgDismissName,
            Arg::TagTooltips => M::ArgTagTooltips, Arg::IsolateAccessibility => M::ArgIsolateAccessibility,
            Arg::Validation => M::ArgValidation, Arg::GroupValidation => M::ArgGroupValidation, Arg::BoxValidation => M::ArgBoxValidation,
            Arg::RowControls => M::ArgRowControls, Arg::Links => M::ArgLinks, Arg::LinkedTabs => M::ArgLinkedTabs,
        }
    }
}

/// A story's parts: the component, its controls, and the code that builds
/// it now.
struct Parts<'b> {
    canvas: rx::View<'b>,
    controls: Vec<ArgControl<'b>>,
    code: rx::Derived<'b, String>,
}

/// A control of the panel and the argument it sets.
struct ArgControl<'b> {
    arg: Arg,
    view: rx::View<'b>,
    offered: Option<Box<dyn Fn(&rx::Ctx<'b>) -> bool + 'b>>,
}

impl<'b> ArgControl<'b> {
    fn new(arg: Arg, view: impl Into<rx::View<'b>>) -> Self { ArgControl { arg, view: view.into(), offered: None } }

    /// Offered only while `offered`: the sample shown now has a use for it
    /// (`tests/controls.rs` finds a control which does nothing).
    fn when(mut self, offered: impl Fn(&rx::Ctx<'b>) -> bool + 'b) -> Self { self.offered = Some(Box::new(offered)); self }
}

/// A choice among `options`, as pills, going on to more lines on a
/// narrow screen.
fn choice<'b, T: Clone + Into<Text>>(value: rx::Input<'b, u8>, arg: Arg, options: &[T]) -> ArgControl<'b> {
    let mut tabs = rx::components::TabBar::new(value).pill().wrap().id(arg);
    for (i, option) in options.iter().enumerate() { tabs = tabs.tab(i as u8, option.clone()); }
    ArgControl::new(arg, tabs)
}

/// `view` in a form whose submit counts: Enter that nothing inside used
/// (in a field, or on a box, a switch or a radio) submits it.
#[view]
pub(super) fn in_form<'b>(cx: &mut rx::Ui<'b>, view: impl rx::IntoView<'b>) {
    let sent = cx.input(0u64);
    rx::column().gap_3().items_start().on(rx::Submit, move |cx, _| cx[sent] += 1)
        .child(view)
        .child(rx::div().id(Ids::Count).text_xs().text_color(craft_ui::theme::colors().muted_foreground).child(rx::text(move |cx| M::Submitted(cx[sent]))))
}

/// Whether the story's keys are a Mac's (the primary modifier Command):
/// a control's cell, given back to the host when the story goes.
pub(super) fn mac_keys<'b>(cx: &mut rx::Ui<'b>) -> rx::Input<'b, bool> {
    struct HostKeys;
    impl Drop for HostKeys {
        fn drop(&mut self) { craft_ui::env::set(craft_ui::env::PrimaryIsCommand, None); }
    }
    let mac = cx.input(false);
    cx.effect(move |cx| cx[mac], |_, mac| craft_ui::env::set(craft_ui::env::PrimaryIsCommand, Some(mac)));
    cx.alloc_owned(HostKeys);
    mac
}

fn text_arg<'b>(value: rx::Input<'b, String>, arg: Arg) -> ArgControl<'b> {
    ArgControl::new(arg, rx::components::TextInput::new(value).label(arg.label()).id(arg))
}

fn bool_arg<'b>(value: rx::Input<'b, bool>, arg: Arg) -> ArgControl<'b> {
    ArgControl::new(arg, rx::components::Switch::new(value).accessibility_label(arg.label()).id(arg))
}

fn quoted(s: &str) -> String { format!("{s:?}") }

/// `view`, laid out right to left when `rtl` (the `right to left`
/// control: arrows that run with the text).
#[view]
fn directed<'c>(rtl: bool, view: rx::View<'c>) {
    if !rtl { return view }
    let rules = craft_ui::style::LayoutDefaults { dir: craft_ui::style::Dir::Rtl, dir_auto: false, ..craft_ui::style::layout_defaults() };
    env::provide(env::Layout, rules, move |_| view)
}

/// The code that lays `code` out right to left, when `rtl`. What `code`
/// declares first stays before it.
fn directed_code(rtl: bool, code: String) -> String {
    if !rtl { return code }
    let at: usize = code.split_inclusive('\n').take_while(|line| line.starts_with("let ")).map(str::len).sum();
    let (declared, inner) = code.split_at(at);
    format!("{declared}let rtl = LayoutDefaults {{ dir: Dir::Rtl, ..layout_defaults() }};\nenv::provide(env::Layout, rtl, |_|\n    {}\n)", inner.replace('\n', "\n    "))
}


/// The surface around a preview, inspector or test explorer. The preview
/// supplies its own component theme inside this gallery-themed frame.
pub(crate) fn surface<'b>() -> rx::Element<'b> {
    rx::div().min_w_0().rounded_xl().border_1().border_color(Sides::ALL, colors().border)
        .overflow_hidden().bg(colors().background)
}

fn section<'b>(icon: IconName, title: StoryMsg) -> rx::Element<'b> {
    rx::row().items_center().gap_2()
        .child(rx::icon(icon).size(Axes::BOTH, px(16.0)).text_color(colors().primary))
        .child(rx::components::Typography::h2(title).text_sm().font_semibold())
}

fn arguments<'b>(story: Story, controls: Vec<ArgControl<'b>>) -> rx::Element<'b> {
    let mut rows = rx::div().id(Ids::Arguments).min_w_0();
    if controls.is_empty() {
        return rows.child(rx::components::Empty::new().description(M::NoAdjustableProperties).p_5());
    }
    for (i, ArgControl { arg, view, offered }) in controls.into_iter().enumerate() {
        let label = if story == Story::Clipboard && arg == Arg::Cut { M::ArgCutText } else { arg.label() };
        // Align with the first line of a wrapped choice group. Switches
        // and labels share the same baseline as a single row of pills.
        let mut row = rx::row().items_start().flex_wrap().gap_x_4().gap_y_1p5()
            .py_2().px_5().mobile(|s| s.p_3());
        if i > 0 { row = row.border_t_1().border_color(Sides::ALL, colors().border); }
        if let Some(offered) = offered { row = row.style_with(move |cx, s| if offered(cx) { s } else { s.hidden() }); }
        rows = rows.child(row
            .child(rx::div().w(px(176.0)).min_h_8().justify_center().flex_shrink_0()
                .tablet(|s| s.w(px(144.0))).mobile(|s| s.w_full().min_h_0())
                .text_sm().font_medium().text_color(colors().muted_foreground).child(rx::label(label)))
            .child(rx::div().min_w_0().min_h_8().justify_center().grow(1.0).flex_basis(px(180.0)).child(view)));
    }
    rows
}

/// Shared by the interactive story and test-only configurations. An
/// isolated fixture has no width switcher or control panel, so its
/// keyboard order and accessibility checks stay local to its controls.
pub(crate) fn preview<'b>(
    story: Story,
    narrow: rx::Derived<'b, bool>,
    themes: crate::themes::Themes<'b>,
    canvas: rx::View<'b>,
    width: Option<rx::Input<'b, u8>>,
) -> rx::Element<'b> {
    use rx::components::{TabBar, Typography};
    let mut bar = rx::row().items_center().justify_between().gap_2().px_5().py_2().mobile(|s| s.p_3())
        .border_b_1().border_color(Sides::ALL, colors().border)
        .child(section(IconName::Eye, M::Canvas));
    if let Some(width) = width {
        let width_tabs = TabBar::new(width).id(Ids::Width).segmented()
            .icon_tab(0u8, IconName::Maximize, M::FullWidth).tab_tooltip(M::FullWidth)
            .icon_tab(1, IconName::Smartphone, M::Phone).tab_tooltip(M::Phone);
        bar = bar.child(rx::div().style_with(move |cx, s| if cx[narrow] { s.hidden() } else { s }).child(width_tabs));
    }
    let stage = surface().id(Ids::Stage).child(bar)
        // Only the phone simulation needs a separate backdrop. Keep the
        // preview mounted, including its focus and edits, across width changes.
        .child(themes.components(move |_| {
            let phone = move |cx: &rx::Ctx<'b>| width.is_some_and(|w| cx[w] == 1) && !cx[narrow];
            rx::row().justify_center().bg(colors().muted)
                .style_with(move |cx, s| if phone(cx) { s.py_6() } else { s })
                .child(rx::row().w_full().min_w_0().min_h(px(216.0)).items_center().justify_center()
                    .bg(colors().background).text_color(colors().foreground)
                    .style_with(move |cx, s| {
                        if cx[narrow] { s.px_3().py_6().min_h(px(160.0)) }
                        else if phone(cx) { s.max_w(px(375.0)).px_3().py_6().rounded_xl().border_1().border_color(Sides::ALL, colors().border) }
                        else { s.px_12().py_10() }
                    })
                    .child(canvas))
        }));

    rx::div().gap_5().mobile(|s| s.gap_4())
        .child(rx::div().gap_2()
            .child(rx::row().items_center().gap_2().text_xs().font_medium().text_color(colors().muted_foreground)
                .child(rx::label(M::Components))
                .child(rx::div().size_1().rounded_full().bg(colors().muted_foreground.opacity(0.6)))
                .child(rx::label(story.group().title())))
            .child(rx::row().items_center().gap_3()
                .child(icons::tile(story.gallery_icon(), 40.0))
                .child(Typography::h1(story.title()).min_w_0().text_3xl().font_bold().tracking_tight().mobile(|s| s.text_2xl())))
            .child(Typography::paragraph(story.about()).text_base().leading_normal().muted().mobile(|s| s.text_sm())))
        .child(stage)
}

/// A story's page: where it is, its title and what it is for, the stage
/// with the component, and the panel of its controls and code.
#[view]
pub fn view<'b>(cx: &mut rx::Ui<'b>, story: Story, narrow: rx::Derived<'b, bool>, themes: crate::themes::Themes<'b>) {
    use rx::components::TabBar;
    let Parts { canvas, controls, code } = (story.spec().parts)(cx);
    let width = cx.input(0u8);
    let panel = cx.input(0u8);
    // Code, line numbers and diff markers retain their reading order in RTL.
    let code_layout = craft_ui::style::LayoutDefaults { dir: Dir::Ltr, dir_auto: false, ..craft_ui::style::layout_defaults() };
    let canvas = if matches!(story, Story::CodeEditor | Story::DiffView) {
        env::provide(env::Layout, code_layout, move |_| canvas)
    } else { canvas };

    let preview = preview(story, narrow, themes, canvas, Some(width));
    // TabBar owns selection, tab-panel visibility and the accessible
    // relationships. Only mount the full source editor when requested.
    let code_block = rx::div().id(Ids::CodeBlock).dir(Dir::Ltr).p_5().mobile(|s| s.p_3())
        .bg(colors().muted.opacity(0.45)).text_color(colors().foreground)
        .font_mono().text_sm().leading_relaxed().min_w_0().max_h(px(480.0)).scroll_both()
        .child(rx::text(move |cx| Text::data(cx[code].clone())));
    let source = rx::show(move |cx| cx[panel] == 2).then(move |rx::Row { cx, .. }| {
        let source = cx.input(String::from(story.starter()));
        env::provide(env::Layout, code_layout, move |_| rx::div().p_3().mobile(|s| s.p_2())
            .child(rx::components::TextInput::new(source).code().multiline(16).read_only().label(M::SourceCode)))
    });
    let addons = surface().id(Ids::Panel)
        .child(TabBar::new(panel).wrap().pt_2()
            .tab(0u8, M::Controls).tab_id(Ids::ControlsTab).panel(0, arguments(story, controls))
            .tab(1, M::Code).tab_id(Ids::CodeTab).panel(1, code_block)
            .tab(2, M::SourceCode).tab_id(Ids::SourceTab).panel(2, source));
    let tests = surface()
        .child(rx::div().px_5().py_4().mobile(|s| s.p_3()).border_b_1().border_color(Sides::ALL, colors().border)
            .child(section(IconName::CircleCheck, M::Test)))
        .child(crate::explorer::card(story));

    preview
        .child(addons)
        .child(tests)
}
