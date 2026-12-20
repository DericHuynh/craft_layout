use craft_ui::prelude::*;
use craft_ui::rx::access::{Decision, Decisions, gated_view};
use craft_ui::rx::components::Button;
use std::cell::Cell;
use std::rc::Rc;

#[test]
fn only_an_allow_mounts_protected_content_and_revocation_disposes_it() {
    let decision = HostCell::new(Decision::Pending);
    let state = decision.clone();
    let mounts = Rc::new(Cell::new(0));
    let disposals = Rc::new(Cell::new(0));
    let counts = (mounts.clone(), disposals.clone());
    let finished = Rc::new(Cell::new(0));
    let completed = finished.clone();
    let mut app = Harness::rx(320.0, 180.0, move |_| {
        column().child(gated_view(|_| 1, move |cx, _| state.get(cx), move |cx, _| {
            counts.0.set(counts.0.get() + 1);
            let disposals = counts.1.clone();
            cx.on_cleanup(move |_| disposals.set(disposals.get() + 1));
            let completed = completed.clone();
            cx.task(craft_ui::tasks::sleep(500.0), move |_, ()| completed.set(completed.get() + 1));
            column().child(Button::new(Text::untranslated("Private action")))
                .child(portal(Button::new(Text::untranslated("Private overlay")))).into()
        })).into()
    });

    for status in [Decision::Pending, Decision::Denied, Decision::Unavailable] {
        decision.set(status);
        app.advance(16.0);
        assert_eq!(mounts.get(), 0);
        assert!(!app.exists("@Private action"));
    }
    decision.set(Decision::Allowed);
    app.advance(16.0);
    assert_eq!(mounts.get(), 1);
    assert!(app.exists("@Private action") && app.exists("@Private overlay"));

    decision.set(Decision::Denied);
    app.advance(16.0);
    assert_eq!(disposals.get(), 1);
    assert!(!app.accessibility().iter().any(|node| node.name.starts_with("Private")));
    app.advance(600.0);
    assert_eq!(finished.get(), 0, "a revoked view cannot deliver a later task result");
}

#[test]
fn switching_allowed_sessions_and_resources_rebuilds_the_view() {
    let scope = HostCell::new((1, 5));
    let key = scope.clone();
    let mut app = Harness::rx(320.0, 180.0, move |_| {
        column().child(gated_view(move |cx| key.get(cx), |_, _| Decision::Allowed, |cx, (session, resource)| {
            let draft = cx.input(false);
            column().child(Button::new(Text::untranslated("Edit draft")).on_click(move |cx| cx[draft] = true))
                .child(text(move |cx| Text::data(format!("Session {session}, resource {resource}: {}", cx[draft])))).into()
        })).into()
    });

    app.click("@Edit draft");
    assert!(app.exists("Session 1, resource 5: true"));
    scope.set((2, 5));
    app.advance(16.0);
    assert!(app.exists("Session 2, resource 5: false"));
    assert!(!app.exists("Session 1, resource 5: true"));
    app.click("@Edit draft");
    scope.set((2, 6));
    app.advance(16.0);
    assert!(app.exists("Session 2, resource 6: false"));
}

#[test]
fn revocation_between_press_and_release_cancels_the_control() {
    let allowed = HostCell::new(true);
    let current = allowed.clone();
    let activations = Rc::new(Cell::new(0));
    let count = activations.clone();
    let mut app = Harness::rx(320.0, 180.0, move |_| {
        column().child(gated_view(|_| "publish", move |cx, _| {
            if current.get(cx) { Decision::Allowed } else { Decision::Denied }
        }, move |_, _| {
            let count = count.clone();
            Button::new(Text::untranslated("Publish")).on_click(move |_| count.set(count.get() + 1)).into()
        })).into()
    });

    let point = app.bounds("@Publish").center();
    app.pointer_down(point);
    allowed.set(false);
    app.advance(16.0).pointer_up(point);
    assert_eq!(activations.get(), 0);
    allowed.set(true);
    app.advance(16.0).click("@Publish");
    assert_eq!(activations.get(), 1);
}

