use super::{A11yNode, Role, TestApp, graph};
use crate::events::Key;

/// Reusable behavior checks. Each must find a matching control. The
/// component_test attribute mounts a fresh fixture for each contract.
#[derive(Clone, Copy, Debug)]
pub enum Contract {
    /// Run the built-in semantic and WCAG contrast audit.
    Accessible,
    /// Tab reaches an enabled keyboard target, with visible focus.
    Focusable,
    /// An enabled clickable target shows press feedback until release.
    Pressable,
    /// A disabled control ignores a pointer activation.
    Disabled,
    /// Keyboard activation selects a previously unselected item.
    Selectable,
    /// A viewport exists, clamps to the end and returns to the start.
    Scrollable,
    /// The splitter has a value, orientation, name, limits and keyboard motion.
    Resizable,
}

impl TestApp {
    fn node(&mut self, id: u64) -> A11yNode {
        self.harness()
            .accessibility()
            .into_iter()
            .find(|n| n.id == id)
            .unwrap_or_else(|| panic!("control {id} disappeared during contract check"))
    }

    fn check_focus(&mut self) {
        let h = self.harness();
        h.press(Key::Tab);
        let focused = h
            .accessibility()
            .into_iter()
            .find(|n| n.focused)
            .expect("Tab did not reach an accessible control");
        assert!(
            focused.focusable && !focused.disabled,
            "invalid Tab target {focused:?}"
        );
        let visible =
            graph::with(|g| g.state_word(focused.element) as u32 & graph::FOCUS_VISIBLE != 0);
        assert_eq!(visible, Some(true), "Tab did not show focus on {focused:?}");
    }

    fn check_press(&mut self, disabled: bool) {
        let control = self
            .harness()
            .accessibility()
            .into_iter()
            .find(|n| {
                n.disabled == disabled
                    && (n.clickable || (disabled && n.role.operated_by_keyboard()))
            })
            .expect("missing matching pointer control");
        crate::view::ElementRef(control.element).scroll_into_view();
        self.expect_valid_frames();
        let point = self.node(control.id).bounds.center();
        let pressed = || {
            graph::with(|g| g.state_word(control.element) as u32 & graph::ACTIVE != 0)
                .expect("no graph")
        };
        self.harness().pointer_down(point);
        assert_eq!(
            pressed(),
            !disabled,
            "incorrect press feedback on {control:?}"
        );
        self.expect_valid_frames();
        self.harness().pointer_up(point);
        assert!(!pressed(), "press feedback persisted on {control:?}");
        if disabled {
            let now = self.node(control.id);
            assert_eq!(
                (
                    now.focused,
                    now.checked,
                    now.selected,
                    now.expanded,
                    now.value
                ),
                (
                    control.focused,
                    control.checked,
                    control.selected,
                    control.expanded,
                    control.value
                ),
                "pointer changed disabled control {control:?}"
            );
        }
    }

    fn check_selection(&mut self) {
        let item = self
            .harness()
            .accessibility()
            .into_iter()
            .find(|n| !n.disabled && n.selected == Some(false) && n.focusable)
            .expect("provide a focusable, unselected item");
        crate::events::focus_element(item.element);
        self.harness().press(Key::Enter);
        assert_eq!(
            self.node(item.id).selected,
            Some(true),
            "Enter did not select {item:?}"
        );
    }

    fn check_scrolling(&mut self) {
        self.harness().enter_window();
        let (port, limit) = graph::with(|g| {
            // Prefer an overflowing viewport when the fixture contains several.
            g.all()
                .into_iter()
                .filter(|&el| g.data(el).and_then(|n| n.scroll()).is_some())
                .map(|el| (el, g.scroll_max(el)))
                .max_by_key(|(_, limit)| limit.0 > 0. || limit.1 > 0.)
        })
        .flatten()
        .expect("no scroll viewport in fixture");
        for (offset, expected) in [((f32::MAX, f32::MAX), limit), ((-1., -1.), (0., 0.))] {
            graph::with(|g| g.scroll_to(port, offset));
            self.expect_valid_frames();
            let current = graph::with(|g| g.data(port)?.scroll().map(|s| s.offset)).flatten();
            assert_eq!(current, Some(expected), "scroll bounds for {port:?}");
        }
    }

    fn check_resize(&mut self) {
        let grip = self
            .harness()
            .accessibility()
            .into_iter()
            .find(|n| n.role == Role::Separator && n.focusable && !n.disabled)
            .expect("no focusable splitter in fixture");
        assert!(!grip.name.is_empty(), "missing splitter name");
        assert!(grip.orientation.is_some(), "missing splitter orientation");
        crate::events::focus_element(grip.element);
        let mut limits = [0.; 2];
        for (slot, key) in limits.iter_mut().zip([Key::Home, Key::End]) {
            self.harness().press(key);
            self.expect_valid_frames();
            let [value, min, max] = self.node(grip.id).value.expect("missing splitter value");
            assert!(
                value.is_finite() && (min..=max).contains(&value),
                "splitter out of range"
            );
            *slot = value;
        }
        assert!(
            limits[0] < limits[1],
            "Home and End must reach distinct, ordered limits {limits:?}"
        );
    }

    /// Exercise a single capability of the current fixture.
    pub fn check(&mut self, contract: Contract) {
        match contract {
            Contract::Accessible => self.expect_accessible(),
            Contract::Focusable => self.check_focus(),
            Contract::Pressable => self.check_press(false),
            Contract::Disabled => self.check_press(true),
            Contract::Selectable => self.check_selection(),
            Contract::Scrollable => self.check_scrolling(),
            Contract::Resizable => self.check_resize(),
        }
        self.expect_valid_frames();
    }
}
