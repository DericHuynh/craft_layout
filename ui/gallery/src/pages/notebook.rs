//! A notes app on nested models (`#[derive(Model)]`): the editor's settings, the
//! sync state and the view are fields of one model, and the notes a keyed
//! collection of note models. The app's components bind to fields directly
//! (`Toggle::new(nb.editor.wrap)`, `Dialog::new(nb.view.settings)`,
//! `TextInput::new(note.body)` of `cx.entry(notes, id)`). Beside it, an
//! inspector counts how often each panel's rules run, reading fields
//! (`cx[note.title]`, `cx[nb.sync.pending]`) or, switched over, whole
//! values (`cx[note].title`, `cx[nb].sync.pending`): the case for field
//! tracking, measured.

use alloc::string::String;
use alloc::vec::Vec;
use core::cell::Cell;
use craft_ui::components::{IconName, Size};
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::Model;
use craft_ui::tasks::sleep;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
pub enum Nb {
    Search,
    Note(usize),
    NewNote,
    Title,
    Body,
    Preview,
    Wrap,
    Spellcheck,
    Sidebar,
    Size,
    Settings,
    Online,
    Whole,
    Runs(usize),
    Status,
}

impl Names<kind::Id> for Nb {}

/// What the Notebook page says.
#[messages]
pub enum NotebookMsg {
    #[text("Notebook")] Title,
    #[text("A notes app on one nested model: every control binds to a field of it, and each panel reads only the fields it shows.")] Subtitle,
    #[text("Notes")] AppTitle,
    #[text("Search notes")] Search,
    #[text("New note")] NewNote,
    #[text("Untitled")] Untitled,
    #[text("Title")] NoteTitle,
    #[text("Note")] NoteBody,
    #[text("Nothing written yet.")] Empty,
    #[text("No notes match.")] NoMatches,
    #[text("Wrap")] Wrap,
    #[text("Spellcheck")] Spellcheck,
    #[text("Sidebar")] Sidebar,
    #[text("Settings")] Settings,
    #[text("Each setting below is a field of the notebook's model; the toolbar and the status bar follow it.")] SettingsNote,
    #[text("Sync online")] Online,
    #[text("Text size")] TextSize,
    #[text("{0} px")] SizeOf(u32),
    #[text("wrapping")] Wrapping,
    #[text(" · ")] Separator,
    #[text("one line")] OneLine,
    #[text("{0} words")] Words(usize),
    #[text("{0} unsaved")] Unsaved(u32),
    #[text("{0} saved")] Saved(u32),
    #[text("Offline")] Offline,
    #[text("Checked {0}×")] Checked(u32),
    #[text("Spellcheck on")] SpellOn,
    #[text("Rule runs")] Inspector,
    #[text("How often each panel's rule has run. Read by field, typing in the search runs the list alone, and the sync check every 1.2 s the status bar alone. Read as a whole model, every write to it runs every panel.")] InspectorNote,
    #[text("Read the whole model")] ReadWhole,
    #[text("List")] ListPanel,
    #[text("Preview")] EditorPanel,
    #[text("Toolbar")] ToolbarPanel,
    #[text("Status bar")] StatusPanel,
    #[text("{0}")] Runs(u32),
    #[text("Reset counts")] Reset,
    // Starter notes.
    #[text("Groceries")] Groceries,
    #[text("Eggs, flour, two lemons and something green for Sunday.")] GroceriesBody,
    #[text("Talk ideas")] Ideas,
    #[text("Fine-grained reactivity without proxies: fields as handles, models nested inside models, and what it costs when you read the whole thing.")] IdeasBody,
    #[text("Trip to Lisbon")] Trip,
    #[text("Tram 28 early, before the crowds. Pastéis in Belém. Book the fado place on Thursday.")] TripBody,
}

use NotebookMsg as M;

/// How the editor shows a note.
#[derive(Clone, PartialEq, Model)]
pub struct Editor { pub wrap: bool, pub size: f32, pub spellcheck: bool }

