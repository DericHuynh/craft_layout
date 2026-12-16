//! The script protocol: what a tool says to a running app, as JSON-RPC 2.0,
//! one message per line, the same over the desktop runner's socket and the
//! web host's `craft_script` export (which a script reaches over CDP or
//! WebDriver BiDi).
//!
//! Methods, each answering `result` or an `error`:
//!
//! - `ping`: `"pong"`;
//! - `semantics`: the accessibility tree (`a11y::to_json`, each element's id
//!   in `key`);
//! - `aria`: the tree as an ARIA snapshot, its YAML (`a11y::aria`);
//! - `aria.match` `{template}`: whether the tree matches an ARIA snapshot
//!   template, as Playwright's `toMatchAriaSnapshot` matches; a mismatch is
//!   an error whose message holds the snapshot;
//! - `audit`: the accessibility audit (`a11y::audit`) as a SARIF 2.1.0 log;
//! - `input` `{input}`: an [`Input`](crate::input::Input) in its text form
//!   (`click:120,40`, `key:shift-Tab`, `type:Hello`);
//! - `locale` `{locale}`: switch the tool locale, `identity`, `pseudo`,
//!   `pseudo-rtl` or `translated` (text already shown keeps its text; set
//!   it before the app mounts).
//! - `tests.list`: the app's test scripts (`script::catalog`), each
//!   `{suite, name, steps}`;
//! - `tests.run` `{suite?, name?}`: plays the scripts that match (all if
//!   neither is given) live, one after another, as a person would watch
//!   them; answers how many started;
//! - `tests.results`: the last run as a CTRF report (`pending` for scripts
//!   still to run), with `running` and `paused` beside it;
//! - `tests.control` `{action}`: `pause` the run before its next step,
//!   `step` it a step on, `resume` it or `stop` it; answers `{running,
//!   paused}`.
//!
//! Params are an object or an array in that order. A batch (an array of
//! requests) is answered with an array; a notification (no `id`) is not
//! answered.
//!
//! The same endpoint is a Model Context Protocol server: `initialize`,
//! `tools/list` and `tools/call` answer as MCP says, each method above a
//! tool, so an agent reaches the app through any stdio bridge to the
//! socket or the page.
//!
//! A script runs the app in the identity locale, so labels are message keys
//! (`⟦KitMessage::Close⟧`) it decodes into the app's message type.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::app::Harness;
use crate::json::Value;

/// JSON-RPC's error codes.
pub mod code {
    /// The message is not JSON.
    pub const PARSE: i32 = -32700;
    /// The JSON is not a request.
    pub const INVALID_REQUEST: i32 = -32600;
    /// No such method.
    pub const METHOD_NOT_FOUND: i32 = -32601;
    /// The params are not what the method takes.
    pub const INVALID_PARAMS: i32 = -32602;
    /// The method ran and failed: an input found no target, a tree did not
    /// match.
    pub const FAILED: i32 = -32000;
}

/// The MCP protocol versions this answers, newest last.
const MCP_VERSIONS: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];

/// The response to one message (a line): a JSON-RPC response, an array of
/// them for a batch, or nothing for a notification.
pub fn respond(harness: &mut Harness, message: &str) -> String {
    let message = message.trim_end_matches(['\r', '\n']);
    let reply = match crate::json::parse(message) {
        Err(why) => Some(error(Value::Null, code::PARSE, &why)),
        Ok(Value::Array(batch)) if batch.is_empty() => Some(error(Value::Null, code::INVALID_REQUEST, "an empty batch")),
        Ok(Value::Array(batch)) => {
            let replies: Vec<Value> = batch.iter().filter_map(|request| one(harness, request)).collect();
            (!replies.is_empty()).then_some(Value::Array(replies))
        }
        Ok(request) => one(harness, &request),
    };
    reply.map(|r| r.to_json()).unwrap_or_default()
}

/// A request as one line of JSON: `method` with `params`, numbered `id`.
pub fn request(id: u64, method: &str, params: Value) -> String {
    Value::object([("jsonrpc", Value::str("2.0")), ("id", Value::Number(id as f64)), ("method", Value::str(method)), ("params", params)]).to_json()
}

fn error(id: Value, code: i32, message: &str) -> Value {
    let error = Value::object([("code", Value::Number(f64::from(code))), ("message", Value::str(message))]);
    Value::object([("jsonrpc", Value::str("2.0")), ("id", id), ("error", error)])
}

