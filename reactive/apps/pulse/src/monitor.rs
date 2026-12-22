//! The graph: a scope per service, a window of samples in each.

use crate::event::Event;
use crate::notify::{Channel, deliver};
use crate::stats::{Sample, Stats, Window};
use craft_planes::{Cx, Derived, Input, Keyed, Scope, Writer};
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::fmt::{self, Write};
use std::rc::Rc;
use std::sync::Arc;

/// When a service is unhealthy. Read by the rules, so it may change while
/// the monitor runs.
#[derive(Clone, PartialEq, Debug)]
pub struct Limits {
    /// The part of a window's requests that may fail.
    pub errors: f64,
    /// The 95th percentile of latency, in ms.
    pub p95: f64,
    /// Fewer requests than this in a window say nothing.
    pub least: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { errors: 0.05, p95: 1000.0, least: 20 }
    }
}

impl Limits {
    /// Changes one limit: `errors=0.02`.
    pub fn set(&mut self, text: &str) -> Result<(), String> {
        let (name, value) = text.split_once('=').ok_or_else(|| format!("expected NAME=NUMBER, not `{text}`"))?;
        let n: f64 = value.trim().parse().ok().filter(|n: &f64| n.is_finite() && *n >= 0.0).ok_or_else(|| format!("not a number: `{}`", value.trim()))?;
        match name.trim() {
            "errors" => self.errors = n,
            "p95" => self.p95 = n,
            "least" => self.least = n as u32,
            name => return Err(format!("unknown limit `{name}` (errors, p95, least)")),
        }
        Ok(())
    }
}

/// Ordered from best to worst.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Health {
    Healthy,
    Slow,
    Silent,
    Failing,
}

impl fmt::Display for Health {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Health::Healthy => "ok",
            Health::Slow => "slow",
            Health::Silent => "silent",
            Health::Failing => "failing",
        })
    }
}

impl Health {
    /// The next state. One that is bad stays so until it is a fifth under
    /// the limit: a rate near the limit does not raise an alert a second.
    fn next(self, s: &Stats, limits: &Limits) -> Health {
        if s.count == 0 {
            return Health::Silent;
        }
        let bar = |bad: Health, limit: f64| if self == bad { limit * 0.8 } else { limit };
        if s.count < limits.least {
            return if self == Health::Silent { Health::Healthy } else { self };
        }
        if s.failure_rate() > bar(Health::Failing, limits.errors) {
            Health::Failing
        } else if s.percentile(0.95) > bar(Health::Slow, limits.p95) {
            Health::Slow
        } else {
            Health::Healthy
        }
    }
}

/// An alert, to deliver.
#[derive(Clone, PartialEq, Debug)]
pub struct Notice {
    pub id: u32,
    pub ts: f64,
    pub service: Arc<str>,
    pub health: Health,
    pub text: String,
}

/// A service's line of the report.
#[derive(Clone, PartialEq, Debug)]
pub struct Row {
    pub service: Arc<str>,
    pub health: Health,
    pub count: u32,
    pub failure_rate: f64,
    pub p50: f64,
    pub p95: f64,
    /// The routes taking the most time: name, requests, mean ms.
    pub routes: Vec<(Arc<str>, u32, f64)>,
}

/// A route's requests in the window. Microseconds, so that sums are exact.
#[derive(Clone, Copy, PartialEq, Default)]
struct Load {
    count: u32,
    micros: u64,
}

fn micros(ms: f64) -> u64 {
    (ms * 1000.0) as u64
}

/// A service's cells: what rules over all services read.
#[derive(Clone, Copy)]
struct Cells {
    stats: Derived<Stats>,
    health: Derived<Health>,
    top: Derived<Vec<(Arc<str>, Load)>>,
}

/// A service's side outside the graph.
struct Service {
    scope: Scope,
    window: Keyed<u32, Sample>,
    routes: Keyed<Arc<str>, Load>,
    /// The samples by the second they came in: slot of `window` and route.
    seconds: BTreeMap<u64, Vec<(u32, Arc<str>)>>,
    /// Slots of `window` to use again. A collection never frees a removed
    /// key's place, so sequence numbers for keys would grow it for good.
    free: Vec<u32>,
    made: u32,
    last: f64,
}

pub struct Monitor {
    cx: Cx,
    window: u64,
    limits: Input<Limits>,
    clock: Input<f64>,
    inbox: Input<Vec<Event>>,
    cells: Keyed<Arc<str>, Cells>,
    report: Derived<Vec<Row>>,
    services: HashMap<Arc<str>, Service>,
    alerts: Alerts,
    late: u64,
}

/// What a service's alert effect needs.
#[derive(Clone)]
struct Alerts {
    clock: Input<f64>,
    /// Owns the deliveries: one goes on after its service is forgotten.
    deliveries: Scope,
    pending: Input<u32>,
    channel: Rc<Channel>,
    log: Rc<RefCell<Vec<String>>>,
    made: Rc<RefCell<u32>>,
}