#[test]
fn replies_cannot_override_newer_checks_revocation_or_another_store() {
    let _ = Harness::rx(320.0, 180.0, |cx| {
        let decisions = Decisions::new(cx);
        let other = Decisions::new(cx);
        assert_eq!(decisions.decision(cx, &"edit"), Decision::Pending);

        let stale = decisions.begin(cx, "edit");
        let current = decisions.begin(cx, "edit");
        assert_eq!(current.key(), &"edit");
        assert!(decisions.resolve(cx, current, Decision::Denied));
        assert!(!decisions.resolve(cx, stale, Decision::Allowed));
        assert_eq!(decisions.decision(cx, &"edit"), Decision::Denied);

        let visible = decisions.begin(cx, "view");
        assert!(decisions.resolve(cx, visible, Decision::Allowed));
        let refreshing = decisions.begin(cx, "view");
        assert!(!decisions.decision(cx, &"view").allows());
        decisions.invalidate(cx, &"view");
        let replacement = decisions.begin(cx, "view");
        assert!(!decisions.resolve(cx, refreshing, Decision::Allowed));
        assert!(decisions.resolve(cx, replacement, Decision::Unavailable));
        assert_eq!(decisions.decision(cx, &"view"), Decision::Unavailable);

        let foreign = other.begin(cx, "edit");
        let local = decisions.begin(cx, "edit");
        assert!(!decisions.resolve(cx, foreign, Decision::Allowed));
        assert!(decisions.resolve(cx, local, Decision::Denied));
        View::empty()
    });
}

#[test]
fn changing_one_permission_does_not_reevaluate_another() {
    let reads = Rc::new(Cell::new(0));
    let counter = reads.clone();
    let mut app = Harness::rx(320.0, 180.0, move |cx| {
        let decisions = Decisions::new(cx);
        let check = decisions.begin(cx, "view");
        decisions.resolve(cx, check, Decision::Allowed);
        column().child(gated_view(|_| "view", move |cx, key| {
            counter.set(counter.get() + 1);
            decisions.decision(cx, key)
        }, |_, _| label(Text::untranslated("Can view")).into()))
            .child(Button::new(Text::untranslated("Refresh edit")).on_click(move |cx| {
                let check = decisions.begin(cx, "edit");
                decisions.resolve(cx, check, Decision::Denied);
            })).into()
    });
    assert!(app.exists("Can view"));
    let before = reads.get();
    assert!(before > 0);
    app.click("@Refresh edit");
    assert_eq!(reads.get(), before);
}

#[test]
fn access_renders_one_branch_and_disposes_on_identity_change() {
    let state = HostCell::new((1, Decision::Pending));
    let source = state.clone();
    let disposals = Rc::new(Cell::new(0));
    let counter = disposals.clone();
    let mut app = Harness::rx(320.0, 160.0, move |_| {
        let key = source.clone();
        column().child(access(move |cx| source.get(cx).1)
            .keyed(move |cx| key.get(cx).0)
            .allowed(move |cx| {
                let counter = counter.clone();
                cx.on_cleanup(move |_| counter.set(counter.get() + 1));
                Button::new(Text::untranslated("Private")).into()
            })
            .pending(|_| label(Text::untranslated("Waiting")).into())
            .denied(|_| label(Text::untranslated("Denied")).into())
            .unavailable(|_| label(Text::untranslated("Retry")).into())).into()
    });
    for (key, decision, expected, disposed) in [
        (1, Decision::Pending, "Waiting", 0),
        (1, Decision::Allowed, "Private", 0),
        (1, Decision::Allowed, "Private", 0),
        (2, Decision::Allowed, "Private", 1),
        (2, Decision::Denied, "Denied", 2),
        (2, Decision::Unavailable, "Retry", 2),
    ] {
        state.set((key, decision));
        app.advance(16.0);
        assert_eq!(app.texts(), [expected]);
        assert_eq!(disposals.get(), disposed);
    }
}

