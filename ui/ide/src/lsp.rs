//! Opt-in rust-analyzer session. All I/O and waits run off the UI thread.
use super::*;
use anyhow::{Context, ensure};
use config::uri::Uri;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex, atomic::AtomicBool, mpsc},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Query {
    Definition,
    Hover,
    Completion,
}

/// A lookup is valid only at its original editor position. Share the same
/// cancellation boundary for local definitions and language server queries.
pub(super) struct Lookup {
    document: Id,
    side: usize,
    caret: usize,
    body: String,
    mode: Option<Mode>,
    note: String,
    cancelled: AtomicBool,
}

impl Lookup {
    pub(super) fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    fn valid<'b>(&self, cx: &Ctx<'b>, studio: Studio<'b>) -> bool {
        cx[studio.workspace.side] == self.side
            && cx[studio.palette.mode] == self.mode
            && studio.active(cx).is_some_and(|doc| {
                doc.id == self.document
                    && cx[doc.pane(self.side).caret] == self.caret
                    && cx[doc.buffer.text] == self.body
            })
    }
}

type Client = Arc<Mutex<Server>>;
#[derive(Model, Default)]
pub struct LanguageServiceState {
    pub ready: bool,
    pub starting: bool,
    pub completions: Vec<String>,
}
#[derive(Clone, Copy)]
pub struct LanguageService<'b> {
    pub state: &'b ModelHandle<'b, LanguageServiceState>,
    server: &'b RefCell<Option<Client>>,
}
struct Server {
    child: Child,
    stdin: ChildStdin,
    rx: mpsc::Receiver<Value>,
    next: u64,
    documents: HashMap<String, (u64, String)>,
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn uri(path: &Path) -> String {
    Uri::file(&path.to_string_lossy()).to_string(false)
}
fn incoming(reader: &mut impl BufRead) -> anyhow::Result<Value> {
    let mut size = None;
    loop {
        let mut header = String::new();
        ensure!(
            reader.read_line(&mut header)? > 0,
            "Language server disconnected"
        );
        if header.trim().is_empty() {
            break;
        }
        if let Some((key, value)) = header.split_once(':')
            && key.eq_ignore_ascii_case("Content-Length")
        {
            size = Some(value.trim().parse::<usize>()?);
        }
    }
    let n = size.context("Missing language server frame length")?;
    ensure!(n <= 32 * 1024 * 1024, "Oversized language server response");
    let mut data = vec![0; n];
    reader.read_exact(&mut data)?;
    Ok(serde_json::from_slice(&data)?)
}
impl Server {
    fn start(root: &Path) -> anyhow::Result<Self> {
        let mut child = Command::new("rust-analyzer")
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("Install rust-analyzer on PATH")?;
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(v) = incoming(&mut reader) {
                if v.get("id").is_some() && tx.send(v).is_err() {
                    break;
                }
            }
        });
        let mut server = Self {
            stdin: child.stdin.take().unwrap(),
            child,
            rx,
            next: 1,
            documents: HashMap::new(),
        };
        let root_uri = uri(root);
        server.request("initialize",json!({
            "processId":std::process::id(),"rootUri":root_uri,"workspaceFolders":[{"uri":root_uri,"name":name(root)}],
            "capabilities":{"general":{"positionEncodings":["utf-16"]},"textDocument":{"hover":{"contentFormat":["plaintext"]}}},
            "initializationOptions":{"checkOnSave":false,"procMacro":{"enable":false},"cargo":{"buildScripts":{"enable":false}}}
        }))?;
        server.notify("initialized", json!({}))?;
        Ok(server)
    }
    fn send(&mut self, msg: Value) -> anyhow::Result<()> {
        let body = serde_json::to_vec(&msg)?;
        write!(self.stdin, "Content-Length: {}\r\n\r\n", body.len())?;
        self.stdin.write_all(&body)?;
        self.stdin.flush()?;
        Ok(())
    }
    fn notify(&mut self, method: &str, params: Value) -> anyhow::Result<()> {
        self.send(json!({"jsonrpc":"2.0","method":method,"params":params}))
    }
    fn request(&mut self, method: &str, params: Value) -> anyhow::Result<Value> {
        self.request_until(method, params, || false)
    }
    fn request_until(
        &mut self,
        method: &str,
        params: Value,
        cancelled: impl Fn() -> bool,
    ) -> anyhow::Result<Value> {
        ensure!(!cancelled(), "Request cancelled");
        self.next += 1;
        let id = self.next;
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))?;
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            // The server mutex serializes synchronization and queries. Release it
            // promptly even if the server ignores cancellation or responds late.
            let remaining = until.saturating_duration_since(Instant::now());
            if cancelled() || remaining.is_zero() {
                self.notify("$/cancelRequest", json!({"id":id}))?;
                anyhow::bail!(if remaining.is_zero() {
                    "Request timed out"
                } else {
                    "Request cancelled"
                });
            }
            let msg = match self
                .rx
                .recv_timeout(remaining.min(Duration::from_millis(10)))
            {
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                result => result?,
            };
            if msg.get("method").is_some() {
                self.send(json!({"jsonrpc":"2.0","id":msg["id"],"error":{"code":-32601,"message":"Not supported"}}))?;
            } else if msg["id"] == id {
                if let Some(err) = msg.get("error") {
                    anyhow::bail!("{}", err["message"])
                }
                return Ok(msg["result"].clone());
            }
        }
    }
    fn sync(&mut self, open: HashMap<String, String>) -> anyhow::Result<()> {
        for u in self
            .documents
            .keys()
            .filter(|p| !open.contains_key(*p))
            .cloned()
            .collect::<Vec<_>>()
        {
            self.notify("textDocument/didClose", json!({"textDocument":{"uri":u}}))?;
            self.documents.remove(&u);
        }
        for (u, text) in open {
            let version = match self.documents.get(&u) {
                Some((_, current)) if *current == text => continue,
                Some((version, _)) => version + 1,
                None => 1,
            };
            if version == 1 {
                self.notify("textDocument/didOpen",json!({"textDocument":{"uri":u,"version":version,"languageId":"rust","text":text}}))?;
            } else {
                self.notify("textDocument/didChange",json!({"textDocument":{"uri":u,"version":version},"contentChanges":[{"text":text}]}))?;
            }
            self.documents.insert(u, (version, text));
        }
        Ok(())
    }
    fn query(
        &mut self,
        which: Query,
        path: &Path,
        at: usize,
        cancelled: impl Fn() -> bool,
    ) -> anyhow::Result<Value> {
        let u = uri(path);
        let text = &self.documents.get(&u).context("Document unavailable")?.1;
        let prefix = &text[..text.floor_char_boundary(at.min(text.len()))];
        let pos = json!({"line":prefix.matches('\n').count(),"character":prefix.rsplit('\n').next().unwrap().encode_utf16().count()});
        let method = match which {
            Query::Hover => "hover",
            Query::Definition => "definition",
            Query::Completion => "completion",
        };
        self.request_until(
            &format!("textDocument/{method}"),
            json!({"textDocument":{"uri":u},"position":pos}),
            cancelled,
        )
    }
}
impl<'b> LanguageService<'b> {
    pub fn new(cx: &mut Ui<'b>) -> Self {
        Self {
            state: cx.model_ref(LanguageServiceState::default()),
            server: cx.alloc_owned(RefCell::new(None)),
        }
    }
    pub fn toggle(self, cx: &mut Ui<'b>, studio: Studio<'b>) {
        if cx[self.state.starting] {
            return;
        }
        if cx[self.state.ready] {
            studio.cancel_lookup(cx);
            self.server.borrow_mut().take();
            cx[self.state.ready] = false;
            cx[self.state.completions].clear();
            cx[studio.panels.note] = "rust-analyzer stopped".into();
            return;
        }
        cx[self.state.starting] = true;
        cx[studio.panels.note] = "Starting rust-analyzer…".into();
        let root = studio.root.to_owned();
        cx.task(
            blocking::unblock(move || Server::start(&root)),
            move |cx, r| {
                cx[self.state.starting] = false;
                match r {
                    Ok(server) => {
                        self.server.replace(Some(Arc::new(Mutex::new(server))));
                        cx[self.state.ready] = true;
                        cx[studio.panels.note] = "rust-analyzer started".into()
                    }
                    Err(e) => cx[studio.panels.note] = format!("{e:#}"),
                }
            },
        );
    }
}
impl<'b> Studio<'b> {
    pub(super) fn watch_lookup(self, cx: &mut Ui<'b>) {
        // When idle this subscribes only to the pending lookup.
        cx.effect(
            move |cx| cx[self.lookup].as_ref().is_some_and(|q| !q.valid(cx, self)),
            move |cx, stale| {
                if stale {
                    self.cancel_lookup(cx);
                }
            },
        );
        cx.on_cleanup(move |cx| {
            if let Some(q) = &cx[self.lookup] {
                q.cancelled.store(true, Ordering::Relaxed);
            }
        });
    }

