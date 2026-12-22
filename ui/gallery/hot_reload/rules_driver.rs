// Appended to the staged gallery's main.rs. The external editor drives the
// file watcher and sends only the expected result of each edit over stdin.
#[derive(Default)]
struct GalleryProbes {
    shown: std::sync::atomic::AtomicUsize,
    tags: std::sync::atomic::AtomicUsize,
}

fn gallery_probes() -> std::sync::Arc<GalleryProbes> {
    static PROBES: std::sync::OnceLock<std::sync::Arc<GalleryProbes>> = std::sync::OnceLock::new();
    PROBES.get_or_init(Default::default).clone()
}

impl GalleryProbes {
    fn reads(&self) -> (usize, usize) {
        use std::sync::atomic::Ordering::Relaxed;
        (self.shown.load(Relaxed), self.tags.load(Relaxed))
    }
}

fn task_window(draft: &str, checked: bool) -> craft_ui::web::WebApp {
    let mut window = craft_ui::web::WebApp::rx(1280., 820., app);
    if checked {
        window.check_frames();
    }
    window.frame(0.);
    window
        .harness()
        .click(Page::Tasks)
        .click("#Ids::NewTask")
        .type_text("Keep this order")
        .press(craft_ui::events::Key::Enter)
        .click("#Ids::NewTask")
        .type_text(draft);
    window.frame(16.);
    assert_draft(&mut window, "1 of 5 done", draft);
    let _ = window.harness().work();
    window
}

fn assert_draft(window: &mut craft_ui::web::WebApp, label: &str, draft: &str) {
    let h = window.harness();
    assert!(h.exists(label), "missing label {label}");
    assert!(h.bounds(label).width > 0.);
    assert!(h.exists("Keep this order"));
    assert_eq!(h.value("#Ids::NewTask"), draft);
    assert!(h.is_focused("#Ids::NewTask"));
    assert!(
        h.accessibility()
            .iter()
            .any(|node| node.value_text.as_deref() == Some(label)),
        "stale progress accessibility value, expected {label}"
    );
}

fn memory_kib() -> (u64, u64) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let read = |name: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .parse::<u64>()
            .unwrap()
    };
    (read("VmRSS:"), read("VmHWM:"))
}

