//! Craft UI showcase: one small app (two task boards and an inspector
//! window) that uses the whole public API, checked as it runs. Each
//! numbered section in `main` exercises one area and asserts what it
//! claims; the output is a narrated transcript. For reviewers: the code is
//! meant to read the way an app would be written, not as a test suite.
//!
//! Run: `cargo run --release --example showcase` (from `ui/`).
//!
//! | Area                         | Where                                        |
//! |------------------------------|----------------------------------------------|
//! | State: cells, derived values | `board`: `cx.input`, `cx.derive`, `cx[h]`     |
//! | Collections of app data      | `board`: `cx.keyed`, `cx.select`, `for_each_in` |
//! | Computed lists               | `board`: `for_each(move \|cx\| 0..n)`          |
//! | Styling                      | `panel_style`, `task_row`: tokens, states    |
//! | Conditions and precedence    | `task_row`: `group_hover`, `when_pref`       |
//! | Layout                       | `.child(x.flex_1())`, `grid()`               |
//! | Components                   | `Button`, `Checkbox`, `TextInput`            |
//! | Typed, scoped ids            | `Ids`, `Board`, `id_scope`                   |
//! | Windows and shared values    | `inspector`, `open_window`, `HostCell`       |
//! | Testing                      | `main`: the `Harness` calls                  |
//! | Renderers                    | `Census` (a `Backend`), `soft`, SVG          |

use craft_ui::render::{Backend, Open, PaintOp};
use craft_ui::rx::components::{Button, Checkbox};
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use craft_ui::rx::{style, view};
use craft_ui::style::Background;
use craft_ui::text::GlyphPlanes;
use craft_ui::web::WebApp;
use craft_ui::window::{open_window, take_window_requests};

// --- Names: enums, never strings ---------------------------------------------

/// Ids inside one board. Two boards use the same ids: each board mounts
/// under its own scope (`Board`), so `Board::Left / Ids::Add` and
/// `Board::Right / Ids::Add` are different elements.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Title, Status, Draft, Add, Count, Done(u32), Up(u32), Task(u32), Name(u32), Handle(u32), Tick(u32), Inspect }
impl Names<kind::Id> for Ids {}

#[messages]
enum Connection {
    #[text("Connecting…")] Connecting,
    #[text("Online")] Online,
}

