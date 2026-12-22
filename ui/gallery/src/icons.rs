//! The gallery's navigation and story illustrations, on the kit's 24px icon grid.

use craft_ui::components::{IconKey, IconName};
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::style::Rgba;
use craft_ui::theme::{ColorToken, ThemeExtension};

/// The same subject drawn as a spare outline, a detailed illustration, or a diagram.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum IconStyle { Outline, Detailed, Diagram }

impl ThemeExtension for IconStyle {
    fn derive(theme: &Theme) -> Self {
        if theme.dark { Self::Detailed } else { Self::Outline }
    }
}

macro_rules! diagram {
    ($outline:literal, $drawing:literal) => { $drawing };
    ($outline:literal) => { $outline };
}

macro_rules! catalog {
    ($($name:ident: $kit:ident, $outline:literal, $detail:literal $(, $diagram:literal)?;)+) => {
        #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
        pub(crate) enum GalleryIcon { $($name),+ }

        impl GalleryIcon {
            pub(crate) fn kit(self) -> IconName {
                match self { $(Self::$name => IconName::$kit),+ }
            }

            fn path(self, style: IconStyle) -> &'static str {
                match self { $(Self::$name => match style {
                    IconStyle::Outline => $outline,
                    IconStyle::Detailed => concat!($outline, " ", $detail),
                    IconStyle::Diagram => diagram!($outline $(, $diagram)?),
                }),+ }
            }
        }
    };
}

