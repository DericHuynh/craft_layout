mod addons;
mod extensions;
mod lsp;
mod palette;
mod snippets;
use palette::word_start;
mod project;
mod services;
mod terminal;
mod view;
use craft_ui::{events::KeyEvent, highlight::Language, prelude::*};
use project::{Hit, Repo, Result, name};
use std::{
    cell::RefCell,
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
use terminal::Terminal;

type Id = u64;
/// The text and saved revision belong to the file. Each pane owns a
/// separate selection, scroll position and undoable replacement queue.
#[derive(Model, Default)]
struct Pane {
    caret: usize,
    anchor: usize,
    top: usize,
    edits: Option<String>,
}
#[derive(Model, Default)]
struct Document {
    text: String,
    saved: Option<String>,
    #[model]
    left: Pane,
    #[model]
    right: Pane,
}

/// Scoped resources stay outside the owned document model.
#[derive(Clone, Copy)]
struct Doc<'b> {
    id: Id,
    path: &'b Path,
    buffer: &'b ModelHandle<'b, Document>,
    focus: [FocusHandle<'b>; 2],
}
impl<'b> Doc<'b> {
    fn pane(self, side: usize) -> &'b ModelHandle<'b, Pane, Document> {
        match side {
            0 => &self.buffer.left,
            1 => &self.buffer.right,
            _ => unreachable!("workspace has two panes"),
        }
    }
    fn dirty(self, cx: &Ctx<'b>) -> bool {
        cx[self.buffer.saved].as_ref() != Some(&cx[self.buffer.text])
    }
    fn language(self) -> Language {
        Language::from_name(&name(self.path))
    }
    fn select(self, cx: &mut Ui<'b>, side: usize, line: usize, column: usize, len: usize) {
        let pos = project::offset(&cx[self.buffer.text], line, column);
        cx[self.pane(side).anchor] = pos;
        cx[self.pane(side).caret] =
            cx[self.buffer.text].floor_char_boundary((pos + len).min(cx[self.buffer.text].len()));
        cx[self.pane(side).top] = line.saturating_sub(4);
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Ord, PartialOrd)]
enum Mode {
    Extensions,
    Trust,
    Remove(usize),
    Files,
    Commands,
    Symbols,
    ProjectSearch,
    Find,
    Line,
    New,
    SaveAs,
    Confirm(Id),
    Reload(Id),
    Commit,
    Diff,
    Completion,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Ord, PartialOrd)]
enum Panel {
    Files,
    Git,
    Outline,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Ord, PartialOrd)]