/// The notebook's sync with its server: edits not yet saved, saves, and
/// how many times it has checked.
#[derive(Clone, PartialEq, Model)]
pub struct Sync { pub pending: u32, pub saved: u32, pub checked: u32, pub online: bool }

/// What the window shows.
#[derive(Clone, PartialEq, Model)]
pub struct Window { pub search: String, pub sidebar: bool, pub settings: bool }

/// The app's state beside its notes: which note is open, and the
/// editor, sync and view, each a model of its own.
#[derive(Clone, PartialEq, Model)]
pub struct Notebook {
    pub selected: u32,
    pub next: u32,
    #[model] pub editor: Editor,
    #[model] pub sync: Sync,
    #[model] pub view: Window,
}

/// A note: an entry of the notes collection, its fields handles of
/// their own (`cx.entry(notes, id)`).
#[derive(Clone, PartialEq, Debug, Model)]
pub struct Note { pub title: String, pub body: String }

/// The notes, by id.
type Notes<'b> = rx::Keyed<'b, u32, Note>;

fn starter() -> Notebook {
    Notebook {
        selected: 1,
        next: 4,
        editor: Editor { wrap: true, size: 15.0, spellcheck: false },
        sync: Sync { pending: 0, saved: 0, checked: 0, online: true },
        view: Window { search: String::new(), sidebar: true, settings: false },
    }
}

fn starter_notes<'b>(cx: &mut rx::Ctx<'b>, notes: Notes<'b>) {
    for (id, title, body) in [(1, M::Ideas, M::IdeasBody), (2, M::Groceries, M::GroceriesBody), (3, M::Trip, M::TripBody)] {
        cx.insert(notes, id, Note { title: craft_ui::strings::text(&title), body: craft_ui::strings::text(&body) });
    }
}

/// How often the sync checks in, milliseconds.
const SYNC_EVERY: f64 = 1200.0;

/// The model's cells, as the page holds them.
type Cells<'b> = NotebookCells<Notebook, rx::Brand<'b>>;

/// The panels the inspector counts.
const PANELS: [M; 4] = [M::ListPanel, M::EditorPanel, M::ToolbarPanel, M::StatusPanel];

/// Each panel's run count (plain counters: counting must not itself be a
/// change the panels hear).
struct Counts([Cell<u32>; 4]);

impl Counts {
    fn bump(&self, panel: usize) { self.0[panel].set(self.0[panel].get() + 1); }
}

#[view]
pub fn page<'b>(cx: &mut rx::Ui<'b>) {
    let nb: Cells<'b> = cx.model(starter());
    let notes: Notes<'b> = cx.keyed();
    starter_notes(cx, notes);
    // Read whole values instead of fields: the inspector's switch.
    let whole = cx.input(false);
    let counts: &'b Counts = cx.alloc(Counts(Default::default()));
    sync_loop(cx, nb);
    // Edits are unsaved until the next sync: any change to the notes counts
    // (this rule reads them all, as a sync does).
    let first = cx.alloc(Cell::new(true));
    cx.effect(move |cx| cx.iter(notes).map(|(id, n)| (*id, n.clone())).collect::<Vec<_>>(), move |cx, _| if !first.replace(false) { cx[nb.sync.pending] += 1 });
    NotebookView { nb, notes, whole, counts }
}

#[derive(Clone, Copy)]
struct NotebookView<'b> {
    nb: Cells<'b>,
    notes: Notes<'b>,
    whole: rx::Input<'b, bool>,
    counts: &'b Counts,
}

/// Reads `field` of the notebook: through its own handle, or (`whole`)
/// through the whole model, as an app reading `cx[nb]` would.
macro_rules! read {
    ($cx:ident, $nb:ident, $whole:ident, $($path:ident).+) => {
        if $cx[$whole] { $cx[$nb].$($path).+.clone() } else { $cx[$nb.$($path).+].clone() }
    };
}

