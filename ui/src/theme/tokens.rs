//! The default light and dark themes: shadcn's neutral palette, with the
//! token names of GPUI-Kit's default theme as Tailwind color names
//! (`primary.hover.background` is `primary-hover`). Generated from the
//! theme's color table.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::open_enum;
/// A color token: a key into the theme's color table (`docs/history/STYLING.md` §4.9),
/// named after GPUI-Kit's theme colors (`PrimaryForeground` is
/// `primary.foreground`). Resolved where it is used, so switching themes
/// restyles it.
#[open_enum]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ColorToken {
    ///     pub accent: crate::style::Color,
    Accent,
    ///     pub accent_foreground: crate::style::Color,
    AccentForeground,
    ///     pub accordion: crate::style::Color,
    Accordion,
    ///     pub background: crate::style::Color,
    Background,
    ///     pub blue: crate::style::Color,
    BaseBlue,
    ///     pub blue_light: crate::style::Color,
    BaseBlueLight,
    ///     pub cyan: crate::style::Color,
    BaseCyan,
    ///     pub cyan_light: crate::style::Color,
    BaseCyanLight,
    ///     pub green: crate::style::Color,
    BaseGreen,
    ///     pub green_light: crate::style::Color,
    BaseGreenLight,
    ///     pub magenta: crate::style::Color,
    BaseMagenta,
    ///     pub magenta_light: crate::style::Color,
    BaseMagentaLight,
    ///     pub red: crate::style::Color,
    BaseRed,
    ///     pub red_light: crate::style::Color,
    BaseRedLight,
    ///     pub yellow: crate::style::Color,
    BaseYellow,
    ///     pub yellow_light: crate::style::Color,
    BaseYellowLight,
    ///     pub border: crate::style::Color,
    Border,
    ///     pub caret: crate::style::Color,
    Caret,
    ///     pub chart_1: crate::style::Color,
    Chart1,
    ///     pub chart_2: crate::style::Color,
    Chart2,
    ///     pub chart_3: crate::style::Color,
    Chart3,
    ///     pub chart_4: crate::style::Color,
    Chart4,
    ///     pub chart_5: crate::style::Color,
    Chart5,
    ///     pub chart_bearish: crate::style::Color,
    ChartBearish,
    ///     pub chart_bullish: crate::style::Color,
    ChartBullish,
    ///     pub chart_grid: crate::style::Color,
    ChartGrid,
    ///     pub danger: crate::style::Color,
    Danger,
    ///     pub danger_foreground: crate::style::Color,
    DangerForeground,
    ///     pub description_list_label_foreground: crate::style::Color,
    DescriptionListLabelForeground,
    ///     pub drag_border: crate::style::Color,
    DragBorder,
    ///     pub drop_target: crate::style::Color,
    DropTarget,
    ///     pub foreground: crate::style::Color,
    Foreground,
    ///     pub group_box: crate::style::Color,
    GroupBox,
    ///     pub group_box_foreground: crate::style::Color,
    GroupBoxForeground,
    ///     pub info: crate::style::Color,
    Info,
    ///     pub info_foreground: crate::style::Color,
    InfoForeground,
    ///     pub input: crate::style::Color,
    InputBorder,
    ///     pub link_active: crate::style::Color,
    LinkActiveForeground,
    ///     pub link: crate::style::Color,
    LinkForeground,
    ///     pub link_hover: crate::style::Color,
    LinkHoverForeground,
    ///     pub list_active: crate::style::Color,
    ListActive,
    ///     pub list_active_border: crate::style::Color,
    ListActiveBorder,
    ///     pub list: crate::style::Color,
    List,
    ///     pub list_even: crate::style::Color,
    ListEven,
    ///     pub list_head: crate::style::Color,
    ListHead,
    ///     pub list_highlight_foreground: crate::style::Color,
    ListHighlightForeground,
    ///     pub list_hover: crate::style::Color,
    ListHover,
    ///     pub muted: crate::style::Color,
    Muted,
    ///     pub muted_foreground: crate::style::Color,
    MutedForeground,
    ///     pub overlay: crate::style::Color,
    Overlay,
    ///     pub popover: crate::style::Color,
    Popover,
    ///     pub popover_foreground: crate::style::Color,
    PopoverForeground,
    ///     pub primary_active: crate::style::Color,
    PrimaryActive,
    ///     pub primary: crate::style::Color,
    Primary,
    ///     pub primary_foreground: crate::style::Color,
    PrimaryForeground,
    ///     pub primary_hover: crate::style::Color,
    PrimaryHover,
    ///     pub progress_bar: crate::style::Color,
    ProgressBar,
    ///     pub ring: crate::style::Color,
    Ring,
    ///     pub scrollbar: crate::style::Color,
    Scrollbar,
    ///     pub scrollbar_thumb: crate::style::Color,
    ScrollbarThumb,
    ///     pub scrollbar_thumb_hover: crate::style::Color,
    ScrollbarThumbHover,
    ///     pub secondary_active: crate::style::Color,
    SecondaryActive,
    ///     pub secondary: crate::style::Color,
    Secondary,
    ///     pub secondary_foreground: crate::style::Color,
    SecondaryForeground,
    ///     pub secondary_hover: crate::style::Color,
    SecondaryHover,
    ///     pub selection: crate::style::Color,
    Selection,
    ///     pub sidebar_accent: crate::style::Color,
    SidebarAccent,
    ///     pub sidebar_accent_foreground: crate::style::Color,
    SidebarAccentForeground,
    ///     pub sidebar: crate::style::Color,
    Sidebar,
    ///     pub sidebar_border: crate::style::Color,
    SidebarBorder,
    ///     pub sidebar_foreground: crate::style::Color,
    SidebarForeground,
    ///     pub sidebar_primary: crate::style::Color,
    SidebarPrimary,
    ///     pub sidebar_primary_foreground: crate::style::Color,
    SidebarPrimaryForeground,
    ///     pub skeleton: crate::style::Color,
    Skeleton,
    ///     pub slider_bar: crate::style::Color,
    SliderBar,
    ///     pub slider_thumb: crate::style::Color,
    SliderThumb,
    ///     pub status_bar: crate::style::Color,
    StatusBar,
    ///     pub status_bar_border: crate::style::Color,
    StatusBarBorder,
    ///     pub success: crate::style::Color,
    Success,
    ///     pub success_foreground: crate::style::Color,
    SuccessForeground,
    ///     pub switch: crate::style::Color,
    Switch,
    ///     pub tab_active: crate::style::Color,
    TabActive,
    ///     pub tab_active_foreground: crate::style::Color,
    TabActiveForeground,
    ///     pub tab: crate::style::Color,
    Tab,
    ///     pub tab_foreground: crate::style::Color,
    TabForeground,
    ///     pub tab_bar: crate::style::Color,
    TabBar,
    ///     pub tab_bar_segmented: crate::style::Color,
    TabBarSegmented,
    ///     pub table_active: crate::style::Color,
    TableActive,
    ///     pub table_active_border: crate::style::Color,
    TableActiveBorder,
    ///     pub table: crate::style::Color,
    Table,
    ///     pub table_even: crate::style::Color,
    TableEven,
    ///     pub table_head: crate::style::Color,
    TableHead,
    ///     pub table_head_foreground: crate::style::Color,
    TableHeadForeground,
    ///     pub table_hover: crate::style::Color,
    TableHover,
    ///     pub table_row_border: crate::style::Color,
    TableRowBorder,
    ///     pub title_bar: crate::style::Color,
    TitleBar,
    ///     pub title_bar_border: crate::style::Color,
    TitleBarBorder,
    ///     pub warning: crate::style::Color,
    Warning,
    ///     pub warning_foreground: crate::style::Color,
    WarningForeground,
    ///     pub window_border: crate::style::Color,
    WindowBorder,
}