enum Bottom {
    Terminal,
    Problems,
    Output,
}
#[derive(Clone, PartialEq, Eq, Debug)]
enum Cmd {
    Analyzer,
    HoverInfo,
    Extension(extensions::Action),
    Install,
    Remove(usize),
    Enable,
    Disable,
    Open(PathBuf),
    Select(Id),
    Close(Id),
    Discard(Id),
    Save,
    SaveClose(Id),
    SaveAll,
    Folder,
    Reveal,
    Panel(Panel),
    TogglePanel,
    Split,
    Bottom(Bottom),
    StopTerminal,
    Mode(Mode),
    Cancel,
    Accept,
    Jump(Hit),
    Replace(bool),
    Refresh,
    Stage(PathBuf, bool),
    Diff(PathBuf),
    Check,
    Run(&'static str),
    Format,
    History(bool),
    Cycle(bool),
    Insert(String),
    ReloadDoc(Id),
    Definition,
}
impl AppEvent for Cmd {}
#[derive(Clone, PartialEq, Eq)]
struct Choice {
    title: String,
    detail: String,
    action: Cmd,
}
impl Choice {
    fn new(title: impl Into<String>, detail: impl Into<String>, action: Cmd) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
            action,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum SearchState {
    #[default]
    Idle,
    Searching,
    AcceptWhenReady,
}
#[derive(Model, Default)]
struct Workspace {
    next: Id,
    tabs: Vec<Id>,
    panes: [Option<Id>; 2],
    side: usize,
    back: Vec<Id>,
    forward: Vec<Id>,
    expanded: BTreeSet<PathBuf>,
    generation: usize,
    repo: Repo,
}

#[derive(Model, Default)]
struct Palette {
    session: usize,
    mode: Option<Mode>,
    query: String,
    replacement: String,
    picked: usize,
    choices: Vec<Choice>,
    search: SearchState,
    diff: (String, String, PathBuf),
}

#[derive(Model, Default)]
struct Panels {
    panel: Option<Panel>,
    bottom: Option<Bottom>,
    note: String,
    output: String,
    problems: Vec<Hit>,
    screen: String,
    term_id: usize,
    checked: bool,
    sidebar: f32,
    height: f32,
}

#[derive(Clone, Copy)]
struct Studio<'b> {
    workspace: &'b ModelHandle<'b, Workspace>,
    palette: &'b ModelHandle<'b, Palette>,
    panels: &'b ModelHandle<'b, Panels>,
    documents: Keyed<'b, Id, Document>,
    views: Keyed<'b, Id, Doc<'b>>,
    addons: addons::Addons<'b>,
    lsp: lsp::LanguageService<'b>,
    root: &'b Path,
    terminal: &'b RefCell<Option<Terminal>>,
    term_focus: Input<'b, Option<ElementRef>>,
    term_stream: &'b std::cell::Cell<Option<TaskHandle<'b>>>,
    lookup: Input<'b, Option<Arc<lsp::Lookup>>>,
    job: &'b Arc<AtomicUsize>,
    request: Input<'b, Option<Arc<palette::Search>>>,
}
impl<'b> Studio<'b> {
    fn new(cx: &mut Ui<'b>, root: PathBuf) -> Self {
        Self {
            workspace: cx.model_ref(Workspace {
                next: 1,
                ..Default::default()
            }),
            palette: cx.model_ref(Palette::default()),
            panels: cx.model_ref(Panels {
                panel: Some(Panel::Files),
                sidebar: 236.,
                height: 228.,
                ..Default::default()
            }),
            documents: cx.keyed(),
            views: cx.keyed(),
            addons: addons::Addons::new(cx),
            lsp: lsp::LanguageService::new(cx),
            root: cx.alloc_owned(root),
            terminal: cx.alloc_owned(RefCell::new(None)),
            term_focus: cx.node_ref(),
            term_stream: cx.alloc(std::cell::Cell::new(None)),
            lookup: cx.input(None),
            job: cx.alloc_owned(Arc::new(AtomicUsize::new(0))),
            request: cx.input(None),
        }
    }
    fn doc(self, cx: &Ctx<'b>, id: Id) -> Option<Doc<'b>> {
        cx.get(self.views, &id).copied()
    }
    fn docs<'a>(self, cx: &'a Ctx<'b>) -> impl Iterator<Item = Doc<'b>> + 'a
    where
        'b: 'a,
    {
        cx[self.workspace.tabs]
            .iter()
            .map(move |id| cx.get(self.views, id).copied().expect("tab has view"))
    }
    fn active(self, cx: &Ctx<'b>) -> Option<Doc<'b>> {
        self.doc(cx, cx[self.workspace.panes][cx[self.workspace.side]]?)
    }
    fn focus(self, cx: &mut Ui<'b>) {
        cx.on_settled(move |cx| {
            if cx[self.palette.mode].is_none()
                && let Some(d) = self.active(cx)
            {
                d.focus[cx[self.workspace.side]].request(cx);
            }
        });
    }
    fn select(self, cx: &mut Ui<'b>, id: Id, record: bool) {
        if self.doc(cx, id).is_none() {
            return;
        }
        if record
            && let Some(old) = self.active(cx)
            && old.id != id
        {
            cx[self.workspace.back].push(old.id);
            cx[self.workspace.forward].clear();
        }
        let side = cx[self.workspace.side];
        cx[self.workspace.panes][side] = Some(id);
        self.focus(cx)
    }
    fn open(self, cx: &mut Ui<'b>, path: PathBuf, new: bool) -> Result<Doc<'b>> {
        project::relative(&path)?;
        let existing = self.docs(cx).find(|d| d.path == path);
        if let Some(d) = existing {
            if new {
                return Err("Already open".into());
            }
            self.select(cx, d.id, true);
            return Ok(d);
        }
        let saved = if new {
            if self
                .root
                .join(&path)
                .try_exists()
                .map_err(|e| e.to_string())?
            {
                return Err("File already exists".into());
            }
            None
        } else {
            Some(project::read(self.root, &path)?)
        };
        let id = cx[self.workspace.next];
        cx[self.workspace.next] += 1;
        for ancestor in path.ancestors().skip(1) {
            cx[self.workspace.expanded].insert(ancestor.into());
        }
        cx.insert(
            self.documents,
            id,
            Document {
                text: saved.clone().unwrap_or_default(),
                saved,
                ..Default::default()
            },
        );
        let buffer = cx.cells_of(self.documents, &id);
        let d = Doc {
            id,
            path: cx.alloc_owned(path),
            buffer: cx.alloc(buffer),
            focus: [cx.focus_handle(), cx.focus_handle()],
        };
        cx.insert(self.views, id, d);
        cx[self.workspace.tabs].push(id);
        self.select(cx, id, true);
        Ok(d)
    }
    fn close(self, cx: &mut Ui<'b>, id: Id) {
        if self.doc(cx, id).is_none() {
            return;
        }
        cx[self.workspace.tabs].retain(|tab| *tab != id);
        for stack in [self.workspace.back, self.workspace.forward] {
            cx[stack].retain(|i| *i != id)
        }
        let mut panes = cx[self.workspace.panes];
        if panes[1] == Some(id) {
            panes[1] = None;
            cx[self.workspace.side] = 0
        }
        if panes[0] == Some(id) {
            panes[0] = cx[self.workspace.tabs]
                .iter()
                .rev()
                .copied()
                .find(|id| Some(*id) != panes[1]);
            if panes[0].is_none() {
                panes[0] = panes[1].take();
                cx[self.workspace.side] = 0
            }
        }
        cx[self.workspace.panes] = panes;
        cx.remove(self.views, &id);
        cx.remove(self.documents, &id);
        self.focus(cx);
    }
    fn save(self, cx: &mut Ui<'b>, d: Doc<'b>) -> Result<()> {
        if d.dirty(cx) {
            project::save(
                self.root,
                d.path,
                cx[d.buffer.saved].as_deref(),
                &cx[d.buffer.text],
            )?;
            cx[d.buffer.saved] = Some(cx[d.buffer.text].clone());
            cx[self.workspace.generation] += 1;
        }
        cx[self.panels.note] = format!("Saved {}", name(d.path));
        Ok(())
    }
    fn refresh(self, cx: &mut Ui<'b>) {
        cx[self.workspace.generation] += 1;
        let root = self.root.to_owned();
        let revision = cx[self.workspace.generation];
        cx.task(
            blocking::unblock(move || project::status(&root)),
            move |cx, result| {
                if revision == cx[self.workspace.generation] {
                    match result {
                        Ok(repo) => cx[self.workspace.repo] = repo,
                        Err(e) if cx[self.panels.panel] == Some(Panel::Git) => {
                            cx[self.panels.note] = e
                        }
                        _ => (),
                    }
                }
            },
        )
    }
    fn dispatch(self, cx: &mut Ui<'b>, a: Cmd) {
        if let Err(error) = self.perform(cx, a) {
            cx[self.panels.note] = error.lines().next().unwrap_or("Failed").to_owned();
            cx[self.panels.output] = error;
        }
    }
    fn perform(self, cx: &mut Ui<'b>, a: Cmd) -> Result<()> {
        use Cmd::*;
        let active = self.active(cx);
        let side = cx[self.workspace.side];
        let root = self.root.to_owned();
        match a {
            Install => self.install_extension(cx),
            Enable => self.enable(cx)?,
            Disable => {
                self.addons.stop(cx);
                cx[self.panels.note] = "Extensions disabled".into()
            }
            Remove(i) => {
                let id = &cx[self.addons.state.installed]
                    .get(i)
                    .ok_or("Extension already removed")?
                    .id;
                extensions::remove(id).map_err(|e| e.to_string())?;
                self.addons.refresh(cx)?;
                self.show_palette(cx, crate::Mode::Extensions)
            }
            Extension(id) => self.run_extension(cx, id)?,
            Open(p) => {
                self.open(cx, p, false)?;
                cx[self.palette.mode] = None;
            }
            Folder => cx.task(
                blocking::unblock(move || rfd::FileDialog::new().set_directory(root).pick_folder()),
                move |_, folder| {
                    if let Some(root) = folder {
                        craft_ui::window::open_window(
                            &format!("{} — Craft", name(&root)),
                            (1280., 820.),
                            move |cx| app(cx, root, None),
                        )
                    }
                },
            ),
            Reveal => {
                cx[self.panels.panel] = Some(crate::Panel::Files);
                if let Some(d) = active {
                    for p in d.path.ancestors().skip(1) {
                        cx[self.workspace.expanded].insert(p.to_owned());
                    }
                }
            }
            Select(id) => self.select(cx, id, true),
            Close(id) => {
                if self.doc(cx, id).is_some_and(|d| d.dirty(cx)) {
                    self.show_palette(cx, crate::Mode::Confirm(id))
                } else {
                    self.close(cx, id)
                }
            }
            Discard(id) => {
                cx[self.palette.mode] = None;
                self.close(cx, id)
            }
            Save => {
                if let Some(d) = active {
                    self.save(cx, d)?;
                    self.refresh(cx)
                } else {
                    self.show_palette(cx, crate::Mode::New)
                }
            }
            SaveClose(id) => {
                if let Some(d) = self.doc(cx, id) {
                    self.save(cx, d)?;
                    cx[self.palette.mode] = None;
                    self.close(cx, id);
                    self.refresh(cx)
                }
            }
            SaveAll => {
                for id in cx[self.workspace.tabs].clone() {
                    if let Some(d) = self.doc(cx, id) {
                        self.save(cx, d)?;
                    }
                }
                self.refresh(cx)
            }
            ReloadDoc(id) => {
                if let Some(d) = self.doc(cx, id) {
                    let body = project::read(self.root, d.path)?;
                    cx[d.buffer.saved] = Some(body.clone());
                    cx[d.buffer.text] = body;
                    cx[self.palette.mode] = None;
                    self.focus(cx)
                }
            }
            TogglePanel => {
                cx[self.panels.panel] = if cx[self.panels.panel].is_none() {
                    Some(crate::Panel::Files)
                } else {
                    None
                }
            }
            Panel(p) => {
                cx[self.panels.panel] = if cx[self.panels.panel] == Some(p) {
                    None
                } else {
                    Some(p)
                };
                if p == crate::Panel::Git {
                    self.refresh(cx)
                }
            }
            Split => {
                if cx[self.workspace.panes][1].is_some() {
                    cx[self.workspace.panes][1] = None;
                    cx[self.workspace.side] = 0
                } else if let Some(d) = active {
                    cx[self.workspace.panes][1] = Some(d.id);
                    cx[self.workspace.side] = 1;
                    cx[d.pane(1).caret] = cx[d.pane(0).caret];
                    cx[d.pane(1).anchor] = cx[d.pane(0).anchor];
                    cx[d.pane(1).top] = cx[d.pane(0).top]
                }
                self.focus(cx)
            }
            History(back) => {
                let (from, to) = if back {
                    (self.workspace.back, self.workspace.forward)
                } else {
                    (self.workspace.forward, self.workspace.back)
                };
                if let Some(id) = cx[from].pop() {
                    if let Some(d) = active {
                        cx[to].push(d.id)
                    }
                    self.select(cx, id, false)
                }
            }
            Cycle(next) => {
                if let Some(d) = active {
                    let n = cx[self.workspace.tabs].len();
                    let i = cx[self.workspace.tabs]
                        .iter()
                        .position(|id| *id == d.id)
                        .unwrap();
                    let id = cx[self.workspace.tabs][(i + if next { 1 } else { n - 1 }) % n];
                    self.select(cx, id, true)
                }
            }
            Bottom(b) => {
                if cx[self.panels.bottom] == Some(b) {
                    cx[self.panels.bottom] = None;
                    self.focus(cx)
                } else {
                    cx[self.panels.bottom] = Some(b);
                    if b == crate::Bottom::Terminal {
                        self.shell(cx)?
                    }
                }
            }
            StopTerminal => {
                if let Some(task) = self.term_stream.take() {
                    cx.cancel(task);
                }
                cx[self.panels.term_id] += 1;
                self.terminal.borrow_mut().take();
                cx[self.panels.screen].clear();
                cx[self.panels.bottom] = None;
                self.focus(cx)
            }
            Run(cmd) => {
                cx[self.panels.bottom] = Some(crate::Bottom::Terminal);
                self.shell(cx)?;
                self.send(&format!("{cmd}\r"))?;
            }
            Refresh => self.refresh(cx),
            Stage(p, stage) => cx.task(
                blocking::unblock(move || {
                    project::git(
                        &root,
                        if stage { &["add"] } else { &["reset", "-q"] },
                        Some(&p),
                    )
                }),
                move |cx, r| {
                    if let Err(e) = r {
                        cx[self.panels.note] = e
                    }
                    self.refresh(cx)
                },
            ),
            Diff(p) => {
                let prefix = project::git(&root, &["rev-parse", "--show-prefix"], None)?;
                let old = project::git(
                    &root,
                    &[
                        "show",
                        &format!("HEAD:{}{}", prefix.trim_end(), p.display()),
                    ],
                    None,
                )
                .unwrap_or_default();
                let current = if let Some(d) = self.docs(cx).find(|d| d.path == p) {
                    cx[d.buffer.text].clone()
                } else if self.root.join(&p).exists() {
                    project::read(self.root, &p)?
                } else {
                    String::new()
                };
                cx[self.palette.diff] = (old, current, p);
                self.show_palette(cx, crate::Mode::Diff)
            }
            Check => {
                if cx[self.panels.checked] {
                    return Err("Check already running".into());
                }
                cx[self.panels.checked] = true;
                cx[self.panels.note] = "Checking saved sources…".into();
                cx.task(
                    blocking::unblock(move || services::check(&root)),
                    move |cx, result| {
                        cx[self.panels.checked] = false;
                        match result {
                            Ok((log, hits)) => {
                                cx[self.panels.note] =
                                    format!("Check finished · {} diagnostics", hits.len());
                                cx[self.panels.output] = log;
                                cx[self.panels.problems] = hits;
                                cx[self.panels.bottom] =
                                    Some(if cx[self.panels.problems].is_empty() {
                                        crate::Bottom::Output
                                    } else {
                                        crate::Bottom::Problems
                                    });
                            }
                            Err(e) => cx[self.panels.note] = e,
                        }
                    },
                )
            }
            Format => {
                if let Some(d) = active {
                    if d.language() != Language::Rust {
                        return self.run_extension(cx, extensions::Action::Format);
                    }
                    let before = cx[d.buffer.text].clone();
                    let copy = before.clone();
                    cx.task(
                        blocking::unblock(move || services::format(&root, copy)),
                        move |cx, result| {
                            if self.doc(cx, d.id).is_none() {
                                return;
                            }
                            match result {
                                Ok(body) if before == cx[d.buffer.text] => {
                                    cx[d.pane(side).edits] = Some(body);
                                    cx[self.panels.note] = "Formatted".into()
                                }
                                Ok(_) => {
                                    cx[self.panels.note] = "File changed during formatting".into()
                                }
                                Err(e) => cx[self.panels.note] = e,
                            }
                        },
                    )
                }
            }
            Cancel => {
                cx[self.palette.mode] = None;
                self.focus(cx)
            }
            Mode(m) => self.show_palette(cx, m),
            Accept => self.accept(cx)?,
            Jump(hit) => {
                let d = self.open(cx, hit.path, false)?;
                let len = if matches!(
                    cx[self.palette.mode],
                    Some(crate::Mode::Find | crate::Mode::ProjectSearch)
                ) {
                    cx[self.palette.query].len()
                } else {
                    0
                };
                cx[self.palette.mode] = None;
                d.select(cx, side, hit.line, hit.column, len);
                self.focus(cx)
            }
            Replace(all) => self.replace(cx, all)?,
            Analyzer => {
                self.lsp.toggle(cx, self);
                self.focus(cx)
            }
            HoverInfo => {
                self.focus(cx);
                self.lsp_query(cx, lsp::Query::Hover)?
            }
            Definition
                if cx[self.lsp.state.ready]
                    && active.is_some_and(|d| d.language() == Language::Rust) =>
            {
                self.lsp_query(cx, lsp::Query::Definition)?
            }
            Definition => self.definition(cx)?,
            Insert(item) => {
                if let Some(d) = active {
                    let caret = cx[d.buffer.text].floor_char_boundary(cx[d.pane(side).caret]);
                    let start = word_start(&cx[d.buffer.text], caret);
                    let mut body = cx[d.buffer.text].clone();
                    body.replace_range(start..caret, &item);
                    cx[d.pane(side).edits] = Some(body);
                    self.focus(cx);
                }
            }
        }
        Ok(())
    }
    fn send(self, s: &str) -> Result<()> {
        self.terminal
            .borrow_mut()
            .as_mut()
            .ok_or("Shell closed")?
            .send(s)
            .map_err(|e| e.to_string())
    }
    fn shell(self, cx: &mut Ui<'b>) -> Result<()> {
        if self.terminal.borrow().is_none() {
            let (terminal, rx) = Terminal::start(self.root)?;
            self.terminal.replace(Some(terminal));
            cx[self.panels.term_id] += 1;
            // Drain a bounded batch per item to preserve the PTY's byte
            // order without formatting the entire screen per read.
            let buffered = rx.clone();
            let stream = cx.subscribe(rx, move |cx, bytes| {
                if let Some(term) = self.terminal.borrow_mut().as_mut() {
                    term.parser.process(&bytes);
                    for _ in 0..32 {
                        let Ok(bytes) = buffered.try_recv() else { break };
                        term.parser.process(&bytes);
                    }
                    cx[self.panels.screen] = term.display();
                }
            }, move |cx| {
                self.term_stream.take();
                self.terminal.borrow_mut().take();
                cx[self.panels.screen].push_str("\n[Shell exited]");
            });
            if self.terminal.borrow().is_some() {
                self.term_stream.set(Some(stream));
            }
        }
        cx.on_settled(move |cx| {
            if let Some(el) = cx[self.term_focus] {
                el.focus()
            }
        });
        Ok(())
    }

}

fn app<'b>(cx: &mut Ui<'b>, root: PathBuf, file: Option<PathBuf>) -> View<'b> {
    let s = Studio::new(cx, root);
    if let Some(p) = file {
        s.dispatch(cx, Cmd::Open(p))
    }
    s.refresh(cx);
    cx.on_close_request(move |cx| {
        let dirty = s.docs(cx).find(|d| d.dirty(cx)).map(|d| d.id);
        if let Some(id) = dirty {
            s.show_palette(cx, Mode::Confirm(id));
            false
        } else {
            true
        }
    });
    view::workspace(cx, s)
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    match args.next().as_deref().and_then(|x| x.to_str()) {
        Some("--list-extensions") => {
            for e in extensions::list().map_err(|e| e.to_string())? {
                println!("{}", e.id)
            }
            return Ok(());
        }
        Some("--install-extension") => {
            let path = PathBuf::from(args.next().ok_or("Expected a VSIX file")?);
            println!(
                "Installed {}",
                extensions::install(&path).map_err(|e| format!("{e:#}"))?
            );
            return Ok(());
        }
        Some("--uninstall-extension") => {
            let id = args.next().ok_or("Expected a publisher.name identifier")?;
            return extensions::remove(&id.to_string_lossy()).map_err(|e| e.to_string());
        }
        _ => (),
    }
    let path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let (root, file) = if path.is_dir() {
        (path, None)
    } else {
        (
            path.parent().ok_or("Expected a project")?.into(),
            Some(PathBuf::from(path.file_name().unwrap())),
        )
    };
    let opts = craft_ui_desktop::Options {
        title: format!("{} — Craft", name(&root)),
        size: (1340., 860.),
        script: vec![],
        quit: false,
        serve: None,
        locale: None,
    };
    let result = craft_ui_desktop::run(opts, move |cx| app(cx, root, file));
    exthost::wait_for_exits();
    result
}

#[cfg(test)]
mod tests;

#[cfg(all(test, feature = "bench-ide"))]
mod bench;