catalog! {
    Gallery: LayoutDashboard, "M12 2 2 7l10 5 10-5zM2 12l10 5 10-5M2 17l10 5 10-5", "M7 4.5l10 5", "M3 3h18v5H3zM3 11h18v4H3zM3 18h18v3H3z";
    Dashboard: LayoutDashboard, "M3 3h18v18H3zM3 8h18M11 8v13", "M6 5.5h.01M6 13h2m6 0h4m-4 4h2";
    Tasks: CircleCheck, "M6 3h12v18H6zM9 8l1 1 2-2m-3 7 1 1 2-2", "M14 8h1m-1 6h1m-6 4h6";
    Notebook: BookOpen, "M6 3h14v18H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2ZM4 17h16", "M8 7h8m-8 4h5";
    Design: Pencil, "M3 3h18v18H3zM3 7h18M7 11h4v6H7zm7 2 3-2 2 6h-5z", "M5 5h.01m3 0h.01";
    Controls: Settings, "M7 4v6m0 4v6M17 4v10m0 4v2M5 10h4v4H5zm10 4h4v4h-4z", "M3 4h.01M12 12h.01m9 8h.01";
    AsyncData: Download, "M4 4h16v5H4zM4 15h16v5H4zM12 11v2", "M7 6.5h.01m3 0h5m-8 11h.01m3 0h5";
    Reactivity: Refresh, "M5 9a7 7 0 0 1 12-3l3 3m0-5v5h-5M19 15a7 7 0 0 1-12 3l-3-3m0 5v-5h5", "M11 12h2m-1-1v2";
    Overlays: PanelRight, "M3 4h14v12H3zM7 16v4h14V8h-4", "M6 7h8m-8 3h5m6 7h1";
    VirtualList: Menu, "M5 3h14v18H5zM8 7h6m-6 5h6m-6 5h6m2-7v4", "M16 6h.01m0 12h.01";
    Tests: CircleCheck, "M9 3h6m-5 0v6l-5 8a2 2 0 0 0 2 4h10a2 2 0 0 0 2-4l-5-8V3", "M8 15h8m-5 3h.01m3-1h.01";
    ThemeDesigner: Palette, "M12 3a9 9 0 0 0 0 18h1a2 2 0 0 0 1-4 1 1 0 0 1 1-2h2a4 4 0 0 0 4-4c0-4-4-8-9-8Z", "M7 10h.01m3-3h.01m5 1h.01m3 3h.01";
    Button: Square, "M3 8h18v8H3zM9 12h6", "M3 19h18", "M4 8h16v8H4zM8 12h8m-4-8v2m0 12v2";
    Shortcuts: Keyboard, "M3 5h18v14H3zM7 10h.01m5 0h.01m5 0h.01m-9 4h8", "M6 14h.01m12 0h.01";
    Tabs: Folder, "M3 7h6V4h6v3h6v13H3zM3 10h18", "M7 14h10m-10 3h6";
    ToggleGroup: Bold, "M3 7h18v10H3zM9 7v10m6-10v10m-4-5 1 1 2-2", "M5.5 12h.01m13 0h.01";
    Menu: Menu, "M5 4h14v16H5zM8 8h8m-8 4h8m-8 4h5", "M16 16h.01";
    Toggle: CircleCheck, "M4 5h16v14H4zM12 8v4m-2-2a3 3 0 1 0 4 0", "M7 22h10";
    Clipboard: Copy, "M8 5H5v16h14V5h-3M9 3h6v4H9z", "M8 11h8m-8 4h8m-8 3h4";
    DropZone: Upload, "M3 15v5h18v-5M12 17V4m-4 9 4 4 4-4", "M3 11v1m18-1v1M3 7v1m18-1v1";
    Switch: Settings, "M8 7h8a5 5 0 0 1 0 10H8A5 5 0 0 1 8 7Zm8 2a3 3 0 1 1 0 6 3 3 0 0 1 0-6Z", "M7 12h2", "M3 7h18v10H3zM14 9h5v6h-5zM7 12h3";
    Checkbox: Check, "M4 4h16v16H4zM8 12l3 3 5-6", "M2 7v10m20-10v10", "M3 9V3h6m6 0h6v6m0 6v6h-6m-6 0H3v-6M7 12l4 4 6-7";
    Slider: Settings, "M3 12h6m6 0h6M12 9a3 3 0 1 1 0 6 3 3 0 0 1 0-6Z", "M3 16v2m6-2v2m6-2v2m6-2v2", "M3 12h6m6 0h6M9 9h6v6H9z";
    Rating: Star, "M12 3l2.7 5.5 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.8 1-6.1L3.2 9.4l6.1-.9Z", "M21 4v4m-2-2h4";
    TextField: Pencil, "M3 7h18v10H3zM10 10v4m-2-4h4m-4 4h4", "M15 12h3";
    Combobox: ChevronsUpDown, "M3 4h18v6H3zM6 7h5m6-1 1 1 1-1M5 10v10h14V10", "M8 14h6m-6 3h4";
    Label: Pencil, "M3 6h18v12H3zM7 10h6m-6 4h4", "M17 10v4m-2-2h4";
    Field: Pencil, "M4 9h16v7H4zM4 5h7m-7 15h10", "M7 12.5h6m3 0h.01";
    RadioGroup: Circle, "M7 5a3 3 0 1 0 0 6 3 3 0 0 0 0-6Zm0 8a3 3 0 1 0 0 6 3 3 0 0 0 0-6Zm0-5h.01M13 8h7m-7 8h7", "M13 10h4m-4 8h3";
    Fieldset: Inbox, "M3 5h4m10 0h4v15H3V5m7 0h4M6 9h12m-12 5h12", "M6 17h6";
    Form: Check, "M5 3h14v18H5zM8 7h8m-8 4h8m-7 5 2 2 4-4", "M8 9h.01m8 10h.01";
    Calendar: Calendar, "M4 5h16v15H4zM4 9h16M8 3v4m8-4v4", "M8 12h.01m4 0h.01m4 0h.01m-8 4h.01m4 0h.01m4 0h.01", "M4 4h16v16H4zM4 9h16M12 9v11m-8-5h16";
    SearchField: Search, "M2 7h20v10H2zM7 10a2 2 0 1 0 0 4 2 2 0 0 0 0-4Zm1.5 3.5 2 2", "M13 12h6";
    TokenField: Pencil, "M2 6h20v12H2zM5 9h8v6H5zM16 9v6", "M8 11l2 2m0-2-2 2m10-1h2";
    Select: ChevronsUpDown, "M3 5h18v7H3zM14 8l2 2 2-2M6 15h12m-12 4h9", "M6 8.5h5";
    NumberInput: Keyboard, "M3 6h18v12H3zM15 6v12m0-6h6M8 9h2v6m-2 0h4", "M17 10l1-1 1 1m-2 4 1 1 1-1";
    OtpInput: Keyboard, "M2 8h5v8H2zm7 0h6v8H9zm8 0h5v8h-5z", "M4.5 12h.01m7.5 0h.01m7.5 0h.01";
    TimeField: Clock, "M7 4a8 8 0 0 0 0 16m0-13v5l3 2M14 8h7v8h-7z", "M16 12h.01m3 0h.01m-8-6h2m-2 12h2";
    DateField: Calendar, "M3 6h18v12H3zM9 6v12m6-12v12", "M5 12h2m4 0h2m4 0h2M7 3v3m10-3v3";
    DatePicker: Calendar, "M3 5h14v14H3zM3 9h14M7 3v4m6-4v4M16 16l3 3 3-3", "M6 12h.01m4 0h.01m4 0h.01m-8 4h.01m4 0h.01";
    ColorPicker: Palette, "M15 3c-3 4-7 8-7 12a6 6 0 0 0 12 0c0-4-3-8-5-12Z", "M4 15a2 2 0 1 0 0 4 2 2 0 0 0 0-4Zm8-1a2 2 0 0 0 2 2";
    List: Menu, "M5 5h15M5 12h15M5 19h15", "M2 5h.01m0 7h.01m0 7h.01";
    Listbox: Menu, "M4 3h16v18H4zM7 8h10M7 15h10", "M7 11h6m-6 7h8m0-6 1 1 2-2";
    GridList: Menu, "M3 4h18v16H3zM3 12h18M9 4v16", "M5 8l1 1 1-1m-2 8h2m5-8h6m-6 8h6";
    CodeEditor: Code, "M3 4h18v16H3zM3 8h18m-11 3-2 3 2 3m4-6 2 3-2 3", "M6 6h.01m3 0h.01m3 0h.01";
    DiffView: File, "M3 4h18v16H3zM12 4v16M5 12h5m4 0h5m-2.5-2.5v5", "M5 7h5m4 0h5m-14 10h5m4 0h5";
    Tag: Info, "M3 5h9l8 8-7 7-10-10zM7 8h.01", "M12 10l4 4";
    TagGroup: Info, "M2 6h8l4 4-4 4H2zM12 16l3 3 7-7-3-3h-2", "M5 10h.01m3 0h.01m8 5h.01";
    Progress: Minus, "M3 9h18v6H3zM11 9v6M6 12h2", "M6 5h6m-6 14h12", "M3 9h18v6H3zM8 9v6m5-6v6m4-6v6";
    Spinner: Loader, "M19 7a8 8 0 1 1-8-3", "M15 4h.01m2 1h.01";
    Alert: TriangleAlert, "M12 4 3 20h18zM12 10v4m0 3h.01", "M3 9h.01m18 0h.01";
    Avatar: User, "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18Zm0 4a3 3 0 1 1 0 6 3 3 0 0 1 0-6Zm-5 11c1-4 9-4 10 0", "M19 19h2";
    Kbd: Keyboard, "M5 5h14v14H5zM9 14l3-4 3 4m-5-.5h4", "M6 21h12";
    Typography: Bold, "M4 19 10 5l6 14m-9-5h6m2 3 3-6 3 6m-5-2h4", "M4 22h16";
    Toast: Message, "M3 5h18v14H3zM6 14h12m-12 2h8", "M7 10l1 1 2-2m3 1h5";
    LiveAnnouncer: Volume, "M3 10h4l5-4v12l-5-4H3zM15 9a4 4 0 0 1 0 6m3-9a8 8 0 0 1 0 12", "M5 12h.01";
    Table: LayoutDashboard, "M3 4h18v16H3zM3 9h18M3 14h18M10 4v16m6-16v16", "M5.5 6.5h.01m7 0h.01m6 0h.01";
    Badge: Bell, "M5 6h11v11H5zM19 3a3 3 0 1 0 0 6 3 3 0 0 0 0-6Z", "M8 11h5m-5 3h3m8-8h.01";
    Separator: Minus, "M3 12h18M7 7h10m-10 10h10", "M3 7h.01m18 0h.01m-18 10h.01m18 0h.01";
    Skeleton: Loader, "M3 6h7v7H3zM13 7h8m-8 5h5m-15 6h18", "M14 3h4m-1 18h4";
    Empty: Inbox, "M3 13l3-7h12l3 7v6H3zm0 0h6l1 2h4l1-2h6", "M10 9h4";
    DescriptionList: BookOpen, "M4 5h16v14H4zm6 0v14M6 9h2m-2 6h2m5-6h4m-4 6h4", "M4 12h16";
    Carousel: Image, "M7 6h10v12H7zM2 9h2v6H2zm18 0h2v6h-2z", "M9 21h.01m3 0h.01m3 0h.01M9 14l2-3 4 4";
    Chart: ChartBar, "M4 4v16h16M8 16v-4m5 4V8m5 8V5", "M6 9l5-3 4 1 4-4";
    Markdown: File, "M4 4h16v16H4zM7 15V9l3 3 3-3v6m4-5v5m-2-2 2 2 2-2", "M7 17h12";
    Card: Square, "M3 5h18v14H3zM3 9h18M7 13h10", "M7 16h6";
    AspectRatio: Image, "M3 7h18v10H3zM6 14l4-4m0 0H7m3 0v3m8-3-4 4m0 0h3m-3 0v-3", "M3 4h18M3 20h18";
    Collapsible: ChevronDown, "M4 5h16v5H4zM8 13l4 4 4-4", "M5 20h14";
    ControlSizes: Maximize, "M3 15h4v4H3zm7-4h5v8h-5zm8-6h4v14h-4z", "M3 22h19";
    Accordion: ChevronDown, "M4 4h16v16H4zM4 9h16M4 15h16m-4-9 1 1 1-1", "M7 12h7m2 5 1 1 1-1";
    GroupBox: Square, "M3 8h18v12H3zM4 4h8", "M6 12h5m-5 4h8m3-4h1";
    Toolbar: Pencil, "M3 7h18v10H3zM8 10v4m-2-2h4m4 0h4", "M12 8.5v7";
    Resizable: PanelLeft, "M3 4h18v16H3zM12 4v16m-4-10-2 2 2 2m8-4 2 2-2 2", "M12 7h.01m0 10h.01";
    ScrollArea: ChevronsUpDown, "M4 3h16v18H4zM16 6v12m0-8v4M7 7h6m-6 4h6m-6 4h4", "M7 18h5";
    TitleBar: Maximize, "M3 4h18v16H3zM3 9h18m-5-3h3", "M6 6.5h.01m3 0h.01m3 0h.01";
    StatusBar: PanelBottom, "M3 4h18v16H3zM3 15h18m-4 2.5h2", "M6 17.5h1m3 0h1m3 0h.01";
    Header: PanelRight, "M3 5h18v14H3zM3 10h18m-15-2h5", "M17 8h.01m2 0h.01M6 14h8";
    FocusGroup: Keyboard, "M3 8h5v8H3zm13 0h5v8h-5zM10 12h4m-1-1 1 1-1 1", "M2 6h7m-7 12h7";
    Stepper: ChevronsRight, "M5 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6Zm7 0a3 3 0 1 0 0 6 3 3 0 0 0 0-6Zm7 0a3 3 0 1 0 0 6 3 3 0 0 0 0-6Z", "M4 12l1 1 1-2m6 1h.01";
    Breadcrumb: ChevronRight, "M3 12h3m3-3 3 3-3 3m5-3h2m3-3 3 3-3 3", "M3 17h3m8 0h2";
    Sidebar: PanelLeft, "M3 4h18v16H3zM10 4v16M5.5 8h2m-2 4h2m-2 4h2", "M13 8h5m-5 4h4";
    Pagination: ChevronsRight, "M4 9l-3 3 3 3m16-6 3 3-3 3M8 9h8v6H8z", "M12 11v2m-1 0h2";
    Link: ExternalLink, "M10 8l2-2a4 4 0 0 1 6 6l-2 2m-2 2-2 2a4 4 0 0 1-6-6l2-2m1 5 6-6", "M19 5h.01m-14 14h.01";
    MenuBar: Menu, "M2 4h20v6H2zM7 10v10h12V10M5 7h3m3 0h3m3 0h2", "M10 14h6m-6 3h4";
    Tree: Folder, "M4 4v15m0-11h5m-5 9h5m3-12h8v6h-8zm0 9h8v6h-8z", "M14 8h3m-3 9h3";
    Settings: Settings, "M3 7h18M3 17h18M8 4v6m8 4v6", "M8 7h.01m8 10h.01";
    Landmarks: LayoutDashboard, "M3 4h18v16H3zM3 8h18M3 16h18m-12-8v8", "M12 11h6m-6 2h3m-8-1h.01";
    Dialog: Square, "M2 4h20v16H2zM6 7h12v10H6zm8 7h2", "M8 10h8m-8 2h4";
    AlertDialog: TriangleAlert, "M3 5h18v14H3zM12 8v4m0 2h.01", "M8 16h3m3 0h3";
    Popover: Message, "M5 4h14v9h-6l-2 2v-2H5zM8 18h8v3H8z", "M8 7h8m-8 3h5";
    Tooltip: Info, "M5 5h14v8h-5l-2 3-2-3H5zm7 12 2 4", "M8 9h8";
    HoverCard: User, "M4 4h16v12H4zM9 7a2 2 0 1 0 0 4 2 2 0 0 0 0-4Zm4 1h4m-4 4h4M12 17l2 4", "M6 14h5";
    Sheet: PanelRight, "M3 4h18v16H3zM12 4v16m3-9h3m-3 4h3", "M6 12h3m-2-2 2 2-2 2";
    ContextMenu: EllipsisVertical, "M8 4h12v13h-7M4 12v9l2-3 3 1z", "M11 8h6m-6 4h4";
    CommandPalette: Terminal, "M3 4h18v16H3zM6 7l3 3-3 3m6 0h5", "M6 16h11";
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Glyph { icon: GalleryIcon, path: &'static str }

impl IconKey for Glyph {
    fn path(&self) -> &'static str { self.path }
    fn label(&self) -> rx::Text { self.icon.kit().label() }
}

fn palette(theme: &Theme) -> (Rgba, Rgba, Rgba) {
    let surface = theme.color(ColorToken::Background);
    let primary = theme.color(ColorToken::Primary);
    let line = theme.color(ColorToken::Border);
    if theme.extension::<IconStyle>() == IconStyle::Diagram {
        return (surface, theme.color(ColorToken::Foreground), line);
    }
    let background = primary.with_alpha(if theme.dark { 0.16 } else { 0.10 }).over(surface);
    let accent = theme.color(ColorToken::LinkForeground).over(background);
    let ink = if accent.contrast_ratio(background) >= 3.0 { accent } else { theme.color(ColorToken::Foreground) };
    let border = primary.with_alpha(if theme.dark { 0.28 } else { 0.18 }).over(surface);
    (background, ink, border)
}

/// Only the decorative glyph is replaced when a preset changes its drawing.
pub(crate) fn glyph<'b>(icon: GalleryIcon, size: f32) -> rx::View<'b> {
    rx::dynamic_element(move |cx| {
        let style = env::get(cx, env::Theme).extension::<IconStyle>();
        icon.path(style)
    }, move |_, path| rx::icon(Glyph { icon, path }).size(Axes::BOTH, px(size)))
}

pub(crate) fn tile<'b>(icon: GalleryIcon, size: f32) -> rx::Element<'b> {
    rx::row().size(Axes::BOTH, px(size)).flex_shrink_0().items_center().justify_center().border_1().rounded_theme()
        .style_with(|cx, style| {
            let theme = env::get(cx, env::Theme);
            let (background, foreground, border) = palette(&theme);
            style.bg(background).text_color(foreground).border_color(Sides::ALL, border)
        })
        .child(glyph(icon, size * 0.66))
}


/// Keep the navigation glyphs quiet beside their labels. The active
/// glyph sits on the same tinted surface as its entire row.
pub(crate) fn nav_icon<'b>(icon: GalleryIcon, selected: impl Fn(&rx::Ctx<'b>) -> bool + 'b) -> rx::Element<'b> {
    rx::row().size_6().flex_shrink_0().items_center().justify_center()
        .text_color(colors().muted_foreground)
        .style_with(move |cx, s| {
            if env::get(cx, env::Theme).extension::<IconStyle>() == IconStyle::Diagram {
                s.bg(colors().background).text_color(colors().foreground)
            } else if selected(cx) {
                s.bg(colors().sidebar_accent).text_color(colors().sidebar_accent_foreground)
            } else {
                s
            }
        })
        .child(glyph(icon, 18.0))
}

pub(crate) fn brand<'b>() -> rx::Element<'b> {
    rx::row().size_9().flex_shrink_0().items_center().justify_center().rounded_theme()
        .bg(colors().primary).text_color(colors().primary_foreground)
        .child(glyph(GalleryIcon::Gallery, 22.0))
}
