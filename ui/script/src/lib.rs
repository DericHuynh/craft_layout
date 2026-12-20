//! Typed scripts for craft_ui apps (`docs/history/STYLING.md` §4.10): drive a running
//! app from another process and read what it shows as the app's own
//! messages, so script code and app code share lookups such as
//! `fn new_issue_button(tree: &Semantic<AppMessage>)`.
//!
//! The app runs in the identity locale, where every message's text is its
//! key (`⟦KitMessage::Close⟧`); the script decodes the accessibility tree
//! with `M::decode` into the same [`Semantic<M>`] a Rust test gets from
//! `Harness::semantics::<M>()`.
//!
//! Two transports speak one protocol (`craft_ui::remote`, JSON-RPC 2.0):
//!
//! - [`Desktop`]: the desktop runner's socket (`--script 127.0.0.1:7878
//!   --locale identity`), or [`headless::serve`] for a windowless app;
//! - [`Cdp`]: the web build in Chromium over the DevTools protocol, opened
//!   with `?locale=identity`.
//!
//! ```no_run
//! use craft_ui::a11y::Role;
//! use craft_ui::strings::KitMessage;
//! use craft_ui_script::{Desktop, Script};
//!
//! let mut script = Script::<KitMessage, _>::new(Desktop::connect("127.0.0.1:7878")?);
//! let tree = script.tree()?;
//! if let Some(close) = tree.root.find(|node| node.role == Role::Button && node.label.message() == Some(&KitMessage::Close)) {
//!     script.click(&tree, close)?;
//! }
//! # Ok::<(), craft_ui_script::Error>(())
//! ```

use craft_ui::a11y::{Label, MessageKey, Orientation, Role, Semantic, States};
use craft_ui::name::Message;
use craft_ui::view::Bounds;
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::marker::PhantomData;
use std::net::TcpStream;

pub mod headless;

/// What went wrong talking to the app.
#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    /// The app answered `error: …`, or something unreadable.
    App(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(error) => write!(f, "{error}"),
            Error::App(error) => f.write_str(error),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::Io(error)
    }
}

/// A way to reach a running app: one JSON-RPC message out (a line), its
/// response back.
pub trait Transport {
    fn request(&mut self, line: &str) -> Result<String, Error>;
}

/// The desktop runner (or [`headless::serve`]) over its socket.
pub struct Desktop {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Desktop {
    pub fn connect(address: impl std::net::ToSocketAddrs) -> Result<Self, Error> {
        let stream = TcpStream::connect(address)?;
        Ok(Desktop { reader: BufReader::new(stream.try_clone()?), writer: stream })
    }
}

impl Transport for Desktop {
    fn request(&mut self, line: &str) -> Result<String, Error> {
        writeln!(self.writer, "{line}")?;
        let mut response = String::new();
        if self.reader.read_line(&mut response)? == 0 {
            return Err(Error::App("the app closed the connection".into()));
        }
        Ok(response.trim_end_matches(['\r', '\n']).into())
    }
}

/// The web build in a browser over the Chrome DevTools Protocol: each
/// request is `window.craftScript(line)` evaluated in the page.
pub struct Cdp {
    socket: tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>,
    next: u64,
}

impl Cdp {
    /// Attach to the page target at `ws_url` (from `http://HOST:PORT/json`).
    pub fn connect(ws_url: &str) -> Result<Self, Error> {
        let (socket, _) = tungstenite::connect(ws_url).map_err(|e| Error::App(format!("{ws_url}: {e}")))?;
        Ok(Cdp { socket, next: 1 })
    }

