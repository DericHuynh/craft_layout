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
    assert_eq!(names, ["aria_snapshot", "aria_match", "input", "audit", "semantics", "tests_list", "tests_run", "tests_results"]);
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

/// An app's own tests over the protocol: listed, run (a suite's, or one
/// by name), each recorded in a window of its own, and reported as CTRF
/// with their steps.
#[test]
fn the_apps_tests_are_listed_run_and_reported() {
    use craft_ui::script::{Check, Script, Step};
    use craft_ui::trace::{self, Offered};
    fn adds() { app().play(&Script::new("adds", vec![Step::new("click:Add", "Press Add").check(Check::shows("count 1"))])).ok(); }
    fn wrong() { app().play(&Script::new("wrong", vec![Step::new("click:Add", "Press Add").check(Check::shows("count 9"))])).ok(); }
    fn other() {}
    fn tests() -> Vec<Offered> {
        let at = |suite: &[&str], name: &str, test: fn()| Offered { suite: suite.iter().map(|s| s.to_string()).collect(), name: name.into(), file: None, test };
        vec![at(&["counter", "add"], "adds", adds), at(&["counter", "add"], "wrong", wrong), at(&["elsewhere"], "other", other)]
    }
    let mut app = app();
    trace::offer(tests);
    let list = reply(&mut app, r#"{"jsonrpc":"2.0","id":1,"method":"tests.list"}"#);
    assert_eq!(list.get("result").map(Value::to_json).as_deref(), Some(r#"[{"suite":"counter::add","name":"adds"},{"suite":"counter::add","name":"wrong"},{"suite":"elsewhere","name":"other"}]"#));
    let run = reply(&mut app, r#"{"jsonrpc":"2.0","id":2,"method":"tests.run","params":{"suite":"counter"}}"#);
    assert_eq!(run.get("result").map(Value::to_json).as_deref(), Some(r#"{"ran":2,"passed":1,"failed":1}"#));
    let results = reply(&mut app, r#"{"jsonrpc":"2.0","id":3,"method":"tests.results"}"#);
    let report = results.get("result").and_then(|r| r.get("report")).unwrap();
    let summary = report.get("results").and_then(|r| r.get("summary")).unwrap();
    assert_eq!((summary.get("tests"), summary.get("passed"), summary.get("failed")), (Some(&Value::Number(2.0)), Some(&Value::Number(1.0)), Some(&Value::Number(1.0))));
    let json = report.to_json();
    assert!(json.contains("\"Press Add\"") && json.contains("\"craft_ui.kind\":\"section\"") && json.contains("count 9"), "every step, in words: {json}");
    // The app's own window is as it was: each test ran in one of its own.
    assert_eq!(app.text_inks().iter().filter(|(t, _)| t == "count 0").count(), 1);
    // One by name.
    let one = reply(&mut app, r#"{"jsonrpc":"2.0","id":4,"method":"tests.run","params":{"name":"other"}}"#);
    assert_eq!(one.get("result").map(Value::to_json).as_deref(), Some(r#"{"ran":1,"passed":1,"failed":0}"#));
    assert_eq!(error_code(&reply(&mut app, r#"{"jsonrpc":"2.0","id":5,"method":"tests.run","params":{"suite":"none"}}"#)), Some(code::INVALID_PARAMS as f64));
}
