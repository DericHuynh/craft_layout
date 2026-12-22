//! Running a UI. [`settle`] is the frame loop: flush writes, poll tasks,
//! lay out, and publish layout-derived values, until nothing changes.
//! [`Harness`] is a headless window driven by scripted input, used by the
//! examples and tests; a windowed backend runs the same loop each frame and
//! paints the same paint list with GPUI.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::graph;
use crate::name::{Id, Names, kind};
use crate::events::{self, Key, Modifiers, MouseButton};
use crate::paint::{Bounds, Scene, to_svg};




crate::local::window_local! {
    static CLOCK: core::cell::Cell<f64> = core::cell::Cell::new(0.0);
    /// Work asked for with [`outside`], to run once the input is handled.
    static OUTSIDE: core::cell::RefCell<Vec<Box<dyn FnOnce() -> Box<dyn FnOnce()>>>> = core::cell::RefCell::new(Vec::new());
}

/// Runs `work` once the input being handled is done, outside the window
/// (so it may open windows of its own: a test's harnesses), then `then`
/// with its result back in this window, before its next frame. A handler
/// cannot open a window: its own is in use until it returns.
pub fn outside<T: 'static>(work: impl FnOnce() -> T + 'static, then: impl FnOnce(T) + 'static) {
    OUTSIDE.with(|jobs| jobs.borrow_mut().push(Box::new(move || {
        let out = work();
        Box::new(move || then(out))
    })));
}

/// The animation clock in milliseconds: `rx` copies it into the root's
/// clock cell each settle, so rules that read `rx::time` follow it. The
/// harness advances it with virtual time; a windowed backend advances it
/// every frame while something animates.
pub fn animation_time() -> f64 {
    CLOCK.with(|c| c.get())
}

/// Run the UI to a settled state: every write applied, every woken task
/// polled, and the layout up to date.
pub fn settle() {
    crate::pipeline::settle();
}

#[doc(hidden)]
pub use crate::pipeline::__counts_rule_runs;

/// What a harness action targets: an element by [`Id`] (or a key, the
/// one-segment path), by its text, or a window point.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum Target<'a> {
    /// The element with this id.
    Id(Id),
    /// The element whose id's text form is this (`Page::Issues /
    /// Issues::Row(42)`): for scripts outside Rust, which name ids as text.
    IdText(&'a str),
    /// The smallest element whose text is exactly this.
    Text(&'a str),
    /// The characters that say this in the first text that has them (a
    /// token in a field's text; `text=@ada` in the text form).
    Part(&'a str),
    /// The first control in reading order whose accessible name is this,
    /// whatever its role: an icon button by its name (`@Bold` in the text
    /// form).
    Named(&'a str),
    /// A window point.
    Point(f32, f32),
    /// The first element in reading order with a role and a name:
    /// `Role::Button.named(IssueMsg::Refresh)`. Tests accessibility too.
    Role(RoleTarget<'a>),
}

/// An element by role and name (see [`Role::named`](crate::a11y::Role::named)).
#[derive(Clone, Copy, Debug)]
pub struct RoleTarget<'a> {
    role: crate::a11y::Role,
    name: RoleName<'a>,
}

#[derive(Clone, Copy, Debug)]
enum RoleName<'a> {
    Message(crate::name::NameId),
    Text(&'a str),
}

impl RoleTarget<'_> {
    // Preserve the test's lookup mode. A message query should still work
    // in another locale, and a literal query should still check spelling.
    fn query(self) -> String {
        match self.name {
            RoleName::Message(id) => alloc::format!("Role::{:?}.named({})", self.role, crate::name::name_text(id)),
            RoleName::Text(name) => alloc::format!("Role::{:?}.labeled({name:?})", self.role),
        }
    }
}

impl Target<'_> {
    pub(crate) fn diagnostic(&self) -> String {
        match self {
            Self::Role(query) => query.query(),
            other => alloc::format!("{other:?}"),
        }
    }
}

/// As a step reads in a trace: its ARIA role and name, `checkbox "Item 2"`
/// (a message's name by its id, `button @Save`).
impl core::fmt::Display for RoleTarget<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.name {
            RoleName::Text(name) => write!(f, "{} {name:?}", self.role.aria()),
            RoleName::Message(id) => write!(f, "{} @{id:?}", self.role.aria()),
        }
    }
}

impl crate::a11y::Role {
    /// The element with this role whose name is `message`, in any locale.
    pub fn named(self, message: impl crate::name::Message) -> RoleTarget<'static> {
        RoleTarget { role: self, name: RoleName::Message(crate::name::intern(&message)) }
    }

    /// The element with this role whose name is the text `name`.
    pub fn labeled(self, name: &str) -> RoleTarget<'_> {
        RoleTarget { role: self, name: RoleName::Text(name) }
    }
}

impl<'a> From<RoleTarget<'a>> for Target<'a> {
    fn from(target: RoleTarget<'a>) -> Self {
        Target::Role(target)
    }
}

impl<'a> From<&'a str> for Target<'a> {
    /// `"#Page::Issues / Issues::Row(42)"` targets an id by its text form
    /// (for scripts), `"@Bold"` a control by its accessible name; anything
    /// else targets text.
    fn from(target: &'a str) -> Self {
        if let Some(id) = target.strip_prefix('#') { return Target::IdText(id) }
        // `text=@ada`: text that starts like a name or an id.
        if let Some(text) = target.strip_prefix("text=") { return Target::Part(text) }
        match target.strip_prefix('@') {
            Some(name) => Target::Named(name),
            None => Target::Text(target),
        }
    }
}

impl From<Id> for Target<'_> {
    fn from(id: Id) -> Self {
        Target::Id(id)
    }
}

impl<K: Names<kind::Id>> From<K> for Target<'_> {
    /// The element whose id is the one-segment path `key`.
    fn from(key: K) -> Self {
        Target::Id(Id::new(key))
    }
}

impl<'a> From<&'a String> for Target<'a> {
    fn from(target: &'a String) -> Self {
        Target::from(target.as_str())
    }
}

impl From<(f32, f32)> for Target<'_> {
    fn from((x, y): (f32, f32)) -> Self {
        Target::Point(x, y)
    }
}

/// A headless window: run an app (`crate::rx`), drive it with input, read
/// its layout and render it to SVG.
pub struct Harness {
    /// Its window: current while the harness is used.
    window: crate::window::Window,
    width: f32,
    height: f32,
    /// The app, ended with the harness.
    rx_app: Option<crate::rx::Child<'static>>,
    /// Its number in a recorded trace (`trace::record`).
    traced: usize,
    clipboard_text: Option<String>,
    opened_in_steps: Vec<String>,
}

impl Harness {
    /// Make this harness's window current (a host driving it directly).
    pub(crate) fn enter_window(&self) { self.window.enter(); }

    pub(crate) fn clipboard_text(&self) -> Option<&str> { self.clipboard_text.as_deref() }

    pub(crate) fn opened_in_steps(&self) -> &[String] { &self.opened_in_steps }

    /// What the platform's text input sees of the focused field now, as a
    /// host mirrors it (`crate::editing::TextInputState`); `None` when no
    /// field has focus.
    pub fn text_input_state(&mut self) -> Option<crate::editing::TextInputState> {
        self.window.enter();
        settle();
        crate::editing::text_input_state()
    }

    /// The boxes of the focused field's characters from UTF-16 position
    /// `start` to `end`, as the platform asks for them
    /// (`crate::editing::char_rects`).
    pub fn char_rects(&mut self, start: usize, end: usize) -> Vec<crate::paint::Bounds> {
        self.window.enter();
        settle();
        crate::editing::char_rects(start, end)
    }