    /// The first page target of the browser whose DevTools listen on
    /// `host:port`.
    pub fn first_page(host: &str, port: u16) -> Result<Self, Error> {
        let mut stream = TcpStream::connect((host, port))?;
        stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
        write!(stream, "GET /json/list HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n\r\n")?;
        // DevTools may keep the connection open: read the headers, then
        // exactly the body they announce.
        let mut reader = BufReader::new(stream);
        let mut length = None;
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header)? == 0 {
                break;
            }
            let header = header.trim_end();
            if header.is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':') {
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse::<usize>().ok();
                }
            }
        }
        let mut bytes = vec![0u8; length.ok_or_else(|| Error::App("DevTools sent no Content-Length".into()))?];
        std::io::Read::read_exact(&mut reader, &mut bytes)?;
        let body = String::from_utf8_lossy(&bytes).into_owned();
        let json = body.as_str();
        let targets: serde_json::Value = serde_json::from_str(json).map_err(|e| Error::App(format!("DevTools targets: {e}")))?;
        let url = targets
            .as_array()
            .and_then(|targets| targets.iter().find(|target| target["type"] == "page"))
            .and_then(|target| target["webSocketDebuggerUrl"].as_str())
            .ok_or_else(|| Error::App("no page target".into()))?;
        Cdp::connect(url)
    }

    /// Evaluate `expression` in the page; its value.
    pub fn evaluate(&mut self, expression: &str) -> Result<serde_json::Value, Error> {
        let id = self.next;
        self.next += 1;
        let call = serde_json::json!({ "id": id, "method": "Runtime.evaluate", "params": { "expression": expression, "returnByValue": true, "awaitPromise": true } });
        self.socket.send(tungstenite::Message::text(call.to_string())).map_err(|e| Error::App(e.to_string()))?;
        loop {
            let message = self.socket.read().map_err(|e| Error::App(e.to_string()))?;
            let Ok(text) = message.to_text() else { continue };
            let Ok(reply) = serde_json::from_str::<serde_json::Value>(text) else { continue };
            if reply["id"] != id {
                continue;
            }
            if let Some(exception) = reply["result"].get("exceptionDetails") {
                return Err(Error::App(format!("in the page: {exception}")));
            }
            return Ok(reply["result"]["result"]["value"].clone());
        }
    }
}

impl Transport for Cdp {
    fn request(&mut self, line: &str) -> Result<String, Error> {
        let expression = format!("window.craftScript({})", serde_json::Value::String(line.into()));
        match self.evaluate(&expression)? {
            serde_json::Value::String(response) => Ok(response),
            other => Err(Error::App(format!("craftScript answered {other}"))),
        }
    }
}

/// The accessibility tree as the script sees it: the typed tree, and where
/// each node is drawn (scripts click at points).
pub struct Tree<M> {
    pub root: Semantic<M>,
    /// Bounds in the root's walk order.
    bounds: Vec<Bounds>,
}

impl<M> Tree<M> {
    /// Where `node` (a node of this tree) is drawn.
    pub fn bounds(&self, node: &Semantic<M>) -> Option<Bounds> {
        let at = self.root.walk().position(|candidate| std::ptr::eq(candidate, node))?;
        self.bounds.get(at).copied()
    }
}

/// A script over one transport, reading labels as `M`'s messages.
pub struct Script<M, T> {
    transport: T,
    next: u64,
    _messages: PhantomData<fn() -> M>,
}

impl<M: Message, T: Transport> Script<M, T> {
    pub fn new(transport: T) -> Self {
        Script { transport, next: 1, _messages: PhantomData }
    }

    /// Call `method` of the script protocol (`craft_ui::remote`) with
    /// `params`: its result, or the app's error.
    pub fn call(&mut self, method: &str, params: serde_json::Value) -> Result<serde_json::Value, Error> {
        let id = self.next;
        self.next += 1;
        let request = serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let response = self.transport.request(&request.to_string())?;
        let mut reply: serde_json::Value = serde_json::from_str(&response).map_err(|e| Error::App(format!("{method}: {e}: {response}")))?;
        if reply["id"] != id {
            return Err(Error::App(format!("{method}: the answer is to another request: {response}")));
        }
        match reply.get_mut("error") {
            Some(error) => Err(Error::App(error["message"].as_str().unwrap_or("an error").to_string())),
            None => Ok(reply["result"].take()),
        }
    }

    /// Do an input, in its text form (`click:#Page::Tasks`, `key:Tab`).
    pub fn input(&mut self, form: &str) -> Result<(), Error> {
        self.call("input", serde_json::json!({ "input": form })).map(drop)
    }

    /// The tree as Playwright's ARIA snapshot YAML.
    pub fn aria_snapshot(&mut self) -> Result<String, Error> {
        match self.call("aria", serde_json::json!({}))? {
            serde_json::Value::String(yaml) => Ok(yaml),
            other => Err(Error::App(format!("aria answered {other}"))),
        }
    }

    /// Whether the tree matches an ARIA snapshot template, as Playwright's
    /// `toMatchAriaSnapshot` matches; the error holds the snapshot.
    pub fn match_aria(&mut self, template: &str) -> Result<(), Error> {
        self.call("aria.match", serde_json::json!({ "template": template })).map(drop)
    }

    /// Click the middle of `node`.
    pub fn click(&mut self, tree: &Tree<M>, node: &Semantic<M>) -> Result<(), Error> {
        let b = tree.bounds(node).ok_or_else(|| Error::App("the node is not in this tree".into()))?;
        self.input(&format!("click:{},{}", b.x + b.width / 2.0, b.y + b.height / 2.0))
    }

    /// The tree now.
    pub fn tree(&mut self) -> Result<Tree<M>, Error> {
        let json = self.call("semantics", serde_json::json!({}))?;
        parse_tree(&json.to_string())
    }
}

