//! The script protocol (`craft_ui::remote`): JSON-RPC 2.0, and the same
//! endpoint as a Model Context Protocol server.

use craft_ui::app::Harness;
use craft_ui::json::{self, Value};
use craft_ui::prelude::*;
use craft_ui::remote::{code, respond};
use craft_ui::rx;

fn app() -> Harness {
    Harness::rx(300.0, 200.0, |cx| {
        let count = cx.input(0);
        column()
            .child(rx::button().w_16().h_8().on(Click, move |cx, _| cx[count] += 1).child(Text::untranslated("Add")))
            .child(text(move |cx| Text::data(format!("count {}", cx[count]))))
            .into()
    })
}

fn reply(app: &mut Harness, message: &str) -> Value {
    json::parse(&respond(app, message)).unwrap_or_else(|e| panic!("{e}"))
}

fn error_code(v: &Value) -> Option<f64> {
    match v.get("error").and_then(|e| e.get("code")) {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    }
}

#[test]
fn methods_answer_as_json_rpc() {
    let mut app = app();
    let r = reply(&mut app, r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#);
    assert_eq!(r.get("id"), Some(&Value::Number(7.0)));
    assert_eq!(r.get("result").and_then(Value::as_str), Some("pong"));
    // Params by name or by position.
    reply(&mut app, r#"{"jsonrpc":"2.0","id":"a","method":"input","params":{"input":"click:Add"}}"#);
    reply(&mut app, r#"{"jsonrpc":"2.0","id":"b","method":"input","params":["click:Add"]}"#);
    let r = reply(&mut app, r#"{"jsonrpc":"2.0","id":1,"method":"aria"}"#);
    assert_eq!(r.get("result").and_then(Value::as_str), Some("- button \"Add\"\n- text: count 2"));
    let r = reply(&mut app, r#"{"jsonrpc":"2.0","id":1,"method":"aria.match","params":{"template":"- text: count 2"}}"#);
    assert_eq!(r.get("result"), Some(&Value::Bool(true)));
    let r = reply(&mut app, r#"{"jsonrpc":"2.0","id":1,"method":"aria.match","params":{"template":"- text: count 3"}}"#);
    assert_eq!(error_code(&r), Some(f64::from(code::FAILED)));
    // The tree and the audit are JSON values, not strings holding JSON.
    let r = reply(&mut app, r#"{"jsonrpc":"2.0","id":1,"method":"semantics"}"#);
    assert!(matches!(r.get("result"), Some(Value::Array(nodes)) if nodes.len() == 2));
    let r = reply(&mut app, r#"{"jsonrpc":"2.0","id":1,"method":"audit"}"#);
    assert_eq!(r.get("result").and_then(|s| s.get("version")).and_then(Value::as_str), Some("2.1.0"));
}

#[test]
fn errors_batches_and_notifications() {
    let mut app = app();
    assert_eq!(error_code(&reply(&mut app, "{not json")), Some(f64::from(code::PARSE)));
    assert_eq!(error_code(&reply(&mut app, r#"{"id":1,"method":"ping"}"#)), Some(f64::from(code::INVALID_REQUEST)));
    assert_eq!(error_code(&reply(&mut app, r#"{"jsonrpc":"2.0","id":1,"method":"fly"}"#)), Some(f64::from(code::METHOD_NOT_FOUND)));
    assert_eq!(error_code(&reply(&mut app, r#"{"jsonrpc":"2.0","id":1,"method":"input"}"#)), Some(f64::from(code::INVALID_PARAMS)));
    assert_eq!(error_code(&reply(&mut app, r#"{"jsonrpc":"2.0","id":1,"method":"input","params":{"input":"click:Nowhere"}}"#)), Some(f64::from(code::FAILED)));
    // A notification runs and is not answered.
    assert_eq!(respond(&mut app, r#"{"jsonrpc":"2.0","method":"input","params":{"input":"click:Add"}}"#), "");
    let batch = reply(&mut app, r#"[{"jsonrpc":"2.0","id":1,"method":"ping"},{"jsonrpc":"2.0","method":"ping"},{"jsonrpc":"2.0","id":2,"method":"aria"}]"#);
    let Value::Array(replies) = batch else { panic!("a batch is answered with an array") };
    assert_eq!(replies.len(), 2, "the notification in it is not answered");
    assert_eq!(replies[1].get("result").and_then(Value::as_str), Some("- button \"Add\"\n- text: count 1"));
    assert_eq!(respond(&mut app, r#"[{"jsonrpc":"2.0","method":"ping"}]"#), "", "a batch of notifications has no answer");
}

#[test]
fn the_endpoint_is_an_mcp_server() {
    let mut app = app();
    let init = reply(&mut app, r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#);
    let result = init.get("result").unwrap();
    assert_eq!(result.get("protocolVersion").and_then(Value::as_str), Some("2025-06-18"));
    assert!(result.get("capabilities").and_then(|c| c.get("tools")).is_some());
    assert_eq!(respond(&mut app, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#), "");
    let list = reply(&mut app, r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    let Some(Value::Array(tools)) = list.get("result").and_then(|r| r.get("tools")) else { panic!("tools") };
    let names: Vec<&str> = tools.iter().filter_map(|t| t.get("name").and_then(Value::as_str)).collect();
    assert_eq!(names, ["aria_snapshot", "aria_match", "input", "audit", "semantics", "tests_list", "tests_run", "tests_results", "tests_control"]);
    assert!(tools.iter().all(|t| t.get("inputSchema").and_then(|s| s.get("type")).and_then(Value::as_str) == Some("object")));
    let call = |app: &mut Harness, name: &str, arguments: &str| {
        let r = reply(app, &format!(r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"{name}","arguments":{arguments}}}}}"#));
        let result = r.get("result").unwrap_or_else(|| panic!("{r:?}")).clone();
        let text = match result.get("content") {
            Some(Value::Array(c)) => c[0].get("text").and_then(Value::as_str).unwrap().to_string(),
            _ => panic!("content"),
        };
        (text, result.get("isError") == Some(&Value::Bool(true)))
    };
    assert_eq!(call(&mut app, "input", r#"{"input":"click:Add"}"#), ("done".to_string(), false));
    assert_eq!(call(&mut app, "aria_snapshot", "{}"), ("- button \"Add\"\n- text: count 1".to_string(), false));
    // A tool that fails is a result the agent reads.
    let (text, failed) = call(&mut app, "aria_match", r#"{"template":"- button \"Remove\""}"#);
    assert!(failed && text.contains("- button \"Add\""), "{text}");
}

/// An app's own tests over the protocol: listed, run live (one suite, or
/// one by name), and reported as CTRF with what is still running.
#[test]
fn the_apps_tests_are_listed_run_and_reported() {
    use craft_ui::script::{self, Check, Script, Step};
    fn scripts() -> Vec<Script> {
        vec![
            Script::new("adds", vec![Step::new("click:Add", "Press Add").check(Check::shows("count 1"))]).in_suite("counter"),
            Script::new("wrong", vec![Step::new("click:Add", "Press Add").check(Check::shows("count 9"))]).in_suite("counter"),
            Script::new("other", vec![Step::see("Look")]).in_suite("elsewhere"),
        ]
    }
    let mut app = app();
    script::catalog(scripts);
    let list = reply(&mut app, r#"{"jsonrpc":"2.0","id":1,"method":"tests.list"}"#);
    assert_eq!(list.get("result").map(Value::to_json).as_deref(), Some(r#"[{"suite":"counter","name":"adds","steps":["Press Add"]},{"suite":"counter","name":"wrong","steps":["Press Add"]},{"suite":"elsewhere","name":"other","steps":["Look"]}]"#));
    let run = reply(&mut app, r#"{"jsonrpc":"2.0","id":2,"method":"tests.run","params":{"suite":"counter"}}"#);
    assert_eq!(run.get("result").map(Value::to_json).as_deref(), Some(r#"{"started":2}"#));
    app.finish_run();
    let results = reply(&mut app, r#"{"jsonrpc":"2.0","id":3,"method":"tests.results"}"#);
    let result = results.get("result").unwrap();
    assert_eq!(result.get("running"), Some(&Value::Bool(false)));
    let summary = result.get("report").and_then(|r| r.get("results")).and_then(|r| r.get("summary")).unwrap();
    assert_eq!((summary.get("tests"), summary.get("passed"), summary.get("failed")), (Some(&Value::Number(2.0)), Some(&Value::Number(1.0)), Some(&Value::Number(1.0))));
    // One by name.
    reply(&mut app, r#"{"jsonrpc":"2.0","id":4,"method":"tests.run","params":{"name":"other"}}"#);
    app.finish_run();
    assert_eq!(script::results().len(), 1);
    assert_eq!(error_code(&reply(&mut app, r#"{"jsonrpc":"2.0","id":5,"method":"tests.run","params":{"suite":"none"}}"#)), Some(code::INVALID_PARAMS as f64));
    // Paused, stepped and stopped from outside.
    reply(&mut app, r#"{"jsonrpc":"2.0","id":6,"method":"tests.run","params":{"suite":"counter"}}"#);
    let paused = reply(&mut app, r#"{"jsonrpc":"2.0","id":7,"method":"tests.control","params":{"action":"pause"}}"#);
    assert_eq!(paused.get("result").map(Value::to_json).as_deref(), Some(r#"{"running":true,"paused":true}"#));
    for _ in 0..40 { app.advance(100.0); }
    assert_eq!(script::progress().map(|p| (p.paused, p.at)), Some((true, 0)), "it waits before the first step");
    reply(&mut app, r#"{"jsonrpc":"2.0","id":8,"method":"tests.control","params":["step"]}"#);
    for _ in 0..40 { app.advance(100.0); }
    // One step: the first test's only one, so it ended; the next waits.
    let ran: Vec<_> = script::results().into_iter().map(|r| r.outcome).collect();
    assert!(!matches!(ran[0], script::Outcome::Waiting | script::Outcome::Running) && script::progress().is_some_and(|p| p.paused && p.run.0 == 1), "{ran:?}");
    let stopped = reply(&mut app, r#"{"jsonrpc":"2.0","id":9,"method":"tests.control","params":{"action":"stop"}}"#);
    assert_eq!(stopped.get("result").map(Value::to_json).as_deref(), Some(r#"{"running":false,"paused":false}"#));
    assert_eq!(error_code(&reply(&mut app, r#"{"jsonrpc":"2.0","id":10,"method":"tests.control","params":{"action":"rewind"}}"#)), Some(code::INVALID_PARAMS as f64));
}