/// The sync: every `SYNC_EVERY` ms it checks in, and saves what is pending
/// while online. It writes the sync fields alone.
fn sync_loop<'b>(cx: &mut rx::Ui<'b>, nb: Cells<'b>) {
    cx.task(sleep(SYNC_EVERY), move |cx, ()| {
        cx[nb.sync.checked] += 1;
        if cx[nb.sync.online] && cx[nb.sync.pending] > 0 {
            let pending = cx[nb.sync.pending];
            cx[nb.sync.saved] += pending;
            cx[nb.sync.pending] = 0;
        }
        sync_loop(cx, nb);
    });
}

impl<'b> Component<'b> for NotebookView<'b> {
    fn view(self, cx: &mut rx::Ui<'b>) -> impl IntoView<'b> {
        use crate::ui::rx::{caption, card, card_title, heading};
        rx::div()
            .gap_6()
            .child(heading(M::Title, M::Subtitle))
            .child(card().p_0().gap_0()
                .child(rx::div().px_4().py_3().child(card_title(M::AppTitle, self.new_note())))
                .child(rx::div().border_t_1().border_color(Sides::ALL, colors().border)
                    .child(rx::div().px_3().py_2().border_b_1().border_color(Sides::ALL, colors().border).child(self.toolbar()))
                    .child(rx::row().flex_wrap().items_stretch()
                        .child(self.sidebar().flex_basis(px(220.0)).grow(1.0))
                        .child(self.editor().flex_basis(px(320.0)).grow(3.0)))
                    .child(self.status()))
                .child(self.settings()))
            .child(card()
                .child(card_title(M::Inspector, rx::components::Switch::new(self.whole).label(M::ReadWhole).id(Nb::Whole)))
                .child(inspector(cx, self.counts))
                .child(caption(rx::label(M::InspectorNote))))
    }

}