impl crate::name::Names<crate::name::kind::Token<crate::style::Rgba>> for ColorToken {}

impl ColorToken {

    /// Its row in a theme's color table.
    pub(crate) const fn index(self) -> usize {
        match self {
            ColorToken::Accent => 0,
            ColorToken::AccentForeground => 1,
            ColorToken::Accordion => 2,
            ColorToken::Background => 3,
            ColorToken::BaseBlue => 4,
            ColorToken::BaseBlueLight => 5,
            ColorToken::BaseCyan => 6,
            ColorToken::BaseCyanLight => 7,
            ColorToken::BaseGreen => 8,
            ColorToken::BaseGreenLight => 9,
            ColorToken::BaseMagenta => 10,
            ColorToken::BaseMagentaLight => 11,
            ColorToken::BaseRed => 12,
            ColorToken::BaseRedLight => 13,
            ColorToken::BaseYellow => 14,
            ColorToken::BaseYellowLight => 15,
            ColorToken::Border => 16,
            ColorToken::Caret => 17,
            ColorToken::Chart1 => 18,
            ColorToken::Chart2 => 19,
            ColorToken::Chart3 => 20,
            ColorToken::Chart4 => 21,
            ColorToken::Chart5 => 22,
            ColorToken::ChartBearish => 23,
            ColorToken::ChartBullish => 24,
            ColorToken::ChartGrid => 25,
            ColorToken::Danger => 26,
            ColorToken::DangerForeground => 27,
            ColorToken::DescriptionListLabelForeground => 28,
            ColorToken::DragBorder => 29,
            ColorToken::DropTarget => 30,
            ColorToken::Foreground => 31,
            ColorToken::GroupBox => 32,
            ColorToken::GroupBoxForeground => 33,
            ColorToken::Info => 34,
            ColorToken::InfoForeground => 35,
            ColorToken::InputBorder => 36,
            ColorToken::LinkActiveForeground => 37,
            ColorToken::LinkForeground => 38,
            ColorToken::LinkHoverForeground => 39,
            ColorToken::ListActive => 40,
            ColorToken::ListActiveBorder => 41,
            ColorToken::List => 42,
            ColorToken::ListEven => 43,
            ColorToken::ListHead => 44,
            ColorToken::ListHighlightForeground => 45,
            ColorToken::ListHover => 46,
            ColorToken::Muted => 47,
            ColorToken::MutedForeground => 48,
            ColorToken::Overlay => 49,
            ColorToken::Popover => 50,
            ColorToken::PopoverForeground => 51,
            ColorToken::PrimaryActive => 52,
            ColorToken::Primary => 53,
            ColorToken::PrimaryForeground => 54,
            ColorToken::PrimaryHover => 55,
            ColorToken::ProgressBar => 56,
            ColorToken::Ring => 57,
            ColorToken::Scrollbar => 58,
            ColorToken::ScrollbarThumb => 59,
            ColorToken::ScrollbarThumbHover => 60,
            ColorToken::SecondaryActive => 61,
            ColorToken::Secondary => 62,
            ColorToken::SecondaryForeground => 63,
            ColorToken::SecondaryHover => 64,
            ColorToken::Selection => 65,
            ColorToken::SidebarAccent => 66,
            ColorToken::SidebarAccentForeground => 67,
            ColorToken::Sidebar => 68,
            ColorToken::SidebarBorder => 69,
            ColorToken::SidebarForeground => 70,
            ColorToken::SidebarPrimary => 71,
            ColorToken::SidebarPrimaryForeground => 72,
            ColorToken::Skeleton => 73,
            ColorToken::SliderBar => 74,
            ColorToken::SliderThumb => 75,
            ColorToken::StatusBar => 76,
            ColorToken::StatusBarBorder => 77,
            ColorToken::Success => 78,
            ColorToken::SuccessForeground => 79,
            ColorToken::Switch => 80,
            ColorToken::TabActive => 81,
            ColorToken::TabActiveForeground => 82,
            ColorToken::Tab => 83,
            ColorToken::TabForeground => 84,
            ColorToken::TabBar => 85,
            ColorToken::TabBarSegmented => 86,
            ColorToken::TableActive => 87,
            ColorToken::TableActiveBorder => 88,
            ColorToken::Table => 89,
            ColorToken::TableEven => 90,
            ColorToken::TableHead => 91,
            ColorToken::TableHeadForeground => 92,
            ColorToken::TableHover => 93,
            ColorToken::TableRowBorder => 94,
            ColorToken::TitleBar => 95,
            ColorToken::TitleBarBorder => 96,
            ColorToken::Warning => 97,
            ColorToken::WarningForeground => 98,
            ColorToken::WindowBorder => 99,
        }
    }

