//! Headless tests of a real Craft window. Every emitted frame is compared
//! with a fresh paint. All helpers drive the same harness as a WebApp.
//!
//! ```
//! use craft_ui::prelude::*;
//! use craft_ui::rx::components::Button;
//!
//! #[ui_test]
//! #[devices(phone, desktop)]
//! #[themes(light, dark)]
//! #[locales(en, "es-MX")]
//! fn save(app: &mut TestApp) {
//!     app.mount(|_| Button::new(KitMessage::Close).into());
//!     app.button(KitMessage::Close).click();
//!     app.expect_accessible();
//! }
//! ```
//!
//! The matrix configures the host defaults. An application can still
//! install its own locale, theme or scoped overrides.
use crate::{
    a11y::{A11yNode, Role},
    app::{Harness, Target},
    env, graph, intl,
    name::Message,
    paint::Bounds,
    rx::{Ui, View},
    theme::Theme,
    web::WebApp,
};
use alloc::{boxed::Box, string::String, vec::Vec};

mod contracts;
mod updates;

pub use contracts::Contract;
pub use craft_macros::{component_test, ui_test};
pub use updates::{BindingUpdate, UpdateTrace};

/// Named matrix sizes in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    /// 390 × 844.
    Phone,
    /// 768 × 1024.
    Tablet,
    /// 1280 × 900.
    Desktop,
}

impl Device {
    /// Initial logical viewport size of this device.
    pub fn size(self) -> (f32, f32) {
        match self {
            Self::Phone => (390., 844.),
            Self::Tablet => (768., 1024.),
            Self::Desktop => (1280., 900.),
        }
    }
}

/// Host appearance before application overrides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    /// Light palette.
    Light,
    /// Dark palette.
    Dark,
}

