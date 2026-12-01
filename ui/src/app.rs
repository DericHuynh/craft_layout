//! Running a UI. [`settle`] is the frame loop: flush writes, poll tasks,
//! lay out, and publish layout-derived values, until nothing changes.
//! [`Harness`] is a headless window driven by scripted input, used by the
//! examples and tests; a windowed backend runs the same loop each frame and
//! paints the same paint list with GPUI.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::graph;
use crate::name::{Id, IdKey};
use crate::events::{self, Key, Modifiers, MouseButton};
use crate::paint::{Bounds, Scene, to_svg};
use crate::reactive::{self, Cx, RawScope, RawSignal, flush};
use crate::style::Styled;
use crate::theme::colors;
use crate::view::{View, mount};

crate::local::ui_local! {
    static CLOCK: core::cell::OnceCell<RawSignal<f64>> = core::cell::OnceCell::new();
}

/// The clock: owned by the runtime for the program's life.
fn clock() -> RawSignal<f64> {
    CLOCK.with(|cell| *cell.get_or_init(|| RawSignal::new(0.0f64)))
}

/// The animation clock in milliseconds. Reactive: animated components
/// (spinners, shimmers) read it. The harness advances it with virtual time;
/// a windowed backend advances it every frame while something animates.
pub fn animation_time() -> f64 {
    clock().get().unwrap_or(0.0)
}

/// Run the UI to a settled state: every write applied, every woken task
/// polled, and the layout up to date.
pub fn settle() {
    // A new frame: bounds notifications start again from the root, and
    // those the last frame left over go out first.
    if graph::installed() {
        graph::with(|graph| {
            graph.notify_floor = None;
            graph.pending_frames = if graph.notify_pending { graph.pending_frames + 1 } else { 0 };
            if graph.notify_pending {
                graph.publish_bounds();
            }
        });
    }
    for _ in 0..64 {
        flush();
        // Focus that was inside an overlay which closed goes back to what
        // opened it.
        if let Some((el, visible)) = graph::with(|graph| graph.focus_return.take()).flatten() {
            crate::events::focus_with(Some(el), visible);
        }
        // A modal that opened takes focus: its first focusable element (a
        // Tab stop, unless it has none), else itself.
        if let Some((modal, visible)) = graph::with(|graph| graph.modal_focus.take()).flatten() {
            let target = graph::with(|graph| graph.entry_focus(modal).unwrap_or(modal));
            crate::events::focus_with(target, visible);
        }
        let ran = reactive::poll_tasks();
        flush();
        if graph::installed() {
            graph::with(|graph| {
                if graph.layout_dirty {
                    graph.solve();
                }
            });
        }
        if !ran && !reactive::has_work() && graph::installed() && graph::with(|graph| graph.layout_dirty) != Some(true) {
            return;
        }
    }
}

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
    /// (for scripts); anything else targets text.
    fn from(target: &'a str) -> Self {
        match target.strip_prefix('#') {
            Some(id) => Target::IdText(id),
            None => Target::Text(target),
        }
    }
}

impl From<Id> for Target<'_> {
    fn from(id: Id) -> Self {
        Target::Id(id)
    }
}

impl<K: IdKey> From<K> for Target<'_> {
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

/// A headless window: mount a root view, drive it with input, read its
/// layout and render it to SVG.
pub struct Harness {
    /// The scope the UI is mounted in, disposed when the harness is dropped.
    scope: RawScope,
    width: f32,
    height: f32,
}