    /// Its CSS-style name (`primary-foreground`).
    pub fn name(self) -> &'static str {
        TOKENS[self.index()]
    }
}

/// Token names, indexed by token id.
pub(crate) const TOKENS: &[&str] = &[
    "accent",
    "accent-foreground",
    "accordion",
    "background",
    "base-blue",
    "base-blue-light",
    "base-cyan",
    "base-cyan-light",
    "base-green",
    "base-green-light",
    "base-magenta",
    "base-magenta-light",
    "base-red",
    "base-red-light",
    "base-yellow",
    "base-yellow-light",
    "border",
    "caret",
    "chart-1",
    "chart-2",
    "chart-3",
    "chart-4",
    "chart-5",
    "chart-bearish",
    "chart-bullish",
    "chart-grid",
    "danger",
    "danger-foreground",
    "description-list-label-foreground",
    "drag-border",
    "drop-target",
    "foreground",
    "group-box",
    "group-box-foreground",
    "info",
    "info-foreground",
    "input-border",
    "link-active-foreground",
    "link-foreground",
    "link-hover-foreground",
    "list-active",
    "list-active-border",
    "list",
    "list-even",
    "list-head",
    "list-highlight-foreground",
    "list-hover",
    "muted",
    "muted-foreground",
    "overlay",
    "popover",
    "popover-foreground",
    "primary-active",
    "primary",
    "primary-foreground",
    "primary-hover",
    "progress-bar",
    "ring",
    "scrollbar",
    "scrollbar-thumb",
    "scrollbar-thumb-hover",
    "secondary-active",
    "secondary",
    "secondary-foreground",
    "secondary-hover",
    "selection",
    "sidebar-accent",
    "sidebar-accent-foreground",
    "sidebar",
    "sidebar-border",
    "sidebar-foreground",
    "sidebar-primary",
    "sidebar-primary-foreground",
    "skeleton",
    "slider-bar",
    "slider-thumb",
    "status-bar",
    "status-bar-border",
    "success",
    "success-foreground",
    "switch",
    "tab-active",
    "tab-active-foreground",
    "tab",
    "tab-foreground",
    "tab-bar",
    "tab-bar-segmented",
    "table-active",
    "table-active-border",
    "table",
    "table-even",
    "table-head",
    "table-head-foreground",
    "table-hover",
    "table-row-border",
    "title-bar",
    "title-bar-border",
    "warning",
    "warning-foreground",
    "window-border",
];

/// `(0xRRGGBB, alpha)` for each token of the light theme.
pub(crate) const LIGHT: &[(u32, f32)] = &[
    (0xf5f5f5, 1.000), // accent
    (0x171717, 1.000), // accent-foreground
    (0xffffff, 1.000), // accordion
    (0xffffff, 1.000), // background
    (0x2563eb, 1.000), // base-blue
    (0x60a5fa, 1.000), // base-blue-light
    (0x0891b2, 1.000), // base-cyan
    (0x22d3ee, 1.000), // base-cyan-light
    (0x16a34a, 1.000), // base-green
    (0x4ade80, 1.000), // base-green-light
    (0x9333ea, 1.000), // base-magenta
    (0xc084fc, 1.000), // base-magenta-light
    (0xdc2626, 1.000), // base-red
    (0xf87171, 1.000), // base-red-light
    (0xca8a04, 1.000), // base-yellow
    (0xfacc15, 1.000), // base-yellow-light
    (0xe5e5e5, 1.000), // border
    (0x0a0a0a, 1.000), // caret
    (0x93c5fd, 1.000), // chart-1
    (0x3b82f6, 1.000), // chart-2
    (0x2563eb, 1.000), // chart-3
    (0x1d4ed8, 1.000), // chart-4
    (0x1e40af, 1.000), // chart-5
    (0xdc2626, 1.000), // chart-bearish
    (0x16a34a, 1.000), // chart-bullish
    (0xe5e5e5, 0.600), // chart-grid
    (0xdc2626, 1.000), // danger
    (0xffffff, 1.000), // danger-foreground
    (0x171717, 1.000), // description-list-label-foreground
    (0x3b82f6, 1.000), // drag-border
    (0x3b82f6, 0.251), // drop-target
    (0x0a0a0a, 1.000), // foreground
    (0xf5f5f5, 1.000), // group-box
    (0x171717, 1.000), // group-box-foreground
    (0x0e7490, 1.000), // info
    (0xffffff, 1.000), // info-foreground
    (0xe5e5e5, 1.000), // input-border
    (0x0a0a0a, 1.000), // link-active-foreground
    (0x0a0a0a, 1.000), // link-foreground
    (0x404040, 1.000), // link-hover-foreground
    (0xbfdbfe, 0.200), // list-active
    (0x60a5fa, 1.000), // list-active-border
    (0xffffff, 1.000), // list
    (0xfafafa, 1.000), // list-even
    (0xfafafa, 1.000), // list-head
    (0x2563eb, 1.000), // list-highlight-foreground
    (0xf5f5f5, 1.000), // list-hover
    (0xf5f5f5, 1.000), // muted
    (0x6b6b6b, 1.000), // muted-foreground
    (0x000000, 0.051), // overlay
    (0xffffff, 1.000), // popover
    (0x0a0a0a, 1.000), // popover-foreground
    (0x0a0a0a, 1.000), // primary-active
    (0x171717, 1.000), // primary
    (0xfafafa, 1.000), // primary-foreground
    (0x262626, 1.000), // primary-hover
    (0x171717, 1.000), // progress-bar
    (0x8a8a8a, 1.000), // ring
    (0xfafafa, 0.000), // scrollbar
    (0xa3a3a3, 0.902), // scrollbar-thumb
    (0xa3a3a3, 1.000), // scrollbar-thumb-hover
    (0xd4d4d4, 1.000), // secondary-active
    (0xe5e5e5, 1.000), // secondary
    (0x171717, 1.000), // secondary-foreground
    (0xe5e5e5, 1.000), // secondary-hover
    (0x55a0fc, 1.000), // selection
    (0xe5e5e5, 1.000), // sidebar-accent
    (0x171717, 1.000), // sidebar-accent-foreground
    (0xfafafa, 1.000), // sidebar
    (0xe5e5e5, 1.000), // sidebar-border
    (0x171717, 1.000), // sidebar-foreground
    (0x171717, 1.000), // sidebar-primary
    (0xfafafa, 1.000), // sidebar-primary-foreground
    (0xf5f5f5, 1.000), // skeleton
    (0x171717, 1.000), // slider-bar
    (0xffffff, 1.000), // slider-thumb
    (0xf8f8f8, 1.000), // status-bar
    (0xe5e5e5, 1.000), // status-bar-border
    (0x15803d, 1.000), // success
    (0xffffff, 1.000), // success-foreground
    (0xd4d4d4, 1.000), // switch
    (0xffffff, 1.000), // tab-active
    (0x171717, 1.000), // tab-active-foreground
    (0x000000, 0.000), // tab
    (0x404040, 1.000), // tab-foreground
    (0xf5f5f5, 1.000), // tab-bar
    (0xf5f5f5, 1.000), // tab-bar-segmented
    (0xbfdbfe, 0.200), // table-active
    (0x60a5fa, 1.000), // table-active-border
    (0xffffff, 1.000), // table
    (0xfafafa, 1.000), // table-even
    (0xfafafa, 1.000), // table-head
    (0x737373, 1.000), // table-head-foreground
    (0xf5f5f5, 1.000), // table-hover
    (0xe5e5e5, 0.702), // table-row-border
    (0xf8f8f8, 1.000), // title-bar
    (0xe5e5e5, 1.000), // title-bar-border
    (0xeab308, 1.000), // warning
    (0x171717, 1.000), // warning-foreground
    (0xe5e5e5, 1.000), // window-border
];

