use super::{A11yNode, Role, Target, TestApp, graph};
use alloc::{format, vec::Vec};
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
    /// The fixture's form holds back an empty submit and says what is wrong.
    /// Once every field is corrected, one click of the submit button saves
    /// it, and no error is left behind. Give it required fields that start
    /// empty and accept any value; for others use
    /// [`TestApp::expect_submits`].
    Submittable,
}

/// What is marked wrong: a control, or the group around one.
fn wrong(app: &mut TestApp) -> Vec<A11yNode> {
    let mut nodes = app.harness().accessibility();
    nodes.retain(|n| n.invalid && !n.disabled && !n.read_only);
    nodes
}

/// Whether [`TestApp::check_submit`] knows how to fill it in.
fn fills(node: &A11yNode) -> bool {
    !node.disabled && !node.read_only
        && matches!(node.role, Role::TextInput | Role::Searchbox | Role::SpinButton | Role::Combobox | Role::Checkbox | Role::Switch | Role::RadioGroup)
}

/// The controls to correct for `wrong`: those marked, and for a marked group
/// with none in it, its first.
fn correctable(app: &mut TestApp, wrong: &[A11yNode]) -> Vec<A11yNode> {
    let nodes = app.harness().accessibility();
    let holds = |outer: &A11yNode, inner: &A11yNode| outer.element != inner.element && graph::with(|g| g.path(inner.element).contains(&outer.element)) == Some(true);
    let mut out: Vec<A11yNode> = Vec::new();
    for node in wrong {
        let pick = if fills(node) { Some(node.clone()) } else if wrong.iter().any(|w| fills(w) && holds(node, w)) { continue } else {
            nodes.iter().find(|n| fills(n) && holds(node, n)).cloned()
        };
        let Some(pick) = pick else { panic!("this contract can't fill in {:?} {:?}: use expect_submits and correct it yourself", node.role, node.name) };
        if out.iter().all(|n| n.element != pick.element) { out.push(pick); }
    }
    out
}

impl TestApp {
    /// Check that the form submitted by the button `submit` works as a
    /// person fills it in: submitting it as it stands is held back with
    /// something marked wrong; after `correct`, which leaves focus in the
    /// last field it fixes, one click on the button submits; and nothing is
    /// marked wrong afterwards.
    ///
    /// Leaving a field can clear its error, which can move the button while
    /// it is pressed, so the click is a pointer's rather than a call.
    #[track_caller]
    pub fn expect_submits<'a>(&mut self, submit: impl super::ControlName<'a>, correct: impl FnOnce(&mut TestApp)) {
        self.submits(submit.with_role(Role::Button), correct);
    }

    #[track_caller]
    fn submits(&mut self, submit: crate::app::Target<'_>, correct: impl FnOnce(&mut TestApp)) {
        use crate::rx::components::saves;
        self.harness().enter_window();
        let before = saves();
        self.get(submit).click();
        assert_eq!(saves(), before, "the form was submitted before it was corrected: it needs a field that starts out wrong");
        assert!(!wrong(self).is_empty(), "the submit did nothing and marked nothing wrong: is {} a submit button in a form?", submit.diagnostic());
        correct(self);
        self.get(submit).click();
        let left: Vec<_> = wrong(self).into_iter().map(|n| format!("{:?} {:?} ({})", n.role, n.name, n.description)).collect();
        assert_eq!(saves(), before + 1, "one click on {} after correcting the form did not submit it. Still wrong: {left:?}", submit.diagnostic());
        assert!(left.is_empty(), "the form was saved but still marks these wrong: {left:?}");
    }

    fn check_submit(&mut self) {
        self.harness().enter_window();
        let button = graph::with(|g| {
            let submits = |el: &graph::El| g.data(*el).and_then(|d| d.extra()).and_then(|e| e.semantics.as_deref()).is_some_and(|s| s.declared.submits && !s.disabled);
            g.all().into_iter().find(submits)
        })
        .flatten()
        .expect("no enabled submit button in a form in this fixture");
        let name = self.harness().accessibility().into_iter().find(|n| n.element == button).expect("the submit button is not exposed").name;
        self.submits(Target::Role(Role::Button.labeled(&name)), |app| {
            let marked = wrong(app);
            for field in correctable(app, &marked) {
                crate::view::ElementRef(field.element).scroll_into_view();
                app.expect_valid_frames();
                match field.role {
                    Role::Checkbox | Role::Switch => {
                        let at = app.node(field.id).bounds.center();
                        app.harness().click(at);
                    }
                    Role::RadioGroup => {
                        let radio = app.harness().accessibility().into_iter()
                            .find(|n| n.role == Role::Radio && !n.disabled && graph::with(|g| g.path(n.element).contains(&field.element)) == Some(true))
                            .expect("a radio group with nothing to choose");
                        app.harness().click(radio.bounds.center());
                    }
                    role => {
                        crate::events::focus_element(field.element);
                        match role {
                            Role::Combobox => { app.harness().press(Key::Down).press(Key::Enter); }
                            Role::SpinButton => { app.harness().press(Key::Up); }
                            _ => { app.harness().type_text("1"); }
                        }
                    }
                }
                app.expect_valid_frames();
            }
        });
    }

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
            Contract::Submittable => self.check_submit(),
        }
        self.expect_valid_frames();
    }
}
