use super::*;
pub fn word_start(s: &str, i: usize) -> usize {
    s[..s.floor_char_boundary(i)].trim_end_matches(word).len()
}
fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
fn symbol(body: &str, i: usize) -> &str {
    let start = word_start(body, i);
    body[start..].split(|c| !word(c)).next().unwrap_or("")
}
fn commands(active: Option<Id>) -> Vec<Choice> {
    use Cmd as C;
    use Mode as M;
    let mut items = vec![
        ("Go to file", "Ctrl P", C::Mode(M::Files)),
        ("Open project…", "Ctrl O", C::Folder),
        ("New file", "Ctrl N", C::Mode(M::New)),
        ("Save", "Ctrl S", C::Save),
        ("Save all", "Ctrl Shift S", C::SaveAll),
        ("Save a copy…", "", C::Mode(M::SaveAs)),
        ("Go to symbol", "Ctrl Shift O", C::Mode(M::Symbols)),
        ("Go to line", "Ctrl G", C::Mode(M::Line)),
        ("Go to definition", "F12", C::Definition),
        ("Find and replace", "Ctrl F", C::Mode(M::Find)),
        ("Search project", "Ctrl Shift F", C::Mode(M::ProjectSearch)),
        ("Complete word", "Ctrl Space", C::Mode(M::Completion)),
        ("Toggle right split", "Ctrl \\", C::Split),
        ("Toggle project panel", "Ctrl B", C::TogglePanel),
        ("Reveal active file", "", C::Reveal),
        ("Toggle terminal", "Ctrl `", C::Bottom(Bottom::Terminal)),
        (
            "Show diagnostics",
            "Ctrl Shift M",
            C::Bottom(Bottom::Problems),
        ),
        ("Rust · start or stop rust-analyzer", "", C::Analyzer),
        ("Rust · show type information", "F2", C::HoverInfo),
        ("Rust · check saved files", "Ctrl Shift B", C::Check),
        ("Rust · run project", "F5", C::Run("cargo run")),
        ("Rust · test project", "", C::Run("cargo test")),
        ("Rust · build project", "", C::Run("cargo build")),
        ("Format document", "Ctrl Shift I", C::Format),
        ("Git · changes", "Ctrl Shift G", C::Panel(Panel::Git)),
        ("Git · commit staged changes", "", C::Mode(M::Commit)),
        ("Refresh project", "", C::Refresh),
    ];
    if let Some(id) = active {
        items.push(("Reload from disk", "", C::Mode(M::Reload(id))));
        items.push(("Close tab", "Ctrl W", C::Close(id)))
    }
    items
        .into_iter()
        .map(|(t, d, c)| Choice::new(t, d, c))
        .collect()
}
fn hit(h: Hit) -> Choice {
    Choice::new(
        h.label.clone(),
        format!("{}:{}", h.path.display(), h.line + 1),
        Cmd::Jump(h),
    )
}
fn ranked(mut choices: Vec<Choice>, q: &str) -> Vec<Choice> {
    choices.retain(|c| project::fuzzy(&c.title, q).is_some());
    if !q.is_empty() {
        choices.sort_by_cached_key(|c| project::fuzzy(&c.title, q));
    }
    choices.truncate(100);
    choices
}
/// The resource key owns one immutable snapshot. Comparing revisions avoids
/// scanning every open buffer when a new query replaces the previous one.
pub(super) struct Search {
    ticket: usize,
    mode: Mode,
    query: String,
    open: Vec<(PathBuf, String)>,
}
impl PartialEq for Search {
    fn eq(&self, other: &Self) -> bool {
        self.ticket == other.ticket
    }
}

impl Search {
    fn run(&self, root: &Path, cancel: &Cancellation) -> Vec<Choice> {
        let cancelled = || cancel.is_cancelled();
        if cancelled() {
            return Vec::new();
        }
        if self.mode == Mode::ProjectSearch {
            return project::search(root, &self.query, &self.open, cancelled)
                .into_iter()
                .map(hit)
                .collect();
        }
        project::matching_files(root, &self.query, cancelled)
            .into_iter()
            .map(|p| Choice::new(name(&p), p.to_string_lossy().into_owned(), Cmd::Open(p)))
            .collect()
    }
}

