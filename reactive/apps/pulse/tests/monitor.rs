use craft_pulse::notify::{Answer, Channel, Timer, promise};
use craft_pulse::{Event, Health, Limits, Monitor, Notice};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

fn event(ts: f64, service: &str, failed: bool, ms: f64) -> Event {
    Event { ts, service: service.into(), route: "/".into(), failed, ms }
}

fn many(ts: f64, service: &str, n: u32, failed: u32, ms: f64) -> Vec<Event> {
    (0..n).map(|i| event(ts, service, i < failed, ms)).collect()
}

/// A channel answered by `send`, with its notices kept.
fn channel(tries: u32, send: impl Fn(&Notice) -> Answer + 'static) -> (Channel, Rc<RefCell<Vec<Notice>>>) {
    let sent = Rc::new(RefCell::new(Vec::new()));
    let kept = sent.clone();
    let send = move |n: &Notice| {
        kept.borrow_mut().push(n.clone());
        send(n)
    };
    (Channel { send: Box::new(send), tries, wait: Duration::from_millis(1), timer: Timer::default() }, sent)
}

fn answered() -> (Channel, Rc<RefCell<Vec<Notice>>>) {
    channel(1, |_| Box::pin(async { Ok(()) }))
}

fn health(sent: &Rc<RefCell<Vec<Notice>>>) -> Vec<Health> {
    sent.borrow().iter().map(|n| n.health).collect()
}

#[test]
fn an_alert_per_change_of_health() {
    let (channel, sent) = answered();
    let mut m = Monitor::new(10, Limits::default(), channel);
    m.ingest(many(1.0, "api", 100, 0, 20.0));
    assert_eq!(health(&sent), []);
    m.ingest(many(2.0, "api", 100, 50, 20.0));
    m.ingest(many(3.0, "api", 100, 50, 20.0));
    assert_eq!(health(&sent), [Health::Failing], "once, though it goes on");
    // Out of the window: too few requests to say, then none.
    m.ingest(many(14.5, "api", 1, 0, 20.0));
    assert_eq!(health(&sent), [Health::Failing]);
    m.ingest(many(15.0, "api", 40, 0, 5000.0));
    m.advance(30.0);
    m.ingest(many(31.0, "api", 1, 0, 20.0));
    assert_eq!(health(&sent), [Health::Failing, Health::Slow, Health::Silent, Health::Healthy]);
}

#[test]
fn a_rate_near_its_limit_does_not_flap() {
    let (channel, sent) = answered();
    let mut m = Monitor::new(1, Limits { errors: 0.10, ..Limits::default() }, channel);
    for step in 0..40 {
        // 11% and 9% by turns.
        m.ingest(many(step as f64 * 3.0, "api", 100, if step % 2 == 0 { 11 } else { 9 }, 1.0));
    }
    assert_eq!(health(&sent), [Health::Failing]);
    m.ingest(many(200.0, "api", 100, 7, 1.0));
    assert_eq!(health(&sent), [Health::Failing, Health::Healthy]);
}

#[test]
fn a_step_is_judged_whole() {
    // Failures leave as as many come in: never both in the window, which
    // would be the only healthy or unhealthy moment.
    let (channel, sent) = answered();
    let mut m = Monitor::new(5, Limits { errors: 0.5, least: 1, ..Limits::default() }, channel);
    let mut first = many(1.0, "api", 10, 0, 1.0);
    first.extend(many(2.0, "api", 10, 9, 1.0));
    m.ingest(first);
    assert_eq!(health(&sent), []);
    // The ten good ones go as ten good ones come.
    m.ingest(many(7.0, "api", 10, 0, 1.0));
    assert_eq!(health(&sent), []);
}

#[test]
fn new_limits_judge_what_is_there() {
    let (channel, sent) = answered();
    let mut m = Monitor::new(10, Limits::default(), channel);
    m.ingest(many(1.0, "api", 100, 3, 20.0));
    m.ingest(many(1.0, "web", 100, 0, 20.0));
    m.set_limits(Limits { errors: 0.02, ..Limits::default() });
    assert_eq!(health(&sent), [Health::Failing]);
    assert_eq!(m.report().iter().map(|r| (&*r.service, r.health)).collect::<Vec<_>>(), [("api", Health::Failing), ("web", Health::Healthy)]);
}

/// A wait for work, as `main`'s.
#[derive(Clone, Default)]
struct Bell(Arc<(Mutex<bool>, Condvar)>);
impl Bell {
    fn on(m: &mut Monitor) -> Bell {
        let bell = Bell::default();
        let ring = bell.clone();
        m.on_work(move || {
            *ring.0.0.lock().unwrap() = true;
            ring.0.1.notify_one();
        });
        bell
    }
    fn pump_until(&self, m: &mut Monitor, done: impl Fn(&Monitor) -> bool) {
        while !done(m) {
            let rung = self.0.0.lock().unwrap();
            let (mut rung, late) = self.0.1.wait_timeout_while(rung, Duration::from_secs(5), |r| !*r).unwrap();
            assert!(!late.timed_out(), "nothing woke the monitor");
            *rung = false;
            drop(rung);
            m.pump();
        }
    }
}

