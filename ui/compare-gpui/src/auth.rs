//! Enterprise document approvals. Use --auth [--quick].
//! Replay the same pages and policy updates in both applications.
//! Measure delivery through the CPU scene, excluding verification and the service.
use super::{WIDTH, gpu::App2, time};
use craft_ui::rx::access::Decision;
use std::{cell::Cell, rc::Rc, time::Duration};

const ROWS: usize = 100;
const LABELS: [&str; 5] = ["Edit", "Share", "Publish", "Export", "Archive"];

#[craft_ui::messages]
enum Msg {
    #[text("Edit")] Edit,
    #[text("Share")] Share,
    #[text("Publish")] Publish,
    #[text("Export")] Export,
    #[text("Archive")] Archive,
    #[text("Access required")] AccessRequired,
}
const ACTIONS: [Msg; LABELS.len()] = [Msg::Edit, Msg::Share, Msg::Publish, Msg::Export, Msg::Archive];

const HEIGHT: f32 = ROWS as f32 * 32.0;
const TARGET: usize = 46;
const PUBLISH: usize = 2;
const CLICK: (f32, f32) = (424.0 + (PUBLISH as f32 + 0.5) * 120.0, (TARGET as f32 + 0.5) * 32.0);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
struct Request {
    tenant: u32,
    document: usize,
    operation: usize,
}
impl craft_ui::keymap::Action for Request {}
impl craft_ui::rx::NamedAction for Request {
    fn label(&self) -> craft_ui::rx::Text {
        craft_ui::rx::Text::from(ACTIONS[self.operation].clone())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Document {
    id: usize,
    team: usize,
    owner: usize,
    locked: bool,
}

impl Document {
    fn request(self, operation: usize) -> Request {
        Request {
            tenant: 7,
            document: self.id,
            operation,
        }
    }
    fn title(self) -> String {
        format!("Contract {}  /  Team {}  /  Owner {}", self.id, self.team, self.owner)
    }
    fn rights(self) -> [bool; 5] {
        let author = self.owner == 4;
        let lead = self.team <= 1;
        [
            !self.locked && (author || lead),
            author,
            lead && !self.locked,
            self.team != 3,
            lead && author,
        ]
    }
}

type Page = Rc<[Document]>;
#[derive(Clone, PartialEq)]
enum Event {
    Open(Page),
    Update(Rc<[(usize, usize, Decision)]>),
    Click,
    Revoke,
}

struct Step {
    name: &'static str,
    event: Event,
}

fn workload() -> Vec<Step> {
    use Decision::{Allowed, Denied};
    let documents: Vec<_> = (0..10_000)
        .map(|id| Document {
            id,
            team: id % 5,
            owner: id % 13,
            locked: id % 7 == 0,
        })
        .collect();
    let mut steps = Vec::new();
    for start in [5_000, 5_100] {
        let page: Page = documents[start..start + ROWS].into();
        assert!(page[TARGET].rights()[PUBLISH]);
        let team = |restore: bool| {
            let mut batch = Vec::new();
            for (index, doc) in page.iter().enumerate().filter(|(_, d)| d.team == 0) {
                for (op, granted) in doc.rights().into_iter().enumerate() {
                    batch.push((index, op, if restore && granted { Allowed } else { Denied }));
                }
            }
            assert_eq!(batch.len(), 100);
            Event::Update(batch.into())
        };
        steps.extend([
            Step {
                name: if start == 5000 { "admit" } else { "next_page" },
                event: Event::Open(page.clone()),
            },
            Step {
                name: "publish",
                event: Event::Click,
            },
            Step {
                name: "revoke_one",
                event: Event::Update(Rc::new([(TARGET, PUBLISH, Denied)])),
            },
            Step {
                name: "blocked_click",
                event: Event::Click,
            },
            Step {
                name: "grant_one",
                event: Event::Update(Rc::new([(TARGET, PUBLISH, Allowed)])),
            },
            Step {
                name: "team_revoke",
                event: team(false),
            },
            Step {
                name: "team_restore",
                event: team(true),
            },
        ]);
    }
    steps.push(Step {
        name: "project_revoke",
        event: Event::Revoke,
    });
    steps
}

type Log = Rc<Cell<Option<Request>>>;

fn dispatch(log: &Log, request: Request) {
    assert!(log.replace(Some(request)).is_none(), "duplicate action dispatch");
}

trait Dashboard {
    fn apply(&mut self, event: &Event);
    fn verify(&mut self, visible: &[Document], rights: &[[bool; 5]]);
}

mod craft {
    use super::*;
    use craft_ui::{prelude::*, rx::components::Button};
    use std::hint::black_box;

    fn set<'b>(cx: &mut Ui<'b>, decisions: Decisions<'b, Request>, key: Request, decision: Decision) {
        let check = decisions.begin(cx, key);
        assert!(decisions.resolve(cx, check, decision));
    }

    pub struct Client {
        app: Harness,
        events: HostCell<Event>,
    }

    impl Client {
        pub fn new(log: Log) -> Self {
            let events = HostCell::new(Event::Revoke);
            let input = events.clone();
            let mut app = Harness::rx(WIDTH, HEIGHT, move |cx| {
                let page = cx.input(Page::from([]));
                let decisions = Decisions::new(cx);
                cx.effect(
                    move |cx| input.get(cx),
                    move |cx, event| {
                        // A single effect delivers a provider batch in one transaction.
                        match event {
                            Event::Open(docs) => {
                                for doc in docs.iter() {
                                    for (op, allowed) in doc.rights().into_iter().enumerate() {
                                        set(
                                            cx,
                                            decisions,
                                            doc.request(op),
                                            if allowed { Decision::Allowed } else { Decision::Denied },
                                        );
                                    }
                                }
                                cx[page] = docs;
                            }
                            Event::Update(batch) => {
                                for &(index, op, decision) in batch.iter() {
                                    let key = cx[page][index].request(op);
                                    set(cx, decisions, key, decision);
                                }
                            }
                            Event::Revoke => cx[page] = Page::from([]),
                            Event::Click => unreachable!(),
                        }
                    },
                );
                column()
                    .child(
                        access(move |cx| {
                            if cx[page].is_empty() {
                                Decision::Denied
                            } else {
                                Decision::Allowed
                            }
                        })
                        .keyed(move |cx| cx[page].first().map(|doc| doc.id))
                        .denied(|_| Msg::AccessRequired.into())
                        .allowed(move |cx| {
                            let mut list = column().w(px(WIDTH));
                            for doc in cx[page].clone().iter() {
                                let mut line = row()
                                    .h_8()
                                    .items_center()
                                    .child(div().w(px(424.0)).child(label(Text::data(doc.title()))));
                                for op in 0..LABELS.len() {
                                    let key = doc.request(op);
                                    let log = log.clone();
                                    let command = action(cx, key)
                                        .requires(decisions.for_key(key))
                                        .run(move |_| dispatch(&log, key));
                                    line = line.child(Button::of(command).w(px(120.0)).h_8());
                                }
                                list = list.child(line);
                            }
                            list.into()
                        }),
                    )
                    .into()
            });
            black_box(app.frame().ops());
            Self { app, events }
        }
    }

    impl Dashboard for Client {
        fn apply(&mut self, event: &Event) {
            if matches!(event, Event::Click) {
                self.app.click(CLICK);
            } else {
                self.events.set(event.clone());
            }
            black_box(self.app.frame().ops());
        }

        fn verify(&mut self, visible: &[Document], rights: &[[bool; 5]]) {
            let buttons: Vec<_> = self
                .app
                .accessibility()
                .into_iter()
                .filter(|node| node.role == Role::Button)
                .collect();
            assert_eq!(buttons.len(), visible.len() * 5);
            for (i, button) in buttons.iter().enumerate() {
                assert_eq!(button.name, LABELS[i % 5]);
                assert_eq!(!button.disabled, rights[i / 5][i % 5], "button {i}");
                assert!(button.bounds.height > 0.0 && button.bounds.y < HEIGHT);
            }
            if let Some(doc) = visible.first() {
                assert!(self.app.exists(doc.title().as_str()));
            } else {
                assert!(self.app.exists("Access required"));
            }
        }
    }
}

mod cached {
    use super::*;
    use gpui::{Context, Entity, Render, StyleRefinement, Window, div, prelude::*, px, rgb, size};