type Watch = (&'static str, Box<dyn Fn(&Harness) -> String>);

/// A test fixture. The matrix macros provide one per case.
pub struct TestApp {
    /// Initial viewport class.
    pub device: Device,
    /// Initial host appearance.
    pub appearance: Appearance,
    /// Initial host language tag.
    pub locale: &'static str,
    web: Option<WebApp>,
    now: f64,
    watches: Vec<Watch>,
}

impl Default for TestApp {
    fn default() -> Self {
        Self::new(Device::Desktop, Appearance::Light, "en")
    }
}

impl TestApp {
    /// Prepare a test. Call [mount](Self::mount) to open a window.
    pub fn new(device: Device, appearance: Appearance, locale: &'static str) -> Self {
        Self {
            device,
            appearance,
            locale,
            web: None,
            now: 0.,
            watches: Vec::new(),
        }
    }

    /// Start a fresh checked window with the configured host environment.
    pub fn mount(&mut self, app: impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b>) {
        let (width, height) = self.device.size();
        let language = intl::Language::parse(self.locale).expect("invalid test locale");
        let theme = match self.appearance {
            Appearance::Light => Theme::light(),
            Appearance::Dark => Theme::dark(),
        };
        self.watches.clear();
        self.now = 0.;
        let mut web = WebApp::rx(width, height, move |cx| {
            #[cfg(feature = "inspector")]
            graph::with(|g| g.tools.bindings = Some(Default::default()));
            env::set_system_language(language);
            env::set(env::Theme, theme.into());
            app(cx)
        });
        web.check_frames();
        web.frame(0.);
        self.web = Some(web);
    }

    /// Access the host for lower-level events.
    #[track_caller]
    pub fn web(&mut self) -> &mut WebApp {
        self.web.as_mut().expect("call TestApp::mount first")
    }

    /// Use any existing Harness operation in this test.
    #[track_caller]
    pub fn harness(&mut self) -> &mut Harness {
        self.web().harness()
    }

    /// Advance the virtual clock in milliseconds and check a frame.
    pub fn advance(&mut self, ms: f64) {
        assert!(ms.is_finite() && ms >= 0., "invalid duration {ms}");
        self.now += ms;
        let now = self.now;
        self.web().frame(now);
    }

    /// Flush pending changes through the frame checker. Checking is
    /// enabled before the first frame and remains active for every frame.
    pub fn expect_valid_frames(&mut self) {
        self.advance(0.);
    }

    /// Check for visible text carrying this exact message and its arguments,
    /// independent of translation. For a control's accessible name use
    /// [control](Self::control).
    #[track_caller]
    pub fn expect_message<M: Message>(&mut self, expected: M) {
        let visible = self.harness().message_inks::<M>();
        if visible.iter().any(|(message, _)| message == &expected) {
            return;
        }
        let wanted = expected.encode();
        let unseen = graph::with(|g| g.find_message(&expected).map(|el| g.unseen(el))).flatten();
        if let Some(why) = unseen {
            panic!("message {wanted} is in the window but can't be seen, {why}. If a person would scroll to it, call scroll_to_message first");
        }
        panic!(
            "expected visible message {wanted}, which is nowhere in the window. Visible: {:?}",
            visible.iter().map(|(m, _)| m.encode()).collect::<Vec<_>>()
        );
    }

    /// Scroll every area around this message until it is in view.
    #[track_caller]
    pub fn scroll_to_message<M: Message>(&mut self, message: M) {
        self.harness().enter_window();
        crate::app::settle();
        let Some(el) = graph::with(|g| g.find_message(&message)).flatten() else {
            panic!("message {} is nowhere in the window", message.encode());
        };
        crate::view::ElementRef(el).scroll_into_view();
        self.expect_valid_frames();
    }

    /// Check that no visible text carries this exact message and its arguments.
    #[track_caller]
    pub fn expect_no_message<M: Message>(&mut self, unexpected: M) {
        let visible = self.harness().message_inks::<M>();
        if let Some((_, bounds)) = visible.iter().find(|(message, _)| message == &unexpected) {
            panic!("unexpected visible message {} at {bounds:?}", unexpected.encode());
        }
    }

    /// Look up a control through its accessible role and typed message.
    /// The role belongs to the rendered control. If a query misses, the
    /// diagnostic suggests matching roles for the same message.
    /// A `&str` names a control by data, such as a person's name on a
    /// button, and matches the accessible name exactly.
    pub fn control<'a>(&mut self, role: Role, name: impl ControlName<'a>) -> Control<'_, 'a> {
        self.get(name.with_role(role))
    }

    /// Look up a button by typed message, independent of its translation,
    /// or by the data it shows: `app.button("Dee")`.
    /// For an option in a single-choice button group, use [radio](Self::radio).
    pub fn button<'a>(&mut self, name: impl ControlName<'a>) -> Control<'_, 'a> {
        self.control(Role::Button, name)
    }

    /// Find a radio button, including an option in `ButtonGroup::selected`.
    pub fn radio<'a>(&mut self, name: impl ControlName<'a>) -> Control<'_, 'a> {
        self.control(Role::Radio, name)
    }

    /// Find a checkbox by its accessible name.
    pub fn checkbox<'a>(&mut self, name: impl ControlName<'a>) -> Control<'_, 'a> {
        self.control(Role::Checkbox, name)
    }

    /// Find an ordinary text field. A `TextInput` configured with `.search()`
    /// is a [searchbox](Self::searchbox).
    pub fn text_input<'a>(&mut self, name: impl ControlName<'a>) -> Control<'_, 'a> {
        self.control(Role::TextInput, name)
    }

    /// Find a search field, such as `TextInput::new(query).search()`.
    pub fn searchbox<'a>(&mut self, name: impl ControlName<'a>) -> Control<'_, 'a> {
        self.control(Role::Searchbox, name)
    }

    /// Find a combobox or a `Select` trigger. Open it with `.click()`, then
    /// choose a row with `app.control(Role::Option, message).click()`.
    pub fn combobox<'a>(&mut self, name: impl ControlName<'a>) -> Control<'_, 'a> {
        self.control(Role::Combobox, name)
    }

    /// Look up a control by a harness target, e.g. an id or a role and literal label.
    pub fn get<'a>(&mut self, target: impl Into<Target<'a>>) -> Control<'_, 'a> {
        Control {
            app: self,
            target: target.into(),
        }
    }

    /// The single sidebar in the window. Use [sidebar_named](Self::sidebar_named)
    /// to disambiguate multiple navigation landmarks.
    #[track_caller]
    pub fn sidebar(&mut self) -> SidebarProbe<'_> {
        let nodes = self.harness().accessibility();
        let mut panels = nodes.iter().filter(|n| n.role == Role::Navigation);
        let panel = panels.next().expect("missing navigation landmark").element;
        assert!(
            panels.next().is_none(),
            "multiple navigation landmarks, use sidebar_named"
        );
        SidebarProbe { app: self, panel }
    }

    /// A sidebar identified by its accessible name.
    #[track_caller]
    pub fn sidebar_named(&mut self, name: impl Message) -> SidebarProbe<'_> {
        let panel = self
            .harness()
            .element(Role::Navigation.named(name))
            .expect("missing named navigation landmark")
            .0;
        SidebarProbe { app: self, panel }
    }

    /// Fail when text or a control runs past the side edge of an area that
    /// scrolls or clips it, such as a table's last column on a phone.
    /// [`expect_no_overflow`](Self::expect_no_overflow) allows it, since the
    /// area itself fits, but a person sees no sign of what is past the edge.
    /// Scrolling up and down is fine, and so is a text field's long line.
    #[track_caller]
    pub fn expect_no_sideways_overflow(&mut self) {
        self.harness().enter_window();
        crate::app::settle();
        let found = graph::with(|g| {
            let (el, more, past) = g.sideways()?;
            Some((g.describe(el), g.bounds(el)?, more, past))
        })
        .flatten();
        if let Some((what, bounds, more, past)) = found {
            panic!("{what} at {bounds:?} cuts off content that goes {more:.0} px past its side: {}", past.join(", "));
        }
    }

    /// Fail on any finding in Craft's accessibility tree or contrast audit.
    #[track_caller]
    pub fn expect_accessible(&mut self) {
        let findings = self.harness().audit();
        if !findings.is_empty() {
            let nodes = self.harness().accessibility();
            let sites = findings
                .iter()
                .filter_map(|finding| {
                    let node = nodes
                        .iter()
                        .find(|n| finding.bounds == Some(n.bounds) && finding.key == n.key())?;
                    graph::with(|g| g.describe(node.element))
                })
                .collect::<Vec<_>>();
            panic!("accessibility findings {findings:#?}\nmatched controls {sites:#?}");
        }
    }

    /// Fail when any visible text inks intersect by more than half a pixel.
    #[track_caller]
    pub fn expect_no_text_overlap(&mut self) {
        let inks = self.harness().text_inks();
        for (index, (a, left)) in inks.iter().enumerate() {
            for (b, right) in &inks[index + 1..] {
                let overlap = left.intersect(right);
                assert!(
                    overlap.width <= 0.5 || overlap.height <= 0.5,
                    "{a:?} at {left:?} overlaps {b:?} at {right:?}"
                );
            }
        }
    }

    /// Check for uncontained layout overflow. A clipping or scrolling
    /// container intentionally bounds its descendants, so its own box
    /// is checked but its private contents may extend outside it.
    #[track_caller]
    pub fn expect_no_overflow(&mut self) {
        self.harness().enter_window();
        crate::app::settle();
        let problem = graph::with(|g| {
            let root = g.elements().root();
            let screen = g.bounds(root)?;
            let mut stack = vec![root];
            while let Some(el) = stack.pop() {
                let Some(data) = g.data(el) else { continue };
                if !graph::Graph::visible(data) {
                    continue;
                }
                let Some(b) = g.bounds(el) else { continue };
                if b.width > 0.
                    && b.height > 0.
                    && g.shown(el)
                    && (b.x < screen.x - 0.5
                        || b.y < screen.y - 0.5
                        || b.right() > screen.right() + 0.5
                        || b.bottom() > screen.bottom() + 0.5)
                {
                    return Some((g.describe(el), b, screen));
                }
                if el == root || (!data.style.clip && data.scroll().is_none()) {
                    stack.extend(g.children(el));
                }
            }
            None
        })
        .expect("missing graph");
        if let Some((what, b, screen)) = problem {
            panic!("{what} at {b:?} overflows {screen:?}");
        }
    }
}

