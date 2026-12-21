//! Use RSCode's host protocol and VSIX profile. Extensions run in the matching
//! VS Code process on Node. Only a user-confirmed workspace may launch it.
use anyhow::{Context, Result, ensure};
use config::workspace::Workspace;
use exthost::{
    ExtensionHost, HostOptions, HostShutdown, Inbox, Runtime, WakingSender,
    extension_management::UserExtensions,
    main_thread::MainThread,
    rpc::{Arg, Reply},
    scan::{ScannedExtension, file_uri},
    session::{self, Session, SessionPaths},
};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};
const VERSION: &str = "1.151.0";
const WAIT: Duration = Duration::from_secs(15);

pub fn data() -> Result<PathBuf> {
    if let Some(p) = std::env::var_os("CRAFT_IDE_DATA") {
        let p = PathBuf::from(p);
        ensure!(p.is_absolute(), "CRAFT_IDE_DATA must be absolute");
        return Ok(p);
    }
    Ok(PathBuf::from(
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .context("Set CRAFT_IDE_DATA")?,
    )
    .join(".craft-ide"))
}
pub fn profile(dir: &Path) -> UserExtensions {
    UserExtensions::new(dir.join("extensions"), VERSION)
}
pub fn list() -> Result<Vec<ScannedExtension>> {
    profile(&data()?).scan()
}
pub fn install(path: &Path) -> Result<String> {
    let dir = data()?;
    std::fs::create_dir_all(dir.join("extensions"))?;
    let ext = profile(&dir).install_vsix(path)?;
    Ok(ext.id)
}
pub fn remove(id: &str) -> Result<()> {
    profile(&data()?).uninstall(id)
}
fn runtime() -> Result<PathBuf> {
    let mut candidates = vec![];
    if let Some(p) = std::env::var_os("CRAFT_EXT_HOST") {
        candidates.push(PathBuf::from(p))
    }
    candidates.push(data()?.join("rscode-1.151.0.4"));
    candidates.extend(
        [
            "/usr/share/rscode/resources/app",
            "/Applications/RSCode.app/Contents/Resources/app",
        ]
        .map(PathBuf::from),
    );
    candidates.into_iter().find(|p|p.is_absolute()&&p.join("out-exthost/bootstrap-exthost.js").is_file())
        .context("Set CRAFT_EXT_HOST to RSCode 1.151.0.4's resources/app directory and install Bun or Node 22.12+")
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub path: PathBuf,
    pub body: String,
    pub language: String,
    pub anchor: usize,
    pub cursor: usize,
    pub dirty: bool,
}
pub struct Outcome {
    pub body: String,
    pub message: String,
}

fn position(body: &str, offset: usize) -> (usize, usize) {
    let prefix = &body[..body.floor_char_boundary(offset.min(body.len()))];
    (
        prefix.matches('\n').count() + 1,
        prefix.rsplit('\n').next().unwrap().encode_utf16().count() + 1,
    )
}
fn byte(body: &str, line: &Value, column: &Value) -> Option<usize> {
    let row = line.as_u64()?.checked_sub(1)? as usize;
    let units = column.as_u64()?.checked_sub(1)? as usize;
    let start = if row == 0 {
        0
    } else {
        body.match_indices('\n').nth(row - 1)?.0 + 1
    };
    let s = body[start..].split('\n').next()?.trim_end_matches('\r');
    let mut count = 0;
    for (i, c) in s.char_indices() {
        if count == units {
            return Some(start + i);
        }
        count += c.len_utf16();
    }
    (count == units).then_some(start + s.len())
}
fn edits(body: &str, values: &Value) -> Option<String> {
    let mut changes = Vec::new();
    for edit in values.as_array()? {
        let r = &edit["range"];
        let start = byte(body, &r["startLineNumber"], &r["startColumn"])?;
        let end = byte(body, &r["endLineNumber"], &r["endColumn"])?;
        changes.push((start, end, edit["text"].as_str()?));
    }
    changes.sort_by_key(|e| e.0);
    let mut out = body.to_owned();
    let mut limit = body.len();
    let crlf = body.contains("\r\n");
    for (start, end, text) in changes.into_iter().rev() {
        if end > limit || start > end {
            return None;
        }
        if crlf && text.contains('\n') {
            let crlf = text.replace("\r\n", "\n").replace('\n', "\r\n");
            out.replace_range(start..end, &crlf);
        } else {
            out.replace_range(start..end, text);
        }
        limit = start;
    }
    Some(out)
}