#[messages]
enum Msg {
    #[text("Mine")] Mine,
    #[text("Team")] Team,
    #[text("New task")] NewTask,
    #[text("Add")] Add,
    #[text("{0} done")] Finished(u32),
    #[text("✓")] Tick,
    #[text("Done")] Done,
    #[text("↑")] Raise,
    #[text("⋮")] Handle,
    #[text("Open inspector")] OpenInspector,
    #[text("Inspector")] Inspector,
    #[text("Status: {0}")] Status(Connection),
    #[text("Go online")] GoOnline,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Board { Left, Right }
impl Names<kind::Id> for Board {}

/// A group: a row's children style themselves on the row's hover.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Card { Row }
impl Names<kind::Group> for Card {}

/// An app preference: set once, every window follows.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Density { Compact }
impl Names<kind::Pref> for Density {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Inspector { Status, Set }
impl Names<kind::Id> for Inspector {}

/// A task, as the app keeps it.
#[derive(Clone, PartialEq, Debug)]
struct Task { title: String, rank: i32, done: bool }

// --- Styles: shared values ---------------------------------------------------

/// A design system's panel: a plain value, applied with `refine_style`.
/// Colors are theme tokens, resolved when the style applies, so they follow
/// theme changes.
fn panel_style() -> StyleRefinement {
    style().p_4().gap_3().rounded_xl().border_1().border_color(Sides::ALL, ColorToken::Border).bg(ColorToken::Background)
}

// --- Components ----------------------------------------------------------------

/// A task board: its own collection of tasks, open ones listed by rank.
/// `status` is a value the whole app shares (set from any window).
#[view]
fn board(cx: &mut Ui, title: Msg, status: HostCell<Connection>) {
    // App data: a collection, a cell per task.
    let tasks = cx.keyed::<u32, Task>();
    for (id, title, rank) in [(1, "Write the spec", 20), (2, "Review the API", 10), (3, "Ship it", 30)] {
        cx.insert(tasks, id, Task { title: title.into(), rank, done: false });
    }
    // The open tasks, by rank: follows the collection per entry (an edit
    // that keeps a task open and its rank re-runs only that task's row).
    let open = cx.select(tasks, |_, t| (!t.done).then_some(t.rank));
    // Plain cells and a derived value.
    let draft = cx.input(String::new());
    let next = cx.input(4u32);
    let finished = cx.derive(move |cx| cx.iter(tasks).filter(|(_, t)| t.done).count() as u32);

    column()
        .style(panel_style())
        .w(px(360.0))
        .child(label(title).id(Ids::Title).text_lg().font_semibold())
        .child(text(move |cx| status.get(cx)).id(Ids::Status).text_sm().text_color(ColorToken::MutedForeground))
        .child(
            row()
                .gap_2()
                // Item properties belong to the parent's arrangement.
                .child(column().child(TextInput::new(draft).placeholder(Msg::NewTask).id(Ids::Draft)).flex_1())
                .child(
                    Button::new(Msg::Add)
                        .primary()
                        .id(Ids::Add)
                        .disabled(move |cx| cx[draft].trim().is_empty())
                        .on_click(move |cx| {
                            let id = cx[next];
                            cx[next] += 1;
                            let title = core::mem::take(&mut cx[draft]);
                            cx.insert(tasks, id, Task { title, rank: id as i32 * 10, done: false });
                        }),
                ),
        )
        .child(text(move |cx| Msg::Finished(cx[finished])).id(Ids::Count))
        // A row per open task; the row's item is the task itself.
        .child(for_each_in(open).row(|EntryRow { cx, item, .. }| task_row(cx, item)))
        // A computed list: a tick per finished task.
        .child(row().gap_1().child(for_each(move |cx| 0..cx[finished]).key(|i| *i).row_element(|Row { cx, item, .. }| label(Msg::Tick).id(Ids::Tick(cx[item])).text_color(ColorToken::Primary))))
}

/// One task's row. `item` is the task in its collection: `cx[item]` reads
/// it, and in a handler `cx[item].done = true` writes it.
#[view]
fn task_row<'c>(cx: &mut Ui<'c>, item: &'c craft_ui::rx::Entry<'_, u32, Task>) {
    let id = *item.key();
    // The row's own state: kept while the task is listed.
    let raised = cx.input(0u32);
    row()
        .id(Ids::Task(id))
        .group(Card::Row)
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .rounded_md()
        // Precedence (see `Element`): own styles, then conditions in the
        // order written, then hover/focus/pressed over all of them.
        .when(State::Hover, |s| s.bg(ColorToken::Accent))
        .when(env::Pref(Density::Compact), |s| s.py_0p5())
        .child(
            Checkbox::new(Binding::split(move |cx| cx[item].done, move |cx, done| cx[item].done = done))
                .accessibility_label(Msg::Done)
                .id(Ids::Done(id)),
        )
        .child(text(move |cx| Text::data(cx[item].title.clone())).id(Ids::Name(id)).flex_1())
        .child(text(move |cx| Text::data(if cx[raised] > 0 { format!("↑{}", cx[raised]) } else { String::new() })).text_xs())
        .child(Button::new(Msg::Raise).ghost().compact().id(Ids::Up(id)).on_click(move |cx| { cx[item].rank -= 15; cx[raised] += 1; }))
        // Hidden until the row is hovered: a group condition.
        .child(label(Msg::Handle).id(Ids::Handle(id)).opacity(0.0).when(State::group(Card::Row, State::Hover), |s| s.opacity(1.0)))
}

/// The main window: two boards side by side, and a button that opens the
/// inspector in a window of its own.
fn main_window(status: HostCell<Connection>) -> impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b> {
    move |_| {
        let (left, right, shared) = (status.clone(), status.clone(), status.clone());
        column()
            .p_4()
            .gap_3()
            .child(Button::new(Msg::OpenInspector).outline().id(Ids::Inspect).on_click(move |_| {
                let status = shared.clone();
                open_window(&craft_ui::strings::text(&Msg::Inspector), (320.0, 160.0), move |_| inspector(status));
            }))
            .child(
                grid()
                    .grid_cols(2)
                    .gap_4()
                    .child(craft_ui::rx::id_scope(Board::Left, view(move |cx| board(cx, Msg::Mine, left))))
                    .child(craft_ui::rx::id_scope(Board::Right, view(move |cx| board(cx, Msg::Team, right)))),
            )
            .into()
    }
}

/// The inspector window: it reads and sets the app's shared status.
#[view]
fn inspector(status: HostCell<Connection>) {
    let shown = status.clone();
    column()
        .style(panel_style())
        .child(text(move |cx| Msg::Status(shown.get(cx))).id(Inspector::Status))
        .child(Button::new(Msg::GoOnline).id(Inspector::Set).on_click(move |_| status.set(Connection::Online)))
}

// --- A custom renderer -----------------------------------------------------------

/// A `Backend` that counts what it is handed. `Scene::replay` applies
/// shifts and tracks clips and layers; a layer's members arrive with their
/// own opacity and the layer is faded as one group on `pop`.
#[derive(Default)]
struct Census { boxes: usize, texts: usize, glyphs: usize, layers: usize, depth: usize, deepest: usize }

impl Backend for Census {
    fn draw(&mut self, op: &PaintOp, _: &GlyphPlanes, _: &Open) {
        match op {
            PaintOp::Quad { .. } => self.boxes += 1,
            PaintOp::Glyphs { start, end, .. } => { self.texts += 1; self.glyphs += (end - start) as usize }
            _ => {}
        }
    }
    fn push(&mut self, op: &PaintOp, _: &Open) {
        if let PaintOp::PushLayer { .. } = op { self.layers += 1 }
        self.depth += 1;
        self.deepest = self.deepest.max(self.depth);
    }
    fn pop(&mut self, _: &Open) { self.depth -= 1 }
}

// --- The run -----------------------------------------------------------------------

fn at(board: Board, id: Ids) -> Id { Id::new(board).child(id) }

fn section(n: u32, title: &str) { println!("\n{n}. {title}"); }

fn main() {
    // A value shared by the whole app: set from outside any window (a
    // network callback), read in every window.
    let status = HostCell::new(Connection::Connecting);
    let mut app = Harness::rx(820.0, 620.0, main_window(status.clone()));

    section(1, "Typed ids, scoped per component instance");
    assert_eq!(app.text(at(Board::Left, Ids::Title)), "Mine");
    assert_eq!(app.text(at(Board::Right, Ids::Title)), "Team");
    println!("   Board::Left / Ids::Title = {:?}, Board::Right / Ids::Title = {:?}", app.text(at(Board::Left, Ids::Title)), app.text(at(Board::Right, Ids::Title)));

    section(2, "A collection, filtered and ordered by rank");
    let order = |app: &Harness, board: Board| -> Vec<String> {
        let mut rows: Vec<(f32, String)> = (1..20).filter(|&id| app.exists(at(board, Ids::Task(id)))).map(|id| (app.bounds(at(board, Ids::Task(id))).y, app.text(at(board, Ids::Name(id))))).collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|(_, t)| t).collect()
    };
    println!("   left board, top to bottom: {:?}", order(&app, Board::Left));
    assert_eq!(order(&app, Board::Left)[0], "Review the API", "rank 10 first");

