//! Icons: Lucide's outline icons (ISC license) as path data on its 24 × 24
//! grid, stroked in the current text color.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::style::{Styled, StyleRefinement};
use crate::reactive::Scope;
use crate::view::{IntoView, TextSource, View, icon_element};

macro_rules! icons {
    ($($name:ident => $data:expr),* $(,)?) => {
        /// An icon, as GPUI-Kit's `IconName`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum IconName { $($name),* }

        impl IconName {
            /// The icon's path data.
            pub fn path(self) -> &'static str {
                match self { $(IconName::$name => $data),* }
            }

            /// The icon's name, `ChevronDown`.
            pub fn name(self) -> &'static str {
                match self { $(IconName::$name => ::core::stringify!($name)),* }
            }

            /// Every icon, for galleries.
            pub fn all() -> &'static [IconName] {
                &[$(IconName::$name),*]
            }
        }
    };
}

const CIRCLE: &str = "M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20z";

icons! {
    Check => "M20 6 9 17l-5-5",
    Close => "M18 6 6 18M6 6l12 12",
    Plus => "M5 12h14M12 5v14",
    Minus => "M5 12h14",
    ChevronDown => "m6 9 6 6 6-6",
    ChevronUp => "m18 15-6-6-6 6",
    ChevronLeft => "m15 18-6-6 6-6",
    ChevronRight => "m9 18 6-6-6-6",
    ChevronsUpDown => "m7 15 5 5 5-5M7 9l5-5 5 5",
    ChevronsLeft => "m11 17-5-5 5-5M18 17l-5-5 5-5",
    ChevronsRight => "m6 17 5-5-5-5M13 17l5-5-5-5",
    Search => "M21 21l-4.34-4.34M3 11a8 8 0 1 0 16 0a8 8 0 1 0-16 0",
    Menu => "M4 12h16M4 6h16M4 18h16",
    Ellipsis => "M5 12h.01M12 12h.01M19 12h.01",
    EllipsisVertical => "M12 5h.01M12 12h.01M12 19h.01",
    Info => "M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20zM12 16v-4M12 8h.01",
    CircleAlert => "M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20zM12 8v4M12 16h.01",
    TriangleAlert => "M21.73 18l-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3zM12 9v4M12 17h.01",
    CircleCheck => "M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20zm-3 10 2 2 4-4",
    CircleX => "M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20zm3 7-6 6M9 9l6 6",
    Circle => CIRCLE,
    Loader => "M21 12a9 9 0 1 1-6.219-8.56",
    Eye => "M2.06 12.35a1 1 0 0 1 0-.7 10.75 10.75 0 0 1 19.88 0 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-19.88 0M9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0",
    EyeOff => "M10.73 5.08A10.43 10.43 0 0 1 12 5c7 0 10 7 10 7a13.16 13.16 0 0 1-1.67 2.68M6.61 6.61A13.53 13.53 0 0 0 2 12s3 7 10 7a9.74 9.74 0 0 0 5.39-1.61M2 2l20 20M14.12 14.12a3 3 0 1 1-4.24-4.24",
    Calendar => "M8 2v4M16 2v4M3 10h18M5 4h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z",
    Clock => "M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20zM12 6v6l4 2",
    User => "M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2M8 7a4 4 0 1 0 8 0a4 4 0 1 0-8 0",
    Settings => "M20 7h-9M14 17H5M14 17a3 3 0 1 0 6 0a3 3 0 1 0-6 0M4 7a3 3 0 1 0 6 0a3 3 0 1 0-6 0",
    Sun => "M8 12a4 4 0 1 0 8 0a4 4 0 1 0-8 0M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41",
    Moon => "M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9z",
    Bell => "M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9M10.3 21a1.94 1.94 0 0 0 3.4 0",
    Copy => "M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2V10a2 2 0 0 1 2-2zM4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2",
    Trash => "M3 6h18M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2",
    Pencil => "M21.17 6.81a1 1 0 0 0-3.99-3.99L3.84 16.17a2 2 0 0 0-.5.83l-1.32 4.35a.5.5 0 0 0 .62.62l4.35-1.32a2 2 0 0 0 .83-.5zM15 5l4 4",
    Star => "M11.53 2.3a.53.53 0 0 1 .94 0l2.31 4.68a2.12 2.12 0 0 0 1.6 1.16l5.16.76a.53.53 0 0 1 .3.9l-3.74 3.64a2.12 2.12 0 0 0-.61 1.88l.88 5.14a.53.53 0 0 1-.77.56l-4.62-2.43a2.12 2.12 0 0 0-1.97 0L6.4 21.01a.53.53 0 0 1-.77-.56l.88-5.14a2.12 2.12 0 0 0-.61-1.88L2.16 9.79a.53.53 0 0 1 .3-.9l5.16-.76a2.12 2.12 0 0 0 1.6-1.16z",
    Heart => "M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7z",
    ArrowUp => "m5 12 7-7 7 7M12 19V5",
    ArrowDown => "M12 5v14M19 12l-7 7-7-7",
    ArrowLeft => "m12 19-7-7 7-7M19 12H5",
    ArrowRight => "M5 12h14M12 5l7 7-7 7",
    PanelLeft => "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM9 3v18",
    PanelRight => "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM15 3v18",
    PanelBottom => "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM3 15h18",
    Inbox => "M22 12h-6l-2 3h-4l-2-3H2M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z",
    Folder => "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2z",
    FolderOpen => "m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2",
    File => "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7zM14 2v4a2 2 0 0 0 2 2h4",
    ExternalLink => "M15 3h6v6M10 14 21 3M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6",
    Globe => "M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20zM12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20M2 12h20",
    Mail => "M4 4h16a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM22 6l-10 7L2 6",
    Send => "M14.54 21.69a.5.5 0 0 0 .94-.02l6.5-19a.5.5 0 0 0-.64-.64l-19 6.5a.5.5 0 0 0-.02.94l7.93 3.18a2 2 0 0 1 1.11 1.11zM21.85 2.15 10.91 13.09",
    Mic => "M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3zM19 10v2a7 7 0 0 1-14 0v-2M12 19v3",
    Image => "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM7 9a2 2 0 1 0 4 0a2 2 0 1 0-4 0M21 15l-3.09-3.09a2 2 0 0 0-2.82 0L6 21",
    Paperclip => "m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48",
    Message => "M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z",
    House => "M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8M3 10a2 2 0 0 1 .71-1.53l7-6a2 2 0 0 1 2.58 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
    LayoutDashboard => "M3 3h7v9H3zM14 3h7v5h-7zM14 12h7v9h-7zM3 16h7v5H3z",
    Bot => "M12 8V4H8M6 8h12a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2zM2 14h2M20 14h2M15 13v2M9 13v2",
    ChartBar => "M3 3v16a2 2 0 0 0 2 2h16M7 16h8M7 11h12M7 6h3",
    ChartPie => "M21 12c.55 0 1-.45.98-1A10 10 0 0 0 13 2.02c-.55-.03-1 .42-1 .98v8a1 1 0 0 0 1 1zM21.21 15.89A10 10 0 1 1 8 2.83",
    SortAscending => "m3 8 4-4 4 4M7 4v16M11 12h4M11 16h7M11 20h10",
    SortDescending => "m3 16 4 4 4-4M7 20V4M11 4h10M11 8h7M11 12h4",
    GripVertical => "M9 12h.01M9 5h.01M9 19h.01M15 12h.01M15 5h.01M15 19h.01",
    Maximize => "M8 3H5a2 2 0 0 0-2 2v3M21 8V5a2 2 0 0 0-2-2h-3M16 21h3a2 2 0 0 0 2-2v-3M3 16v3a2 2 0 0 0 2 2h3",
    Minimize => "M5 12h14",
    Bold => "M6 12h9a4 4 0 0 1 0 8H7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h7a4 4 0 0 1 0 8",
    Italic => "M19 4h-9M14 20H5M15 4 9 20",
    Underline => "M6 4v6a6 6 0 0 0 12 0V4M4 20h16",
    Code => "m16 18 6-6-6-6M8 6l-6 6 6 6",
    BookOpen => "M12 7v14M3 18a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6a3 3 0 0 0-3 3 3 3 0 0 0-3-3z",
    Palette => "M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8zM13.5 6.5h.01M17.5 10.5h.01M6.5 12.5h.01M8.5 7.5h.01",
    Filter => "M22 3H2l8 9.46V19l4 2v-8.54z",
    Download => "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5 5-5M12 15V3",
    Upload => "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M17 8l-5-5-5 5M12 3v12",
    Refresh => "M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8M21 3v5h-5M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16M8 16H3v5",
    Undo => "M3 7v6h6M21 17a9 9 0 0 0-9-9 9 9 0 0 0-6 2.3L3 13",
    Redo => "M21 7v6h-6M3 17a9 9 0 0 1 9-9 9 9 0 0 1 6 2.3l3 2.7",
    Square => "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
    Dot => "M11 12a1 1 0 1 0 2 0a1 1 0 1 0-2 0",
    Keyboard => "M2 6h20v12H2zM6 10h.01M10 10h.01M14 10h.01M18 10h.01M8 14h8",
    Terminal => "M4 17l6-6-6-6M12 19h8",
    Github => "M15 22v-4a4.8 4.8 0 0 0-1-3.5c3 0 6-2 6-5.5.08-1.25-.27-2.48-1-3.5.28-1.15.28-2.35 0-3.5 0 0-1 0-3 1.5-2.64-.5-5.36-.5-8 0C6 2 5 2 5 2c-.3 1.15-.3 2.35 0 3.5A5.4 5.4 0 0 0 4 9c0 3.5 3 5.5 6 5.5-.39.49-.68 1.05-.85 1.65S8.93 17.38 9 18v4M9 18c-4.51 2-5-2-7-2",
    Volume => "M11 4.7a.7.7 0 0 0-1.2-.5L6.4 7.6A1.4 1.4 0 0 1 5.4 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.4a1.4 1.4 0 0 1 1 .4l3.4 3.4a.7.7 0 0 0 1.2-.5zM16 9a5 5 0 0 1 0 6M19.36 18.36a9 9 0 0 0 0-12.73",
    Play => "M6 3l14 9-14 9z",
    Pause => "M14 4h4v16h-4zM6 4h4v16H6z",
    Building => "M6 22V4a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v18zM6 12H4a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2h2M18 9h2a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-2M10 6h4M10 10h4M10 14h4M10 18h4",
    CreditCard => "M4 5h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM2 10h20",
    LogOut => "M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4M16 17l5-5-5-5M21 12H9",
    TrendingUp => "M22 7l-8.5 8.5-5-5L2 17M16 7h6v6",
    TrendingDown => "M22 17l-8.5-8.5-5 5L2 7M16 17h6v-6",
}