/// What a control is called: a typed message, whatever the language, or a
/// `&str` for a name that is data.
pub trait ControlName<'a> {
    /// The control with this name and `role`.
    fn with_role(self, role: Role) -> Target<'a>;
}

impl<'a, M: Message> ControlName<'a> for M {
    fn with_role(self, role: Role) -> Target<'a> {
        Target::Role(role.named(self))
    }
}

impl<'a> ControlName<'a> for &'a str {
    fn with_role(self, role: Role) -> Target<'a> {
        Target::Role(role.labeled(self))
    }
}

impl<'a> ControlName<'a> for &'a String {
    fn with_role(self, role: Role) -> Target<'a> {
        Target::Role(role.labeled(self))
    }
}

/// A live semantic target, resolved again for each operation.
pub struct Control<'app, 'name> {
    app: &'app mut TestApp,
    target: Target<'name>,
}

impl Control<'_, '_> {
    /// Press and release using normal pointer hit testing, then check the frame.
    #[track_caller]
    pub fn click(&mut self) -> &mut Self {
        self.app.harness().click(self.target);
        self.app.expect_valid_frames();
        self
    }

    /// Give keyboard focus to the control.
    #[track_caller]
    pub fn focus(&mut self) -> &mut Self {
        self.app.harness().focus(self.target);
        self.app.expect_valid_frames();
        self
    }

