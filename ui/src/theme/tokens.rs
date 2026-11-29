//! The default light and dark themes: shadcn's neutral palette, with the
//! token names of GPUI-Kit's default theme as Tailwind color names
//! (`primary.hover.background` is `primary-hover`). Generated from the
//! theme's color table.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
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
    (0xef4444, 1.000), // danger
    (0xfafafa, 1.000), // danger-foreground
    (0x171717, 1.000), // description-list-label-foreground
    (0x3b82f6, 1.000), // drag-border
    (0x3b82f6, 0.251), // drop-target
    (0x0a0a0a, 1.000), // foreground
    (0xf5f5f5, 1.000), // group-box
    (0x171717, 1.000), // group-box-foreground
    (0x06b6d4, 1.000), // info
    (0xfafafa, 1.000), // info-foreground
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
    (0x737373, 1.000), // muted-foreground
    (0x000000, 0.051), // overlay
    (0xffffff, 1.000), // popover
    (0x0a0a0a, 1.000), // popover-foreground
    (0x0a0a0a, 1.000), // primary-active
    (0x171717, 1.000), // primary
    (0xfafafa, 1.000), // primary-foreground
    (0x262626, 1.000), // primary-hover
    (0x171717, 1.000), // progress-bar
    (0xa3a3a3, 1.000), // ring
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
    (0x22c55e, 1.000), // success
    (0xfafafa, 1.000), // success-foreground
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
    (0xfafafa, 1.000), // warning-foreground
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
    (0xdc2626, 1.000), // danger-foreground
    (0xf5f5f5, 1.000), // description-list-label-foreground
    (0x3b82f6, 1.000), // drag-border
    (0x3b82f6, 0.098), // drop-target
    (0xfafafa, 1.000), // foreground
    (0x0a0a0a, 1.000), // group-box
    (0xfafafa, 1.000), // group-box-foreground
    (0x22d3ee, 1.000), // info
    (0x0891b2, 1.000), // info-foreground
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
    (0xf5f5f5, 1.000), // list-hover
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
    (0x16a34a, 1.000), // success-foreground
    (0x404040, 1.000), // switch
    (0x0a0a0a, 1.000), // tab-active
    (0xfafafa, 1.000), // tab-active-foreground
    (0x000000, 0.000), // tab
    (0xd4d4d4, 1.000), // tab-foreground
    (0x171717, 1.000), // tab-bar
    (0x171717, 1.000), // tab-bar-segmented
    (0xbfdbfe, 0.200), // table-active
    (0x60a5fa, 1.000), // table-active-border
    (0x0a0a0a, 1.000), // table
    (0xfafafa, 1.000), // table-even
    (0xfafafa, 1.000), // table-head
    (0x525252, 1.000), // table-head-foreground
    (0xf5f5f5, 1.000), // table-hover
    (0x262626, 0.702), // table-row-border
    (0x171717, 1.000), // title-bar
    (0x262626, 1.000), // title-bar-border
    (0xfacc15, 1.000), // warning
    (0xca8a04, 1.000), // warning-foreground
    (0x262626, 1.000), // window-border
];