impl<'b> NotebookView<'b> {
    fn new_note(self) -> rx::components::Button<'b> {
        let Self { nb, notes, .. } = self;
        rx::components::Button::new(M::NewNote).icon(IconName::Plus).primary().with_size(Size::Small)
            .id(Nb::NewNote).on_click(move |cx| {
                let id = cx[nb.next];
                cx[nb.next] += 1;
                cx.insert(notes, id, Note { title: String::new(), body: String::new() });
                cx[nb.selected] = id;
                cx[nb.view.search].clear();
            })
    }

    #[view('b)]
    fn toolbar(self) {
        let Self { nb, whole, counts, .. } = self;
        use rx::components::{Button, Separator, Toggle, Toolbar};
        Toolbar::new().label(M::Settings)
            .child(Toggle::new(nb.view.sidebar).icon(IconName::PanelLeft).label(M::Sidebar).id(Nb::Sidebar))
            .child(Separator::vertical())
            .child(Toggle::new(nb.editor.wrap).label(M::Wrap).id(Nb::Wrap))
            .child(Toggle::new(nb.editor.spellcheck).label(M::Spellcheck).id(Nb::Spellcheck))
            .child(Separator::vertical())
            .child(rx::components::Slider::new(nb.editor.size).range(12.0, 24.0).step(1.0).id(Nb::Size).accessibility_label(M::TextSize).w(px(96.0)))
            .child(rx::div().text_xs().tabular_nums().text_color(colors().muted_foreground).child(rx::text(move |cx| {
                counts.bump(2);
                let size = read!(cx, nb, whole, editor.size);
                let wrap = read!(cx, nb, whole, editor.wrap);
                Text::spans([span(M::SizeOf(size as u32)), span(M::Separator), span(if wrap { M::Wrapping } else { M::OneLine })])
            })))
            .child(Separator::vertical())
            .child(Button::new(M::Settings).icon(IconName::Settings).ghost().with_size(Size::Small).id(Nb::Settings).on_click(move |cx| cx[nb.view.settings] = true))
    }

    #[view('b)]
    fn sidebar(self) {
        let Self { nb, notes, whole, counts } = self;
        use rx::components::TextInput;
        // The ids the search keeps. With no search it reads the ids alone, so
        // an edit to a note does not run it; a search reads what it matches.
        let shown = move |cx: &rx::Ctx<'b>| -> Vec<u32> {
            counts.bump(0);
            let query = read!(cx, nb, whole, view.search).to_lowercase();
            if query.is_empty() && !cx[whole] { return cx.keys(notes).copied().collect(); }
            cx.iter(notes)
                .filter(|(_, n)| query.is_empty() || n.title.to_lowercase().contains(&query) || n.body.to_lowercase().contains(&query))
                .map(|(id, _)| *id)
                .collect()
        };
        // A row per note: its title through its own entry, so a note's row
        // runs again for its title alone.
        let list = for_each(move |cx| shown(cx).into_iter().map(|id| (id, id))).pairs().row_element(move |row| {
            let id = row.cx[row.item];
            let note = row.cx.cells_of(notes, &id);
            rx::row().id(Nb::Note(id as usize)).items_center().gap_2().px_3().py_2p5().rounded_md().cursor_pointer().text_sm()
                .role(craft_ui::a11y::Role::Button).focusable()
                .aria_current(craft_ui::a11y::CurrentKind::Item, move |cx| cx[nb.selected] == id)
                .when(State::FocusVisible, |s| s.outline(2.0, colors().ring))
                .when(State::Hover, |s| s.bg(colors().list_hover))
                .style_with(move |cx, s| if cx[nb.selected] == id { s.bg(colors().list_active).font_semibold() } else { s })
                .on(Click, move |cx, _| cx[nb.selected] = id)
                .child(rx::icon(IconName::File).size_4().flex_shrink_0().style_with(move |cx, s| {
                    s.text_color(if cx[nb.selected] == id { colors().primary } else { colors().muted_foreground })
                }))
                .child(rx::text(move |cx| {
                    counts.bump(0);
                    let title = if cx[whole] { cx[note].title.clone() } else { cx[note.title].clone() };
                    if title.is_empty() { Text::from(M::Untitled) } else { Text::data(title) }
                }).text_ellipsis().min_w_0().flex_1())
        });
        rx::div().p_3().gap_3().min_w_0().border_r_1().border_color(Sides::ALL, colors().border)
            .style_with(move |cx, s| if cx[nb.view.sidebar] { s } else { s.hidden() })
            .child(TextInput::new(nb.view.search).placeholder(M::Search).label(M::Search).id(Nb::Search)
                .prefix(rx::icon(IconName::Search).size_4().text_color(colors().muted_foreground)))
            .child(rx::div().gap_1().max_h(px(320.0)).overflow_y_scroll().child(list)
                .child(rx::show(move |cx| !cx[nb.view.search].is_empty() && !cx.iter(notes).any(|(_, n)| {
                    let q = cx[nb.view.search].to_lowercase();
                    n.title.to_lowercase().contains(&q) || n.body.to_lowercase().contains(&q)
                })).then_element(|_| rx::div().px_3().text_sm().text_color(colors().muted_foreground).child(rx::label(M::NoMatches)))))
    }

    #[view('b)]
    fn editor(self) {
        let Self { nb, notes, whole, counts } = self;
        use rx::components::TextInput;
        // The open note, remade when the selection moves: its fields are
        // handles of their own, bound straight to the fields and the preview.
        let open = dynamic_element(move |cx| cx[nb.selected], move |cx, id| {
            let note = cx.cells_of(notes, &id);
            let preview = rx::text(move |cx| {
                counts.bump(1);
                let body = if cx[whole] { cx[note].body.clone() } else { cx[note.body].clone() };
                if body.is_empty() { Text::from(M::Empty) } else { Text::data(body) }
            });
            let label = |name: M| rx::div().text_xs().font_medium().text_color(colors().muted_foreground).child(rx::label(name));
            rx::div().gap_3().min_w_0()
                .child(rx::div().gap_1p5().child(label(M::NoteTitle))
                    .child(TextInput::new(note.title).placeholder(M::Untitled).label(M::NoteTitle).id(Nb::Title)))
                .child(rx::div().gap_1p5().child(label(M::NoteBody))
                    .child(TextInput::new(note.body).multiline(3).placeholder(M::Empty).label(M::NoteBody).id(Nb::Body)))
                // One line scrolls sideways; wrapped, it fits the width.
                .child(rx::div().gap_1p5().min_w_0().child(label(M::EditorPanel))
                    .child(rx::div().id(Nb::Preview).min_w_0().p_4().rounded_lg().bg(colors().muted).scroll_x()
                        .style_with(move |cx, s| {
                            let s = s.text_size(px(cx[nb.editor.size])).leading_relaxed();
                            if cx[nb.editor.wrap] { s } else { s.text_no_wrap() }
                        })
                        .child(preview)))
        });
        rx::div().p_4().gap_3().min_w_0().child(open)
    }

    #[view('b)]
    fn status(self) {
        let Self { nb, notes, whole, counts } = self;
        use rx::components::StatusBar;
        let sync = move |cx: &rx::Ctx<'b>| {
            counts.bump(3);
            (read!(cx, nb, whole, sync.pending), read!(cx, nb, whole, sync.saved), read!(cx, nb, whole, sync.checked), read!(cx, nb, whole, sync.online), read!(cx, nb, whole, editor.spellcheck))
        };
        // The open note's words, through its entry.
        let words = dynamic_element(move |cx| cx[nb.selected], move |cx, id| {
            let note = cx.cells_of(notes, &id);
            rx::text(move |cx| {
                counts.bump(3);
                let body = if cx[whole] { &cx[note].body } else { &cx[note.body] };
                Text::from(M::Words(body.split_whitespace().count()))
            })
        });
        let bar = rx::view(move |cx| {
            let state = cx.derive(sync);
            StatusBar::new().id(Nb::Status).rounded_b_xl()
                .left(words)
                .child(rx::show(move |cx| cx[state].4).then_element(|_| rx::label(M::SpellOn)))
                .right(rx::text(move |cx| { let s = cx[state]; if !s.3 { Text::from(M::Offline) } else if s.0 > 0 { Text::from(M::Unsaved(s.0)) } else { Text::from(M::Saved(s.1)) } }))
                .right(rx::text(move |cx| M::Checked(cx[state].2)))
        });
        rx::div().tabular_nums().child(bar)
    }

    #[view('b)]
    fn settings(self) {
        let Self { nb, .. } = self;
        use rx::components::{Dialog, Slider, Switch};
        Dialog::new(nb.view.settings).title(M::Settings).description(M::SettingsNote)
            .content_element(move |_| rx::div().gap_4()
                .child(Switch::new(nb.editor.spellcheck).label(M::Spellcheck))
                .child(Switch::new(nb.sync.online).label(M::Online).id(Nb::Online))
                .child(rx::div().gap_2().child(rx::div().text_sm().child(rx::label(M::TextSize))).child(Slider::new(nb.editor.size).range(12.0, 24.0).step(1.0).accessibility_label(M::TextSize))))
    }
}