fn one(harness: &mut Harness, request: &Value) -> Option<Value> {
    let id = request.get("id").cloned();
    let valid_id = matches!(id, None | Some(Value::Null | Value::Number(_) | Value::String(_)));
    let (Some("2.0"), Some(method), true) = (request.get("jsonrpc").and_then(Value::as_str), request.get("method").and_then(Value::as_str), valid_id) else {
        return Some(error(id.unwrap_or(Value::Null), code::INVALID_REQUEST, "a request has jsonrpc \"2.0\", a method, and a number or string id"));
    };
    let params = request.get("params").cloned().unwrap_or(Value::Object(Vec::new()));
    let outcome = call(harness, method, &params);
    // A notification is not answered.
    let id = id?;
    Some(match outcome {
        Ok(result) => Value::object([("jsonrpc", Value::str("2.0")), ("id", id), ("result", result)]),
        Err((code, message)) => error(id, code, &message),
    })
}

type Outcome = Result<Value, (i32, String)>;

/// The string param `name`, by name or at `position`.
fn param<'p>(params: &'p Value, name: &str, position: usize) -> Result<&'p str, (i32, String)> {
    optional(params, name, position).ok_or_else(|| (code::INVALID_PARAMS, alloc::format!("`{name}` (a string) is missing")))
}

/// The string param `name` if given.
fn optional<'p>(params: &'p Value, name: &str, position: usize) -> Option<&'p str> {
    let value = match params {
        Value::Array(items) => items.get(position),
        object => object.get(name),
    };
    value.and_then(Value::as_str)
}

fn call(harness: &mut Harness, method: &str, params: &Value) -> Outcome {
    match method {
        "ping" => Ok(Value::str("pong")),
        "semantics" => Ok(Value::Raw(crate::a11y::to_json(&harness.accessibility()))),
        "aria" => Ok(Value::str(harness.aria_snapshot())),
        "aria.match" => {
            let template = param(params, "template", 0)?;
            crate::a11y::aria::matches(&harness.accessibility(), template).map(|()| Value::Bool(true)).map_err(|why| (code::FAILED, why))
        }
        "audit" => Ok(Value::Raw(crate::a11y::audit::to_sarif(&harness.audit(), "app"))),
        "input" => {
            let input = crate::input::Input::parse(param(params, "input", 0)?).map_err(|e| (code::INVALID_PARAMS, alloc::format!("{e}")))?;
            crate::input::Host::send(harness, input).map(|()| Value::Null).map_err(|e| (code::FAILED, alloc::format!("{e}")))
        }
        "locale" => {
            let name = param(params, "locale", 0)?;
            let locale = parse_locale(name).ok_or_else(|| (code::INVALID_PARAMS, alloc::format!("unknown locale {name:?}")))?;
            crate::env::set(crate::env::Locale, locale);
            Ok(Value::Null)
        }
        "tests.list" => Ok(Value::Array(crate::script::scripts().iter().map(|s| Value::object([
            ("suite", Value::str(s.suite)),
            ("name", Value::str(s.name)),
            ("steps", Value::Array(s.steps.iter().map(|step| Value::str(step.say)).collect())),
        ])).collect())),
        "tests.run" => {
            let (suite, name) = (optional(params, "suite", 0), optional(params, "name", 1));
            let chosen: Vec<_> = crate::script::scripts().into_iter()
                .filter(|s| suite.is_none_or(|x| s.suite == x) && name.is_none_or(|x| s.name == x))
                .collect();
            if chosen.is_empty() { return Err((code::INVALID_PARAMS, String::from("no test matches"))); }
            let started = chosen.len();
            crate::script::play_all(chosen);
            Ok(Value::object([("started", Value::Number(started as f64))]))
        }
        "tests.control" => {
            match param(params, "action", 0)? {
                "pause" => crate::script::pause(),
                "resume" => crate::script::resume(),
                "step" => crate::script::step(),
                "stop" => crate::script::stop(),
                other => return Err((code::INVALID_PARAMS, alloc::format!("no action {other:?}: pause, resume, step or stop"))),
            }
            Ok(Value::object([("running", Value::Bool(crate::script::running())), ("paused", Value::Bool(crate::script::paused()))]))
        }
        "tests.results" => Ok(Value::object([
            ("running", Value::Bool(crate::script::running())),
            ("paused", Value::Bool(crate::script::paused())),
            ("report", Value::Raw(crate::script::results_ctrf(&crate::script::results()))),
        ])),
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str);
            let version = asked.filter(|v| MCP_VERSIONS.contains(v)).unwrap_or(MCP_VERSIONS[MCP_VERSIONS.len() - 1]);
            Ok(Value::object([
                ("protocolVersion", Value::str(version)),
                ("capabilities", Value::object([("tools", Value::Object(Vec::new()))])),
                ("serverInfo", Value::object([("name", Value::str("craft_ui")), ("version", Value::str(env!("CARGO_PKG_VERSION")))])),
                ("instructions", Value::str(INSTRUCTIONS)),
            ]))
        }
        "notifications/initialized" | "notifications/cancelled" => Ok(Value::Null),
        "tools/list" => Ok(Value::object([("tools", Value::Array(TOOLS.iter().map(Tool::describe).collect()))])),
        "tools/call" => {
            let name = param(params, "name", 0)?;
            let tool = TOOLS.iter().find(|t| t.name == name).ok_or_else(|| (code::INVALID_PARAMS, alloc::format!("no tool {name:?}")))?;
            let arguments = params.get("arguments").cloned().unwrap_or(Value::Object(Vec::new()));
            // A tool that ran and failed is a result the agent reads, not a
            // protocol error.
            let (text, failed) = match call(harness, tool.method, &arguments) {
                Ok(Value::String(s)) => (s, false),
                Ok(Value::Null) => (String::from("done"), false),
                Ok(value) => (value.to_json(), false),
                Err((_, message)) => (message, true),
            };
            let content = Value::Array(vec![Value::object([("type", Value::str("text")), ("text", Value::String(text))])]);
            Ok(Value::object([("content", content), ("isError", Value::Bool(failed))]))
        }
        _ => Err((code::METHOD_NOT_FOUND, alloc::format!("no method {method:?}"))),
    }
}