/// The theme's color tokens, with the field names of GPUI-Kit's `ThemeColor`.
/// Each is a token resolved against the current theme where it is used.
#[derive(Clone, Copy, Debug)]
pub struct ThemeColors {
    pub accent: crate::style::Color,
    pub accent_foreground: crate::style::Color,
    pub accordion: crate::style::Color,
    pub background: crate::style::Color,
    pub blue: crate::style::Color,
    pub blue_light: crate::style::Color,
    pub cyan: crate::style::Color,
    pub cyan_light: crate::style::Color,
    pub green: crate::style::Color,
    pub green_light: crate::style::Color,
    pub magenta: crate::style::Color,
    pub magenta_light: crate::style::Color,
    pub red: crate::style::Color,
    pub red_light: crate::style::Color,
    pub yellow: crate::style::Color,
    pub yellow_light: crate::style::Color,
    pub border: crate::style::Color,
    pub caret: crate::style::Color,
    pub chart_1: crate::style::Color,
    pub chart_2: crate::style::Color,
    pub chart_3: crate::style::Color,
    pub chart_4: crate::style::Color,
    pub chart_5: crate::style::Color,
    pub chart_bearish: crate::style::Color,
    pub chart_bullish: crate::style::Color,
    pub chart_grid: crate::style::Color,
    pub danger: crate::style::Color,
    pub danger_foreground: crate::style::Color,
    pub description_list_label_foreground: crate::style::Color,
    pub drag_border: crate::style::Color,
    pub drop_target: crate::style::Color,
    pub foreground: crate::style::Color,
    pub group_box: crate::style::Color,
    pub group_box_foreground: crate::style::Color,
    pub info: crate::style::Color,
    pub info_foreground: crate::style::Color,
    pub input: crate::style::Color,
    pub link_active: crate::style::Color,
    pub link: crate::style::Color,
    pub link_hover: crate::style::Color,
    pub list_active: crate::style::Color,
    pub list_active_border: crate::style::Color,
    pub list: crate::style::Color,
    pub list_even: crate::style::Color,
    pub list_head: crate::style::Color,
    pub list_highlight_foreground: crate::style::Color,
    pub list_hover: crate::style::Color,
    pub muted: crate::style::Color,
    pub muted_foreground: crate::style::Color,
    pub overlay: crate::style::Color,
    pub popover: crate::style::Color,
    pub popover_foreground: crate::style::Color,
    pub primary_active: crate::style::Color,
    pub primary: crate::style::Color,
    pub primary_foreground: crate::style::Color,
    pub primary_hover: crate::style::Color,
    pub progress_bar: crate::style::Color,
    pub ring: crate::style::Color,
    pub scrollbar: crate::style::Color,
    pub scrollbar_thumb: crate::style::Color,
    pub scrollbar_thumb_hover: crate::style::Color,
    pub secondary_active: crate::style::Color,
    pub secondary: crate::style::Color,
    pub secondary_foreground: crate::style::Color,
    pub secondary_hover: crate::style::Color,
    pub selection: crate::style::Color,
    pub sidebar_accent: crate::style::Color,
    pub sidebar_accent_foreground: crate::style::Color,
    pub sidebar: crate::style::Color,
    pub sidebar_border: crate::style::Color,
    pub sidebar_foreground: crate::style::Color,
    pub sidebar_primary: crate::style::Color,
    pub sidebar_primary_foreground: crate::style::Color,
    pub skeleton: crate::style::Color,
    pub slider_bar: crate::style::Color,
    pub slider_thumb: crate::style::Color,
    pub status_bar: crate::style::Color,
    pub status_bar_border: crate::style::Color,
    pub success: crate::style::Color,
    pub success_foreground: crate::style::Color,
    pub switch: crate::style::Color,
    pub tab_active: crate::style::Color,
    pub tab_active_foreground: crate::style::Color,
    pub tab: crate::style::Color,
    pub tab_foreground: crate::style::Color,
    pub tab_bar: crate::style::Color,
    pub tab_bar_segmented: crate::style::Color,
    pub table_active: crate::style::Color,
    pub table_active_border: crate::style::Color,
    pub table: crate::style::Color,
    pub table_even: crate::style::Color,
    pub table_head: crate::style::Color,
    pub table_head_foreground: crate::style::Color,
    pub table_hover: crate::style::Color,
    pub table_row_border: crate::style::Color,
    pub title_bar: crate::style::Color,
    pub title_bar_border: crate::style::Color,
    pub warning: crate::style::Color,
    pub warning_foreground: crate::style::Color,
    pub window_border: crate::style::Color,
}