impl Monitor {
    /// Watches the last `window` seconds of each service.
    pub fn new(window: u64, limits: Limits, channel: Channel) -> Monitor {
        let mut cx = Cx::new();
        let limits = cx.input(limits);
        let clock = cx.input(0.0);
        let inbox = cx.input(Vec::new());
        let pending = cx.input(0);
        let cells = cx.keyed::<Arc<str>, Cells>();
        let report = cx.derive(move |cx| {
            let mut rows: Vec<Row> = cx.iter(cells).map(|(name, c)| row(cx, name, c)).collect();
            rows.sort_by(|a, b| b.health.cmp(&a.health).then_with(|| a.service.cmp(&b.service)));
            rows
        });
        let (deliveries, ()) = cx.scope(|_| ());
        let alerts = Alerts { clock, deliveries, pending, channel: Rc::new(channel), log: Rc::default(), made: Rc::default() };
        Monitor { cx, window: window.max(1), limits, clock, inbox, cells, report, services: HashMap::new(), alerts, late: 0 }
    }

    /// Sends events from another thread; [`pump`](Self::pump) takes them.
    pub fn sender(&mut self) -> impl Fn(Vec<Event>) + Clone + Send + 'static {
        let (writer, inbox): (Writer<_, _>, _) = (self.cx.writer(), self.inbox);
        move |mut events| writer.send(move |cx| cx[inbox].append(&mut events))
    }

    /// Calls `wake`, from any thread, when `pump` has something to do.
    pub fn on_work(&mut self, wake: impl Fn() + Clone + Send + Sync + 'static) {
        self.cx.on_sent(wake.clone());
        self.cx.on_wake(wake);
    }

    /// Takes the events other threads sent and polls the deliveries that
    /// woke.
    pub fn pump(&mut self) {
        self.cx.receive();
        if !self.cx[self.inbox].is_empty() {
            let events = self.cx.take(self.inbox);
            self.ingest(events);
        }
        self.cx.poll_ready();
    }

    pub fn set_limits(&mut self, limits: Limits) {
        self.cx.set(self.limits, limits);
        self.cx.flush();
    }

    pub fn now(&self) -> f64 {
        self.cx[self.clock]
    }

    /// Adds events and moves the clock to the newest.
    pub fn ingest(&mut self, events: Vec<Event>) {
        let now = events.iter().map(|e| e.ts).fold(self.now(), f64::max);
        self.step(events, now);
    }

    /// Moves the clock on: what is out of the window goes, and services
    /// silent for ten windows are forgotten.
    pub fn advance(&mut self, now: f64) {
        self.step(Vec::new(), now.max(self.now()));
    }

    /// One transaction: alerts see only the state after it, never a window
    /// with the new samples in and the old ones not yet out.
    fn step(&mut self, events: Vec<Event>, now: f64) {
        let Monitor { cx, services, late, alerts, limits, clock, cells, .. } = self;
        let (limits, clock, cells) = (*limits, *clock, *cells);
        let window = self.window as f64;
        cx.transaction(|cx| {
            cx.set(clock, now);
            for e in events {
                if e.ts <= now - window {
                    *late += 1;
                    continue;
                }
                if !services.contains_key(&e.service) {
                    services.insert(e.service.clone(), Service::new(cx, e.service.clone(), cells, limits, alerts));
                }
                services.get_mut(&e.service).unwrap().add(cx, e);
            }
            services.values_mut().for_each(|s| s.expire(cx, now - window));
            services.retain(|name, s| {
                let live = now - s.last <= 10.0 * window;
                if !live {
                    // The report stops reading the cells before they go.
                    cx.remove(cells, name);
                    cx.dispose(s.scope);
                    alerts.log.borrow_mut().push(format!("{} {name} forgotten after {:.0}s of silence", time(now), now - s.last));
                }
                live
            });
        });
    }

    /// The services, worst first.
    pub fn report(&self) -> &[Row] {
        &self.cx[self.report]
    }

    /// Alerts and deliveries since the last call, a line each.
    pub fn log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.alerts.log.borrow_mut())
    }

    /// Alerts not delivered or given up yet.
    pub fn pending(&self) -> u32 {
        self.cx[self.alerts.pending]
    }

    /// Events dropped for being older than the window when they came.
    pub fn late(&self) -> u64 {
        self.late
    }

    /// The report as text.
    pub fn text(&self) -> String {
        let rows = self.report();
        let wide = rows.iter().map(|r| r.service.chars().count()).max().unwrap_or(0).max(7);
        let mut out = format!("{}  last {}s\n{:<wide$}  {:<7}  {:>7}  {:>6}  {:>6}  {:>6}  slowest routes\n", time(self.now()), self.window, "service", "health", "req/s", "errors", "p50", "p95");
        for r in rows {
            let routes: Vec<String> = r.routes.iter().map(|(name, n, mean)| format!("{name} {n}×{mean:.0}ms")).collect();
            let rate = r.count as f64 / self.window as f64;
            let _ = writeln!(out, "{:<wide$}  {:<7}  {rate:>7.1}  {:>5.1}%  {:>6.0}  {:>6.0}  {}", r.service, r.health, r.failure_rate * 100.0, r.p50, r.p95, routes.join(", "));
        }
        out
    }
}