impl Harness {
    /// Mount `app` in a window of `width` × `height` and settle it.
    /// `app` receives the root scope: `Harness::new(400.0, 300.0, |cx| app(cx))`.
    pub fn new(width: f32, height: f32, app: impl for<'a> FnOnce(Cx<'a>) -> View<'a>) -> Self {
        let scope = RawScope::root_with(|cx| Self::start(cx, width, height, |cx| app(cx)));
        settle();
        Self { scope, width, height }
    }

    /// Mount `view` in a window, in a scope under `cx`: for tests that make
    /// state in a root scope and drive it while the window runs.
    ///
    /// ```ignore
    /// let (_root, ()) = root(|cx| {
    ///     let rows = cx.signal(3);
    ///     let mut h = Harness::mount(cx, 300.0, 200.0, list(rows));
    ///     rows.set(5);
    ///     h.frame();
    /// });
    /// ```
    pub fn mount<'a>(cx: Cx<'a>, width: f32, height: f32, view: View<'a>) -> Self {
        let scope = cx.detached(move |inner| Self::start(inner, width, height, move |_| view));
        settle();
        Self { scope, width, height }
    }

    fn start<'c, 'a>(cx: crate::reactive::Scope<'c, 'a>, width: f32, height: f32, app: impl FnOnce(crate::reactive::Scope<'c, 'a>) -> View<'a>) {
        graph::uninstall();
        graph::install(width, height);
        let (body, overlay) = graph::with(|graph| (graph.body, graph.overlay)).unwrap_or_else(|| {
            let root = graph::detached_root();
            (root, root)
        });
        let observer = reactive::untrack(|| {
            // The window surface follows the theme, as GPUI-Kit's Root.
            let surface = column().bg(colors().background).text_color(colors().foreground).text_sm();
            let refinement = surface_refinement(surface);
            crate::view::bind(cx, move || {
                let theme = crate::theme::theme();
                let mut style = crate::style::Style::default();
                refinement.apply(&mut style, &theme);
                let background = match &style.bg {
                    Some(crate::style::Background::Solid(color)) => *color,
                    _ => crate::style::Rgba::WHITE,
                };
                graph::with(|graph| {
                    graph.background = background;
                    graph.set_style(body, style);
                });
            });
            let view = app(cx);
            mount(view, cx, body, Some(overlay));
        });
        let () = observer;
    }

    fn locate(&self, target: &Target<'_>) -> Option<Bounds> {
        Self::locate_in(target, None)
    }

    /// Where `target` is drawn, among the elements under `within` (all
    /// elements without it).
    fn locate_in(target: &Target<'_>, within: Option<graph::El>) -> Option<Bounds> {
        settle();
        graph::with(|graph| {
            let inside = |graph: &graph::Graph, el: graph::El| within.is_none_or(|root| graph.path(el).contains(&root));
            match target {
            Target::Point(x, y) => Some(Bounds::new(*x, *y, 0.0, 0.0)),
            Target::Id(id) => graph.find_id(*id).filter(|&el| inside(graph, el)).and_then(|el| graph.bounds(el)),
            Target::IdText(text) => graph.find_id_text(text).filter(|&el| inside(graph, el)).and_then(|el| graph.bounds(el)),
            Target::Role(RoleTarget { role, name }) => graph
                .accessibility()
                .into_iter()
                .find(|node| {
                    node.role == *role
                        && match name {
                            RoleName::Message(message) => node.label_message == Some(*message),
                            RoleName::Text(text) => node.name == *text,
                        }
                        && inside(graph, node.element)
                })
                .map(|node| node.bounds),
            Target::Text(text) => {
                let mut best: Option<(f32, Bounds)> = None;
                for el in graph.all() {
                    if graph.text_content(el) == *text
                        && inside(graph, el)
                        && let Some(bounds) = graph.bounds(el)
                    {
                        let area = bounds.width * bounds.height;
                        if best.is_none_or(|(best, _)| area < best) {
                            best = Some((area, bounds));
                        }
                    }
                }
                best.map(|(_, bounds)| bounds)
            }
            }
        })
        .flatten()
    }

    fn point<'t>(&self, target: impl Into<Target<'t>>) -> (f32, f32) {
        let target = target.into();
        let bounds = self.locate(&target).unwrap_or_else(|| panic!("no element matches {target:?}"));
        match target {
            Target::Point(x, y) => (x, y),
            _ => bounds.center(),
        }
    }

    /// Whether an element matches `target`.
    pub fn exists<'t>(&self, target: impl Into<Target<'t>>) -> bool {
        self.locate(&target.into()).is_some()
    }

    /// Where the element matching `target` is drawn.
    pub fn bounds<'t>(&self, target: impl Into<Target<'t>>) -> Bounds {
        let target = target.into();
        self.locate(&target).unwrap_or_else(|| panic!("no element matches {target:?}"))
    }

    /// Every visible text run in the window, in reading order: in the
    /// identity locale, a run that isn't a message's key (`⟦…⟧`) never went
    /// through a message.
    pub fn texts(&self) -> Vec<String> {
        settle();
        graph::with(|graph| graph.texts()).unwrap_or_default()
    }

    /// Every visible text run with the box its glyphs are drawn in (each
    /// line placed as painting places it): for checking that no text spills
    /// over another.
    pub fn text_inks(&self) -> Vec<(String, Bounds)> {
        settle();
        graph::with(|graph| graph.text_inks()).unwrap_or_default()
    }

    /// The text of the element with `id` and its descendants.
    pub fn text(&self, id: impl Into<Id>) -> String {
        let id = id.into();
        settle();
        graph::with(|graph| graph.find_id(id).map(|el| graph.text_content(el)).unwrap_or_default()).unwrap_or_default()
    }

    /// Move the pointer over `target`.
    pub fn hover<'t>(&mut self, target: impl Into<Target<'t>>) -> &mut Self {
        let (x, y) = self.point(target);
        events::pointer_move(x, y, Modifiers::default());
        self
    }

    /// Click `target`: move there, press and release.
    pub fn click<'t>(&mut self, target: impl Into<Target<'t>>) -> &mut Self {
        let (x, y) = self.point(target);
        events::pointer_move(x, y, Modifiers::default());
        events::pointer_down(x, y, MouseButton::Left, Modifiers::default());
        events::pointer_up(x, y, MouseButton::Left, Modifiers::default());
        self
    }

    /// Right-click `target`.
    pub fn right_click<'t>(&mut self, target: impl Into<Target<'t>>) -> &mut Self {
        let (x, y) = self.point(target);
        events::pointer_move(x, y, Modifiers::default());
        events::pointer_down(x, y, MouseButton::Right, Modifiers::default());
        events::pointer_up(x, y, MouseButton::Right, Modifiers::default());
        self
    }

    /// Press on `from` and drag to `to` in a few steps.
    pub fn drag<'t>(&mut self, from: impl Into<Target<'t>>, to: (f32, f32)) -> &mut Self {
        let (x, y) = self.point(from);
        events::pointer_move(x, y, Modifiers::default());
        events::pointer_down(x, y, MouseButton::Left, Modifiers::default());
        for step in 1..=4 {
            let t = step as f32 / 4.0;
            events::pointer_move(x + (to.0 - x) * t, y + (to.1 - y) * t, Modifiers::default());
        }
        events::pointer_up(to.0, to.1, MouseButton::Left, Modifiers::default());
        self
    }

    /// Scroll the wheel by `dy` over `target`.
    pub fn scroll<'t>(&mut self, target: impl Into<Target<'t>>, dy: f32) -> &mut Self {
        let (x, y) = self.point(target);
        events::wheel(x, y, (0.0, dy), Modifiers::default());
        self
    }

    /// Type `text` into the focused element.
    pub fn type_text(&mut self, text: &str) -> &mut Self {
        events::type_text(text);
        self
    }

    pub fn press(&mut self, key: Key) -> &mut Self {
        events::key_down(key, Modifiers::default());
        self
    }

    pub fn press_with(&mut self, key: Key, modifiers: Modifiers) -> &mut Self {
        events::key_down(key, modifiers);
        self
    }

    /// Resize the window.
    pub fn resize(&mut self, width: f32, height: f32) -> &mut Self {
        self.width = width;
        self.height = height;
        graph::with(|graph| graph.resize(width, height));
        settle();
        self
    }

    /// Advance the UI clock by `ms`, firing timers in order.
    pub fn advance(&mut self, ms: f64) -> &mut Self {
        let end = reactive::now() + ms;
        settle();
        while let Some(next) = reactive::next_timer() {
            if next > end {
                break;
            }
            reactive::advance_time(next);
            settle();
        }
        reactive::advance_time(end);
        clock().set(end);
        settle();
        self
    }

    /// The scene of the current frame, freshly painted in full.
    pub fn paint(&self) -> Scene {
        settle();
        graph::with(|graph| graph.paint()).unwrap_or_default()
    }

    /// The window's background: what a renderer clears to before the scene.
    pub fn background(&self) -> crate::style::Rgba {
        graph::with(|graph| graph.background).unwrap_or(crate::style::Rgba::WHITE)
    }

    /// The next incremental frame: what changed since the last one, as a
    /// canvas repaints it (see [`crate::web`]).
    pub fn frame(&mut self) -> crate::graph::Frame {
        settle();
        graph::with(|graph| graph.paint_frame()).unwrap_or_default()
    }

    /// The current frame as SVG, text drawn from the font's outlines.
    pub fn svg(&self) -> String {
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

    /// The accessibility tree assistive technology sees (`crate::a11y`).
    pub fn accessibility(&self) -> Vec<crate::a11y::A11yNode> {
        settle();
        graph::with(|graph| graph.accessibility()).unwrap_or_default()
    }

    /// Do `input` (see [`crate::input`]): the one entry point the desktop
    /// runner, the differential harness and scripts share.
    pub fn apply(&mut self, input: &crate::input::Input<'_>) -> &mut Self {
        use crate::input::Input;
        match input {
            Input::Click(target) => self.click(*target),
            Input::RightClick(target) => self.right_click(*target),
            Input::Hover(target) => self.hover(*target),
            Input::Press(key, modifiers) => self.press_with(*key, *modifiers),
            Input::Type(text) => self.type_text(text),
            Input::Scroll(target, dy) => self.scroll(*target, *dy),
            Input::Wait(ms) => self.advance(*ms),
            Input::Resize(width, height) => self.resize(*width, *height),
        }
    }

    /// The window's headless identity: every exposed element's id, role,
    /// label and states, as a tree, with labels from `M`'s messages typed
    /// (`STYLING.md` §4.10).
    pub fn semantics<M: crate::name::Message>(&self) -> crate::a11y::Semantic<M> {
        crate::a11y::semantic_tree(&self.accessibility())
    }

    /// Actions on the elements under the one with `id` only:
    /// `app.within(row).click(Role::Checkbox.named(IssueMsg::Done))`.
    pub fn within(&mut self, id: impl Into<Id>) -> Within<'_> {
        let id = id.into();
        settle();
        let root = graph::with(|graph| graph.find_id(id)).flatten().unwrap_or_else(|| panic!("no element has the id {id}"));
        Within { harness: self, root }
    }

    /// Element count, for diagnostics.
    pub fn element_count(&self) -> usize {
        graph::with(|graph| graph.all().len()).unwrap_or(0)
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.scope.dispose();
        graph::uninstall();
    }
}