pub(crate) static COLORS: ThemeColors = ThemeColors {
    accent: crate::style::Color::Token(0, 1.0),
    accent_foreground: crate::style::Color::Token(1, 1.0),
    accordion: crate::style::Color::Token(2, 1.0),
    background: crate::style::Color::Token(3, 1.0),
    blue: crate::style::Color::Token(4, 1.0),
    blue_light: crate::style::Color::Token(5, 1.0),
    cyan: crate::style::Color::Token(6, 1.0),
    cyan_light: crate::style::Color::Token(7, 1.0),
    green: crate::style::Color::Token(8, 1.0),
    green_light: crate::style::Color::Token(9, 1.0),
    magenta: crate::style::Color::Token(10, 1.0),
    magenta_light: crate::style::Color::Token(11, 1.0),
    red: crate::style::Color::Token(12, 1.0),
    red_light: crate::style::Color::Token(13, 1.0),
    yellow: crate::style::Color::Token(14, 1.0),
    yellow_light: crate::style::Color::Token(15, 1.0),
    border: crate::style::Color::Token(16, 1.0),
    caret: crate::style::Color::Token(17, 1.0),
    chart_1: crate::style::Color::Token(18, 1.0),
    chart_2: crate::style::Color::Token(19, 1.0),
    chart_3: crate::style::Color::Token(20, 1.0),
    chart_4: crate::style::Color::Token(21, 1.0),
    chart_5: crate::style::Color::Token(22, 1.0),
    chart_bearish: crate::style::Color::Token(23, 1.0),
    chart_bullish: crate::style::Color::Token(24, 1.0),
    chart_grid: crate::style::Color::Token(25, 1.0),
    danger: crate::style::Color::Token(26, 1.0),
    danger_foreground: crate::style::Color::Token(27, 1.0),
    description_list_label_foreground: crate::style::Color::Token(28, 1.0),
    drag_border: crate::style::Color::Token(29, 1.0),
    drop_target: crate::style::Color::Token(30, 1.0),
    foreground: crate::style::Color::Token(31, 1.0),
    group_box: crate::style::Color::Token(32, 1.0),
    group_box_foreground: crate::style::Color::Token(33, 1.0),
    info: crate::style::Color::Token(34, 1.0),
    info_foreground: crate::style::Color::Token(35, 1.0),
    input: crate::style::Color::Token(36, 1.0),
    link_active: crate::style::Color::Token(37, 1.0),
    link: crate::style::Color::Token(38, 1.0),
    link_hover: crate::style::Color::Token(39, 1.0),
    list_active: crate::style::Color::Token(40, 1.0),
    list_active_border: crate::style::Color::Token(41, 1.0),
    list: crate::style::Color::Token(42, 1.0),
    list_even: crate::style::Color::Token(43, 1.0),
    list_head: crate::style::Color::Token(44, 1.0),
    list_highlight_foreground: crate::style::Color::Token(45, 1.0),
    list_hover: crate::style::Color::Token(46, 1.0),
    muted: crate::style::Color::Token(47, 1.0),
    muted_foreground: crate::style::Color::Token(48, 1.0),
    overlay: crate::style::Color::Token(49, 1.0),
    popover: crate::style::Color::Token(50, 1.0),
    popover_foreground: crate::style::Color::Token(51, 1.0),
    primary_active: crate::style::Color::Token(52, 1.0),
    primary: crate::style::Color::Token(53, 1.0),
    primary_foreground: crate::style::Color::Token(54, 1.0),
    primary_hover: crate::style::Color::Token(55, 1.0),
    progress_bar: crate::style::Color::Token(56, 1.0),
    ring: crate::style::Color::Token(57, 1.0),
    scrollbar: crate::style::Color::Token(58, 1.0),
    scrollbar_thumb: crate::style::Color::Token(59, 1.0),
    scrollbar_thumb_hover: crate::style::Color::Token(60, 1.0),
    secondary_active: crate::style::Color::Token(61, 1.0),
    secondary: crate::style::Color::Token(62, 1.0),
    secondary_foreground: crate::style::Color::Token(63, 1.0),
    secondary_hover: crate::style::Color::Token(64, 1.0),
    selection: crate::style::Color::Token(65, 1.0),
    sidebar_accent: crate::style::Color::Token(66, 1.0),
    sidebar_accent_foreground: crate::style::Color::Token(67, 1.0),
    sidebar: crate::style::Color::Token(68, 1.0),
    sidebar_border: crate::style::Color::Token(69, 1.0),
    sidebar_foreground: crate::style::Color::Token(70, 1.0),
    sidebar_primary: crate::style::Color::Token(71, 1.0),
    sidebar_primary_foreground: crate::style::Color::Token(72, 1.0),
    skeleton: crate::style::Color::Token(73, 1.0),
    slider_bar: crate::style::Color::Token(74, 1.0),
    slider_thumb: crate::style::Color::Token(75, 1.0),
    status_bar: crate::style::Color::Token(76, 1.0),
    status_bar_border: crate::style::Color::Token(77, 1.0),
    success: crate::style::Color::Token(78, 1.0),
    success_foreground: crate::style::Color::Token(79, 1.0),
    switch: crate::style::Color::Token(80, 1.0),
    tab_active: crate::style::Color::Token(81, 1.0),
    tab_active_foreground: crate::style::Color::Token(82, 1.0),
    tab: crate::style::Color::Token(83, 1.0),
    tab_foreground: crate::style::Color::Token(84, 1.0),
    tab_bar: crate::style::Color::Token(85, 1.0),
    tab_bar_segmented: crate::style::Color::Token(86, 1.0),
    table_active: crate::style::Color::Token(87, 1.0),
    table_active_border: crate::style::Color::Token(88, 1.0),
    table: crate::style::Color::Token(89, 1.0),
    table_even: crate::style::Color::Token(90, 1.0),
    table_head: crate::style::Color::Token(91, 1.0),
    table_head_foreground: crate::style::Color::Token(92, 1.0),
    table_hover: crate::style::Color::Token(93, 1.0),
    table_row_border: crate::style::Color::Token(94, 1.0),
    title_bar: crate::style::Color::Token(95, 1.0),
    title_bar_border: crate::style::Color::Token(96, 1.0),
    warning: crate::style::Color::Token(97, 1.0),
    warning_foreground: crate::style::Color::Token(98, 1.0),
    window_border: crate::style::Color::Token(99, 1.0),
};