impl<'b> Studio<'b> {
    pub fn watch_palette(self, cx: &mut Ui<'b>) {
        // Mode and query change together when opening a palette. Start only
        // one search per settled input, including programmatic mode changes.
        cx.effect(
            move |cx| {
                (
                    cx[self.palette.session],
                    cx[self.palette.mode],
                    cx[self.palette.query].clone(),
                )
            },
            move |cx, _| self.filter(cx),
        );
        let result = cx.resource_cancellable(
            move |cx| cx[self.request].clone(),
            move |request, cancel| async move {
                let request = request?;
                let ticket = request.ticket;
                let root = self.root.to_owned();
                let items = blocking::unblock(move || request.run(&root, &cancel)).await;
                Some((ticket, items))
            },
        );
        // Retire the session identity on close. The resource signals the
        // worker directly, even if a cancellation races a filesystem read.
        cx.on_cleanup(move |_| {
            self.job.fetch_add(1, Ordering::Relaxed);
        });
        cx.effect(
            // Track only the ticket. Move the potentially large result into
            // the model once instead of cloning every choice in the effect.
            move |cx| {
                cx[result.value]
                    .as_ref()
                    .and_then(|v| v.as_ref().map(|(ticket, _)| *ticket))
            },
            move |cx, answer| {
                let Some(ticket) = answer else {
                    return;
                };
                if !cx[self.request].as_ref().is_some_and(|req| {
                    req.ticket == ticket
                        && cx[self.palette.mode] == Some(req.mode)
                        && req.query == cx[self.palette.query]
                }) {
                    return;
                }
                let Some((_, items)) = cx[result.value].take().flatten() else {
                    return;
                };
                cx[self.request] = None;
                cx[self.panels.note] = if items.is_empty() {
                    "No matches".into()
                } else {
                    String::new()
                };
                let accept =
                    cx[self.palette.search] == SearchState::AcceptWhenReady && !items.is_empty();
                cx[self.palette.search] = SearchState::Idle;
                cx[self.palette.choices] = items;
                if accept {
                    self.dispatch(cx, Cmd::Accept);
                }
            },
        );
    }