/// The run counts, refreshed twice a second (reading counters is not a
/// change the panels hear).
fn inspector<'b>(cx: &mut rx::Ui<'b>, counts: &'b Counts) -> rx::Element<'b> {
    use rx::components::Button;
    let tick = cx.input(0u32);
    fn refresh<'b>(cx: &mut rx::Ui<'b>, tick: rx::Input<'b, u32>) {
        cx.task(sleep(500.0), move |cx, ()| { cx[tick] += 1; refresh(cx, tick); });
    }
    refresh(cx, tick);
    let mut grid = rx::row().flex_wrap().gap_3();
    for (i, panel) in PANELS.into_iter().enumerate() {
        let value = rx::div().id(Nb::Runs(i)).child(rx::text(move |cx| {
            let _ = cx[tick];
            Text::from(M::Runs(counts.0[i].get()))
        }));
        grid = grid.child(crate::ui::rx::metric(panel, value).px_4().py_3().rounded_lg().bg(colors().muted)
            .min_w_0().flex_1().flex_basis(px(120.0)));
    }
    rx::div().gap_3()
        .child(grid)
        .child(rx::row().child(Button::new(M::Reset).icon(IconName::Refresh).outline().with_size(Size::Small).on_click(move |cx| {
            for c in &counts.0 { c.set(0); }
            cx[tick] += 1;
        })))
}