#[test]
fn control_requirements_compose_with_disabled_in_either_order() {
    let status = HostCell::new(Decision::Denied);
    let decision = status.clone();
    let busy = HostCell::new(false);
    let saving = busy.clone();
    let calls = Rc::new(Cell::new(0));
    let count = calls.clone();
    let mut app = Harness::rx(400.0, 200.0, move |cx| {
        let read = cx.reader(move |cx| decision.get(cx));
        let blocked = cx.reader(move |cx| saving.get(cx));
        let count2 = count.clone();
        column()
            .child(Button::new(Text::untranslated("First")).requires(read.clone()).disabled(blocked.clone())
                .on_click(move |_| count.set(count.get()+1)))
            .child(Button::new(Text::untranslated("Second")).disabled(blocked).requires(read)
                .on_click(move |_| count2.set(count2.get()+1)))
            .into()
    });
    for (decision, blocked, enabled) in [
        (Decision::Denied, false, false),
        (Decision::Unavailable, false, false),
        (Decision::Pending, false, false),
        (Decision::Allowed, true, false),
        (Decision::Allowed, false, true),
    ] {
        status.set(decision);
        busy.set(blocked);
        app.advance(16.0);
        let buttons: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::Button).collect();
        assert_eq!(buttons.len(), 2);
        assert!(buttons.iter().all(|n| n.disabled != enabled));
        app.click("@First").click("@Second");
        assert_eq!(calls.get(), if enabled { 2 } else { 0 });
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
struct Publish(u32);
impl Action for Publish {}
impl craft_ui::rx::NamedAction for Publish {
    fn label(&self) -> Text { Text::untranslated("Publish") }
}

#[test]
fn a_single_registration_guards_every_action_surface() {
    use craft_ui::rx::{components::{Command, CommandPalette, DropdownMenu}, run_action};
    use craft_ui::web::WebApp;
    let state = HostCell::new(Decision::Allowed);
    let status = state.clone();
    let calls = Rc::new(Cell::new(0));
    let count = calls.clone();
    let mut web = WebApp::rx(720.0, 540.0, move |cx| {
        let open = cx.input(false);
        let publish = action(cx, Publish(1)).requires(move |cx| status.get(cx))
            .run(move |_| count.set(count.get()+1));
        column()
            .shortcut(craft_ui::shortcut!("f9"), publish)
            .child(Button::of(publish))
            .child(Button::new(Text::untranslated("Program")).on_click(move |_| run_action(publish)))
            .child(Button::new(Text::untranslated("Palette")).on_click(move |cx| cx[open] = true))
            .child(DropdownMenu::new().trigger(Button::new(Text::untranslated("File")))
                .menu(move |menu| menu.action_of(publish)))
            .child(CommandPalette::new(open).commands([Command::of(publish)]))
            .into()
    });
    let id = web.harness().accessibility().into_iter().find(|n| n.name == "Publish").unwrap().id;
    for decision in [Decision::Allowed, Decision::Denied, Decision::Unavailable, Decision::Pending, Decision::Allowed] {
        state.set(decision);
        let before = calls.get();
        let allowed = decision.allows();
        web.harness().advance(16.0);
        web.a11y_action(id, 0);
        let app = web.harness();
        app.click("@Publish").click("@Program").press(Key::F(9));
        assert_eq!(calls.get(), before + if allowed { 4 } else { 0 }, "{decision:?}");
        app.click("@File");
        let item = app.accessibility().into_iter().find(|n| n.role == Role::MenuItem).unwrap();
        assert_eq!(item.disabled, !allowed);
        app.click(Role::MenuItem.labeled("Publish"));
        if !allowed { app.press(Key::Escape); }
        app.click("@Palette");
        let option = app.accessibility().into_iter().find(|n| n.role == Role::Option).unwrap();
        assert_eq!(option.disabled, !allowed);
        app.press(Key::Enter);
        if !allowed { app.press(Key::Escape); }
        assert_eq!(calls.get(), before + if allowed { 6 } else { 0 }, "{decision:?}");
    }
}

#[test]
fn queued_dispatch_rechecks_decisions_and_independent_enable_rules() {
    let calls = Rc::new(Cell::new(0));
    let count = calls.clone();
    let mut app = Harness::rx(400.0, 240.0, move |cx| {
        let decisions = Decisions::new(cx);
        let check = decisions.begin(cx, 7);
        decisions.resolve(cx, check, Decision::Allowed);
        let ready = cx.input(false);
        cx.enable(Publish(7), move |cx| cx[ready]);
        let publish = action(cx, Publish(7)).requires(decisions.for_key(7))
            .run(move |_| count.set(count.get()+1));
        column()
            .child(Button::of(publish))
            .child(Button::new(Text::untranslated("Ready")).on_click(move |cx| cx[ready] = true))
            .child(Button::new(Text::untranslated("Revoke")).on_click(move |cx| {
                craft_ui::rx::run_action(publish);
                decisions.invalidate(cx, &7);
            })).into()
    });
    app.click("@Publish").click("@Ready").click("@Publish").click("@Revoke").click("@Publish");
    assert_eq!(calls.get(), 1);
}

#[test]
fn queued_actions_cannot_transfer_to_replacement_or_fall_back_after_disposal() {
    let calls = Rc::new(Cell::new(0));
    let count = calls.clone();
    let mut app = Harness::rx(400.0, 240.0, move |cx| {
        let generation = cx.input(1);
        column()
            .on(Publish(1), |_, _| panic!("retired action fell through"))
            .child(Button::of(Publish(1)))
            .child(Button::new(Text::untranslated("Switch")).on_click(move |cx| {
                craft_ui::rx::run_action(Publish(1));
                cx[generation] += 1;
            }))
            .child(dynamic(move |cx| cx[generation], move |cx, epoch| {
                if epoch <= 2 {
                    let count = count.clone();
                    action(cx, Publish(1)).requires(|_| Decision::Allowed)
                        .run(move |_| count.set(count.get()+epoch));
                }
                View::empty()
            })).into()
    });
    app.click("@Publish").click("@Switch");
    assert_eq!(calls.get(), 1);
    app.click("@Publish").click("@Switch").click("@Publish");
    assert_eq!(calls.get(), 3);
    assert!(app.accessibility().iter().any(|n| n.name == "Publish" && n.disabled));
}

#[test]
fn local_shortcut_keeps_priority_over_an_authorized_window_command() {
    let value = Rc::new(Cell::new(0));
    let result = value.clone();
    let mut app = Harness::rx(400.0, 200.0, move |cx| {
        let local = result.clone();
        let global = action(cx, Publish(1)).requires(|_| Decision::Allowed).run(move |_| result.set(1));
        column()
            .shortcut(craft_ui::shortcut!("f9"), global)
            .child(Button::new(Text::untranslated("Outside")))
            .child(column().shortcut(craft_ui::shortcut!("f9"), Publish(2))
                .on(Publish(2), move |_, _| local.set(2))
                .child(Button::new(Text::untranslated("Inside"))))
            .into()
    });
    app.click("@Inside").press(Key::F(9));
    assert_eq!(value.get(), 2);
    app.click("@Outside").press(Key::F(9));
    assert_eq!(value.get(), 1);
}

#[test]
fn authorization_is_local_to_the_owning_window() {
    let calls = Rc::new(Cell::new(0));
    let window = |decision| {
        let count = calls.clone();
        Harness::rx(360.0, 160.0, move |cx| {
            let publish = action(cx, Publish(1)).requires(move |_| decision)
                .run(move |_| count.set(count.get()+1));
            column().child(Button::of(publish)).into()
        })
    };
    let mut a = window(Decision::Allowed);
    let mut b = window(Decision::Denied);
    a.click("@Publish");
    b.click("@Publish");
    assert_eq!(calls.get(), 1);
    drop(b);
    a.click("@Publish");
    assert_eq!(calls.get(), 2);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Document {
    Read(u32),
    Publish(u32),
}

impl Document {
    fn read(id: u32) -> impl Permission<Self> { permission(Self::Read(id)) }
    fn publish(id: u32) -> impl Permission<Self> { permission(Self::Publish(id)) }
}

#[messages]
enum DocumentMsg {
    #[text("Checking document")] Checking,
    #[text("Access denied")] Denied,
    #[text("Try again")] Retry,
    #[text("Draft")] Draft,
    #[text("Document {0} edits {1}")] Edits(u32, i32),
}

struct DocumentView(u32);

impl<'b> Component<'b> for DocumentView {
    fn view(self, cx: &mut Ui<'b>) -> impl IntoView<'b> {
        let edits = cx.input(0);
        column()
            .child(text(move |cx| DocumentMsg::Edits(self.0, cx[edits])))
            .child(Button::new(DocumentMsg::Draft).on_click(move |cx| cx[edits] += 1))
    }
}

#[test]
fn typed_rules_accept_component_factories_and_dispose_drafts() {
    use craft_ui::rx::components::Spinner;
    let mut app = Harness::rx(540.0, 400.0, |cx| {
        let decisions = Decisions::new(cx);
        decisions.provide(move |_| {
            let set = move |value| Button::new(Text::data(format!("{value:?}"))).on_click(move |cx| {
                let check = decisions.begin(cx, Document::Read(42));
                decisions.resolve(cx, check, value);
            });
            column()
                .child(set(Decision::Allowed))
                .child(set(Decision::Denied))
                .child(set(Decision::Unavailable))
                .child(access(Document::read(42))
                    .allowed(|| DocumentView(42))
                    .pending(|| Spinner::new().label(DocumentMsg::Checking))
                    .denied(|| DocumentMsg::Denied)
                    .unavailable(|| DocumentMsg::Retry))
        })
    });
    assert!(app.exists("@Checking document"));
    assert!(!app.exists("@Draft"));
    app.click("@Allowed").click("@Draft");
    assert!(app.exists("Document 42 edits 1"));
    app.click("@Denied");
    assert!(app.exists("Access denied") && !app.exists("@Draft"));
    app.click("@Unavailable");
    assert!(app.exists("Try again") && !app.exists("Access denied"));
    app.click("@Allowed");
    assert!(app.exists("Document 42 edits 0"));
}

#[test]
fn one_typed_rule_guards_action_control_and_portal() {
    let calls = Rc::new(Cell::new(0));
    let count = calls.clone();
    let mut app = Harness::rx(540.0, 400.0, move |cx| {
        let decisions = Decisions::new(cx);
        let read = decisions.begin(cx, Document::Read(7));
        decisions.resolve(cx, read, Decision::Allowed);
        let other = decisions.begin(cx, Document::Publish(8));
        decisions.resolve(cx, other, Decision::Allowed);
        decisions.provide(move |cx| {
            let publish = action(cx, Publish(7)).requires(Document::publish(7))
                .run(move |_| count.set(count.get() + 1));
            column()
                .child(Button::of(publish))
                .child(Button::new(Text::untranslated("Local")).requires(Document::publish(7)))
                .child(Button::new(Text::untranslated("Run")).on_click(move |_| craft_ui::rx::run_action(publish)))
                .child(Button::new(Text::untranslated("Grant")).on_click(move |cx| {
                    let check = decisions.begin(cx, Document::Publish(7));
                    decisions.resolve(cx, check, Decision::Allowed);
                }))
                .child(Button::new(Text::untranslated("Revoke")).on_click(move |cx| {
                    decisions.invalidate(cx, &Document::Publish(7));
                }))
                .child(portal(access(Document::publish(7)).allowed(|| Text::untranslated("Can publish"))))
        })
    });
    let check = |app: &Harness, allowed| {
        for name in ["Publish", "Local"] {
            let node = app.accessibility().into_iter().find(|n| n.name == name).unwrap();
            assert_eq!(!node.disabled, allowed, "{name}");
        }
        assert_eq!(app.exists("Can publish"), allowed);
    };
    check(&app, false);
    app.click("@Run").click("@Grant");
    check(&app, true);
    app.click("@Run").click("@Publish").click("@Revoke").click("@Run");
    check(&app, false);
    assert_eq!(calls.get(), 2);
}

#[test]
fn nearest_typed_provider_wins_and_missing_providers_fail_closed() {
    let app = Harness::rx(540.0, 400.0, |cx| {
        let outer = Decisions::new(cx);
        let inner = Decisions::new(cx);
        let a = outer.begin(cx, Document::Read(42));
        let b = inner.begin(cx, Document::Read(42));
        outer.resolve(cx, a, Decision::Allowed);
        inner.resolve(cx, b, Decision::Denied);
        column()
            .child(access(Document::read(42))
                .allowed(|| Text::untranslated("Leak"))
                .unavailable(|| Text::untranslated("No provider")))
            .child(outer.provide(move |_| column()
                .child(access(Document::read(42)).allowed(|| Text::untranslated("Outer")))
                .child(inner.provide(move |_| column().child(access(Document::read(42))
                    .allowed(|| Text::untranslated("Leak"))
                    .denied(|| Text::untranslated("Inner")))))
                .child(access(Document::read(42)).allowed(|| Text::untranslated("Restored")))))
            .into()
    });
    assert_eq!(app.texts(), ["No provider", "Outer", "Inner", "Restored"]);
}

#[test]
fn a_consumer_cannot_supply_a_missing_provider_to_an_outer_action() {
    let called = Rc::new(Cell::new(false));
    let count = called.clone();
    let mut app = Harness::rx(400.0, 180.0, move |cx| {
        let publish = action(cx, Publish(7)).requires(Document::publish(7))
            .run(move |_| count.set(true));
        let decisions = Decisions::new(cx);
        let check = decisions.begin(cx, Document::Publish(7));
        decisions.resolve(cx, check, Decision::Allowed);
        decisions.provide(move |_| column().child(Button::of(publish)))
    });
    app.click("@Publish");
    assert!(!called.get());
    assert!(app.accessibility().iter().any(|n| n.name == "Publish" && n.disabled));
}

#[test]
fn switching_between_allowed_typed_requests_resets_local_state() {
    let mut app = Harness::rx(420.0, 220.0, |cx| {
        let decisions = Decisions::new(cx);
        for id in [1, 2] {
            let check = decisions.begin(cx, Document::Read(id));
            decisions.resolve(cx, check, Decision::Allowed);
        }
        decisions.provide(move |cx| {
            let id = cx.input(1);
            column()
                .child(Button::new(Text::untranslated("Next")).on_click(move |cx| cx[id] = 2))
                .child(access(move |cx| Document::read(cx[id])(cx))
                    .allowed(|| DocumentView(0)))
        })
    });
    app.click("@Draft");
    assert!(app.exists("Document 0 edits 1"));
    app.click("@Next");
    assert!(app.exists("Document 0 edits 0"));
}

#[test]
fn typed_branches_translate_in_their_scope_and_keep_data_verbatim() {
    #[messages]
    enum GateMsg {
        #[text("Checking access")] Pending,
        #[text("Report {0}")] Allowed(u32),
        #[text("Access denied")] Denied,
        #[text("Try again")] Retry,
    }
    craft_ui::translations! { German for GateMsg as "de" {
        GateMsg::Pending => "Zugriff wird geprüft",
        GateMsg::Allowed(id) => "Bericht {id}",
        GateMsg::Denied => "Zugriff verweigert",
        GateMsg::Retry => "Erneut versuchen",
    }}
    let state = HostCell::new(Decision::Pending);
    let input = state.clone();
    let mut app = Harness::rx(480.0, 260.0, move |cx| {
        let decisions = Decisions::new(cx);
        cx.effect(move |cx| input.get(cx), move |cx, decision| {
            let check = decisions.begin(cx, Document::Read(7));
            decisions.resolve(cx, check, decision);
        });
        decisions.provide(|_| column()
            .child(GateMsg::Denied)
            .child(Text::data("report.txt"))
            .child(env::refine(env::Messages::<GateMsg>::KEY, German, |_| {
                access(Document::read(7))
                    .pending(|| GateMsg::Pending)
                    .allowed(|| GateMsg::Allowed(7))
                    .denied(|| GateMsg::Denied)
                    .unavailable(|| GateMsg::Retry)
            })))
    });
    for (decision, expected) in [
        (Decision::Pending, "Zugriff wird geprüft"),
        (Decision::Allowed, "Bericht 7"),
        (Decision::Denied, "Zugriff verweigert"),
        (Decision::Unavailable, "Erneut versuchen"),
    ] {
        state.set(decision);
        app.advance(16.0);
        assert!(app.exists(expected), "{expected}");
        assert!(app.exists("Access denied") && app.exists("report.txt"));
        assert!(app.untranslated_texts().is_empty());
    }
}
