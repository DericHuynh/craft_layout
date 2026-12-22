// Compiled into the same binary as the gallery by test.py. Keep the
// original harness alive through both edit/undo pairs and the entire catalog.
#[derive(Default)]
struct GalleryProbes {
    shown: std::sync::atomic::AtomicUsize,
    tags: std::sync::atomic::AtomicUsize,
}

// Capture this Arc in the mounted callbacks. Thread-local storage in
// the binary crate cannot be linked into the CLI's Linux patch library.
fn gallery_probes() -> std::sync::Arc<GalleryProbes> {
    static PROBES: std::sync::OnceLock<std::sync::Arc<GalleryProbes>> = std::sync::OnceLock::new();
    PROBES.get_or_init(Default::default).clone()
}

fn main() {
    craft_ui::hot::watch_sources!();
    use craft_ui::{events::Key, web::WebApp};
    use std::time::{Duration, Instant};
    static HOST: std::sync::OnceLock<std::thread::Thread> = std::sync::OnceLock::new();
    HOST.set(std::thread::current()).unwrap();
    craft_ui::rx::set_task_waker(|| HOST.get().unwrap().unpark());
    let pid = std::process::id();
    let probes = gallery_probes();
    let mut window = WebApp::rx(1280., 820., app);
    window.check_frames();
    window.frame(0.);
    let h = window.harness();
    assert!(tests::all().len() > 1400);
    h.click(Page::Tasks)
        .click("#Ids::NewTask")
        .type_text("Keep this order")
        .press(Key::Enter);
    h.click("#Ids::NewTask").type_text("Unsent draft");
    assert!(h.exists("1 of 5 done"));
    assert!(h.is_focused("#Ids::NewTask"));
    window.frame(16.);
    let field = window.harness().bounds("#Ids::NewTask");
    let _ = window.harness().work();
    let shown = probes.shown.load(std::sync::atomic::Ordering::Relaxed);
    let tags = probes.tags.load(std::sync::atomic::Ordering::Relaxed);
    assert!(shown > 0 && tags >= 5, "missing Tasks probes");
    println!(
        "GALLERY_READY pid={pid} cases={} shown={shown} tags={tags}",
        tests::all().len()
    );

    let mut frame = 16.;
    for (stage, label, draft) in [
        ("ISOLATED", "4 of 5 done", "Unsent draft"),
        ("UNDONE", "1 of 5 done", "Unsent draft"),
        ("PATCHED", "4 of 5 done", "Unsent draft"),
        ("RESTORED", "1 of 6 done", "Last draft"),
    ] {
        let start = Instant::now();
        loop {
            assert!(start.elapsed() < Duration::from_secs(180), "missed {stage}");
            std::thread::park_timeout(Duration::from_secs(2));
            frame += 16.;
            let frame_start = Instant::now();
            window.frame(frame);
            let frame_us = frame_start.elapsed().as_micros();
            let h = window.harness();
            if !h.exists(label) {
                let _ = h.work();
                continue;
            }
            assert!(h.exists("Keep this order"));
            assert_eq!(h.value("#Ids::NewTask"), draft);
            assert!(h.is_focused("#Ids::NewTask"));
            assert!(h.bounds(label).width > 0.);
            assert!(
                h.accessibility()
                    .iter()
                    .any(|node| node.value_text.as_deref() == Some(label))
            );
            let work = h.work();
            let elapsed_ms = start.elapsed().as_millis();
            let observed = (
                probes.shown.load(std::sync::atomic::Ordering::Relaxed),
                probes.tags.load(std::sync::atomic::Ordering::Relaxed),
            );
            println!(
                "GALLERY_WORK stage={stage} elapsed_ms={elapsed_ms} frame_us={frame_us} shown={} tags={} layout={} painted={} reused={}",
                observed.0, observed.1, work.layout, work.painted, work.reused,
            );
            if matches!(stage, "ISOLATED" | "UNDONE") {
                // The task rows and the completion count read the same
                // input. Only the completion rule changed, in either direction.
                assert_eq!(observed, (shown, tags), "sibling work after {stage}");
                assert_eq!(h.bounds("#Ids::NewTask"), field);
                println!("GALLERY_{stage} pid={pid} label={label}");
                break;
            }
            // The same already-mounted button must use the changed
            // handler, then the original handler after the second edit.
            h.click("#Ids::Add");
            let submitted = if stage == "PATCHED" {
                "UNSENT DRAFT"
            } else {
                "Last draft"
            };
            assert!(h.exists(submitted), "stale Add handler after {stage}");
            if stage == "PATCHED" {
                assert!(h.exists("5 of 6 done"));
                h.click("#Ids::NewTask").type_text("Last draft");
            }
            let _ = h.work();
            println!("GALLERY_{stage} pid={pid} label={label} submitted={submitted}");
            break;
        }
    }
    let h = window.harness();
    assert!(h.exists("UNSENT DRAFT") && h.exists("1 of 7 done"));
    h.click("#Ids::Toggle(5)");
    assert!(h.exists("2 of 7 done"));
    h.click(Page::Dashboard).click(Page::Tasks);
    assert!(h.exists("Keep this order") && h.exists("2 of 7 done"));
    window.frame(frame + 16.);
    window.resize(620., 820.);
    window.frame(frame + 32.);
    window.resize(1280., 820.);
    window.frame(frame + 48.);
    println!("GALLERY_INTERACTIONS pid={pid}");

    let catalog = tests::all();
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
    println!("GALLERY_PASS pid={pid} cases={}", catalog.len());
}