    /// A window of `width` × `height` running `app`, settled.
    pub fn rx(width: f32, height: f32, app: impl for<'b> FnOnce(&mut crate::rx::Ui<'b>) -> crate::rx::View<'b>) -> Self {
        // A harness is a developer's tool: its inspector says where each
        // element was built.
        Self::mount(width, height, true, app)
    }

    /// Mount a component with a default presentation, or a named
    /// function returning a concrete builder rather than an erased view.
    pub fn component<C: for<'b> crate::rx::Component<'b>>(width: f32, height: f32, app: C) -> Self {
        Self::rx(width, height, move |cx| crate::rx::IntoView::into_view(app.view(cx)))
    }

    /// A headless window that also records direct dependencies of element
    /// bindings. Use [`inspector_html`](Self::inspector_html) after an interaction.
    #[cfg(feature = "inspector")]
    pub fn instrumented(width: f32, height: f32, app: impl for<'b> FnOnce(&mut crate::rx::Ui<'b>) -> crate::rx::View<'b>) -> Self {
        Self::rx(width, height, move |cx| {
            graph::with(|g| g.tools.bindings = Some(Default::default()));
            app(cx)
        })
    }

    /// Export a self-contained interactive report of the current window.
    /// Advances the frame, like [`frame`](Self::frame). Bounds, reads and
    /// paint damage describe this snapshot. Work totals are since the last
    /// `work()` call. The report includes application text and source paths.
    #[cfg(feature = "inspector")]
    pub fn inspector_html(&mut self) -> String {
        let frame = self.frame();
        let work = graph::with(|g| g.tools.work).unwrap_or_default();
        let svg = self.svg();
        graph::with(|g| crate::debug::report(g, self.width, self.height, &svg, &frame, work)).unwrap_or_default()
    }

    /// [`rx`](Self::rx) as an app runs, without the inspector's records
    /// (where each element was built, its style layers): what an element
    /// costs an app, for measuring.
    #[doc(hidden)]
    pub fn measured(width: f32, height: f32, app: impl for<'b> FnOnce(&mut crate::rx::Ui<'b>) -> crate::rx::View<'b>) -> Self {
        Self::mount(width, height, false, app)
    }

    fn mount(width: f32, height: f32, inspected: bool, app: impl for<'b> FnOnce(&mut crate::rx::Ui<'b>) -> crate::rx::View<'b>) -> Self {
        let began = crate::trace::micros();
        let window = crate::window::Window::new();
        graph::install(width, height);
        graph::record_sites(inspected);
        crate::condition::set_record_layers(inspected);
        let rx_app = crate::rx::mount_window(move |cx| {
            crate::rx::window_surface(cx);
            app(cx)
        });
        settle();
        let harness = Self { window, width, height, rx_app, traced: crate::trace::opened(), clipboard_text: None, opened_in_steps: Vec::new() };
        harness.traced(alloc::format!("open {width}x{height}"), None, (began, Default::default()));
        harness
    }

    /// Records a step taken (`did`, aimed at `target`, begun at `mark`)
    /// with the frame it left, while a trace is recorded.
    fn traced(&self, did: String, target: Option<Bounds>, mark: (u64, crate::graph::Work)) {
        if !crate::trace::recording() { return }
        // The step's frame, painted: its layout and paint are its work.
        let frame = self.paint();
        let (duration_us, work) = self.since(mark);
        // A revealed password is visible by design, but storing its
        // glyphs would turn a trace or its SVG into a credential store.
        let exposed = graph::with(|g| g.all().into_iter().any(|el| {
            g.data(el).is_some_and(|n| n.text_origin == Some(crate::rx::words::TextOrigin::Protected) && !n.text().is_empty())
        })).unwrap_or(true);
        let frame = alloc::rc::Rc::new(if exposed { Scene::default() } else { frame });
        let svg = (!exposed && crate::trace::capturing_svg()).then(|| self.svg());
        crate::trace::step(did, crate::trace::Action {
            window: self.traced, target, size: (self.width, self.height),
            background: self.background(), frame, attachment: None,
            duration_us, work,
        }, mark.0, svg);
    }

    /// Now and the engine's work so far, to time a step from.
    fn mark(&self) -> (u64, crate::graph::Work) {
        self.window.enter();
        (crate::trace::micros(), graph::with(|graph| graph.tools.work).unwrap_or_default())
    }

    /// The time and work since `mark`.
    fn since(&self, (began, before): (u64, crate::graph::Work)) -> (u64, crate::graph::Work) {
        let (now, after) = self.mark();
        // `Harness::work` takes the count: what is left is all since then.
        let less = |a: u64, b: u64| if a >= b { a - b } else { a };
        (now.saturating_sub(began), crate::graph::Work { layout: less(after.layout, before.layout), painted: less(after.painted, before.painted), reused: less(after.reused, before.reused) })
    }

    /// The element `target` names, as an app holds it from a `NodeRef`.
    pub fn element<'t>(&self, target: impl Into<Target<'t>>) -> Option<crate::view::ElementRef> {
        self.window.enter();
        Self::find_in(&target.into(), None).and_then(|(el, _)| el).map(crate::view::ElementRef)
    }

    fn locate(&self, target: &Target<'_>) -> Option<Bounds> {
        Self::locate_in(target, None)
    }

    /// Where `target` is drawn, among the elements under `within` (all
    /// elements without it).
    fn locate_in(target: &Target<'_>, within: Option<graph::El>) -> Option<Bounds> {
        Self::find_in(target, within).map(|(_, bounds)| bounds)
    }

    /// The element `target` names (none for a point) and where it is drawn.
    fn find_in(target: &Target<'_>, within: Option<graph::El>) -> Option<(Option<graph::El>, Bounds)> {
        settle();
        graph::with(|graph| {
            let inside = |graph: &graph::Graph, el: graph::El| within.is_none_or(|root| graph.path(el).contains(&root));
            match target {
            Target::Point(x, y) => Some((None, Bounds::new(*x, *y, 0.0, 0.0))),
            Target::Id(id) => graph.find_id(*id).filter(|&el| inside(graph, el)).and_then(|el| Some((Some(el), graph.bounds(el)?))),
            Target::IdText(text) => graph.find_id_text(text).filter(|&el| inside(graph, el)).and_then(|el| Some((Some(el), graph.bounds(el)?))),
            Target::Role(RoleTarget { role, name }) => graph
                .accessibility()
                .into_iter()
                .find(|node| {
                    // `Heading(0)` asks for a heading of any level.
                    (node.role == *role || (*role == crate::a11y::Role::Heading(0) && matches!(node.role, crate::a11y::Role::Heading(_))))
                        && match name {
                            RoleName::Message(message) => node.label_message == Some(*message),
                            RoleName::Text(text) => node.name == *text,
                        }
                        && inside(graph, node.element)
                })
                .map(|node| (Some(node.element), node.bounds)),
            // The first so named; or, when that takes no focus, a control
            // inside it named the same (a cell named by its one button:
            // the button).
            Target::Named(name) => {
                let all = graph.accessibility();
                let mut matches = all.iter().filter(|node| node.name == *name && inside(graph, node.element));
                let first = matches.next()?;
                let takes = |el| graph.data(el).is_some_and(|d| d.focusable);
                let pick = if takes(first.element) { first } else {
                    matches.filter(|node| takes(node.element) && graph.path(node.element).contains(&first.element)).last().unwrap_or(first)
                };
                Some((Some(pick.element), pick.bounds))
            }
            Target::Text(text) => {
                let mut best: Option<(f32, graph::El, Bounds)> = None;
                for el in graph.all() {
                    if graph.text_content(el) == *text
                        && inside(graph, el)
                        && let Some(bounds) = graph.bounds(el)
                    {
                        let area = bounds.width * bounds.height;
                        if best.is_none_or(|(best, _, _)| area < best) {
                            best = Some((area, el, bounds));
                        }
                    }
                }
                best.map(|(_, el, bounds)| (Some(el), bounds))
            }
            // The box of those characters.
            Target::Part(text) => graph.all().into_iter().find_map(|el| {
                let data = graph.data(el)?;
                if data.kind != crate::style::NodeKind::Text || !inside(graph, el) { return None; }
                let at = data.public_text().find(*text)?;
                let boxes = graph.text_selection(el, at, at + text.len());
                Some((Some(el), boxes.into_iter().reduce(|a, b| a.union(&b))?))
            }),
            }
        })
        .flatten()
    }

    /// Where the row holding `target` is drawn (the option, row or tree
    /// item around its text), for a drag to one of its edges; the target's
    /// own bounds when no row holds it.
    fn row_bounds(target: &Target<'_>) -> Option<Bounds> {
        let (el, bounds) = Self::find_in(target, None)?;
        let Some(el) = el else { return Some(bounds) };
        graph::with(|graph| {
            let nodes = graph.accessibility();
            let rows = [crate::a11y::Role::Option, crate::a11y::Role::Row, crate::a11y::Role::TreeItem, crate::a11y::Role::ListItem];
            graph.path(el).into_iter().find_map(|at| nodes.iter().find(|n| n.element == at && rows.contains(&n.role)).map(|n| n.bounds))
        }).flatten().or(Some(bounds))
    }

    /// What a click at `at` is for, and where it is drawn.
    fn aimed(at: (f32, f32)) -> Option<(graph::El, Bounds)> {
        let el = events::click_target(at.0, at.1)?;
        Some((el, graph::with(|graph| graph.bounds(el)).flatten()?))
    }

    /// Why a release at `at` will not click the element that was pressed
    /// there: the press itself moved it (it took focus from a field, whose
    /// error went away above it). None if it is still there, or is gone, as
    /// a menu's row is once the press has acted, or if the press did its work
    /// as it went down.
    fn slipped((el, before): (graph::El, Bounds), at: (f32, f32)) -> Option<String> {
        settle();
        if events::has_press_worked() { return None; }
        graph::with(|graph| {
            let now = graph.bounds(el)?;
            if now.contains(at.0, at.1) || !before.contains(at.0, at.1) { return None; }
            let hit = graph.hit(at.0, at.1);
            if hit.is_some_and(|hit| graph.path(hit).contains(&el)) { return None; }
            let by = |now: f32, before: f32, more: &str, less: &str| {
                let by = now - before;
                (by.abs() > 0.05).then(|| alloc::format!("{:.0} px {}", by.abs(), if by > 0.0 { more } else { less }))
            };
            let moved: Vec<String> = [by(now.y, before.y, "down", "up"), by(now.x, before.x, "right", "left")].into_iter().flatten().collect();
            let moved = if moved.is_empty() { String::from("changed size") } else { alloc::format!("moved {}", moved.join(" and ")) };
            let on = hit.map_or_else(|| String::from("nothing"), |hit| graph.describe(hit));
            Some(alloc::format!("it {moved} between the press and the release, which landed on {on}. A person's click is lost the same way: keep what is pressed in place until the press ends"))
        }).flatten()
    }

    /// Why nothing matches `target`: what is there instead, so a test
    /// that misses says what it would have found.
    pub(crate) fn miss(target: &Target<'_>) -> String {
        settle();
        let why = graph::with(|graph| Self::diagnose(graph, target)).unwrap_or_default();
        let query = target.diagnostic();
        if why.is_empty() { alloc::format!("no element matches {query}") } else { alloc::format!("no element matches {query}: {why}") }
    }

    /// A test's mistake, `why`: in `cargo test` a panic at the caller's
    /// line. While the test is recorded (the gallery runs it in its page,
    /// where a panic would stop the page) it is the test's failed check
    /// instead, and the harness goes on with `fallback`.
    #[track_caller]
    fn failed<T>(why: String, fallback: T) -> T {
        if !crate::trace::recording() { panic!("{why}") }
        crate::trace::check(&why, Some(why.clone()));
        fallback
    }

    /// [`failed`](Self::failed) for a target nothing matches.
    #[track_caller]
    fn missed<T>(target: &Target<'_>, fallback: T) -> T { Self::failed(Self::miss(target), fallback) }

    fn diagnose(graph: &mut graph::Graph, target: &Target<'_>) -> String {
        fn listed(items: impl Iterator<Item = String>) -> String {
            let items: Vec<String> = items.take(12).collect();
            if items.is_empty() { String::from("(none)") } else { items.join(", ") }
        }
        let unplaced = |graph: &graph::Graph, el: graph::El| alloc::format!("{} exists but is not laid out (hidden, or not yet shown)", graph.describe(el));
        let ids = |graph: &graph::Graph, near: &str| -> String {
            let all: Vec<String> = graph.all().into_iter().filter_map(|el| graph.data(el).and_then(|d| d.id())).map(|id| alloc::format!("{id}")).collect();
            let last = near.rsplit(" / ").next().unwrap_or(near);
            let close: Vec<&String> = all.iter().filter(|id| id.contains(last) || last.contains(id.rsplit(" / ").next().unwrap_or(id))).collect();
            if close.is_empty() { alloc::format!("ids now: {}", listed(all.iter().cloned())) } else { alloc::format!("ids like it: {}", listed(close.into_iter().cloned())) }
        };
        match target {
            Target::Point(..) => String::new(),
            Target::Id(id) => match graph.find_id(*id) {
                Some(el) => unplaced(graph, el),
                None => ids(graph, &alloc::format!("{id}")),
            },
            Target::IdText(text) => match graph.find_id_text(text) {
                Some(el) => unplaced(graph, el),
                None => ids(graph, text),
            },
            Target::Text(text) | Target::Part(text) => {
                if let Some(el) = graph.all().into_iter().find(|&el| graph.text_content(el) == *text) { return unplaced(graph, el) }
                let lower = text.to_lowercase();
                let texts = graph.texts();
                let close: Vec<String> = texts.iter().filter(|t| t.to_lowercase().contains(&lower) || lower.contains(&t.to_lowercase())).map(|t| alloc::format!("{t:?}")).collect();
                if close.is_empty() { alloc::format!("texts shown: {}", listed(texts.iter().map(|t| alloc::format!("{t:?}")))) } else { alloc::format!("texts like it: {}", listed(close.into_iter())) }
            }
            Target::Named(_) => {
                let names: Vec<String> = graph.accessibility().iter().filter(|n| !n.name.is_empty()).map(|n| alloc::format!("{:?}", n.name)).collect();
                alloc::format!("controls are named {}", listed(names.into_iter()))
            }
            Target::Role(RoleTarget { role, name }) => {
                let nodes = graph.accessibility();
                let same_role: Vec<String> = nodes.iter().filter(|n| n.role == *role || (*role == crate::a11y::Role::Heading(0) && matches!(n.role, crate::a11y::Role::Heading(_)))).map(|n| match n.label_message {
                    Some(m) => alloc::format!("{} (message)", crate::name::name_text(m)),
                    None => alloc::format!("{:?}", n.name),
                }).collect();
                let named = |n: &&crate::a11y::A11yNode| match name { RoleName::Message(m) => n.label_message == Some(*m), RoleName::Text(t) => n.name == *t };
                let mut alternatives = Vec::new();
                for node in nodes.iter().filter(named) {
                    if !alternatives.contains(&node.role) {
                        alternatives.push(node.role);
                    }
                }
                let mut out = alloc::format!("{role:?}s are named {}", listed(same_role.into_iter()));
                if !alternatives.is_empty() {
                    let queries = alternatives.into_iter().map(|role| RoleTarget { role, name: *name }.query());
                    out.push_str(&alloc::format!(". Matching queries for that name: {}", listed(queries)));
                }
                out
            }
        }
    }

    fn point<'t>(&self, target: impl Into<Target<'t>>) -> (f32, f32) {
        let target = target.into();
        // Missed while recorded: a point off the window, which no input reaches.
        let Some((el, bounds)) = Self::find_in(&target, None) else { return Self::missed(&target, (-1.0e6, -1.0e6)) };
        // As a person would, and as browser test drivers do: scroll the
        // element into view first, so a pointer can reach it.
        // (Part of an element's text is found again after.)
        let bounds = match el {
            Some(el) if matches!(target, Target::Part(_)) => {
                graph::with(|graph| graph.scroll_into_view(el));
                Self::find_in(&target, None).map_or(bounds, |(_, bounds)| bounds)
            }
            Some(el) => graph::with(|graph| {
                graph.scroll_into_view(el);
                graph.bounds(el)
            })
            .flatten()
            .unwrap_or(bounds),
            None => bounds,
        };
        settle();
        match target {
            Target::Point(x, y) => (x, y),
            _ => bounds.center(),
        }
    }

    /// Gives `target` keyboard focus as the app's code would
    /// (`ElementRef::focus`): no pointer and no Tab, so nothing is hovered
    /// or pressed on the way. Panics if nothing matches.
    #[track_caller]
    pub fn focus<'t>(&mut self, target: impl Into<Target<'t>>) -> &mut Self {
        self.window.enter();
        let target = target.into();
        let Some((Some(el), _)) = Self::find_in(&target, None) else { return Self::missed(&target, self) };
        crate::events::focus(Some(el));
        settle();
        self
    }

    /// Whether `target` has keyboard focus.
    pub fn is_focused<'t>(&self, target: impl Into<Target<'t>>) -> bool {
        self.window.enter();
        let Some((Some(el), _)) = Self::find_in(&target.into(), None) else { return false };
        graph::with(|graph| graph.focus.focused == Some(el)).unwrap_or(false)
    }

    /// Whether `target` is in `state` now, as its styles see it: hovered
    /// or pressed only while enabled, `FocusVisible` while it shows a
    /// focus ring. `None` when nothing matches.
    pub fn in_state<'t>(&self, target: impl Into<Target<'t>>, state: crate::a11y::State) -> Option<bool> {
        self.window.enter();
        settle();
        let Some((Some(el), _)) = Self::find_in(&target.into(), None) else { return None };
        let word = graph::with(|graph| graph.state_word(el)).unwrap_or(0) as u32;
        let enabled = word & graph::DISABLED == 0 || !matches!(state, crate::a11y::State::Hover | crate::a11y::State::Pressed);
        Some(word & state.bit() != 0 && enabled)
    }

    /// The style `target` is drawn with now: every layer applied (its
    /// own, reactive, conditions, hover, focus, pressed) and the theme
    /// resolved. `Harness::inspect` says which layer set what.
    pub fn computed_style<'t>(&self, target: impl Into<Target<'t>>) -> crate::style::Style {
        self.window.enter();
        let target = target.into();
        let Some((Some(el), _)) = Self::find_in(&target, None) else { return Self::missed(&target, Default::default()) };
        graph::with(|graph| graph.data(el).map(|data| crate::style::Style::clone(&data.style))).flatten().unwrap_or_else(|| Self::missed(&target, Default::default()))
    }

    /// Whether an element matches `target`.
    pub fn exists<'t>(&self, target: impl Into<Target<'t>>) -> bool {
        self.window.enter();
        self.locate(&target.into()).is_some()
    }

    /// Where the element matching `target` is drawn.
    #[track_caller]
    pub fn bounds<'t>(&self, target: impl Into<Target<'t>>) -> Bounds {
        self.window.enter();
        let target = target.into();
        self.locate(&target).unwrap_or_else(|| Self::missed(&target, Bounds::default()))
    }

    /// Every visible text run in the window, in reading order: in the
    /// identity locale, a run that isn't a message's key (`⟦…⟧`) never went
    /// through a message.
    /// The texts on screen written in place with `Text::untranslated` rather than
    /// as messages: what a shipped screen should have none of.
    pub fn untranslated_texts(&self) -> Vec<String> {
        self.window.enter();
        settle();
        graph::with(|graph| graph.untranslated_texts()).unwrap_or_default()
    }

    /// Every visible text run in the window, in reading order.
    pub fn texts(&self) -> Vec<String> {
        self.window.enter();
        settle();
        graph::with(|graph| graph.texts()).unwrap_or_default()
    }

    /// Every visible text run with the box its glyphs are drawn in (each
    /// line placed as painting places it): for checking that no text spills
    /// over another.
    /// Each visible text with its color, the color under it and their WCAG
    /// contrast ratio, under the current theme (see
    /// [`TextContrast`](crate::a11y::TextContrast)).
    pub fn text_contrasts(&self) -> Vec<crate::graph::TextContrast> {
        self.window.enter();
        settle();
        let page = crate::theme::theme().color(crate::theme::ColorToken::Background);
        graph::with(|graph| graph.text_contrasts(page)).unwrap_or_default()
    }

    /// Every visible text run with the box its glyphs are drawn in: for
    /// checking that no text spills over another.
    pub fn text_inks(&self) -> Vec<(String, Bounds)> {
        self.window.enter();
        settle();
        graph::with(|graph| graph.text_inks()).unwrap_or_default()
    }

    /// Typed messages on visible text elements and their clipped ink boxes.
    /// Pass a message root to include every family it declares.
    pub fn message_inks<M: crate::name::Message>(&self) -> Vec<(M, Bounds)> {
        self.window.enter();
        settle();
        graph::with(|graph| graph.message_inks::<M>()).unwrap_or_default()
    }

    /// The text of the element `target` names (an id, `"#Ids::Name"`, a
    /// text, a role) and its descendants. A target that names nothing
    /// fails here, at the caller's line: it never reads as empty text.
    #[track_caller]
    pub fn text<'t>(&self, target: impl Into<Target<'t>>) -> String {
        let target = target.into();
        match self.try_text(target) {
            Some(text) => text,
            None => Self::missed(&target, String::new()),
        }
    }

    /// The text of the element `target` names, if there is one.
    pub fn try_text<'t>(&self, target: impl Into<Target<'t>>) -> Option<String> {
        self.window.enter();
        let target = target.into();
        let el = Self::find_in(&target, None)?.0?;
        graph::with(|graph| graph.text_content(el))
    }

    /// The value of the field `target` names: what was typed, `""` when
    /// empty (where [`text`](Self::text) reads the placeholder it shows),
    /// or a select's chosen option. Fails at the caller's line when the
    /// target names nothing or something without a value.
    #[track_caller]
    pub fn value<'t>(&self, target: impl Into<Target<'t>>) -> String {
        self.window.enter();
        let target = target.into();
        let Some(el) = Self::find_in(&target, None).and_then(|f| f.0) else { return Self::missed(&target, String::new()) };
        match self.accessibility().into_iter().find(|n| n.element == el).and_then(|n| n.value_text) {
            Some(value) => value,
            None => Self::failed(alloc::format!("{} has no value: it is not a field", target.diagnostic()), String::new()),
        }
    }

    /// Move the pointer over `target`.
    #[track_caller]
    pub fn hover<'t>(&mut self, target: impl Into<Target<'t>>) -> &mut Self { self.sent(crate::input::Input::Hover(target.into())) }

    /// Click `target`: move there, press and release.
    #[track_caller]
    pub fn click<'t>(&mut self, target: impl Into<Target<'t>>) -> &mut Self { self.sent(crate::input::Input::Click(target.into())) }

    /// Click `target` while holding `modifiers` (a shift-click): move
    /// there, press and release, each with them held.
    #[track_caller]
    pub fn click_with<'t>(&mut self, target: impl Into<Target<'t>>, modifiers: Modifiers) -> &mut Self {
        use crate::input::Input;
        self.window.enter();
        let (x, y) = self.point(target);
        self.sent(Input::PointerMove { x, y, modifiers });
        let aimed = Self::aimed((x, y));
        self.sent(Input::PointerDown { x, y, button: MouseButton::Left, modifiers });
        let slipped = aimed.and_then(|aimed| Self::slipped(aimed, (x, y)));
        self.sent(Input::PointerUp { x, y, button: MouseButton::Left, modifiers });
        if let Some(why) = slipped { Self::failed(alloc::format!("clicking {x},{y} missed: {why}"), ()); }
        self
    }

    /// Right-click `target`.
    #[track_caller]
    pub fn right_click<'t>(&mut self, target: impl Into<Target<'t>>) -> &mut Self { self.sent(crate::input::Input::RightClick(target.into())) }

    /// Press on `from` and drag to `to` (window coordinates) in a few
    /// steps. `from` is scrolled into view first, which may move it: to
    /// drag by an amount, use [`drag_by`](Self::drag_by).
    #[track_caller]
    pub fn drag<'t>(&mut self, from: impl Into<Target<'t>>, to: (f32, f32)) -> &mut Self {
        self.window.enter();
        let (x, y) = self.point(from);
        self.drag_from((x, y), to)
    }

    /// Press on `from` and drag it by `(dx, dy)` in a few steps, from
    /// where it is once scrolled into view.
    #[track_caller]
    pub fn drag_by<'t>(&mut self, from: impl Into<Target<'t>>, by: (f32, f32)) -> &mut Self {
        self.window.enter();
        let (x, y) = self.point(from);
        self.drag_from((x, y), (x + by.0, y + by.1))
    }

    /// Press the left button at `at` (window coordinates) and hold it:
    /// with [`pointer_move`](Self::pointer_move) and
    /// [`pointer_up`](Self::pointer_up), a press, drag and release a step
    /// at a time, where [`drag`](Self::drag) sends a whole one.
    #[track_caller]
    pub fn pointer_down(&mut self, at: (f32, f32)) -> &mut Self {
        self.sent(crate::input::Input::PointerMove { x: at.0, y: at.1, modifiers: Modifiers::default() });
        self.sent(crate::input::Input::PointerDown { x: at.0, y: at.1, button: MouseButton::Left, modifiers: Modifiers::default() })
    }

    /// Move the pointer to `to` (window coordinates), the left button
    /// `held` or not, as a device reports a move. A move with no button
    /// held while the window still holds a press is the release it never
    /// saw (the button let go outside the window): the press is released
    /// at `to` first, which ends its drag, and the pointer moves on with
    /// no button held, so a later move does not carry the drag on.
    #[track_caller]
    pub fn pointer_move(&mut self, to: (f32, f32), held: bool) -> &mut Self {
        use crate::input::Input;
        self.window.enter();
        // `events::pointer_move_held`'s rule, each step its own input.
        if let Some(button) = events::held_button().filter(|_| !held) {
            self.sent(Input::PointerUp { x: to.0, y: to.1, button, modifiers: Modifiers::default() });
        }
        self.sent(Input::PointerMove { x: to.0, y: to.1, modifiers: Modifiers::default() })
    }

    /// Let go of the left button at `at` (window coordinates).
    #[track_caller]
    pub fn pointer_up(&mut self, at: (f32, f32)) -> &mut Self {
        self.sent(crate::input::Input::PointerUp { x: at.0, y: at.1, button: MouseButton::Left, modifiers: Modifiers::default() })
    }

    #[track_caller]
    fn drag_from(&mut self, (x, y): (f32, f32), to: (f32, f32)) -> &mut Self {
        use crate::input::Input;
        let (button, modifiers) = (MouseButton::Left, Modifiers::default());
        let mark = self.mark();
        crate::trace::quietly(|| {
            self.sent(Input::PointerMove { x, y, modifiers });
            self.sent(Input::PointerDown { x, y, button, modifiers });
            for step in 1..=4 {
                let t = step as f32 / 4.0;
                self.sent(Input::PointerMove { x: x + (to.0 - x) * t, y: y + (to.1 - y) * t, modifiers });
            }
            self.sent(Input::PointerUp { x: to.0, y: to.1, button, modifiers });
        });
        self.traced(alloc::format!("drag from {x},{y} to {},{}", to.0, to.1), Some(Bounds::new(x, y, 0.0, 0.0)), mark);
        self
    }

    /// Scroll the wheel by `dy` over `target`.
    #[track_caller]
    pub fn scroll<'t>(&mut self, target: impl Into<Target<'t>>, dy: f32) -> &mut Self { self.sent(crate::input::Input::Scroll(target.into(), dy)) }

    /// Type `text` into the focused element.
    #[track_caller]
    pub fn type_text(&mut self, text: &str) -> &mut Self { self.sent(crate::input::Input::Type(text.into())) }

    /// Press `shortcut`'s keys, with the primary modifier as this
    /// platform has it.
    #[track_caller]
    pub fn press_shortcut(&mut self, shortcut: crate::keymap::Shortcut) -> &mut Self {
        let modifiers = shortcut.modifiers(crate::platform::primary_is_command());
        self.sent(crate::input::Input::Press(*shortcut.key(), modifiers))
    }

    /// Press `key` with no modifiers.
    #[track_caller]
    pub fn press(&mut self, key: Key) -> &mut Self { self.sent(crate::input::Input::Press(key, Modifiers::default())) }

    /// Press `key` while holding `modifiers`.
    #[track_caller]
    pub fn press_with(&mut self, key: Key, modifiers: Modifiers) -> &mut Self { self.sent(crate::input::Input::Press(key, modifiers)) }

    /// `send`, failing at the caller's line when the input names no
    /// element (a test's mistake).
    #[track_caller]
    fn sent(&mut self, input: crate::input::Input<'_>) -> &mut Self {
        if let Err(error) = self.send_traced(input) { Self::failed(error, ()); }
        self
    }

    /// Does `input` (none: only waits), then waits `settle_ms` for it to
    /// take effect; recorded as one action, named by the input (`look`
    /// without one), its frame the window settled.
    pub(crate) fn settled_step(&mut self, input: Option<crate::input::Input<'_>>, settle_ms: f64) -> Result<(), String> {
        let opened = crate::platform::open_request_count();
        let traced = crate::trace::recording();
        let mark = if traced { self.mark() } else { Default::default() };
        let did = if traced {
            input.as_ref().map_or_else(|| String::from("look"), |i| i.recording(self).unwrap_or_else(|| String::from("[redacted]")))
        } else { String::new() };
        let target = match (&input, traced) {
            (Some(crate::input::Input::Click(t) | crate::input::Input::RightClick(t) | crate::input::Input::ShiftClick(t) | crate::input::Input::Hover(t) | crate::input::Input::HoverWithModifiers(t, _) | crate::input::Input::Scroll(t, _)), true) => self.locate(t),
            _ => None,
        };
        crate::trace::quietly(|| -> Result<(), String> {
            if let Some(input) = input { crate::input::Host::send(self, input)?; }
            self.advance(settle_ms);
            Ok(())
        })?;
        if traced { self.traced(did, target, mark); }
        self.opened_in_steps.extend(crate::platform::open_requests_from(opened));
        Ok(())
    }

    /// Does `input` as [`Host::send`](crate::input::Host::send) does,
    /// recorded while a trace is: what it did, where its target was
    /// before, the frame after (a wait records itself in `advance`).
    pub(crate) fn send_traced(&mut self, input: crate::input::Input<'_>) -> Result<(), String> {
        use crate::input::Input;
        let traced = crate::trace::recording() && !matches!(input, Input::Wait(_));
        let mark = if traced { self.mark() } else { Default::default() };
        let (did, target) = if traced {
            let target = match &input {
                Input::Click(t) | Input::RightClick(t) | Input::ShiftClick(t) | Input::Hover(t) | Input::HoverWithModifiers(t, _) | Input::Scroll(t, _) => self.locate(t),
                Input::PointerMove { x, y, .. } | Input::PointerDown { x, y, .. } | Input::PointerUp { x, y, .. } => Some(Bounds::new(*x, *y, 0.0, 0.0)),
                _ => None,
            };
            (input.recording(self).unwrap_or_else(|| String::from("[redacted]")), target)
        } else { (String::new(), None) };
        crate::input::Host::send(self, input)?;
        if traced { self.traced(did, target, mark); }
        Ok(())
    }

    /// Resize the window.
    #[track_caller]
    pub fn resize(&mut self, width: f32, height: f32) -> &mut Self { self.sent(crate::input::Input::Resize(width, height)) }

    /// When the host should call the app next if no input comes: at the
    /// next frame while something animates or a frame is due, at a timer's
    /// deadline, or not at all (idle: a still window costs nothing).
    pub fn next_wakeup(&mut self) -> Wakeup {
        self.window.enter();
        settle();
        let dirty = graph::with(|graph| graph.paint_dirty || graph.layout_dirty).unwrap_or(false);
        if dirty || crate::rx::animating() || crate::events::flinging() || crate::rx::due() {
            return Wakeup::Frame;
        }
        match crate::tasks::next_timer() {
            Some(deadline) => Wakeup::At(deadline),
            None => Wakeup::Idle,
        }
    }

    /// Advance the UI clock by `ms`, firing timers in order.
    pub fn advance(&mut self, ms: f64) -> &mut Self {
        let mark = self.mark();
        let end = crate::tasks::now() + ms;
        settle();
        // A fling after a touch pan scrolls on with the clock.
        crate::events::fling(ms);
        while let Some(next) = crate::tasks::next_timer() {
            if next > end {
                break;
            }
            crate::tasks::advance_time(next);
            settle();
        }
        crate::tasks::advance_time(end);
        CLOCK.with(|c| c.set(end));
        settle();
        self.traced(alloc::format!("wait {ms}ms"), None, mark);
        self.run_outside();
        self
    }

    /// Runs the work its app asked to run `outside` its window, then each
    /// result's follow-up back in it.
    fn run_outside(&self) {
        loop {
            self.window.enter();
            let jobs = OUTSIDE.with(|jobs| core::mem::take(&mut *jobs.borrow_mut()));
            if jobs.is_empty() { return }
            let thens: Vec<Box<dyn FnOnce()>> = jobs.into_iter().map(|job| job()).collect();
            self.window.enter();
            for then in thens { then(); }
            settle();
        }
    }

    /// Where `target` is once scrolled into view, as a pointer reaching for
    /// it would need it; `None` if nothing matches.
    pub fn reveal<'t>(&mut self, target: impl Into<Target<'t>>) -> Option<Bounds> {
        self.window.enter();
        let target = target.into();
        let (el, bounds) = Self::find_in(&target, None)?;
        let bounds = match el {
            Some(el) => graph::with(|graph| { graph.scroll_into_view(el); graph.bounds(el) }).flatten().unwrap_or(bounds),
            None => bounds,
        };
        settle();
        Some(match el { Some(el) => graph::with(|graph| graph.bounds(el)).flatten().unwrap_or(bounds), None => bounds })
    }

    /// The scene of the current frame, freshly painted in full, every
    /// operation where it lands (logical pixels).
    pub fn paint(&self) -> Scene {
        self.window.enter();
        settle();
        graph::with(|graph| graph.paint().resolved(graph.scale)).unwrap_or_default()
    }

    /// What the element `target` names and its subtree paint, alone: a
    /// visual snapshot of one part of the window, to compare before and
    /// after a change (`assert_ne!(before, app.paint_of(id))`).
    #[track_caller]
    pub fn paint_of<'t>(&self, target: impl Into<Target<'t>>) -> Scene {
        self.window.enter();
        settle();
        let target = target.into();
        let Some(el) = Self::find_in(&target, None).and_then(|f| f.0) else { return Self::missed(&target, Scene::default()) };
        graph::with(|graph| graph.paint_subtree(el).resolved(graph.scale)).unwrap_or_default()
    }

    /// The theme `target` is styled under: its subtree's
    /// (`env::provide(env::Theme, ..)`), else the window's.
    #[track_caller]
    pub fn theme_at<'t>(&self, target: impl Into<Target<'t>>) -> alloc::rc::Rc<crate::theme::Theme> {
        self.window.enter();
        let target = target.into();
        let Some(el) = Self::find_in(&target, None).and_then(|f| f.0) else { return Self::missed(&target, crate::theme::current_theme()) };
        graph::with(|graph| graph.theme_of(el)).unwrap_or_else(crate::theme::current_theme)
    }

    /// The full scene with scroll offsets kept as whole-device-pixel
    /// `PaintOp::Shift`s, for a renderer that moves operations exactly
    /// (the GPU one).
    pub fn paint_shifted(&self) -> Scene {
        self.window.enter();
        settle();
        graph::with(|graph| graph.paint()).unwrap_or_default()
    }

    /// The window's background: what a renderer clears to before the scene.
    pub fn background(&self) -> crate::style::Rgba {
        self.window.enter();
        graph::with(|graph| graph.background).unwrap_or(crate::style::Rgba::WHITE)
    }

    /// The next incremental frame: what changed since the last one, as a
    /// canvas repaints it (see [`crate::web`]).
    pub fn frame(&mut self) -> crate::graph::Frame {
        self.window.enter();
        settle();
        graph::with(|graph| { let f = graph.paint_frame(); let _s = crate::stages::span("paint.resolve"); f.resolved(graph.scale) }).unwrap_or_default()
    }

    /// The current frame as SVG, text drawn from the font's outlines.
    pub fn svg(&self) -> String {
        self.window.enter();
        let scene = self.paint();
        graph::with(|graph| {
            let background = graph.background;
            to_svg(&scene, self.width, self.height, background, &mut |font, glyph| graph.glyph_outline(font, glyph))
        })
        .unwrap_or_default()
    }

    /// Write the current frame to `path` as SVG.
    #[cfg(feature = "std")]
    pub fn save_svg(&self, path: impl AsRef<std::path::Path>) -> &Self {
        self.window.enter();
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(path, self.svg()).expect("write the SVG");
        self
    }

    /// A developer's description of the element matching `target` and its
    /// ancestors: style, layout parameters, bounds, state (devtools).
    pub fn inspect<'t>(&self, target: impl Into<Target<'t>>) -> String {
        self.window.enter();
        settle();
        let target = target.into();
        // An id names the element itself (even one that takes no hits);
        // anything else is what is hit at its point.
        if let Target::Id(id) = target {
            return graph::with(|graph| graph.find_id(id).map(|el| graph.inspect(el))).flatten().unwrap_or_default();
        }
        let (x, y) = self.point(target);
        graph::with(|graph| graph.hit(x, y).map(|el| graph.inspect(el))).flatten().unwrap_or_default()
    }

    /// The work done since the last call: layout producers evaluated and
    /// elements repainted, counted apart (a sparse change should cost a
    /// little of each).
    pub fn work(&mut self) -> crate::graph::Work {
        self.window.enter();
        settle();
        graph::with(|graph| core::mem::take(&mut graph.tools.work)).unwrap_or_default()
    }

    /// Files dropped on `target` from outside the app (the desktop's file
    /// manager): what the host does for a file drop. Whether something
    /// took them.
    pub fn drop_files<'t>(&mut self, target: impl Into<Target<'t>>, paths: &[&str]) -> bool {
        self.window.enter();
        let (x, y) = self.point(target);
        events::drop_data(x, y, crate::events::DragData::Files(paths.iter().map(|p| String::from(*p)).collect()))
    }

    /// What live regions announced since the last call, in order: what a
    /// screen reader would read out without the user moving focus.
    pub fn announcements(&mut self) -> Vec<String> {
        self.window.enter();
        settle();
        graph::with(|graph| core::mem::take(&mut graph.a11y.announcements)).unwrap_or_default()
    }

    /// What live regions have announced and [`announcements`](Self::announcements)
    /// has not yet taken, in order, leaving them there.
    pub fn announced(&self) -> Vec<String> {
        self.window.enter();
        settle();
        graph::with(|graph| graph.a11y.announcements.clone()).unwrap_or_default()
    }

    /// The accessibility tree assistive technology sees (`crate::a11y`).
    pub fn accessibility(&self) -> Vec<crate::a11y::A11yNode> {
        self.window.enter();
        settle();
        graph::with(|graph| graph.accessibility()).unwrap_or_default()
    }

    /// The accessibility audit of the frame (`crate::a11y::audit`): unnamed
    /// controls, focus on elements that are not controls, Tab stops out of
    /// reading order, and text below WCAG AA contrast.
    pub fn audit(&self) -> Vec<crate::a11y::audit::Finding> {
        let mut out = crate::a11y::audit::tree(&self.accessibility());
        out.extend(crate::a11y::audit::contrast(&self.text_contrasts()));
        out
    }

    /// The accessibility tree as Playwright's ARIA snapshot YAML of the web
    /// mirror (`crate::a11y::aria`).
    pub fn aria_snapshot(&self) -> String {
        crate::a11y::aria::snapshot(&self.accessibility())
    }

    /// Asserts the accessibility tree matches `template`, an ARIA snapshot
    /// as Playwright's `toMatchAriaSnapshot` takes it: partial, in order.
    #[track_caller]
    pub fn assert_aria_snapshot(&self, template: &str) {
        if let Err(why) = crate::a11y::aria::matches(&self.accessibility(), template) {
            Self::failed(why, ());
        }
    }

    /// The window's headless identity: every exposed element's id, role,
    /// label and states, as a tree, with labels from `M`'s messages typed
    /// (`docs/history/STYLING.md` §4.10).
    pub fn semantics<M: crate::name::Message>(&self) -> crate::a11y::Semantic<M> {
        self.window.enter();
        crate::a11y::semantic_tree(&self.accessibility())
    }

    /// Actions on the elements under the one with `id` only:
    /// `app.within(row).click(Role::Checkbox.named(IssueMsg::Done))`.
    pub fn within(&mut self, id: impl Into<Id>) -> Within<'_> {
        self.window.enter();
        let id = id.into();
        settle();
        // Missed while recorded: the whole window is the scope.
        let root = graph::with(|graph| graph.find_id(id)
            .unwrap_or_else(|| Self::failed(alloc::format!("no element has the id {id}"), graph.elements().root())))
            .expect("a harness has a window");
        Within { harness: self, root }
    }

    /// Element count, for diagnostics.
    pub fn element_count(&self) -> usize {
        self.window.enter();
        graph::with(|graph| graph.all().len()).unwrap_or(0)
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        // The app ends in its own window; the window then ends.
        self.window.enter();
        graph::end_window();
        if let Some(app) = self.rx_app.take() { crate::rx::unmount(app); }
    }
}


