//! A panic in a rule names the rules it unwound through (`trace.rs`), and
//! a stop (an async cell read before it answered) names none. Each case
//! runs in a child process, whose stderr the test reads.

use std::future::Future;
use std::pin::Pin;
use std::process::Command;
use std::task::{Context, Poll};

/// A future that never answers.
struct Never;
impl Future for Never {
    type Output = u64;
    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<u64> { Poll::Pending }
}

fn rule_panics() {
    craft_planes::root(|cx| {
        let x = cx.input(1u64);
        let inner = cx.derive(move |cx| if cx[x] == 2 { panic!("the inner rule failed") } else { cx[x] });
        let outer = cx.derive(move |cx| cx[inner] + 1);
        assert_eq!(cx[outer], 2);
        cx[x] = 2;
        let _ = cx[outer];
    });
}

fn effect_panics() {
    craft_planes::root(|cx| {
        let x = cx.input(1u64);
        cx.effect(move |cx| cx[x], |_, v| if v == 2 { panic!("the effect failed") });
        cx.flush();
        cx[x] = 2;
        cx.flush();
    });
}

fn stops_quietly() {
    craft_planes::root(|cx| {
        let a = cx.derive(|_| Never);
        let d = cx.derive(move |cx| cx[a] + 1);
        assert_eq!(cx.try_read(|cx| cx[d]), None);
        // A panic after the stop, outside every rule: nothing to name.
        panic!("after the stop");
    });
}

/// Runs `case` in a child process: its stderr.
fn stderr_of(case: &str) -> String {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env("TRACE_CASE", case)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The child: runs the case `TRACE_CASE` names (nothing without one).
#[test]
fn child() {
    match std::env::var("TRACE_CASE").as_deref() {
        Ok("rule") => rule_panics(),
        Ok("effect") => effect_panics(),
        Ok("stop") => stops_quietly(),
        _ => {}
    }
}

#[test]
fn a_panic_in_a_rule_names_the_rules_it_unwound_through() {
    let err = stderr_of("rule");
    assert!(err.contains("the inner rule failed"), "{err}");
    let through: Vec<_> = err.lines().filter(|l| l.starts_with("craft_planes: unwound through")).collect();
    // First as the outer rule's sources are looked at. Then the outer rule
    // runs, to meet the panic itself (it may catch it).
    let rule = "craft_planes: unwound through the rule made in trace::rule_panics::{{closure}}::{{closure}}";
    assert_eq!(through, [rule; 3], "{err}");
}

#[test]
fn a_panic_in_an_effect_names_it() {
    let err = stderr_of("effect");
    assert!(err.contains("the effect failed"), "{err}");
    assert!(err.lines().any(|l| l == "craft_planes: unwound through the effect made in trace::effect_panics::{{closure}}::{{closure}}"), "{err}");
}

#[test]
fn a_stop_names_nothing() {
    let err = stderr_of("stop");
    assert!(err.contains("after the stop"), "{err}");
    assert!(!err.contains("unwound through"), "{err}");
}