/// `(0xRRGGBB, alpha)` for each token of the dark theme.
pub(crate) const DARK: &[(u32, f32)] = &[
    (0x262626, 1.000), // accent
    (0xfafafa, 1.000), // accent-foreground
    (0x0a0a0a, 1.000), // accordion
    (0x0a0a0a, 1.000), // background
    (0x60a5fa, 1.000), // base-blue
    (0x93c5fd, 1.000), // base-blue-light
    (0x22d3ee, 1.000), // base-cyan
    (0x67e8f9, 1.000), // base-cyan-light
    (0x4ade80, 1.000), // base-green
    (0x86efac, 1.000), // base-green-light
    (0xc084fc, 1.000), // base-magenta
    (0xd8b4fe, 1.000), // base-magenta-light
    (0xf87171, 1.000), // base-red
    (0xfca5a5, 1.000), // base-red-light
    (0xfacc15, 1.000), // base-yellow
    (0xfde047, 1.000), // base-yellow-light
    (0x262626, 1.000), // border
    (0xfafafa, 1.000), // caret
    (0x93c5fd, 1.000), // chart-1
    (0x3b82f6, 1.000), // chart-2
    (0x2563eb, 1.000), // chart-3
    (0x1d4ed8, 1.000), // chart-4
    (0x1e40af, 1.000), // chart-5
    (0xdc2626, 1.000), // chart-bearish
    (0x16a34a, 1.000), // chart-bullish
    (0x262626, 0.600), // chart-grid
    (0xf87171, 1.000), // danger
    (0x0a0a0a, 1.000), // danger-foreground
    (0xf5f5f5, 1.000), // description-list-label-foreground
    (0x3b82f6, 1.000), // drag-border
    (0x3b82f6, 0.098), // drop-target
    (0xfafafa, 1.000), // foreground
    (0x0a0a0a, 1.000), // group-box
    (0xfafafa, 1.000), // group-box-foreground
    (0x22d3ee, 1.000), // info
    (0x0a0a0a, 1.000), // info-foreground
    (0x2f2f2f, 1.000), // input-border
    (0xd4d4d4, 1.000), // link-active-foreground
    (0xfafafa, 1.000), // link-foreground
    (0xffffff, 1.000), // link-hover-foreground
    (0x1e40af, 0.200), // list-active
    (0x1d4ed8, 1.000), // list-active-border
    (0x0a0a0a, 1.000), // list
    (0x171717, 0.400), // list-even
    (0x171717, 0.400), // list-head
    (0x60a5fa, 1.000), // list-highlight-foreground
    (0x262626, 1.0), // list-hover
    (0x262626, 1.000), // muted
    (0xa3a3a3, 1.000), // muted-foreground
    (0x000000, 0.200), // overlay
    (0x0a0a0a, 1.000), // popover
    (0xfafafa, 1.000), // popover-foreground
    (0xe5e5e5, 1.000), // primary-active
    (0xfafafa, 1.000), // primary
    (0x171717, 1.000), // primary-foreground
    (0xf5f5f5, 1.000), // primary-hover
    (0xf5f5f5, 1.000), // progress-bar
    (0x737373, 1.000), // ring
    (0x171717, 0.000), // scrollbar
    (0x525252, 0.902), // scrollbar-thumb
    (0x525252, 1.000), // scrollbar-thumb-hover
    (0x212121, 1.000), // secondary-active
    (0x262626, 1.000), // secondary
    (0xfafafa, 1.000), // secondary-foreground
    (0x292929, 1.000), // secondary-hover
    (0x1d4ed8, 1.000), // selection
    (0x262626, 1.000), // sidebar-accent
    (0xf5f5f5, 1.000), // sidebar-accent-foreground
    (0x0a0a0a, 1.000), // sidebar
    (0x262626, 1.000), // sidebar-border
    (0xf5f5f5, 1.000), // sidebar-foreground
    (0xf5f5f5, 1.000), // sidebar-primary
    (0x0a0a0a, 1.000), // sidebar-primary-foreground
    (0x171717, 1.000), // skeleton
    (0xfafafa, 1.000), // slider-bar
    (0x0a0a0a, 1.000), // slider-thumb
    (0x171717, 1.000), // status-bar
    (0x262626, 1.000), // status-bar-border
    (0x4ade80, 1.000), // success
    (0x0a0a0a, 1.000), // success-foreground
    (0x404040, 1.000), // switch
    (0x0a0a0a, 1.000), // tab-active
    (0xfafafa, 1.000), // tab-active-foreground
    (0x000000, 0.000), // tab
    (0xd4d4d4, 1.000), // tab-foreground
    (0x171717, 1.000), // tab-bar
    (0x171717, 1.000), // tab-bar-segmented
    (0x1e40af, 0.2), // table-active
    (0x60a5fa, 1.000), // table-active-border
    (0x0a0a0a, 1.000), // table
    (0x171717, 0.4), // table-even
    (0x171717, 1.0), // table-head
    (0x525252, 1.000), // table-head-foreground
    (0x262626, 1.0), // table-hover
    (0x262626, 0.702), // table-row-border
    (0x171717, 1.000), // title-bar
    (0x262626, 1.000), // title-bar-border
    (0xfacc15, 1.000), // warning
    (0x0a0a0a, 1.000), // warning-foreground
    (0x262626, 1.000), // window-border
];