/// A label from a name shown in the identity locale: a key decodes as `M`,
/// or is `Unknown`; other text is a literal.
fn label<M: Message>(name: &str) -> Label<M> {
    match craft_ui::strings::identity_key(name) {
        Some(key) => match M::decode(key) {
            Some(message) => Label::Message(message),
            None => Label::Unknown(MessageKey(key.into())),
        },
        None if name.is_empty() => Label::None,
        None => Label::Text(name.into()),
    }
}

/// The typed tree from the protocol's `semantics` JSON.
pub fn parse_tree<M: Message>(json: &str) -> Result<Tree<M>, Error> {
    let nodes: Vec<serde_json::Value> = serde_json::from_str(json).map_err(|e| Error::App(format!("semantics: {e}")))?;
    // The wire format names the target on its owner. States marks the target itself.
    let active = nodes.iter().filter_map(|node| node["activeDescendant"].as_u64()).collect::<HashSet<_>>();
    fn build<M: Message>(nodes: &[serde_json::Value], active: &HashSet<u64>, parent: Option<u64>, bounds: &mut Vec<(u64, Bounds)>) -> Vec<Semantic<M>> {
        nodes
            .iter()
            .filter(|node| node["parent"].as_u64() == parent)
            .map(|node| {
                let id = node["id"].as_u64().unwrap_or(0);
                let f = |key: &str| node[key].as_f64().unwrap_or(0.0) as f32;
                bounds.push((id, Bounds { x: f("x"), y: f("y"), width: f("w"), height: f("h") }));
                let text = |key: &str| node[key].as_str().map(String::from);
                let flag = |key: &str| node[key].as_bool();
                let index = |key: &str| node[key].as_u64().and_then(|v| usize::try_from(v).ok());
                let value = node["value"].as_array().and_then(|v| Some([v.first()?.as_f64()? as f32, v.get(1)?.as_f64()? as f32, v.get(2)?.as_f64()? as f32]));
                Semantic {
                    id: None,
                    role: Role::from_aria(node["role"].as_str().unwrap_or(""), node["level"].as_u64().unwrap_or(0) as u8).unwrap_or(Role::Group),
                    label: label(node["name"].as_str().unwrap_or("")),
                    states: States {
                        focusable: flag("focusable").unwrap_or(false),
                        focused: flag("focused").unwrap_or(false),
                        checked: flag("checked"),
                        mixed: node["checked"] == "mixed",
                        selected: flag("selected"),
                        expanded: flag("expanded"),
                        disabled: flag("disabled").unwrap_or(false),
                        invalid: flag("invalid").unwrap_or(false),
                        read_only: flag("readOnly").unwrap_or(false),
                        required: flag("required").unwrap_or(false),
                        multiline: flag("multiline").unwrap_or(false),
                        value,
                        value_step: node["valueStep"].as_f64().map(|step| step as f32),
                        value_text: text("valueText"),
                        orientation: match node["orientation"].as_str() {
                            Some("horizontal") => Some(Orientation::Horizontal),
                            Some("vertical") => Some(Orientation::Vertical),
                            _ => None,
                        },
                        level: index("level"),
                        set_position: index("posInSet").zip(index("setSize")),
                        active_descendant: active.contains(&id),
                        description: text("description"),
                        href: text("href"),
                    },
                    children: build(nodes, active, Some(id), bounds),
                }
            })
            .collect()
    }
    let mut bounds = Vec::new();
    let children = build::<M>(&nodes, &active, None, &mut bounds);
    let root = Semantic { id: None, role: Role::Group, label: Label::None, states: States::default(), children };
    // Bounds in walk order: the root (none), then its nodes in reading order.
    let by_id: std::collections::HashMap<u64, Bounds> = bounds.into_iter().collect();
    let order = walk_ids(&nodes);
    let mut ordered = vec![Bounds { x: 0.0, y: 0.0, width: 0.0, height: 0.0 }];
    ordered.extend(order.into_iter().map(|id| by_id[&id]));
    Ok(Tree { root, bounds: ordered })
}

/// Node ids in the same order `Semantic::walk` visits the built tree.
fn walk_ids(nodes: &[serde_json::Value]) -> Vec<u64> {
    let children = |parent: Option<u64>| nodes.iter().filter(move |node| node["parent"].as_u64() == parent).filter_map(|node| node["id"].as_u64()).collect::<Vec<_>>();
    let mut out = Vec::new();
    let mut stack: Vec<u64> = children(None).into_iter().rev().collect();
    while let Some(id) = stack.pop() {
        out.push(id);
        stack.extend(children(Some(id)).into_iter().rev());
    }
    out
}