/// Anything drawn as an icon (`STYLING.md` §4.8): the kit's [`IconName`]s
/// and an app's own (`enum AppIcon { Logo }` with its paths). An icon
/// always has a name, so an icon-only button can always be named.
pub trait IconKey: crate::name::Name {
    /// The path data, on a 24 × 24 grid, stroked.
    fn path(&self) -> &'static str;
    /// What it is called (a message: `msg(AppMessage::Logo)`).
    fn label(&self) -> TextSource<'static>;
    /// The path drawn right to left (`Dir::Rtl`), for an icon that points
    /// along the line (an arrow, a chevron); `None` draws it as it is.
    fn mirrored(&self) -> Option<&'static str> { None }
}

impl IconKey for IconName {
    /// The nearest [`IconSet`]'s path for it, else the kit's (Lucide).
    fn path(&self) -> &'static str {
        crate::reactive::ambient_context_value::<InstalledIcons, _>(|icons| icons.0.resolved.path(*self)).flatten().unwrap_or_else(|| IconName::path(*self))
    }

    /// `KitMessage::Icon(self)`: "Chevron down".
    fn label(&self) -> TextSource<'static> {
        crate::view::msg(crate::strings::KitMessage::Icon(*self))
    }

    /// Arrows and chevrons along the line point the other way: each draws
    /// its mirror image's path (Lucide's pairs mirror exactly).
    fn mirrored(&self) -> Option<&'static str> {
        let pair = match self {
            IconName::ChevronLeft => IconName::ChevronRight,
            IconName::ChevronRight => IconName::ChevronLeft,
            IconName::ChevronsLeft => IconName::ChevronsRight,
            IconName::ChevronsRight => IconName::ChevronsLeft,
            IconName::ArrowLeft => IconName::ArrowRight,
            IconName::ArrowRight => IconName::ArrowLeft,
            _ => return None,
        };
        Some(IconKey::path(&pair))
    }
}