fn row(cx: &Cx, name: &Arc<str>, c: &Cells) -> Row {
    let s = &cx[c.stats];
    Row {
        service: name.clone(),
        health: cx[c.health],
        count: s.count,
        failure_rate: s.failure_rate(),
        p50: s.percentile(0.5),
        p95: s.percentile(0.95),
        routes: cx[c.top].iter().map(|(name, l)| (name.clone(), l.count, l.micros as f64 / 1000.0 / l.count as f64)).collect(),
    }
}

impl Service {
    fn new(cx: &mut Cx, name: Arc<str>, cells: Keyed<Arc<str>, Cells>, limits: Input<Limits>, alerts: &Alerts) -> Service {
        let (alerts, id) = (alerts.clone(), name.clone());
        let (scope, (window, routes, mine)) = cx.scope(|cx| {
            let window = cx.keyed::<u32, Sample>();
            let routes = cx.keyed::<Arc<str>, Load>();
            let stats = window.incremental().fold_with(cx, Window);
            // Reads its own last value, which a plain rule cannot.
            let health = cx.derive_in_place(Health::Healthy, move |cx, health| {
                let next = health.next(&cx[stats], &cx[limits]);
                std::mem::replace(health, next) != next
            });
            let top = routes
                .incremental()
                .filter(|_, _, load| load.count > 0)
                .sort_by_key(|_, _, load| Reverse(load.micros))
                .take(3)
                .collect(cx);
            let mut was = Health::Healthy;
            cx.effect(
                move |cx| cx[health],
                move |cx, now| {
                    let before = std::mem::replace(&mut was, now);
                    if now != before {
                        let stats = cx[stats];
                        alerts.raise(cx, &id, &stats, before, now);
                    }
                },
            );
            (window, routes, Cells { stats, health, top })
        });
        cx.insert(cells, name, mine);
        Service { scope, window, routes, seconds: BTreeMap::new(), free: Vec::new(), made: 0, last: 0.0 }
    }

    fn add(&mut self, cx: &mut Cx, e: Event) {
        let slot = self.free.pop().unwrap_or_else(|| {
            self.made += 1;
            self.made - 1
        });
        cx.insert(self.window, slot, Sample { failed: e.failed, ms: e.ms });
        self.count(cx, &e.route, |l| {
            l.count += 1;
            l.micros += micros(e.ms);
        });
        self.last = self.last.max(e.ts);
        self.seconds.entry(e.ts as u64).or_default().push((slot, e.route));
    }

    /// Drops the samples of whole seconds before `oldest`.
    fn expire(&mut self, cx: &mut Cx, oldest: f64) {
        while let Some(second) = self.seconds.first_entry().filter(|s| (*s.key() + 1) as f64 <= oldest) {
            for (slot, route) in second.remove() {
                let sample = cx.remove(self.window, &slot).expect("a sample in the window");
                self.free.push(slot);
                self.count(cx, &route, |l| {
                    l.count -= 1;
                    l.micros -= micros(sample.ms);
                });
            }
        }
    }

    /// Changes a route's load. One at zero stays, for the same reason as
    /// `free`; there are as many as the service has endpoints.
    fn count(&self, cx: &mut Cx, route: &Arc<str>, f: impl FnOnce(&mut Load)) {
        match cx.get_mut(self.routes, route) {
            Some(load) => f(load),
            None => {
                let mut load = Load::default();
                f(&mut load);
                cx.insert(self.routes, route.clone(), load);
            }
        }
    }
}

impl Alerts {
    fn raise(&self, cx: &mut Cx, service: &Arc<str>, s: &Stats, was: Health, now: Health) {
        let text = match now {
            Health::Healthy => format!("recovered from {was}"),
            Health::Slow => format!("slow: p95 {:.0}ms over {} requests", s.percentile(0.95), s.count),
            Health::Failing => format!("failing: {:.1}% of {} requests", s.failure_rate() * 100.0, s.count),
            Health::Silent => "silent: no requests".to_string(),
        };
        let id = {
            let mut made = self.made.borrow_mut();
            *made += 1;
            *made
        };
        let notice = Notice { id, ts: cx[self.clock], service: service.clone(), health: now, text };
        self.log.borrow_mut().push(format!("{} #{id} {service} {}", time(notice.ts), notice.text));
        cx[self.pending] += 1;
        let (pending, log) = (self.pending, self.log.clone());
        let delivery = deliver(self.channel.clone(), notice);
        cx.enter(self.deliveries, |cx| {
            cx.task(delivery, move |cx, result| {
                cx[pending] -= 1;
                match result {
                    Ok(1) => {}
                    Ok(n) => log.borrow_mut().push(format!("#{id} delivered on try {n}")),
                    Err(why) => log.borrow_mut().push(format!("#{id} not delivered: {why}")),
                }
            });
        });
    }
}

/// `HH:MM:SS`, UTC.
fn time(ts: f64) -> String {
    let s = ts as u64 % 86_400;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