    pub(super) fn start_lookup(self, cx: &mut Ui<'b>, doc: Doc<'b>, note: String) -> Arc<Lookup> {
        self.cancel_lookup(cx);
        let side = cx[self.workspace.side];
        let q = Arc::new(Lookup {
            document: doc.id,
            side,
            caret: cx[doc.pane(side).caret],
            body: cx[doc.buffer.text].clone(),
            mode: cx[self.palette.mode],
            note,
            cancelled: AtomicBool::new(false),
        });
        cx[self.panels.note] = q.note.clone();
        cx[self.lookup] = Some(q.clone());
        q
    }

    fn cancel_lookup(self, cx: &mut Ui<'b>) {
        if let Some(q) = cx[self.lookup].take() {
            q.cancelled.store(true, Ordering::Relaxed);
            if cx[self.panels.note] == q.note {
                cx[self.panels.note].clear();
            }
        }
    }

    pub(super) fn finish_lookup(self, cx: &mut Ui<'b>, q: &Arc<Lookup>) -> bool {
        if !cx[self.lookup]
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, q))
        {
            return false;
        }
        let valid = q.valid(cx, self);
        self.cancel_lookup(cx);
        valid
    }

    pub fn lsp_query(self, cx: &mut Ui<'b>, which: Query) -> Result<()> {
        let d = self.active(cx).ok_or("Open a Rust source file first")?;
        if d.language() != Language::Rust {
            return Err("Select a Rust document".into());
        }
        let client = self
            .lsp
            .server
            .borrow()
            .clone()
            .ok_or("Start rust-analyzer from the command palette")?;
        let open = self
            .docs(cx)
            .filter(|doc| doc.language() == Language::Rust)
            .map(|doc| (uri(&self.root.join(doc.path)), cx[doc.buffer.text].clone()))
            .collect();
        let path = self.root.join(d.path);
        let lookup = self.start_lookup(cx, d, "Querying rust-analyzer…".into());
        let worker = lookup.clone();
        let token = client.clone();
        cx.task(
            blocking::unblock(move || {
                ensure!(!worker.cancelled(), "Request cancelled");
                let mut server = client.lock().unwrap();
                ensure!(!worker.cancelled(), "Request cancelled");
                server.sync(open)?;
                server.query(which, &path, worker.caret, || worker.cancelled())
            }),
            move |cx, result| {
                if !self
                    .lsp
                    .server
                    .borrow()
                    .as_ref()
                    .is_some_and(|v| Arc::ptr_eq(v, &token))
                {
                    return;
                }
                if !self.finish_lookup(cx, &lookup) {
                    return;
                }
                let response = match result {
                    Ok(v) => v,
                    Err(e) => {
                        cx[self.panels.note] = e.to_string();
                        return;
                    }
                };
                match which {
                    Query::Hover => {
                        let contents = &response["contents"];
                        let part = |v: &Value| {
                            v.as_str()
                                .or_else(|| v["value"].as_str())
                                .unwrap_or("")
                                .to_owned()
                        };
                        cx[self.panels.output] = contents
                            .as_array()
                            .map(|v| v.iter().map(part).collect::<Vec<_>>().join("\n"))
                            .unwrap_or_else(|| part(contents));
                        if cx[self.panels.output].is_empty() {
                            cx[self.panels.note] = "No type information".into()
                        } else {
                            cx[self.panels.bottom] = Some(Bottom::Output)
                        }
                    }
                    Query::Definition => {
                        let location = response.get(0).unwrap_or(&response);
                        if let Some(u) = location["uri"].as_str().and_then(|v| Uri::parse(v).ok())
                            && let Ok(p) = Path::new(&u.fs_path()).strip_prefix(self.root)
                            && let Some(line) = location["range"]["start"]["line"].as_u64()
                            && let Ok(doc) = self.open(cx, p.into(), false)
                        {
                            let units = location["range"]["start"]["character"]
                                .as_u64()
                                .unwrap_or_default()
                                as usize;
                            let mut n = 0;
                            let column = cx[doc.buffer.text]
                                .lines()
                                .nth(line as usize)
                                .unwrap_or("")
                                .chars()
                                .take_while(|ch| {
                                    n += ch.len_utf16();
                                    n <= units
                                })
                                .count();
                            doc.select(cx, cx[self.workspace.side], line as usize, column, 0);
                        } else {
                            cx[self.panels.note] = "No definition inside this project".into()
                        }
                    }
                    Query::Completion => {
                        if cx[self.palette.mode] == Some(Mode::Completion) {
                            let items = response.get("items").unwrap_or(&response);
                            cx[self.lsp.state.completions] = items
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|i| {
                                    if i["insertTextFormat"] == 2
                                        || i.get("additionalTextEdits").is_some()
                                    {
                                        return None;
                                    }
                                    let item = i["textEdit"]["newText"]
                                        .as_str()
                                        .or_else(|| i["insertText"].as_str())
                                        .or_else(|| i["label"].as_str())?;
                                    item.chars()
                                        .all(|c| c == '_' || c.is_alphanumeric())
                                        .then(|| item.into())
                                })
                                .collect();
                            self.filter(cx);
                        }
                    }
                }
            },
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn cancelled_request_releases_server_and_late_response_is_ignored() -> anyhow::Result<()> {
        // Echo outgoing frames so the test can inspect the actual wire protocol.
        let mut child = Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut wire = BufReader::new(child.stdout.take().unwrap());
        let (tx, rx) = mpsc::channel();
        let mut server = Server {
            stdin: child.stdin.take().unwrap(),
            child,
            rx,
            next: 0,
            documents: HashMap::new(),
        };
        let sent = std::cell::Cell::new(false);
        let result = server.request_until("first", Value::Null, || sent.replace(true));
        assert!(result.unwrap_err().to_string().contains("cancelled"));
        tx.send(json!({"id":1,"result":"old"}))?;
        tx.send(json!({"id":2,"result":"new"}))?;
        assert_eq!(server.request("second", Value::Null)?, "new");
        assert_eq!(incoming(&mut wire)?["method"], "first");
        let cancel = incoming(&mut wire)?;
        assert_eq!(cancel["method"], "$/cancelRequest");
        assert_eq!(cancel["params"]["id"], 1);
        assert_eq!(incoming(&mut wire)?["method"], "second");
        Ok(())
    }

    #[test]
    #[ignore = "requires rust-analyzer on PATH"]
    fn unsaved_definition() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let p = dir.path().join("src/main.rs");
        std::fs::create_dir_all(p.parent().unwrap())?;
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname='craft_lsp_probe'\nversion='0.1.0'\nedition='2024'\n",
        )?;
        std::fs::write(&p, "fn main() {}")?;
        let mut s = Server::start(dir.path())?;
        s.sync(HashMap::from([(uri(&p), "fn main() {}".into())]))?;
        let body = "fn greeting() {}\nfn main() { greeting(); }";
        s.sync(HashMap::from([(uri(&p), body.into())]))?;
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(100));
            if let Ok(r) = s.query(
                Query::Definition,
                &p,
                body.rfind("greeting").unwrap() + 2,
                || false,
            ) && r[0]["range"]["start"]["line"] == 0
            {
                assert_eq!(r[0]["uri"], uri(&p));
                return Ok(());
            }
        }
        anyhow::bail!("rust-analyzer did not resolve the unsaved definition")
    }
}
