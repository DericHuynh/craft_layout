//! Extension management belongs to the window. Installation never starts a host.
use super::*;
use extensions::{Action, Host, Snapshot};
use exthost::scan::ScannedExtension;

#[derive(Model, Default)]
pub struct AddonsState {
    pub snippets: Vec<snippets::Snippet>,
    pub installed: Vec<ScannedExtension>,
    pub enabled: bool,
    pub busy: bool,
}
#[derive(Clone, Copy)]
pub struct Addons<'b> {
    pub state: &'b ModelHandle<'b, AddonsState>,
    pub host: &'b RefCell<Option<Host>>,
}
impl<'b> Addons<'b> {
    pub fn new(cx: &mut Ui<'b>) -> Self {
        Self {
            state: cx.model_ref(AddonsState {
                installed: extensions::list().unwrap_or_default(),
                ..Default::default()
            }),
            host: cx.alloc_owned(RefCell::new(None)),
        }
    }
    pub fn commands(self, cx: &Ctx<'b>) -> Vec<Choice> {
        let mut list = vec![Choice::new(
            "Extensions · manage VSIX packages",
            "Ctrl Shift X",
            Cmd::Mode(Mode::Extensions),
        )];
        if !cx[self.state.enabled] {
            return list;
        }
        for ext in &cx[self.state.installed] {
            if !ext.has_code() {
                continue;
            }
            if let Some(commands) = ext.description["contributes"]["commands"].as_array() {
                for c in commands {
                    let Some(id) = c["command"].as_str() else {
                        continue;
                    };
                    let title = c["title"]
                        .as_str()
                        .or_else(|| c["title"]["value"].as_str())
                        .unwrap_or(id);
                    list.push(Choice::new(
                        title,
                        &ext.id,
                        Cmd::Extension(Action::Command(id.into())),
                    ));
                }
            }
        }
        list
    }
    pub fn stop(self, cx: &mut Ui<'b>) {
        cx[self.state.enabled] = false;
        cx[self.state.snippets].clear();
        self.host.borrow_mut().take();
    }
    pub fn refresh(self, cx: &mut Ui<'b>) -> Result<()> {
        self.stop(cx);
        cx[self.state.installed] = extensions::list().map_err(|e| e.to_string())?;
        Ok(())
    }
}
pub fn language(p: &Path) -> String {
    match p.extension().and_then(|s| s.to_str()).unwrap_or("") {
        "ts" => "typescript",
        "tsx" => "typescriptreact",
        "jsx" => "javascriptreact",
        "rs" => "rust",
        "md" => "markdown",
        "py" => "python",
        "cpp" | "hpp" => "cpp",
        "sh" => "shellscript",
        "jsonc" => "jsonc",
        _ => match Language::from_name(&name(p)) {
            Language::Plain => "plaintext",
            l => return l.name().to_lowercase(),
        },
    }
    .into()
}
impl<'b> Studio<'b> {
    pub fn install_extension(self, cx: &mut Ui<'b>) {
        cx.task(
            blocking::unblock(|| {
                let Some(p) = rfd::FileDialog::new()
                    .add_filter("VS Code extension", &["vsix"])
                    .pick_file()
                else {
                    return Ok(None);
                };
                extensions::install(&p)
                    .map(Some)
                    .map_err(|e| format!("{e:#}"))
            }),
            move |cx, result| match result {
                Ok(Some(id)) => {
                    cx[self.panels.note] = match self.addons.refresh(cx) {
                        Ok(()) => format!("Installed {id}. Extensions are disabled."),
                        Err(e) => e,
                    }
                }
                Ok(None) => (),
                Err(e) => cx[self.panels.note] = e,
            },
        )
    }
    pub fn enable(self, cx: &mut Ui<'b>) -> Result<()> {
        let addons = self.addons;
        cx[addons.state.snippets] = snippets::read(&cx[addons.state.installed]);
        if cx[addons.state.installed]
            .iter()
            .any(ScannedExtension::has_code)
        {
            let host = Host::launch(
                self.root.to_owned(),
                extensions::data().map_err(|e| e.to_string())?,
                cx[addons.state.installed].clone(),
            )
            .map_err(|e| e.to_string())?;
            addons.host.replace(Some(host));
        }
        cx[addons.state.enabled] = true;
        cx[self.palette.mode] = None;
        self.show_palette(cx, Mode::Commands);
        Ok(())
    }
    pub fn run_extension(self, cx: &mut Ui<'b>, action: Action) -> Result<()> {
        let addons = self.addons;
        if cx[addons.state.busy] {
            return Err("An extension command is still running".into());
        }
        let d = self.active(cx).ok_or("Open a file first")?;
        let side = cx[self.workspace.side];
        let prior = cx[d.buffer.text].clone();
        let snapshot = Snapshot {
            path: self.root.join(d.path),
            body: prior.clone(),
            language: language(d.path),
            dirty: d.dirty(cx),
            anchor: cx[d.pane(side).anchor],
            cursor: cx[d.pane(side).caret],
        };
        let id = action.label().to_owned();
        let rx = addons
            .host
            .borrow()
            .as_ref()
            .ok_or("Enable extensions first")?
            .run(action, snapshot)
            .map_err(|e| e.to_string())?;
        self.focus(cx);
        cx[addons.state.busy] = true;
        cx[self.panels.note] = format!("Running {id}…");
        cx.task(async move { rx.recv().await }, move |cx, result| {
            cx[addons.state.busy] = false;
            cx[self.panels.note] = match result {
                Ok(Ok(out))
                    if cx[addons.state.enabled]
                        && self.doc(cx, d.id).is_some()
                        && cx[d.buffer.text] == prior =>
                {
                    if out.body != prior {
                        let target = if cx[self.workspace.panes][side] == Some(d.id) {
                            side
                        } else {
                            0
                        };
                        cx[d.pane(target).edits] = Some(out.body);
                    }
                    if out.message.is_empty() {
                        format!("Finished {id}")
                    } else {
                        out.message
                    }
                }
                Ok(Ok(_)) => "Skipped stale extension edit".into(),
                Ok(Err(e)) => {
                    cx[self.panels.output] = format!("{e:#}");
                    format!("{id} failed · see Output")
                }
                Err(_) => {
                    addons.stop(cx);
                    "Extension host exited".into()
                }
            }
        });
        Ok(())
    }
}