/// A harness narrowed to one element's subtree (see [`Harness::within`]).
pub struct Within<'h> {
    harness: &'h mut Harness,
    root: graph::El,
}

impl Within<'_> {
    fn point<'t>(&self, target: impl Into<Target<'t>>) -> (f32, f32) {
        let target = target.into();
        let Some(bounds) = Harness::locate_in(&target, Some(self.root)) else { return Harness::failed(alloc::format!("no element under the scope matches {target:?}"), (-1.0e6, -1.0e6)) };
        bounds.center()
    }

    /// Whether an element under the scope matches `target`.
    pub fn exists<'t>(&self, target: impl Into<Target<'t>>) -> bool {
        Harness::locate_in(&target.into(), Some(self.root)).is_some()
    }

    /// Where the element under the scope matching `target` is drawn.
    pub fn bounds<'t>(&self, target: impl Into<Target<'t>>) -> Bounds {
        let target = target.into();
        Harness::locate_in(&target, Some(self.root)).unwrap_or_else(|| Harness::failed(alloc::format!("no element under the scope matches {target:?}"), Bounds::default()))
    }

    /// Click the element under the scope matching `target`.
    #[track_caller]
    pub fn click<'t>(&mut self, target: impl Into<Target<'t>>) -> &mut Self {
        let point = self.point(target);
        self.harness.click(point);
        self
    }

    /// Move the pointer over the element under the scope matching `target`.
    #[track_caller]
    pub fn hover<'t>(&mut self, target: impl Into<Target<'t>>) -> &mut Self {
        let point = self.point(target);
        self.harness.hover(point);
        self
    }
}