/// The kit's icons restyled wholesale: a path for each [`IconName`] it
/// draws differently (`None`: the kit's).
pub trait IconSet: 'static {
    fn path(&self, icon: IconName) -> Option<&'static str>;
}

/// A shared icon set: what a provider resolves to, and a `Terminal::Value`
/// for `with_icons_as`.
pub type SharedIcons = alloc::rc::Rc<dyn IconSet>;

/// The kit's own icons (no override).
#[derive(Clone, Copy, Debug, Default)]
pub struct KitIcons;

impl IconSet for KitIcons {
    fn path(&self, _icon: IconName) -> Option<&'static str> { None }
}

/// `own` over `base`: `own`'s path where it has one, `base`'s otherwise.
struct LayeredIcons {
    base: SharedIcons,
    own: SharedIcons,
}

impl IconSet for LayeredIcons {
    fn path(&self, icon: IconName) -> Option<&'static str> { self.own.path(icon).or_else(|| self.base.path(icon)) }
}

/// The icon provider in a subtree (`crate::inherit::Node`).
struct InstalledIcons(crate::inherit::Node<SharedIcons>);

impl<'a, 'p> Scope<'a, 'p> {
    /// Draw the kit's icons from `icons` everywhere under this scope, over
    /// the icons inherited (`Inherit::DEFAULT`: the nearest set above, else
    /// the kit's).
    pub fn provide_icons(self, icons: impl IconSet) {
        self.install_icons(None, alloc::rc::Rc::new(icons), false);
    }