    pub fn show_palette(self, cx: &mut Ui<'b>, m: Mode) {
        cx[self.palette.session] += 1;
        cx[self.palette.mode] = Some(m);
        cx[self.palette.picked] = 0;
        cx[self.panels.note].clear();
        cx[self.palette.choices].clear();
        let d = self.active(cx);
        let side = cx[self.workspace.side];
        cx[self.palette.query] = match (m, d) {
            (Mode::Find, Some(d)) => {
                let (a, b) = (cx[d.pane(side).anchor], cx[d.pane(side).caret]);
                cx[d.buffer.text]
                    .get(a.min(b)..a.max(b))
                    .filter(|s| !s.contains('\n'))
                    .unwrap_or("")
                    .into()
            }
            (Mode::Completion, Some(d)) => {
                let pos = cx[d.buffer.text].floor_char_boundary(cx[d.pane(side).caret]);
                cx[d.buffer.text][word_start(&cx[d.buffer.text], pos)..pos].to_owned()
            }
            _ => String::new(),
        };
        if m == Mode::Completion {
            cx[self.lsp.state.completions].clear();
            if cx[self.lsp.state.ready] && d.is_some_and(|d| d.language() == Language::Rust) {
                let _ = self.lsp_query(cx, lsp::Query::Completion);
            }
        }
    }
    fn next_ticket(self) -> usize {
        self.job.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
    }
    fn cancel_search(self, cx: &mut Ui<'b>) -> Option<usize> {
        cx[self.request].as_ref()?;
        cx[self.request] = None;
        cx[self.palette.search] = SearchState::Idle;
        if cx[self.panels.note] == "Searching…" {
            cx[self.panels.note].clear();
        }
        Some(self.next_ticket())
    }
    pub fn filter(self, cx: &mut Ui<'b>) {
        let ticket = self.cancel_search(cx);
        let Some(mode) = cx[self.palette.mode] else {
            return;
        };
        cx[self.palette.picked] = 0;
        let q = cx[self.palette.query].clone();
        let d = self.active(cx);
        let choices = match mode {
            Mode::Commands => {
                let mut items = commands(d.map(|d| d.id));
                items.extend(self.addons.commands(cx));
                ranked(items, &q)
            }
            Mode::Symbols => d.map_or(vec![], |d| {
                ranked(
                    project::outline(&cx[d.buffer.text], d.path)
                        .into_iter()
                        .map(hit)
                        .collect(),
                    &q,
                )
            }),
            Mode::Completion => {
                let mut words = BTreeSet::new();
                for d in self.docs(cx) {
                    words.extend(
                        cx[d.buffer.text]
                            .split(|c| !word(c))
                            .filter(|w| w.starts_with(&q) && w.len() > q.len())
                            .take(4000),
                    );
                }
                let lang = d.map(|d| addons::language(d.path)).unwrap_or_default();
                let mut results = cx[self.addons.state.snippets]
                    .iter()
                    .filter_map(|s| s.choice(&lang, &q))
                    .take(40)
                    .collect::<Vec<_>>();
                results.extend(
                    cx[self.lsp.state.completions]
                        .iter()
                        .filter(|v| v.starts_with(&q))
                        .take(80)
                        .map(|w| Choice::new(w, "rust-analyzer", Cmd::Insert(w.clone()))),
                );
                results.extend(
                    words
                        .into_iter()
                        .take(100)
                        .map(|w| Choice::new(w, "Buffer", Cmd::Insert(w.into()))),
                );
                results
            }
            Mode::Find if !q.is_empty() => d.map_or(vec![], |d| {
                let text = &cx[d.buffer.text];
                text.match_indices(&q)
                    .take(100)
                    .map(|(at, _)| {
                        let (line, column) = project::location(text, at);
                        hit(Hit {
                            path: d.path.into(),
                            line,
                            column,
                            label: text[..at]
                                .rsplit('\n')
                                .next()
                                .unwrap()
                                .trim_start()
                                .chars()
                                .take(40)
                                .chain(text[at..].split('\n').next().unwrap().chars().take(60))
                                .collect(),
                        })
                    })
                    .collect()
            }),
            Mode::Files | Mode::ProjectSearch if mode == Mode::Files || !q.is_empty() => {
                let open = if mode == Mode::Files {
                    vec![]
                } else {
                    self.docs(cx)
                        .map(|d| (d.path.to_owned(), cx[d.buffer.text].clone()))
                        .collect()
                };
                cx[self.panels.note] = "Searching…".into();
                cx[self.palette.search] = SearchState::Searching;
                cx[self.palette.choices].clear();
                cx[self.request] = Some(Arc::new(Search {
                    ticket: ticket.unwrap_or_else(|| self.next_ticket()),
                    mode,
                    query: q,
                    open,
                }));
                return;
            }
            _ => vec![],
        };
        cx[self.palette.choices] = choices;
    }
    pub fn accept(self, cx: &mut Ui<'b>) -> Result<()> {
        if cx[self.palette.search] != SearchState::Idle
            && matches!(
                cx[self.palette.mode],
                Some(Mode::Files | Mode::ProjectSearch)
            )
        {
            cx[self.palette.search] = SearchState::AcceptWhenReady;
            return Ok(());
        }
        let q = cx[self.palette.query].trim().to_owned();
        match cx[self.palette.mode] {
            Some(Mode::New) => {
                self.open(cx, q.into(), true)?;
            }
            Some(Mode::SaveAs) => {
                let d = self.active(cx).ok_or("No active file")?;
                let p = PathBuf::from(q);
                project::save(self.root, &p, None, &cx[d.buffer.text])?;
                self.open(cx, p, false)?;
                self.refresh(cx)
            }
            Some(Mode::Commit) => {
                if q.is_empty() {
                    return Err("Enter a commit message".into());
                }
                let root = self.root.to_owned();
                cx[self.panels.note] = "Committing…".into();
                cx.task(
                    blocking::unblock(move || project::git(&root, &["commit", "-m", &q], None)),
                    move |cx, r| {
                        let log = r.unwrap_or_else(|e| e);
                        cx[self.panels.note] = log.lines().next().unwrap_or("").into();
                        cx[self.panels.output] = log;
                        self.refresh(cx)
                    },
                )
            }
            Some(Mode::Line) => {
                let d = self.active(cx).ok_or("No file open")?;
                let (line, col) = q.split_once(':').unwrap_or((&q, "1"));
                let number = |v: &str| {
                    v.parse::<usize>()
                        .ok()
                        .and_then(|n| n.checked_sub(1))
                        .ok_or("Enter a line number or line:column")
                };
                d.select(cx, cx[self.workspace.side], number(line)?, number(col)?, 0)
            }
            Some(_) => {
                let choice = cx[self.palette.choices]
                    .get(cx[self.palette.picked])
                    .ok_or("Choose a result")?
                    .clone();
                if !matches!(choice.action, Cmd::Jump(_)) {
                    cx[self.palette.mode] = None
                }
                return self.perform(cx, choice.action);
            }
            None => return Ok(()),
        }
        cx[self.palette.mode] = None;
        self.focus(cx);
        Ok(())
    }
    pub fn replace(self, cx: &mut Ui<'b>, all: bool) -> Result<()> {
        let d = self.active(cx).ok_or("No file open")?;
        let q = cx[self.palette.query].clone();
        if q.is_empty() {
            return Err("Enter text to find".into());
        }
        let r = cx[self.palette.replacement].clone();
        let mut body = cx[d.buffer.text].clone();
        if all {
            body = body.replace(&q, &r)
        } else if let Some(Choice {
            action: Cmd::Jump(h),
            ..
        }) = cx[self.palette.choices].get(cx[self.palette.picked])
        {
            let at = project::offset(&cx[d.buffer.text], h.line, h.column);
            if cx[d.buffer.text][at..].starts_with(&q) {
                body.replace_range(at..at + q.len(), &r)
            }
        }
        let side = cx[self.workspace.side];
        cx[d.pane(side).edits] = Some(body);
        cx.on_settled(move |cx| self.filter(cx));
        Ok(())
    }
    pub fn definition(self, cx: &mut Ui<'b>) -> Result<()> {
        let d = self.active(cx).ok_or("No file open")?;
        let token = symbol(
            &cx[d.buffer.text],
            cx[d.pane(cx[self.workspace.side]).caret],
        )
        .to_owned();
        if token.is_empty() {
            return Err("Place the cursor on a symbol".into());
        }
        let root = self.root.to_owned();
        let open = self
            .docs(cx)
            .map(|d| (d.path.to_owned(), cx[d.buffer.text].clone()))
            .collect::<Vec<_>>();
        let lookup = self.start_lookup(cx, d, format!("Looking up {token}…"));
        let worker = lookup.clone();
        cx.task(
            blocking::unblock(move || {
                let lookup = |p: &Path, s: &str| {
                    project::outline(s, p).into_iter().find(|h| {
                        h.label
                            .split(|c| !word(c))
                            .filter(|x| !x.is_empty())
                            .skip_while(|s| matches!(*s, "pub" | "crate" | "async" | "export"))
                            .nth(1)
                            == Some(&token)
                    })
                };
                open.iter()
                    .take_while(|_| !worker.cancelled())
                    .find_map(|(p, s)| lookup(p, s))
                    .or_else(|| {
                        project::walk_files(&root, || worker.cancelled())
                            .filter(|p| !open.iter().any(|(file, _)| file == p))
                            .find_map(|p| lookup(&p, &project::read(&root, &p).ok()?))
                    })
            }),
            move |cx, item| {
                if !self.finish_lookup(cx, &lookup) {
                    return;
                }
                if let Some(h) = item {
                    self.dispatch(cx, Cmd::Jump(h))
                } else {
                    cx[self.panels.note] = "No matching declaration".into()
                }
            },
        );
        Ok(())
    }
    pub fn key(self, cx: &mut Ui<'b>, e: &KeyEvent) {
        let key = if let Key::Char(c) = e.key {
            Key::Char(c.to_ascii_lowercase())
        } else {
            e.key
        };
        let m = e.modifiers;
        let cmd = if cx[self.palette.mode].is_some() {
            match key {
                Key::Escape => Cmd::Cancel,
                Key::Down | Key::Up if !cx[self.palette.choices].is_empty() => {
                    let n = cx[self.palette.choices].len();
                    cx[self.palette.picked] =
                        (cx[self.palette.picked] + if key == Key::Down { 1 } else { n - 1 }) % n;
                    e.stop_propagation();
                    return;
                }
                Key::Enter => Cmd::Accept,
                _ => return,
            }
        } else if m.control || m.platform {
            match (key, m.shift) {
                (Key::Char('i'), true) => Cmd::Format,
                (Key::Char('x'), true) => Cmd::Mode(Mode::Extensions),
                (Key::Char('p'), true) => Cmd::Mode(Mode::Commands),
                (Key::Char('p'), _) => Cmd::Mode(Mode::Files),
                (Key::Char('o'), true) => Cmd::Mode(Mode::Symbols),
                (Key::Char('o'), _) => Cmd::Folder,
                (Key::Char('s'), true) => Cmd::SaveAll,
                (Key::Char('s'), _) => Cmd::Save,
                (Key::Char('n'), _) => Cmd::Mode(Mode::New),
                (Key::Char('w'), _) => {
                    if let Some(d) = self.active(cx) {
                        Cmd::Close(d.id)
                    } else {
                        return;
                    }
                }
                (Key::Char('g'), true) => Cmd::Panel(Panel::Git),
                (Key::Char('g'), _) => Cmd::Mode(Mode::Line),
                (Key::Char('f'), true) => Cmd::Mode(Mode::ProjectSearch),
                (Key::Char('f' | 'h'), _) => Cmd::Mode(Mode::Find),
                (Key::Char('b'), true) => Cmd::Check,
                (Key::Char('b'), _) => Cmd::TogglePanel,
                (Key::Char('m'), true) => Cmd::Bottom(Bottom::Problems),
                (Key::Char('\\'), _) => Cmd::Split,
                (Key::Char('`'), _) => Cmd::Bottom(Bottom::Terminal),
                (Key::Space, _) => Cmd::Mode(Mode::Completion),
                (Key::Tab, reverse) => Cmd::Cycle(!reverse),
                _ => return,
            }
        } else {
            match key {
                Key::F(1) => Cmd::Mode(Mode::Commands),
                Key::F(2) => Cmd::HoverInfo,
                Key::F(5) => Cmd::Run("cargo run"),
                Key::F(12) => Cmd::Definition,
                Key::Left | Key::Right if m.alt => Cmd::History(key == Key::Left),
                _ => return,
            }
        };
        e.stop_propagation();
        if !e.repeat {
            self.dispatch(cx, cmd)
        }
    }
}