#[cfg(feature = "hot-reload")]
fn main() {
    use std::time::{Duration, Instant};
    // SAFETY: only the test's local editor writes the staged module. Its
    // functions are pure, accept and return scalars and never retain state.
    let watcher =
        unsafe { pages::tasks::watch_rules(std::path::Path::new("src/pages/task_rules.rs")) }
            .unwrap();
    let pid = std::process::id();
    let catalog = tests::all();
    assert!(catalog.len() > 1400);
    let probes = gallery_probes();
    // Keep the second graph asleep across edits. Its drafts are deliberately
    // distinct so an accidental state transfer between windows is observable.
    let checked = std::env::var("CRAFT_LIVE_FRAMES").as_deref() != Ok("1");
    let mut peer = task_window("Peer draft", true);
    let mut window = task_window("Unsent draft", checked);
    let field = window.harness().bounds("#Ids::NewTask");
    let (shown, tags) = probes.reads();
    assert!(shown >= 2 && tags >= 10, "missing Tasks probes");
    let (rss, peak) = memory_kib();
    println!(
        "GALLERY_READY pid={pid} cases={} shown={shown} tags={tags} rss_kib={rss} peak_kib={peak} checked={checked}",
        catalog.len()
    );

    let mut generation = 0;
    let mut frame = 16.;
    let mut draft = "Unsent draft";
    let mut previous = String::from("1 of 5 done");
    let mut sibling_reads = probes.reads();
    for line in std::io::stdin().lines() {
        let line = line.unwrap();
        if line == "QUIT" {
            break;
        }
        let mut words = line.split_whitespace();
        let stage = words.next().unwrap();
        let count: usize = words.next().unwrap().parse().unwrap();
        let total: usize = words.next().unwrap().parse().unwrap();
        assert!(words.next().is_none());
        let label = format!("{count} of {total} done");
        let report = watcher
            .recv_timeout(Duration::from_secs(120))
            .expect("watcher did not report the edit");
        let (build_us, load_us, bytes) = if stage == "REJECT" {
            let Err(error) = report else {
                panic!("incompatible patch accepted")
            };
            eprintln!(
                "GALLERY_REJECTED {}",
                error.lines().next().unwrap_or_default()
            );
            assert_eq!(previous, label, "rejection must preserve the active rule");
            (0, 0, 0)
        } else {
            let report = report.unwrap_or_else(|error| panic!("{stage} failed: {error}"));
            assert!(
                report.generation > generation,
                "stale generation on {stage}"
            );
            generation = report.generation;
            (
                report.build.as_micros(),
                report.load.as_micros(),
                report.bytes,
            )
        };

        // No harness calls between publication and this first actual frame.
        // The default mode compares incremental painting with a full repaint.
        // CRAFT_LIVE_FRAMES=1 skips only that comparison in the primary window.
        frame += 16.;
        let start = Instant::now();
        let drew = window.frame(frame).is_some();
        let frame_us = start.elapsed().as_micros();
        println!("GALLERY_FRAME pid={pid} stage={stage}");
        let verify = Instant::now();
        assert!(drew || previous == label, "missed first paint for {stage}");
        assert_draft(&mut window, &label, draft);
        assert_eq!(window.harness().bounds("#Ids::NewTask"), field);
        let work = window.harness().work();
        let (shown, tags) = probes.reads();
        assert_eq!((shown, tags), sibling_reads, "sibling work after {stage}");
        let verify_us = verify.elapsed().as_micros();

        let post = Instant::now();
        previous = label;
        if matches!(stage, "ACTION" | "RESTORE") {
            let changed = stage == "ACTION";
            peer.frame(frame);
            assert_draft(
                &mut peer,
                &previous,
                if changed { "Peer draft" } else { "Peer last" },
            );
            assert_eq!(probes.reads(), sibling_reads, "sleeping graph rebuilt rows");
            // Both pre-existing buttons must dispatch the same generation.
            let submitted = if changed {
                "UNSENT DRAFT"
            } else {
                "Last draft"
            };
            let peer_submitted = if changed { "PEER DRAFT" } else { "Peer last" };
            for (app, text, next) in [
                (&mut window, submitted, "Last draft"),
                (&mut peer, peer_submitted, "Peer last"),
            ] {
                let h = app.harness();
                h.click("#Ids::Add");
                assert!(h.exists(text), "stale Add handler after {stage}");
                assert_eq!(h.value("#Ids::NewTask"), "");
                if changed {
                    h.click("#Ids::NewTask").type_text(next);
                }
                app.frame(frame);
                let _ = app.harness().work();
            }
            draft = "Last draft";
            sibling_reads = probes.reads();
        }
        let post_us = post.elapsed().as_micros();
        let (rss, peak) = memory_kib();
        println!(
            "GALLERY_SAMPLE pid={pid} stage={stage} generation={generation} build_us={build_us} load_us={load_us} bytes={bytes} frame_us={frame_us} verify_us={verify_us} layout={} painted={} reused={} shown={shown} tags={tags} rss_kib={rss} peak_kib={peak} post_us={post_us}",
            work.layout, work.painted, work.reused
        );
    }
    drop(watcher);
    let h = window.harness();
    assert!(h.exists("UNSENT DRAFT") && h.exists("Last draft") && h.exists("1 of 7 done"));
    h.click("#Ids::Toggle(5)");
    assert!(h.exists("2 of 7 done"));
    h.click(Page::Dashboard).click(Page::Tasks);
    assert!(h.exists("Keep this order") && h.exists("2 of 7 done"));
    window.frame(frame + 16.);
    window.resize(620., 820.);
    window.frame(frame + 32.);
    window.resize(1280., 820.);
    window.frame(frame + 48.);
    assert!(peer.harness().exists("1 of 7 done"));
    println!("GALLERY_INTERACTIONS pid={pid} windows=2");

    let mut failures = Vec::new();
    for (i, case) in catalog.iter().enumerate() {
        let run = case.run();
        if !run.passed() || run.steps.is_empty() {
            failures.push((case.path(), run.message));
        }
        if (i + 1) % 100 == 0 {
            println!("GALLERY_TESTS {}", i + 1);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    assert!(window.harness().exists("Keep this order"));
    assert!(peer.harness().exists("PEER DRAFT"));
    println!("GALLERY_PASS pid={pid} cases={}", catalog.len());
}