    /// As `provide_icons`, with `inherit` saying what they are over.
    pub fn provide_icons_as(self, inherit: crate::inherit::Inherit<SharedIcons>, icons: impl IconSet) {
        self.install_icons(Some(inherit), alloc::rc::Rc::new(icons), false);
    }

    pub(crate) fn install_icons(self, inherit: Option<crate::inherit::Inherit<SharedIcons>>, icons: SharedIcons, scope: bool) {
        let above = self.use_context::<InstalledIcons>().map(|installed| installed.0.clone());
        let node = crate::inherit::Node::under(above.as_ref(), inherit, alloc::rc::Rc::new(KitIcons) as SharedIcons, None, scope, |base| {
            alloc::rc::Rc::new(LayeredIcons { base, own: icons }) as SharedIcons
        });
        self.provide(InstalledIcons(node));
    }
}

/// `children` with their kit icons drawn from `icons`, in a scope of their
/// own.
pub fn with_icons<'a>(icons: impl IconSet, children: impl for<'b> FnOnce(Scope<'b, 'a>) -> View<'b> + 'a) -> View<'a> {
    crate::view::provide_with(move |cx| cx.provide_icons(icons), children)
}

/// As `with_icons`, with `inherit` saying what they are over.
pub fn with_icons_as<'a>(inherit: crate::inherit::Inherit<SharedIcons>, icons: impl IconSet, children: impl for<'b> FnOnce(Scope<'b, 'a>) -> View<'b> + 'a) -> View<'a> {
    crate::view::provide_with(move |cx| cx.provide_icons_as(inherit, icons), children)
}

/// An icon, resolved: its path and its name.
pub struct Glyph {
    pub(crate) path: &'static str,
    pub(crate) mirrored: Option<&'static str>,
    pub(crate) label: TextSource<'static>,
}

impl Glyph {
    pub fn of(icon: &impl IconKey) -> Self {
        Glyph { path: icon.path(), mirrored: icon.mirrored(), label: icon.label() }
    }
}

/// An icon element. Its size defaults to 16px; it takes the current text
/// color.
pub struct Icon {
    path: &'static str,
    mirrored: Option<&'static str>,
    style: StyleRefinement,
}

impl Icon {
    pub fn new(icon: impl IconKey) -> Self {
        Self { path: icon.path(), mirrored: icon.mirrored(), style: StyleRefinement::default() }
    }
}

impl Styled for Icon {
    #[inline(always)]
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<'a> IntoView<'a> for Icon {
    fn into_view(self) -> View<'a> {
        icon_element(self.path, 2.0, false).mirrored_icon(self.mirrored).size_4().refine_style(&self.style).into_view()
    }
}

impl<'a> IntoView<'a> for IconName {
    fn into_view(self) -> View<'a> {
        Icon::new(self).into_view()
    }
}