const INSTRUCTIONS: &str = "A craft_ui app. Read the screen with aria_snapshot (the accessibility tree as Playwright's ARIA \
snapshot YAML); act with input (click:<text or #id>, key:<key>, type:<text>, scroll:<target>:<dy>); check with aria_match and audit; \
run the app's own tests with tests_list, tests_run and tests_results, pausing or stepping them with tests_control.";

/// A method offered as an MCP tool.
struct Tool {
    name: &'static str,
    method: &'static str,
    description: &'static str,
    /// The string arguments it takes, each with what it is.
    arguments: &'static [(&'static str, &'static str)],
    /// Those it may take.
    optional: &'static [(&'static str, &'static str)],
}

impl Tool {
    fn describe(&self) -> Value {
        let properties = Value::Object(
            self.arguments.iter().chain(self.optional).map(|(name, about)| (String::from(*name), Value::object([("type", Value::str("string")), ("description", Value::str(*about))]))).collect(),
        );
        let required = Value::Array(self.arguments.iter().map(|(name, _)| Value::str(*name)).collect());
        let schema = Value::object([("type", Value::str("object")), ("properties", properties), ("required", required)]);
        Value::object([("name", Value::str(self.name)), ("description", Value::str(self.description)), ("inputSchema", schema)])
    }
}

const TOOLS: &[Tool] = &[
    Tool {
        name: "aria_snapshot",
        method: "aria",
        description: "The app's accessibility tree as Playwright ARIA snapshot YAML: roles, names, states, text.",
        arguments: &[],
        optional: &[],
    },
    Tool {
        name: "aria_match",
        method: "aria.match",
        description: "Check the tree against an ARIA snapshot template (partial, in order, as Playwright's toMatchAriaSnapshot).",
        arguments: &[("template", "ARIA snapshot YAML, for example `- button \"Save\"`")],
        optional: &[],
    },
    Tool {
        name: "input",
        method: "input",
        description: "Do one input: click:<text or #id>, click:<x>,<y>, key:<key, e.g. shift-Tab>, type:<text>, scroll:<target>:<dy>.",
        arguments: &[("input", "the input in its text form")],
        optional: &[],
    },
    Tool {
        name: "audit",
        method: "audit",
        description: "Accessibility audit (unnamed controls, focus order, WCAG AA contrast) as a SARIF 2.1.0 log.",
        arguments: &[],
        optional: &[],
    },
    Tool {
        name: "semantics",
        method: "semantics",
        description: "The accessibility tree as JSON: every node with its id, role, name, bounds and states.",
        arguments: &[],
        optional: &[],
    },
    Tool {
        name: "tests_list",
        method: "tests.list",
        description: "The app's test scripts: each one's suite, name and steps.",
        arguments: &[],
        optional: &[],
    },
    Tool {
        name: "tests_run",
        method: "tests.run",
        description: "Play test scripts live in the app, one after another (all, a suite's, or one). Read how they went with tests_results.",
        arguments: &[],
        optional: &[("suite", "only this suite's scripts"), ("name", "only the script with this name")],
    },
    Tool {
        name: "tests_results",
        method: "tests.results",
        description: "The last test run as a CTRF report, and whether it is still running or paused.",
        arguments: &[],
        optional: &[],
    },
    Tool {
        name: "tests_control",
        method: "tests.control",
        description: "Pause the test run before its next step, do one step, resume it, or stop it.",
        arguments: &[("action", "pause, step, resume or stop")],
        optional: &[],
    },
];

/// A tool locale by name: `identity`, `pseudo`, `pseudo-rtl` or `translated`.
pub fn parse_locale(name: &str) -> Option<crate::strings::Locale> {
    use crate::strings::Locale;
    match name.trim() {
        "identity" => Some(Locale::Identity),
        "pseudo" => Some(Locale::Pseudo),
        "pseudo-rtl" => Some(Locale::PseudoRtl),
        "translated" => Some(Locale::Translated),
        _ => None,
    }
}