    section(3, "A row writes its task: through the filter and the order");
    app.click(at(Board::Left, Ids::Up(3)));
    println!("   raising \"Ship it\" once (rank 30 to 15): {:?}", order(&app, Board::Left));
    assert_eq!(order(&app, Board::Left)[1], "Ship it", "between 10 and 20");
    app.click(at(Board::Left, Ids::Up(3)));
    println!("   and again (rank 0): {:?}", order(&app, Board::Left));
    assert_eq!(order(&app, Board::Left)[0], "Ship it");
    app.click(at(Board::Left, Ids::Done(2)));
    assert!(!app.exists(at(Board::Left, Ids::Task(2))), "a done task leaves the open list");
    assert_eq!(app.text(at(Board::Left, Ids::Count)), "1 done");
    assert!(app.exists(at(Board::Left, Ids::Tick(0))), "a computed list: one tick per done task");
    assert_eq!(app.text(at(Board::Right, Ids::Count)), "0 done", "the other board has its own tasks");
    println!("   left: {}, right: {}", app.text(at(Board::Left, Ids::Count)), app.text(at(Board::Right, Ids::Count)));

    section(4, "Cells and derived values; a disabled button");
    app.click(at(Board::Left, Ids::Add));
    assert!(!app.exists(at(Board::Left, Ids::Task(4))), "Add is disabled while the draft is empty");
    app.click(at(Board::Left, Ids::Draft)).type_text("Write the docs");
    assert!(app.is_focused(at(Board::Left, Ids::Draft)));
    app.click(at(Board::Left, Ids::Add));
    assert!(app.exists(at(Board::Left, Ids::Task(4))), "the new task gets a row");
    println!("   added {:?}", app.text(at(Board::Left, Ids::Name(4))));