/// The theme's color tokens, with the field names of GPUI-Kit's `ThemeColor`.
/// Each is a token resolved against the current theme where it is used.
#[derive(Clone, Copy, Debug)]
pub struct ThemeColors {
    /// Background for hovered or highlighted items, such as menu rows.
    pub accent: crate::style::Color,
    /// Text on an accent background.
    pub accent_foreground: crate::style::Color,
    /// Background of an accordion.
    pub accordion: crate::style::Color,
    /// Background of the window.
    pub background: crate::style::Color,
    /// Base blue.
    pub blue: crate::style::Color,
    /// Light tint of the base blue.
    pub blue_light: crate::style::Color,
    /// Base cyan.
    pub cyan: crate::style::Color,
    /// Light tint of the base cyan.
    pub cyan_light: crate::style::Color,
    /// Base green.
    pub green: crate::style::Color,
    /// Light tint of the base green.
    pub green_light: crate::style::Color,
    /// Base magenta.
    pub magenta: crate::style::Color,
    /// Light tint of the base magenta.
    pub magenta_light: crate::style::Color,
    /// Base red.
    pub red: crate::style::Color,
    /// Light tint of the base red.
    pub red_light: crate::style::Color,
    /// Base yellow.
    pub yellow: crate::style::Color,
    /// Light tint of the base yellow.
    pub yellow_light: crate::style::Color,
    /// Default border color.
    pub border: crate::style::Color,
    /// The text cursor in inputs.
    pub caret: crate::style::Color,
    /// First chart series color.
    pub chart_1: crate::style::Color,
    /// Second chart series color.
    pub chart_2: crate::style::Color,
    /// Third chart series color.
    pub chart_3: crate::style::Color,
    /// Fourth chart series color.
    pub chart_4: crate::style::Color,
    /// Fifth chart series color.
    pub chart_5: crate::style::Color,
    /// Falling values in a chart, such as a down candle.
    pub chart_bearish: crate::style::Color,
    /// Rising values in a chart, such as an up candle.
    pub chart_bullish: crate::style::Color,
    /// Grid lines in a chart.
    pub chart_grid: crate::style::Color,
    /// Destructive actions and errors.
    pub danger: crate::style::Color,
    /// Text on a danger background.
    pub danger_foreground: crate::style::Color,
    /// Label text in a description list.
    pub description_list_label_foreground: crate::style::Color,
    /// Border shown on an item while it is dragged.
    pub drag_border: crate::style::Color,
    /// Highlight of a place where a dragged item can be dropped.
    pub drop_target: crate::style::Color,
    /// Default text color.
    pub foreground: crate::style::Color,
    /// Background of a group box.
    pub group_box: crate::style::Color,
    /// Text in a group box.
    pub group_box_foreground: crate::style::Color,
    /// Informational messages.
    pub info: crate::style::Color,
    /// Text on an info background.
    pub info_foreground: crate::style::Color,
    /// Border of text inputs and other form controls.
    pub input: crate::style::Color,
    /// Link text while it is pressed.
    pub link_active: crate::style::Color,
    /// Link text.
    pub link: crate::style::Color,
    /// Link text under the pointer.
    pub link_hover: crate::style::Color,
    /// Background of the selected list row.
    pub list_active: crate::style::Color,
    /// Border of the selected list row.
    pub list_active_border: crate::style::Color,
    /// Background of a list.
    pub list: crate::style::Color,
    /// Background of even list rows, for striping.
    pub list_even: crate::style::Color,
    /// Background of a list header.
    pub list_head: crate::style::Color,
    /// Matched text in a filtered list.
    pub list_highlight_foreground: crate::style::Color,
    /// Background of the list row under the pointer.
    pub list_hover: crate::style::Color,
    /// Background of subdued areas.
    pub muted: crate::style::Color,
    /// Secondary, de-emphasized text.
    pub muted_foreground: crate::style::Color,
    /// Backdrop behind modal dialogs and sheets.
    pub overlay: crate::style::Color,
    /// Background of popovers, menus and tooltips.
    pub popover: crate::style::Color,
    /// Text in popovers, menus and tooltips.
    pub popover_foreground: crate::style::Color,
    /// Primary buttons while pressed.
    pub primary_active: crate::style::Color,
    /// Background of primary buttons and other main actions.
    pub primary: crate::style::Color,
    /// Text on a primary background.
    pub primary_foreground: crate::style::Color,
    /// Primary buttons under the pointer.
    pub primary_hover: crate::style::Color,
    /// The filled part of a progress bar.
    pub progress_bar: crate::style::Color,
    /// Focus ring around the focused control.
    pub ring: crate::style::Color,
    /// Scrollbar track.
    pub scrollbar: crate::style::Color,
    /// Scrollbar thumb.
    pub scrollbar_thumb: crate::style::Color,
    /// Scrollbar thumb under the pointer.
    pub scrollbar_thumb_hover: crate::style::Color,
    /// Secondary buttons while pressed.
    pub secondary_active: crate::style::Color,
    /// Background of secondary buttons.
    pub secondary: crate::style::Color,
    /// Text on a secondary background.
    pub secondary_foreground: crate::style::Color,
    /// Secondary buttons under the pointer.
    pub secondary_hover: crate::style::Color,
    /// Background of selected text.
    pub selection: crate::style::Color,
    /// Background of the active or hovered sidebar item.
    pub sidebar_accent: crate::style::Color,
    /// Text on a sidebar accent background.
    pub sidebar_accent_foreground: crate::style::Color,
    /// Background of a sidebar.
    pub sidebar: crate::style::Color,
    /// Border of a sidebar.
    pub sidebar_border: crate::style::Color,
    /// Text in a sidebar.
    pub sidebar_foreground: crate::style::Color,
    /// Primary accents in a sidebar.
    pub sidebar_primary: crate::style::Color,
    /// Text on a sidebar primary background.
    pub sidebar_primary_foreground: crate::style::Color,
    /// Placeholder blocks shown while content loads.
    pub skeleton: crate::style::Color,
    /// The filled track of a slider.
    pub slider_bar: crate::style::Color,
    /// The handle of a slider.
    pub slider_thumb: crate::style::Color,
    /// Background of a status bar.
    pub status_bar: crate::style::Color,
    /// Border of a status bar.
    pub status_bar_border: crate::style::Color,
    /// Success messages and states.
    pub success: crate::style::Color,
    /// Text on a success background.
    pub success_foreground: crate::style::Color,
    /// Track of a switch when it is off.
    pub switch: crate::style::Color,
    /// Background of the selected tab.
    pub tab_active: crate::style::Color,
    /// Text of the selected tab.
    pub tab_active_foreground: crate::style::Color,
    /// Background of an unselected tab.
    pub tab: crate::style::Color,
    /// Text of an unselected tab.
    pub tab_foreground: crate::style::Color,
    /// Background of a tab bar.
    pub tab_bar: crate::style::Color,
    /// Background of a segmented tab bar.
    pub tab_bar_segmented: crate::style::Color,
    /// Background of the selected table row.
    pub table_active: crate::style::Color,
    /// Border of the selected table row.
    pub table_active_border: crate::style::Color,
    /// Background of a table.
    pub table: crate::style::Color,
    /// Background of even table rows, for striping.
    pub table_even: crate::style::Color,
    /// Background of a table header.
    pub table_head: crate::style::Color,
    /// Text in a table header.
    pub table_head_foreground: crate::style::Color,
    /// Background of the table row under the pointer.
    pub table_hover: crate::style::Color,
    /// Lines between table rows.
    pub table_row_border: crate::style::Color,
    /// Background of the title bar.
    pub title_bar: crate::style::Color,
    /// Border under the title bar.
    pub title_bar_border: crate::style::Color,
    /// Warning messages and states.
    pub warning: crate::style::Color,
    /// Text on a warning background.
    pub warning_foreground: crate::style::Color,
    /// Border around the window.
    pub window_border: crate::style::Color,
}