/// When a host should next call the app ([`Harness::next_wakeup`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wakeup {
    /// At the next display frame: something moves.
    Frame,
    /// At this time on the UI clock (`tasks::now`): a timer is due.
    At(f64),
    /// Not until input or a woken task (`rx::set_task_waker`).
    Idle,
}

impl crate::input::Host for Harness {
    /// Does `input`: what a user does at a target (it moves there, scrolled
    /// into view, then acts), or what a device sends at a point.
    fn send(&mut self, input: crate::input::Input<'_>) -> Result<(), String> {
        use crate::input::{Input, TouchPhase};
        self.window.enter();
        let at = |this: &Self, target: &Target<'_>| -> Result<(f32, f32), String> {
            settle();
            if this.locate(target).is_none() { return Err(Self::miss(target)); }
            Ok(this.point(*target))
        };
        let none = Modifiers::default();
        match input {
            Input::A11yActivate(target) => {
                settle();
                let Some((Some(el), _)) = Self::find_in(&target, None) else { return Err(Self::miss(&target)); };
                let allowed = graph::with(|g| g.accessibility().iter().any(|n| n.element == el && n.clickable && !n.disabled)).unwrap_or(false);
                if !allowed { return Err(alloc::format!("{target:?} has no accessibility activation action")); }
                events::a11y_click(el);
            }
            Input::A11yFocus(target) => {
                settle();
                let Some((Some(el), _)) = Self::find_in(&target, None) else { return Err(Self::miss(&target)); };
                events::focus_element(el);
                settle();
            }
            Input::Click(target) | Input::RightClick(target) | Input::ShiftClick(target) => {
                let button = if matches!(input, Input::RightClick(_)) { MouseButton::Right } else { MouseButton::Left };
                let held = if matches!(input, Input::ShiftClick(_)) { Modifiers { shift: true, ..none } } else { none };
                let (x, y) = at(self, &target)?;
                events::pointer_move(x, y, held);
                let aimed = if button == MouseButton::Left { Self::aimed((x, y)) } else { None };
                events::pointer_down(x, y, button, held);
                let slipped = aimed.and_then(|aimed| Self::slipped(aimed, (x, y)));
                events::pointer_up(x, y, button, held);
                if let Some(why) = slipped { return Err(alloc::format!("clicking {} missed: {why}", target.diagnostic())); }
            }
            Input::Hover(target) => { let (x, y) = at(self, &target)?; events::pointer_move(x, y, none); }
            Input::HoverWithModifiers(target, keys) => { let (x, y) = at(self, &target)?; events::pointer_move(x, y, keys); }
            Input::Scroll(target, dy) => { let (x, y) = at(self, &target)?; events::wheel(x, y, (0.0, dy), none); }
            Input::Press(key, modifiers) => events::key_down(key, modifiers),
            Input::Type(text) => events::type_text(&text),
            Input::Wait(ms) => { self.advance(ms); }
            Input::Resize(width, height) => {
                self.width = width;
                self.height = height;
                graph::with(|graph| graph.resize(width, height));
                settle();
            }
            Input::PointerMove { x, y, modifiers } => events::pointer_move(x, y, modifiers),
            Input::PointerLeave => events::pointer_leave(),
            Input::PointerDown { x, y, button, modifiers } => events::pointer_down(x, y, button, modifiers),
            Input::PointerUp { x, y, button, modifiers } => events::pointer_up(x, y, button, modifiers),
            Input::Wheel { x, y, dx, dy, modifiers } => events::wheel(x, y, (dx, dy), modifiers),
            Input::Touch { phase, x, y, t } => match phase {
                TouchPhase::Start => events::touch_down(x, y, t),
                TouchPhase::Move => events::touch_move(x, y, t),
                TouchPhase::End => events::touch_up(x, y, t),
                TouchPhase::Cancel => events::touch_cancel(t),
            },
            Input::Compose(text) => crate::editing::compose(&text),
            Input::Commit(text) => crate::editing::commit(&text),
            Input::Paste(text) => crate::editing::paste(&text),
            Input::ReplaceText { start, end, text, selection } => {
                if !crate::editing::replace(start, end, &text, selection) { return Err(String::from("no focused field takes the edit")); }
            }
            Input::Tap(target) => {
                let (x, y) = at(self, &target)?;
                let t = crate::tasks::now();
                events::touch_down(x, y, t);
                events::touch_up(x, y, t + 50.0);
            }
            Input::LongPress(target) => {
                let (x, y) = at(self, &target)?;
                events::touch_down(x, y, crate::tasks::now());
                self.advance(events::LONG_PRESS_MS + 50.0);
                self.window.enter();
                events::touch_up(x, y, crate::tasks::now());
            }
            Input::AssistiveLongPress(target) => {
                let (x, y) = at(self, &target)?;
                events::assistive_touch_down(x, y, crate::tasks::now());
                self.advance(events::LONG_PRESS_MS + 50.0);
                self.window.enter();
                events::assistive_touch_drag();
                events::touch_up(x, y, crate::tasks::now());
            }
            Input::TouchDrag(target, dx, dy) => {
                let (x, y) = at(self, &target)?;
                let t = crate::tasks::now();
                events::touch_down(x, y, t);
                // In steps, as a finger moves.
                for step in 1..=4 {
                    let k = step as f32 / 4.0;
                    events::touch_move(x + dx * k, y + dy * k, t + 16.0 * step as f64);
                }
                events::touch_up(x + dx, y + dy, t + 80.0);
            }
            Input::MarkComposition(marks) => {
                if !crate::editing::mark_composition(&marks) { return Err(String::from("no focused field takes the marks")); }
            }
            Input::SelectText { anchor, caret } => {
                if !crate::editing::select(anchor, caret) { return Err(String::from("no focused field takes the selection")); }
            }
            Input::DragTo { from, to, edge, touch, hold } => {
                let edged = |this: &Self, target: &Target<'_>, edge: crate::input::Edge| -> Result<(f32, f32), String> {
                    let point = at(this, target)?;
                    let b = Self::row_bounds(target).ok_or_else(|| Self::miss(target))?;
                    Ok(edge.point(b, point))
                };
                let (x0, y0) = at(self, &from)?;
                if self.locate(&to).is_none() { return Err(Self::miss(&to)); }
                // Revealing the destination can scroll the source away
                // from the point where we want to press it.
                let long_press = if touch {
                    events::touch_down(x0, y0, crate::tasks::now());
                    self.advance(events::LONG_PRESS_MS + 50.0);
                    self.window.enter();
                    Some(crate::tasks::now())
                } else {
                    events::pointer_move(x0, y0, none);
                    events::pointer_down(x0, y0, MouseButton::Left, none);
                    // Past the slop first, then on in steps.
                    events::pointer_move(x0 + 6.0, y0 + 6.0, none);
                    None
                };
                let (x1, y1) = edged(self, &to, edge).inspect_err(|_| events::pointer_cancel())?;
                for step in 1..=4 {
                    let k = step as f32 / 4.0;
                    let (x, y) = (x0 + (x1 - x0) * k, y0 + (y1 - y0) * k);
                    if let Some(start) = long_press { events::touch_move(x, y, start + 16.0 * step as f64); }
                    else { events::pointer_move(x, y, none); }
                }
                if !hold {
                    if let Some(start) = long_press { events::touch_up(x1, y1, start + 80.0); }
                    else { events::pointer_up(x1, y1, MouseButton::Left, none); }
                }
            }
            Input::Hold(target) => {
                let (x, y) = at(self, &target)?;
                events::pointer_move(x, y, none);
                events::pointer_down(x, y, MouseButton::Left, none);
            }
            Input::TouchHold(target) => {
                let (x, y) = at(self, &target)?;
                events::touch_down(x, y, crate::tasks::now());
            }
            Input::LiftNear(target) => {
                let b = self.locate(&target).ok_or_else(|| Self::miss(&target))?;
                let (x, y) = (b.x + b.width / 2.0, b.y + b.height + 4.0);
                if events::pressed_by_touch() { events::touch_up(x, y, crate::tasks::now()); } else { events::pointer_up(x, y, MouseButton::Left, none); }
            }
            Input::Cancel => events::pointer_cancel(),
            Input::Repeat(key, modifiers) => events::key_repeat(key, modifiers),
            Input::Composing(key, modifiers) => events::key_composing(key, modifiers),
            Input::Contact(w, h) => events::set_contact(w, h),
            Input::TouchMove(target) => {
                let (x, y) = at(self, &target)?;
                events::touch_move(x, y, crate::tasks::now());
            }
            Input::Window(active) => { crate::rx::set_window_active(active); settle(); }
            Input::Blur => { events::focus_with(None, false); settle(); }
            Input::Copy => { self.clipboard_text = crate::editing::copy_text(); }
            Input::Cut => { self.clipboard_text = crate::editing::cut_text(); }
            Input::Release => {
                let at = graph::with(|graph| graph.pointer.at).flatten().unwrap_or((0.0, 0.0));
                if events::pressed_by_touch() { events::touch_up(at.0, at.1, crate::tasks::now()); } else { events::pointer_up(at.0, at.1, MouseButton::Left, none); }
            }
            Input::ReleaseWithModifiers(keys) => {
                let at = graph::with(|graph| graph.pointer.at).flatten().unwrap_or((0.0, 0.0));
                events::pointer_up(at.0, at.1, MouseButton::Left, keys);
            }
            Input::FileDragPreview(to, types, expected) => {
                use crate::rx::drag::{self, ExternalFiles};
                let point = at(self, &to)?;
                let operation = drag::external_files(Some(ExternalFiles {
                    point, types, names: None, handles: Vec::new(), operations: crate::rx::collection::dnd::Operations::ALL, modifiers: none,
                }));
                if operation != expected {
                    return Err(alloc::format!("file drag over {to:?} offered {operation:?}, expected {expected:?}"));
                }
            }
            Input::DropOn(to, edge, paths) => {
                let point = at(self, &to)?;
                let b = Self::row_bounds(&to).ok_or_else(|| Self::miss(&to))?;
                let (x, y) = edge.point(b, point);
                if !events::drop_data(x, y, events::DragData::Files(paths)) { return Err(alloc::format!("nothing at {x},{y} takes files")); }
                settle();
            }
            Input::DropFiles { x, y, paths } => {
                if !events::drop_data(x, y, events::DragData::Files(paths)) { return Err(alloc::format!("nothing at {x},{y} takes files")); }
                settle();
            }
        }
        self.run_outside();
        Ok(())
    }

    fn semantics(&self) -> Vec<crate::a11y::A11yNode> { self.accessibility() }
}