    section(5, "Fine-grained updates: an edit repaints only what changed");
    let _ = app.frame();
    let _ = app.work();
    // The top task stays on top: only its row's text changes.
    app.click(at(Board::Right, Ids::Up(2)));
    let _ = app.frame();
    let work = app.work();
    println!("   raising the top task: {} elements repainted, {} layout producers", work.painted, work.layout);
    assert!(work.painted > 0 && work.painted <= 6, "its row's pieces, not the window: {work:?}");

    section(6, "Styling: tokens, groups, preferences, precedence");
    let row = at(Board::Right, Ids::Task(2));
    let handle = at(Board::Right, Ids::Handle(2));
    // The pointer is still over this row (section 5 clicked in it): move it off.
    app.hover(Ids::Inspect);
    let plain = app.computed_style(row).bg.clone();
    assert_eq!(app.computed_style(handle).opacity, 0.0, "the handle is hidden");
    app.hover(row);
    assert_ne!(app.computed_style(row).bg, plain, "hover sets the row's background");
    assert_eq!(app.computed_style(handle).opacity, 1.0, "the row's hover shows its handle (group condition)");
    env::set(env::Pref(Density::Compact), true);
    let compact = app.bounds(row).height;
    env::set(env::Pref(Density::Compact), false);
    let roomy = app.bounds(row).height;
    println!("   row height: {roomy} roomy, {compact} compact (a preference condition)");
    assert!(compact < roomy);
    if let Some(Background::Solid(c)) = app.computed_style(row).bg.as_ref() { println!("   hovered row background: {c:?} (the Accent token)") }
    env::set(env::Theme, Theme::dark().into());
    let dark = app.computed_style(at(Board::Left, Ids::Status)).text.color;
    env::set(env::Theme, Theme::light().into());
    let light = app.computed_style(at(Board::Left, Ids::Status)).text.color;
    env::set(env::Theme, Theme::dark().into());
    println!("   the status line's MutedForeground token: {dark:?} dark, {light:?} light");
    assert_ne!(dark, light, "tokens follow the theme");

    section(7, "Keyboard and accessibility");
    app.click(at(Board::Left, Ids::Draft));
    assert!(app.is_focused(at(Board::Left, Ids::Draft)));
    app.press(Key::Tab);
    // Add is disabled (the draft is empty), so Tab passes it to the first
    // row's checkbox ("Ship it", on top since section 3).
    assert!(app.is_focused(at(Board::Left, Ids::Done(3))), "Tab skips the disabled button");
    println!("   Tab from the draft skips the disabled Add and lands on the first task's checkbox");
    let tree = app.accessibility();
    let checkboxes = tree.iter().filter(|n| n.role == Role::Checkbox).count();
    println!("   accessibility tree: {} nodes, {checkboxes} checkboxes named {:?}", tree.len(), tree.iter().find(|n| n.role == Role::Checkbox).map(|n| n.name.clone()));
    assert!(checkboxes >= 4);

    section(8, "Windows: the app opens one; shared values reach both");
    app.click(Ids::Inspect);
    let request = take_window_requests().pop().expect("the app asked for a window");
    println!("   the app asked for {:?} at {:?}", request.title, request.size);
    let mut window = WebApp::rx(request.size.0, request.size.1, request.app);
    window.harness().click(Inspector::Set);
    assert_eq!(app.text(at(Board::Left, Ids::Status)), "Online", "set in the inspector, shown in the main window");
    println!("   main window status: {:?}", app.text(at(Board::Left, Ids::Status)));
    drop(window);
    app.click(at(Board::Left, Ids::Up(1)));
    println!("   the inspector closed; the main window still works");

    section(9, "Renderers: a custom backend, the SVG writer");
    let mut census = Census::default();
    app.paint().replay(&mut census, Bounds::new(0.0, 0.0, 820.0, 620.0), 1.0);
    println!("   {} boxes, {} text runs ({} glyphs), {} faded layers, nesting depth {}", census.boxes, census.texts, census.glyphs, census.layers, census.deepest);
    assert!(census.boxes > 10 && census.glyphs > 50);
    std::fs::create_dir_all("target/frames").ok();
    app.save_svg("target/frames/showcase.svg");
    println!("   wrote target/frames/showcase.svg");

    println!("\nAll sections passed.");
}