pub(crate) static COLORS: ThemeColors = ThemeColors {
    accent: crate::style::Color::Token(ColorToken::Accent, 1.0),
    accent_foreground: crate::style::Color::Token(ColorToken::AccentForeground, 1.0),
    accordion: crate::style::Color::Token(ColorToken::Accordion, 1.0),
    background: crate::style::Color::Token(ColorToken::Background, 1.0),
    blue: crate::style::Color::Token(ColorToken::BaseBlue, 1.0),
    blue_light: crate::style::Color::Token(ColorToken::BaseBlueLight, 1.0),
    cyan: crate::style::Color::Token(ColorToken::BaseCyan, 1.0),
    cyan_light: crate::style::Color::Token(ColorToken::BaseCyanLight, 1.0),
    green: crate::style::Color::Token(ColorToken::BaseGreen, 1.0),
    green_light: crate::style::Color::Token(ColorToken::BaseGreenLight, 1.0),
    magenta: crate::style::Color::Token(ColorToken::BaseMagenta, 1.0),
    magenta_light: crate::style::Color::Token(ColorToken::BaseMagentaLight, 1.0),
    red: crate::style::Color::Token(ColorToken::BaseRed, 1.0),
    red_light: crate::style::Color::Token(ColorToken::BaseRedLight, 1.0),
    yellow: crate::style::Color::Token(ColorToken::BaseYellow, 1.0),
    yellow_light: crate::style::Color::Token(ColorToken::BaseYellowLight, 1.0),
    border: crate::style::Color::Token(ColorToken::Border, 1.0),
    caret: crate::style::Color::Token(ColorToken::Caret, 1.0),
    chart_1: crate::style::Color::Token(ColorToken::Chart1, 1.0),
    chart_2: crate::style::Color::Token(ColorToken::Chart2, 1.0),
    chart_3: crate::style::Color::Token(ColorToken::Chart3, 1.0),
    chart_4: crate::style::Color::Token(ColorToken::Chart4, 1.0),
    chart_5: crate::style::Color::Token(ColorToken::Chart5, 1.0),
    chart_bearish: crate::style::Color::Token(ColorToken::ChartBearish, 1.0),
    chart_bullish: crate::style::Color::Token(ColorToken::ChartBullish, 1.0),
    chart_grid: crate::style::Color::Token(ColorToken::ChartGrid, 1.0),
    danger: crate::style::Color::Token(ColorToken::Danger, 1.0),
    danger_foreground: crate::style::Color::Token(ColorToken::DangerForeground, 1.0),
    description_list_label_foreground: crate::style::Color::Token(ColorToken::DescriptionListLabelForeground, 1.0),
    drag_border: crate::style::Color::Token(ColorToken::DragBorder, 1.0),
    drop_target: crate::style::Color::Token(ColorToken::DropTarget, 1.0),
    foreground: crate::style::Color::Token(ColorToken::Foreground, 1.0),
    group_box: crate::style::Color::Token(ColorToken::GroupBox, 1.0),
    group_box_foreground: crate::style::Color::Token(ColorToken::GroupBoxForeground, 1.0),
    info: crate::style::Color::Token(ColorToken::Info, 1.0),
    info_foreground: crate::style::Color::Token(ColorToken::InfoForeground, 1.0),
    input: crate::style::Color::Token(ColorToken::InputBorder, 1.0),
    link_active: crate::style::Color::Token(ColorToken::LinkActiveForeground, 1.0),
    link: crate::style::Color::Token(ColorToken::LinkForeground, 1.0),
    link_hover: crate::style::Color::Token(ColorToken::LinkHoverForeground, 1.0),
    list_active: crate::style::Color::Token(ColorToken::ListActive, 1.0),
    list_active_border: crate::style::Color::Token(ColorToken::ListActiveBorder, 1.0),
    list: crate::style::Color::Token(ColorToken::List, 1.0),
    list_even: crate::style::Color::Token(ColorToken::ListEven, 1.0),
    list_head: crate::style::Color::Token(ColorToken::ListHead, 1.0),
    list_highlight_foreground: crate::style::Color::Token(ColorToken::ListHighlightForeground, 1.0),
    list_hover: crate::style::Color::Token(ColorToken::ListHover, 1.0),
    muted: crate::style::Color::Token(ColorToken::Muted, 1.0),
    muted_foreground: crate::style::Color::Token(ColorToken::MutedForeground, 1.0),
    overlay: crate::style::Color::Token(ColorToken::Overlay, 1.0),
    popover: crate::style::Color::Token(ColorToken::Popover, 1.0),
    popover_foreground: crate::style::Color::Token(ColorToken::PopoverForeground, 1.0),
    primary_active: crate::style::Color::Token(ColorToken::PrimaryActive, 1.0),
    primary: crate::style::Color::Token(ColorToken::Primary, 1.0),
    primary_foreground: crate::style::Color::Token(ColorToken::PrimaryForeground, 1.0),
    primary_hover: crate::style::Color::Token(ColorToken::PrimaryHover, 1.0),
    progress_bar: crate::style::Color::Token(ColorToken::ProgressBar, 1.0),
    ring: crate::style::Color::Token(ColorToken::Ring, 1.0),
    scrollbar: crate::style::Color::Token(ColorToken::Scrollbar, 1.0),
    scrollbar_thumb: crate::style::Color::Token(ColorToken::ScrollbarThumb, 1.0),
    scrollbar_thumb_hover: crate::style::Color::Token(ColorToken::ScrollbarThumbHover, 1.0),
    secondary_active: crate::style::Color::Token(ColorToken::SecondaryActive, 1.0),
    secondary: crate::style::Color::Token(ColorToken::Secondary, 1.0),
    secondary_foreground: crate::style::Color::Token(ColorToken::SecondaryForeground, 1.0),
    secondary_hover: crate::style::Color::Token(ColorToken::SecondaryHover, 1.0),
    selection: crate::style::Color::Token(ColorToken::Selection, 1.0),
    sidebar_accent: crate::style::Color::Token(ColorToken::SidebarAccent, 1.0),
    sidebar_accent_foreground: crate::style::Color::Token(ColorToken::SidebarAccentForeground, 1.0),
    sidebar: crate::style::Color::Token(ColorToken::Sidebar, 1.0),
    sidebar_border: crate::style::Color::Token(ColorToken::SidebarBorder, 1.0),
    sidebar_foreground: crate::style::Color::Token(ColorToken::SidebarForeground, 1.0),
    sidebar_primary: crate::style::Color::Token(ColorToken::SidebarPrimary, 1.0),
    sidebar_primary_foreground: crate::style::Color::Token(ColorToken::SidebarPrimaryForeground, 1.0),
    skeleton: crate::style::Color::Token(ColorToken::Skeleton, 1.0),
    slider_bar: crate::style::Color::Token(ColorToken::SliderBar, 1.0),
    slider_thumb: crate::style::Color::Token(ColorToken::SliderThumb, 1.0),
    status_bar: crate::style::Color::Token(ColorToken::StatusBar, 1.0),
    status_bar_border: crate::style::Color::Token(ColorToken::StatusBarBorder, 1.0),
    success: crate::style::Color::Token(ColorToken::Success, 1.0),
    success_foreground: crate::style::Color::Token(ColorToken::SuccessForeground, 1.0),
    switch: crate::style::Color::Token(ColorToken::Switch, 1.0),
    tab_active: crate::style::Color::Token(ColorToken::TabActive, 1.0),
    tab_active_foreground: crate::style::Color::Token(ColorToken::TabActiveForeground, 1.0),
    tab: crate::style::Color::Token(ColorToken::Tab, 1.0),
    tab_foreground: crate::style::Color::Token(ColorToken::TabForeground, 1.0),
    tab_bar: crate::style::Color::Token(ColorToken::TabBar, 1.0),
    tab_bar_segmented: crate::style::Color::Token(ColorToken::TabBarSegmented, 1.0),
    table_active: crate::style::Color::Token(ColorToken::TableActive, 1.0),
    table_active_border: crate::style::Color::Token(ColorToken::TableActiveBorder, 1.0),
    table: crate::style::Color::Token(ColorToken::Table, 1.0),
    table_even: crate::style::Color::Token(ColorToken::TableEven, 1.0),
    table_head: crate::style::Color::Token(ColorToken::TableHead, 1.0),
    table_head_foreground: crate::style::Color::Token(ColorToken::TableHeadForeground, 1.0),
    table_hover: crate::style::Color::Token(ColorToken::TableHover, 1.0),
    table_row_border: crate::style::Color::Token(ColorToken::TableRowBorder, 1.0),
    title_bar: crate::style::Color::Token(ColorToken::TitleBar, 1.0),
    title_bar_border: crate::style::Color::Token(ColorToken::TitleBarBorder, 1.0),
    warning: crate::style::Color::Token(ColorToken::Warning, 1.0),
    warning_foreground: crate::style::Color::Token(ColorToken::WarningForeground, 1.0),
    window_border: crate::style::Color::Token(ColorToken::WindowBorder, 1.0),
};