#[derive(Default)]
struct CommandState {
    editor: String,
    version: u64,
    body: String,
    message: String,
}
struct Formatter {
    handle: u64,
    selector: Value,
}
impl Formatter {
    fn matches(&self, language: &str, path: &Path) -> bool {
        self.selector.as_array().is_some_and(|selectors| {
            selectors.iter().any(|item| {
                if let Some(s) = item.as_str() {
                    return s == language || s == "*";
                }
                if !item.is_object() || item.get("notebookType").is_some() {
                    return false;
                }
                let matches_field = |name: &str, expected: &str| {
                    item.get(name).is_none_or(|v| v == "*" || v == expected)
                };
                matches_field("language", language)
                    && matches_field("scheme", "file")
                    && item.get("pattern").is_none_or(|pattern| {
                        pattern
                            .as_str()
                            .and_then(|s| globset::Glob::new(s).ok())
                            .is_some_and(|g| g.compile_matcher().is_match(path))
                    })
            })
        })
    }
}

type Providers = Arc<Mutex<Vec<Formatter>>>;
struct Bridge {
    state: Arc<Mutex<CommandState>>,
    providers: Providers,
}
impl MainThread for Bridge {
    fn flush(&mut self, _: &mut Session) {}
    fn handle(
        &mut self,
        _: &mut Session,
        proxy: &'static str,
        method: &str,
        args: &[Arg],
    ) -> Option<Result<Reply, Value>> {
        let arg = |i| match args.get(i) {
            Some(Arg::Json(v)) => v,
            _ => &Value::Null,
        };
        match (proxy, method) {
            ("MainThreadLanguageFeatures", "$registerDocumentFormattingSupport") => {
                self.providers.lock().ok()?.push(Formatter {
                    handle: arg(0).as_u64()?,
                    selector: arg(1).clone(),
                });
                Some(Ok(Reply::Empty))
            }
            ("MainThreadLanguageFeatures", "$unregister") => {
                let handle = arg(0).as_u64()?;
                self.providers.lock().ok()?.retain(|p| p.handle != handle);
                Some(Ok(Reply::Empty))
            }
            ("MainThreadTextEditors", "$tryApplyEdits") => {
                let mut state = self.state.lock().ok()?;
                let mut applied = false;
                if !state.editor.is_empty()
                    && arg(0) == state.editor.as_str()
                    && arg(1) == state.version
                    && let Some(body) = edits(&state.body, arg(2))
                {
                    state.body = body;
                    state.version += 1;
                    applied = true;
                }
                Some(Ok(Reply::Json(json!(applied))))
            }
            ("MainThreadMessageService", "$showMessage") => {
                self.state.lock().ok()?.message = arg(1).as_str().unwrap_or_default().into();
                Some(Ok(Reply::Empty))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Command(String),
    Format,
}
impl Action {
    pub fn label(&self) -> &str {
        match self {
            Self::Command(id) => id,
            Self::Format => "document formatting",
        }
    }
}

struct RuntimeSession {
    providers: Providers,
    session: Session,
    state: Arc<Mutex<CommandState>>,
    sequence: u64,
}
impl RuntimeSession {
    fn start(
        root: &Path,
        dir: &Path,
        inbox: Inbox,
        extensions: Vec<ScannedExtension>,
    ) -> Result<Self> {
        let app_root = runtime()?;
        let workspace = Workspace::folder(root.into());
        let paths = SessionPaths {
            app_root: &app_root,
            user_data: dir,
            workspace: Some(&workspace),
        };
        let mut init = session::init_data(&paths, &extensions, VERSION);
        init["environment"]["appName"] = json!("Craft");
        let host = ExtensionHost::start(
            HostOptions {
                runtime: match std::env::var("CRAFT_EXT_RUNTIME").as_deref() {
                    Ok("bun") => Runtime::Bun,
                    Ok("node") => Runtime::Node,
                    Ok(_) => anyhow::bail!("CRAFT_EXT_RUNTIME must be bun or node"),
                    Err(_) if Runtime::Bun.executable().is_absolute() => Runtime::Bun,
                    Err(_) => Runtime::Node,
                },
                entry: &app_root.join("out-exthost/bootstrap-exthost.js"),
                extra_env: vec![],
                extra_args: vec![],
                inbox,
            },
            &init,
        )?;
        let mut session = Session::new(host);
        let state = Arc::new(Mutex::new(CommandState::default()));
        let providers = Providers::default();
        session.main_thread = Some(Box::new(Bridge {
            state: state.clone(),
            providers: providers.clone(),
        }));
        session.start(
            &extensions,
            Some(session::workspace_data(&init, &workspace)),
        )?;
        Ok(Self {
            session,
            state,
            providers,
            sequence: 0,
        })
    }
    fn execute(&mut self, action: Action, snapshot: Snapshot) -> Result<Outcome> {
        self.sequence += 1;
        let editor = format!("craft:{}", self.sequence);
        let uri = file_uri(&snapshot.path);
        let (al, ac) = position(&snapshot.body, snapshot.anchor);
        let (l, c) = position(&snapshot.body, snapshot.cursor);
        let (last, end) = position(&snapshot.body, snapshot.body.len());
        let eol = if snapshot.body.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let lines = snapshot
            .body
            .split('\n')
            .map(|s| s.trim_end_matches('\r'))
            .collect::<Vec<_>>();
        let delta = json!({
            "addedDocuments":[{"uri":uri,"versionId":1,"lines":lines,"EOL":eol,"encoding":"utf8",
                "languageId":snapshot.language,"isDirty":snapshot.dirty,"isReadonly":false}],
            "addedEditors":[{"id":editor,"documentUri":uri,"editorPosition":0,
                "selections":[{"selectionStartLineNumber":al,"selectionStartColumn":ac,"positionLineNumber":l,"positionColumn":c}],
                "visibleRanges":[{"startLineNumber":1,"startColumn":1,"endLineNumber":last,"endColumn":end}],
                "options":{"tabSize":4,"indentSize":4,"originalIndentSize":"tabSize","insertSpaces":true,"cursorStyle":1,"lineNumbers":1}}],
            "newActiveEditor":editor
        });
        *self.state.lock().unwrap() = CommandState {
            editor: editor.clone(),
            version: 1,
            body: snapshot.body,
            message: String::new(),
        };
        let s = &mut self.session;
        let result = (|| -> Result<()> {
            s.call(
                "ExtHostDocumentsAndEditors",
                "$acceptDocumentsAndEditorsDelta",
                vec![Arg::Json(delta)],
                WAIT,
            )?;
            let mut events = vec![
                "onStartupFinished".to_string(),
                format!("onLanguage:{}", snapshot.language),
            ];
            if let Action::Command(id) = &action {
                events.push(format!("onCommand:{id}"));
            }
            for event in events {
                s.call(
                    "ExtHostExtensionService",
                    "$activateByEvent",
                    vec![Arg::Json(json!(event)), Arg::Json(json!(0))],
                    WAIT,
                )?;
            }
            match action {
                Action::Command(id) => {
                    s.call(
                        "ExtHostCommands",
                        "$executeContributedCommand",
                        vec![Arg::Json(json!(id)), Arg::Json(json!([]))],
                        WAIT,
                    )?;
                }
                Action::Format => {
                    let handle = self
                        .providers
                        .lock()
                        .unwrap()
                        .iter()
                        .rev()
                        .find(|p| p.matches(&snapshot.language, &snapshot.path))
                        .map(|p| p.handle)
                        .context("No matching document formatter registered")?;
                    let reply = s.call(
                        "ExtHostLanguageFeatures",
                        "$provideDocumentFormattingEdits",
                        vec![
                            Arg::Json(json!(handle)),
                            Arg::Json(uri.clone()),
                            Arg::Json(json!({"tabSize":4,"insertSpaces":true})),
                        ],
                        WAIT,
                    )?;
                    let Reply::Json(values) = reply else {
                        anyhow::bail!("Formatter returned no result")
                    };
                    let mut state = self.state.lock().unwrap();
                    state.body = edits(&state.body, &values).context("Invalid formatter edits")?;
                }
            }
            Ok(())
        })();
        s.notify(
            "ExtHostDocumentsAndEditors",
            "$acceptDocumentsAndEditorsDelta",
            vec![json!({
                "removedEditors":[editor],"removedDocuments":[uri],"newActiveEditor":null
            })],
        );
        let state = std::mem::take(&mut *self.state.lock().unwrap());
        result?;
        Ok(Outcome {
            body: state.body,
            message: state.message,
        })
    }
}

type Request = (Action, Snapshot, async_channel::Sender<Result<Outcome>>);
pub struct Host {
    requests: WakingSender<Request>,
    shutdown: HostShutdown,
}
impl Drop for Host {
    fn drop(&mut self) {
        self.shutdown.close()
    }
}
impl Host {
    pub fn launch(root: PathBuf, dir: PathBuf, extensions: Vec<ScannedExtension>) -> Result<Self> {
        runtime()?;
        let inbox = Inbox::default();
        let (tx, rx) = mpsc::channel::<Request>();
        let host = Self {
            requests: WakingSender::new(tx, inbox.waker()),
            shutdown: inbox.shutdown_handle(),
        };
        std::thread::Builder::new()
            .name("craft-extensions".into())
            .spawn(move || {
                let mut client = match RuntimeSession::start(&root, &dir, inbox, extensions) {
                    Ok(s) => s,
                    Err(e) => {
                        if let Ok((_, _, tx)) = rx.recv() {
                            let _ = tx.send_blocking(Err(e));
                        }
                        return;
                    }
                };
                loop {
                    while let Ok((id, snapshot, reply)) = rx.try_recv() {
                        let _ = reply.send_blocking(client.execute(id, snapshot));
                    }
                    if !matches!(client.session.pump(Duration::from_secs(30)), Ok(true)) {
                        break;
                    }
                }
            })?;
        Ok(host)
    }
    pub fn run(
        &self,
        id: Action,
        snapshot: Snapshot,
    ) -> Result<async_channel::Receiver<Result<Outcome>>> {
        let (tx, rx) = async_channel::bounded(1);
        self.requests
            .send((id, snapshot, tx))
            .map_err(|_| anyhow::anyhow!("Extension host stopped. Re-enable extensions."))?;
        Ok(rx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formatter_selector_and_crlf_edits() {
        let f = Formatter {
            handle: 7,
            selector: json!([{"language":"javascript","scheme":"file","pattern":"**/*.js"}]),
        };
        assert!(f.matches("javascript", Path::new("src/test.js")));
        assert!(!f.matches("javascript", Path::new("src/test.ts")));
        assert!(!f.matches("typescript", Path::new("src/test.js")));
        let edit = json!([{"range":{"startLineNumber":1,"startColumn":1,"endLineNumber":2,"endColumn":2},"text":"a\nb"}]);
        assert_eq!(edits("x\r\ny", &edit).as_deref(), Some("a\r\nb"));
    }
    #[test]
    fn utf16_edit_ranges_reject_split_surrogates_and_overlaps() {
        let range = |a, b| json!({"range":{"startLineNumber":1,"startColumn":a,"endLineNumber":1,"endColumn":b},"text":"ok"});
        assert_eq!(
            edits("a🦀b", &json!([range(2, 4)])).as_deref(),
            Some("aokb")
        );
        assert_eq!(edits("a🦀b", &json!([range(2, 3)])), None);
        assert_eq!(edits("abcd", &json!([range(1, 3), range(2, 4)])), None);
    }
    #[test]
    #[ignore = "requires the RSCode runtime, Bun or Node and the trusted Tyriar.sort-lines 1.12.0 VSIX"]
    fn unmodified_sort_lines() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p = profile(dir.path());
        std::fs::create_dir_all(&p.folder)?;
        let ext = p.install_vsix(Path::new(&std::env::var("CRAFT_TEST_VSIX")?))?;
        ensure!(ext.id.eq_ignore_ascii_case("tyriar.sort-lines"));
        let workspace = dir.path().join("workspace");
        std::fs::create_dir_all(&workspace)?;
        let host = Host::launch(workspace.clone(), dir.path().into(), p.scan()?)?;
        let body = "third\nfirst\nsecond".to_string();
        let snapshot = Snapshot {
            path: workspace.join("sample.txt"),
            cursor: body.len(),
            body,
            language: "plaintext".into(),
            anchor: 0,
            dirty: true,
        };
        let rx = host.run(Action::Command("sortLines.sortLines".into()), snapshot)?;
        let result = rx.recv_blocking()??;
        assert_eq!(result.body, "first\nsecond\nthird");
        drop(host);
        Ok(())
    }

    #[test]
    #[ignore = "requires the RSCode runtime, Bun or Node and the trusted esbenp.prettier-vscode 12.4.0 VSIX"]
    fn unmodified_prettier() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p = profile(dir.path());
        std::fs::create_dir_all(&p.folder)?;
        let ext = p.install_vsix(Path::new(&std::env::var("CRAFT_TEST_PRETTIER")?))?;
        ensure!(ext.id.eq_ignore_ascii_case("esbenp.prettier-vscode"));
        let workspace = dir.path().join("workspace");
        std::fs::create_dir_all(&workspace)?;
        let host = Host::launch(workspace.clone(), dir.path().into(), p.scan()?)?;
        for _ in 0..2 {
            let snapshot = Snapshot {
                path: workspace.join("index.js"),
                cursor: 0,
                body: "const x={key:42}".into(),
                language: "javascript".into(),
                anchor: 0,
                dirty: true,
            };
            let out = host.run(Action::Format, snapshot)?.recv_blocking()??;
            assert_eq!(out.body, "const x = { key: 42 };\n");
        }
        Ok(())
    }
}