    /// Focus the control and press a key.
    #[track_caller]
    pub fn press(&mut self, key: crate::events::Key) -> &mut Self {
        self.app.harness().focus(self.target).press(key);
        self.app.expect_valid_frames();
        self
    }

    /// Focus the control and type at its current selection. Check the frame
    /// after focus and again after the text input event. Fail before typing
    /// if focus moved elsewhere, for example into a modal dialog.
    #[track_caller]
    pub fn type_text(&mut self, text: &str) -> &mut Self {
        self.focus().expect_focused();
        self.app.harness().type_text(text);
        self.app.expect_valid_frames();
        self
    }

    /// Check a field's value, including the chosen option of a select.
    /// An empty field has value `""` even when a placeholder is visible.
    #[track_caller]
    pub fn expect_value(&mut self, expected: &str) -> &mut Self {
        let actual = self.app.harness().value(self.target);
        assert_eq!(actual, expected, "{} value", self.target.diagnostic());
        self
    }

    /// Check the text of the matched element and its descendants.
    /// Use [expect_value](Self::expect_value) for a field's current value.
    #[track_caller]
    pub fn expect_text(&mut self, expected: &str) -> &mut Self {
        let actual = self.app.harness().text(self.target);
        assert_eq!(actual, expected, "{} text", self.target.diagnostic());
        self
    }

    /// Verify focus after an interaction.
    #[track_caller]
    pub fn expect_focused(&mut self) -> &mut Self {
        let harness = self.app.harness();
        if !harness.is_focused(self.target) {
            if !harness.exists(self.target) {
                panic!("{}", Harness::miss(&self.target));
            }
            panic!("{} is not focused", self.target.diagnostic());
        }
        self
    }

    /// Verify a semantic state on the control.
    #[track_caller]
    pub fn expect_state(&mut self, state: crate::a11y::State, expected: bool) -> &mut Self {
        let Some(actual) = self.app.harness().in_state(self.target, state) else {
            panic!("{}", Harness::miss(&self.target));
        };
        assert_eq!(
            actual,
            expected,
            "{} state {state:?}",
            self.target.diagnostic()
        );
        self
    }
}

/// Drives one mounted navigation panel by its landmark and separator.
pub struct SidebarProbe<'a> {
    app: &'a mut TestApp,
    panel: graph::El,
}

impl SidebarProbe<'_> {
    fn bounds(&mut self) -> Bounds {
        self.app.harness().enter_window();
        graph::with(|g| g.bounds(self.panel))
            .flatten()
            .expect("sidebar disappeared")
    }

    /// Assert the panel's actual width in logical pixels.
    #[track_caller]
    pub fn expect_width(&mut self, width: impl Into<f64>) -> &mut Self {
        let actual = self.bounds().width;
        let width = width.into() as f32;
        assert!(
            (actual - width).abs() <= 0.5,
            "expected sidebar width {width}, got {actual}"
        );
        self
    }

    /// Assert the sidebar occupies the current theme's icon-rail width.
    #[track_caller]
    pub fn expect_collapsed(&mut self) -> &mut Self {
        self.app.harness().enter_window();
        let rail = graph::with(|g| {
            g.theme_of(self.panel)
                .extension::<crate::rx::components::SidebarStyle>()
                .rail_width
        })
        .unwrap();
        self.expect_width(rail)
    }

    /// Drag this panel's own separator to a width, accounting for either edge
    /// and mirrored layouts. Expect the resulting width explicitly to test limits.
    pub fn resize_to(&mut self, width: impl Into<f64>) -> &mut Self {
        let b = self.bounds();
        let handle = self
            .app
            .harness()
            .accessibility()
            .into_iter()
            .find(|n| {
                n.role == Role::Separator
                    && n.focusable
                    && graph::with(|g| g.path(n.element).contains(&self.panel)) == Some(true)
            })
            .expect("no interactive separator within sidebar");
        let from = handle.bounds.center();
        let delta = width.into() as f32 - b.width;
        let dx = if from.0 < b.center().0 { -delta } else { delta };
        self.app.harness().drag_by(from, (dx, 0.));
        self.app.expect_valid_frames();
        self
    }
}