    struct Record {
        doc: Document,
        rights: [bool; 5],
        rendered: Option<[bool; 5]>,
        log: Log,
    }

    impl Render for Record {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.rendered = Some(self.rights);
            let mut line = div()
                .flex()
                .items_center()
                .h_8()
                .w_full()
                .child(div().w(px(424.)).child(self.doc.title()));
            for (op, label) in LABELS.iter().enumerate() {
                let enabled = self.rights[op];
                line = line.child(
                    div()
                        .id(("action", op))
                        .w(px(120.))
                        .h_8()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .bg(rgb(0xf4f4f5))
                        .opacity(if enabled { 1. } else { 0.5 })
                        .child(*label)
                        .on_click(cx.listener(move |this, _, _, _| {
                            if this.rights[op] {
                                dispatch(&this.log, this.doc.request(op));
                            }
                        })),
                );
            }
            line
        }
    }

    struct Project {
        records: Vec<Entity<Record>>,
        log: Log,
        rendered: Option<usize>,
    }

    impl Render for Project {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.rendered = Some(self.records.len());
            let view = div()
                .size_full()
                .flex()
                .flex_col()
                .font_family("Inter Variable")
                .text_sm()
                .bg(rgb(0xffffff));
            if self.records.is_empty() {
                view.child("Access required")
            } else {
                let style = StyleRefinement::default().w_full().h_8();
                view.children(self.records.iter().map(|row| row.clone().cached(style.clone())))
            }
        }
    }

    pub struct Client(App2);
    impl Client {
        pub fn new(log: Log) -> Self {
            let mut app = App2::new();
            let handle = app
                .cx
                .open_window(size(px(WIDTH), px(HEIGHT)), |_, cx| {
                    cx.new(|_| Project {
                        records: Vec::new(),
                        log,
                        rendered: None,
                    })
                })
                .unwrap();
            app.window = Some(handle.into());
            app.frame();
            Self(app)
        }
    }

    impl Dashboard for Client {
        fn apply(&mut self, event: &Event) {
            if matches!(event, Event::Click) {
                self.0.click(CLICK);
            } else {
                self.0.root(|root, cx| {
                    let project = root.downcast::<Project>().unwrap();
                    match event {
                        Event::Open(docs) => project.update(cx, |this, cx| {
                            this.records = docs
                                .iter()
                                .map(|&doc| {
                                    cx.new(|_| Record {
                                        doc,
                                        rights: doc.rights(),
                                        rendered: None,
                                        log: this.log.clone(),
                                    })
                                })
                                .collect();
                            cx.notify();
                        }),
                        Event::Revoke => project.update(cx, |this, cx| {
                            this.records.clear();
                            cx.notify();
                        }),
                        Event::Update(batch) => {
                            for changes in batch.chunk_by(|a, b| a.0 == b.0) {
                                let record = project.read(cx).records[changes[0].0].clone();
                                record.update(cx, |this, cx| {
                                    for &(_, op, decision) in changes {
                                        this.rights[op] = decision.allows();
                                    }
                                    cx.notify();
                                });
                            }
                        }
                        Event::Click => unreachable!(),
                    }
                });
            }
            self.0.frame();
        }

        fn verify(&mut self, visible: &[Document], rights: &[[bool; 5]]) {
            self.0.root(|root, cx| {
                let entity = root.downcast::<Project>().unwrap();
                let project = entity.read(cx);
                assert_eq!(project.rendered, Some(visible.len()));
                assert_eq!(project.records.len(), visible.len());
                for (i, record) in project.records.iter().enumerate() {
                    let row = record.read(cx);
                    assert_eq!(row.doc, visible[i]);
                    assert_eq!(row.rendered, Some(rights[i]), "row {i}");
                }
            });
        }
    }
}