fn surface_refinement(mut div: crate::view::Div<'_>) -> crate::style::StyleRefinement {
    div.style().clone()
}

/// A harness narrowed to one element's subtree (see [`Harness::within`]).
pub struct Within<'h> {
    harness: &'h mut Harness,
    root: graph::El,
}

impl Within<'_> {
    fn point<'t>(&self, target: impl Into<Target<'t>>) -> (f32, f32) {
        let target = target.into();
        let bounds = Harness::locate_in(&target, Some(self.root)).unwrap_or_else(|| panic!("no element under the scope matches {target:?}"));
        bounds.center()
    }

    /// Whether an element under the scope matches `target`.
    pub fn exists<'t>(&self, target: impl Into<Target<'t>>) -> bool {
        Harness::locate_in(&target.into(), Some(self.root)).is_some()
    }

    /// Where the element under the scope matching `target` is drawn.
    pub fn bounds<'t>(&self, target: impl Into<Target<'t>>) -> Bounds {
        let target = target.into();
        Harness::locate_in(&target, Some(self.root)).unwrap_or_else(|| panic!("no element under the scope matches {target:?}"))
    }

    /// Click the element under the scope matching `target`.
    pub fn click<'t>(&mut self, target: impl Into<Target<'t>>) -> &mut Self {
        let point = self.point(target);
        self.harness.click(point);
        self
    }

    /// Move the pointer over the element under the scope matching `target`.
    pub fn hover<'t>(&mut self, target: impl Into<Target<'t>>) -> &mut Self {
        let point = self.point(target);
        self.harness.hover(point);
        self
    }
}