#[test]
fn deliveries_are_tried_again_then_given_up() {
    let left = Cell::new(2);
    let (channel, sent) = channel(4, move |n| {
        let ok = n.health != Health::Silent && left.replace(left.get() - 1) <= 0;
        // Answered on another thread, some before the first poll.
        let (done, answer) = promise();
        std::thread::spawn(move || done(if ok { Ok(()) } else { Err("no route".to_string()) }));
        Box::pin(answer)
    });
    let mut m = Monitor::new(10, Limits::default(), channel);
    let bell = Bell::on(&mut m);
    m.ingest(many(1.0, "api", 100, 50, 20.0));
    assert_eq!(m.pending(), 1);
    bell.pump_until(&mut m, |m| m.pending() == 0);
    assert_eq!(m.log(), ["00:00:01 #1 api failing: 50.0% of 100 requests", "#1 delivered on try 3"]);
    m.advance(20.0);
    bell.pump_until(&mut m, |m| m.pending() == 0);
    assert_eq!(m.log(), ["00:00:20 #2 api silent: no requests", "#2 not delivered: no route (4 tries)"]);
    assert_eq!(sent.borrow().len(), 3 + 4);
}

#[test]
fn a_delivery_outlives_its_service() {
    let answers = Rc::new(RefCell::new(Vec::new()));
    let kept = answers.clone();
    let (channel, _) = channel(1, move |_| {
        let (done, answer) = promise();
        kept.borrow_mut().push(done);
        Box::pin(answer)
    });
    let mut m = Monitor::new(1, Limits::default(), channel);
    m.ingest(many(1.0, "api", 100, 50, 20.0));
    m.advance(5.0);
    m.advance(100.0);
    assert!(m.report().is_empty(), "forgotten");
    assert_eq!(m.pending(), 2);
    answers.borrow_mut().drain(..).for_each(|done| done(Ok(())));
    m.pump();
    assert_eq!(m.pending(), 0);
    // It may come back.
    m.ingest(many(101.0, "api", 30, 0, 20.0));
    assert_eq!((m.report().len(), m.report()[0].count, m.report()[0].health), (1, 30, Health::Healthy));
}

#[test]
fn threads_send_events() {
    let (channel, _) = answered();
    let mut m = Monitor::new(60, Limits::default(), channel);
    let bell = Bell::on(&mut m);
    let threads: Vec<_> = (0..4)
        .map(|t| {
            let send = m.sender();
            std::thread::spawn(move || (0..500).for_each(|i| send(vec![event(1.0 + i as f64 / 100.0, ["a", "b"][t % 2], false, 1.0)])))
        })
        .collect();
    bell.pump_until(&mut m, |m| m.report().iter().map(|r| r.count).sum::<u32>() == 2000);
    threads.into_iter().for_each(|t| t.join().unwrap());
    assert_eq!(m.report().iter().map(|r| r.count).collect::<Vec<_>>(), [1000, 1000]);
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

#[test]
fn every_step_agrees_with_a_count_of_the_window() {
    const WINDOW: u64 = 8;
    let seeds = std::env::var("SEEDS").map_or(100, |s| s.parse().unwrap());
    let mut forgotten = 0;
    for seed in 1..=seeds {
        let mut g = Rng(u64::wrapping_mul(seed, 0x9e37_79b9_7f4a_7c15));
        let mut m = Monitor::new(WINDOW, Limits { least: 5, ..Limits::default() }, answered().0);
        let (mut kept, mut now): (Vec<Event>, f64) = (Vec::new(), 100.0);
        for step in 0..120 {
            now += match g.below(20) {
                0 => 100.0,
                1..=4 => 5.0,
                _ => g.below(20) as f64 / 10.0,
            };
            let mut events: Vec<Event> = (0..g.below(12))
                .map(|_| Event {
                    // Some out of order, some too late.
                    ts: now - g.below(110) as f64 / 10.0,
                    service: ["a", "b", "c"][g.below(3) as usize].into(),
                    route: ["/x", "/y", "/z", "/w"][g.below(4) as usize].into(),
                    failed: g.below(6) == 0,
                    ms: g.below(3000) as f64,
                })
                .collect();
            events.push(event(now, "a", false, 7.0));
            m.ingest(events.clone());
            kept.extend(events.into_iter().filter(|e| e.ts > now - WINDOW as f64));
            // The monitor drops whole seconds.
            kept.retain(|e| e.ts.floor() + 1.0 > now - WINDOW as f64);

            let mut want: BTreeMap<&str, (u32, u32, BTreeMap<&str, (u32, u64)>)> = BTreeMap::new();
            for e in &kept {
                let w = want.entry(&e.service).or_default();
                w.0 += 1;
                w.1 += e.failed as u32;
                let r = w.2.entry(&e.route).or_default();
                *r = (r.0 + 1, r.1 + e.ms as u64 * 1000);
            }
            for row in m.report() {
                let empty = Default::default();
                let w = want.remove(&*row.service).unwrap_or(empty);
                let at = format!("seed {seed} step {step} {}", row.service);
                assert_eq!((row.count, (row.failure_rate * row.count as f64).round() as u32), (w.0, w.1), "{at}");
                let mut mss: Vec<f64> = kept.iter().filter(|e| e.service == row.service).map(|e| e.ms.max(1.0)).collect();
                mss.sort_by(f64::total_cmp);
                if let Some(p95) = mss.get((mss.len() as f64 * 0.95).ceil() as usize - (!mss.is_empty()) as usize) {
                    assert!(row.p95 >= p95 * 0.999 && row.p95 <= p95 * 1.1, "{at}: p95 {} for {p95}", row.p95);
                }
                // Routes tie on time in any order: compare the times.
                let mut most: Vec<u64> = w.2.values().map(|r| r.1).collect();
                most.sort_by(|a, b| b.cmp(a));
                most.truncate(3);
                let got: Vec<u64> = row.routes.iter().map(|r| (r.1 as f64 * r.2 * 1000.0).round() as u64).collect();
                assert_eq!(got, most, "{at}");
            }
            assert!(want.is_empty(), "seed {seed} step {step}: missing {want:?}");
        }
        forgotten += m.log().iter().filter(|l| l.contains("forgotten")).count();
    }
    assert!(forgotten > 50, "services come and go: {forgotten}");
}