type Samples = std::collections::BTreeMap<&'static str, Vec<Duration>>;

fn replay<D: Dashboard>(new: impl Fn(Log) -> D, steps: &[Step], samples: &mut Samples) {
    let log = Log::default();
    let mut app = new(log.clone());
    let mut visible = &[][..];
    let mut rights = Vec::new();
    let mut total = Duration::ZERO;
    for step in steps {
        let mut expected = None;
        match &step.event {
            Event::Open(page) => {
                visible = page;
                rights = page.iter().map(|d| d.rights()).collect();
            }
            Event::Update(batch) => {
                for &(i, op, decision) in batch.iter() {
                    rights[i][op] = decision.allows();
                }
            }
            Event::Click if rights[TARGET][PUBLISH] => expected = Some(visible[TARGET].request(PUBLISH)),
            Event::Click => {}
            Event::Revoke => {
                visible = &[];
                rights.clear();
            }
        }
        let elapsed = time(|| app.apply(&step.event));
        assert_eq!(log.take(), expected, "{}", step.name);
        app.verify(visible, &rights);
        samples.entry(step.name).or_default().push(elapsed);
        total += elapsed;
    }
    samples.entry("replay_total").or_default().push(total);
}

pub fn run(quick: bool) {
    let steps = workload();
    let mut results = [Samples::new(), Samples::new()];
    let rounds = if quick { 3 } else { 60 };
    for round in 0..=rounds {
        for engine in [round % 2, 1 - round % 2] {
            if engine == 0 {
                replay(craft::Client::new, &steps, &mut results[engine]);
            } else {
                replay(cached::Client::new, &steps, &mut results[engine]);
            }
            if round == 0 {
                results[engine].clear();
            }
        }
    }
    println!("step\tframework\tn\tp50_us\tp95_us");
    for (name, samples) in ["Craft", "GPUI cached rows"].into_iter().zip(results) {
        for (step, mut times) in samples {
            times.sort_unstable();
            let n = times.len();
            let percentile = |p: usize| times[(n * p).div_ceil(100) - 1].as_secs_f64() * 1e6;
            println!("{step}\t{name}\t{n}\t{:.2}\t{:.2}", percentile(50), percentile(95));
        }
    }
}