#[cfg(test)]
mod tests {
    use super::*;

    /// Surfaces a row or cell is drawn on stay dark in the dark theme: a
    /// light value copied from the light table shows as a white band.
    #[test]
    fn dark_surfaces_are_dark() {
        let dark = crate::theme::Theme::dark();
        for token in [ColorToken::List, ColorToken::ListEven, ColorToken::ListHover, ColorToken::ListActive, ColorToken::Table, ColorToken::TableEven, ColorToken::TableHead, ColorToken::TableHover, ColorToken::TableActive, ColorToken::Accent, ColorToken::Muted, ColorToken::Secondary, ColorToken::Popover, ColorToken::Background] {
            let c = dark.color(token);
            let luminance = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
            assert!(luminance * c.a < 0.5, "{token:?} is light in the dark theme: {c:?}");
        }
    }
}

/// Ink on paper (`Theme::wireframe`): white surfaces, black text, borders
/// and filled accents (with white text on them), light gray for hover,
/// active and selection. The empty value for a theme (`Terminal::Value(Theme::wireframe())`).
pub(crate) const WIREFRAME: &[(u32, f32)] = &[
    (0xeeeeee, 1.000), // accent
    (0x000000, 1.000), // accent-foreground
    (0xffffff, 1.000), // accordion
    (0xffffff, 1.000), // background
    (0x000000, 1.000), // base-blue
    (0xffffff, 1.000), // base-blue-light
    (0x000000, 1.000), // base-cyan
    (0xffffff, 1.000), // base-cyan-light
    (0x000000, 1.000), // base-green
    (0xffffff, 1.000), // base-green-light
    (0x000000, 1.000), // base-magenta
    (0xffffff, 1.000), // base-magenta-light
    (0x000000, 1.000), // base-red
    (0xffffff, 1.000), // base-red-light
    (0x000000, 1.000), // base-yellow
    (0xffffff, 1.000), // base-yellow-light
    (0x000000, 1.000), // border
    (0x000000, 1.000), // caret
    (0x000000, 1.000), // chart-1
    (0x000000, 1.000), // chart-2
    (0x000000, 1.000), // chart-3
    (0x000000, 1.000), // chart-4
    (0x000000, 1.000), // chart-5
    (0x000000, 1.000), // chart-bearish
    (0x000000, 1.000), // chart-bullish
    (0x555555, 1.000), // chart-grid
    (0x000000, 1.000), // danger
    (0xffffff, 1.000), // danger-foreground
    (0x555555, 1.000), // description-list-label-foreground
    (0x000000, 1.000), // drag-border
    (0xeeeeee, 1.000), // drop-target
    (0x000000, 1.000), // foreground
    (0xffffff, 1.000), // group-box
    (0x000000, 1.000), // group-box-foreground
    (0x000000, 1.000), // info
    (0xffffff, 1.000), // info-foreground
    (0x000000, 1.000), // input-border
    (0x000000, 1.000), // link-active-foreground
    (0x000000, 1.000), // link-foreground
    (0x000000, 1.000), // link-hover-foreground
    (0xeeeeee, 1.000), // list-active
    (0x000000, 1.000), // list-active-border
    (0xffffff, 1.000), // list
    (0xffffff, 1.000), // list-even
    (0xffffff, 1.000), // list-head
    (0x000000, 1.000), // list-highlight-foreground
    (0xeeeeee, 1.000), // list-hover
    (0xffffff, 1.000), // muted
    (0x555555, 1.000), // muted-foreground
    (0x000000, 0.051), // overlay
    (0xffffff, 1.000), // popover
    (0x000000, 1.000), // popover-foreground
    (0x333333, 1.000), // primary-active
    (0x000000, 1.000), // primary
    (0xffffff, 1.000), // primary-foreground
    (0x333333, 1.000), // primary-hover
    (0x000000, 1.000), // progress-bar
    (0x000000, 1.000), // ring
    (0xffffff, 1.000), // scrollbar
    (0x555555, 1.000), // scrollbar-thumb
    (0x333333, 1.000), // scrollbar-thumb-hover
    (0xeeeeee, 1.000), // secondary-active
    (0xffffff, 1.000), // secondary
    (0x000000, 1.000), // secondary-foreground
    (0xeeeeee, 1.000), // secondary-hover
    (0xdddddd, 1.000), // selection
    (0xeeeeee, 1.000), // sidebar-accent
    (0x000000, 1.000), // sidebar-accent-foreground
    (0xffffff, 1.000), // sidebar
    (0x000000, 1.000), // sidebar-border
    (0x000000, 1.000), // sidebar-foreground
    (0x000000, 1.000), // sidebar-primary
    (0xffffff, 1.000), // sidebar-primary-foreground
    (0xeeeeee, 1.000), // skeleton
    (0x000000, 1.000), // slider-bar
    (0xffffff, 1.000), // slider-thumb
    (0xffffff, 1.000), // status-bar
    (0x000000, 1.000), // status-bar-border
    (0x000000, 1.000), // success
    (0xffffff, 1.000), // success-foreground
    (0xdddddd, 1.000), // switch
    (0xeeeeee, 1.000), // tab-active
    (0x000000, 1.000), // tab-active-foreground
    (0xffffff, 1.000), // tab
    (0x000000, 1.000), // tab-foreground
    (0xffffff, 1.000), // tab-bar
    (0xffffff, 1.000), // tab-bar-segmented
    (0xeeeeee, 1.000), // table-active
    (0x000000, 1.000), // table-active-border
    (0xffffff, 1.000), // table
    (0xffffff, 1.000), // table-even
    (0xffffff, 1.000), // table-head
    (0x000000, 1.000), // table-head-foreground
    (0xeeeeee, 1.000), // table-hover
    (0x000000, 1.000), // table-row-border
    (0xffffff, 1.000), // title-bar
    (0x000000, 1.000), // title-bar-border
    (0x000000, 1.000), // warning
    (0xffffff, 1.000), // warning-foreground
    (0x000000, 1.000), // window-border
];

/// Names other design systems use for the same tokens (shadcn/ui, Radix):
/// one concept, and the name you reach for finds it.
#[allow(non_upper_case_globals)]
impl ColorToken {
    /// A card's surface: the popover surface.
    pub const Card: ColorToken = ColorToken::Popover;
    /// A card's text.
    pub const CardForeground: ColorToken = ColorToken::PopoverForeground;
    /// Destructive actions and errors: danger.
    pub const Destructive: ColorToken = ColorToken::Danger;
    /// Text on a destructive surface.
    pub const DestructiveForeground: ColorToken = ColorToken::DangerForeground;
}
