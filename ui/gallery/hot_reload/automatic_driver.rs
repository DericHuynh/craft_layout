// Appended to the staged gallery binary. Edit requests are outbound only.
// No edit is sent to the app except by saving ordinary Rust in tasks.rs.
use craft_ui::view::ElementRef;
use craft_ui::web::WebApp;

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

struct TasksWindow {
    app: WebApp,
    draft: &'static str,
    mounted: [ElementRef; 7],
}

fn mounted(app: &mut WebApp) -> [ElementRef; 7] {
    let h = app.harness();
    [
        "#Ids::NewTask",
        "#Ids::Add",
        "#Ids::Toggle(1)",
        "#Ids::Toggle(2)",
        "#Ids::Toggle(3)",
        "#Ids::Toggle(4)",
        "#Ids::Toggle(5)",
    ]
    .map(|id| h.element(id).unwrap_or_else(|| panic!("missing {id}")))
}

impl TasksWindow {
    fn new(draft: &'static str) -> Self {
        let mut window = WebApp::rx(1280., 820., app);
        window.check_frames();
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
        let mut page = Self {
            mounted: mounted(&mut window),
            app: window,
            draft,
        };
        page.check(1, 5, false);
        page
    }

    fn check(&mut self, count: usize, total: usize, column: bool) {
        const EXTRA: &str = "Live progress";
        let label = format!("{count} of {total} done");
        assert_eq!(mounted(&mut self.app), self.mounted, "controls remounted");
        let h = self.app.harness();
        assert_eq!(h.value("#Ids::NewTask"), self.draft);
        assert!(h.is_focused("#Ids::NewTask"));
        assert!(h.exists("Keep this order"));
        assert!(h.exists(label.as_str()), "missing visible {label}");
        assert_eq!(h.exists(EXTRA), column);
        let nodes = h.accessibility();
        let bar = nodes
            .iter()
            .find(|node| node.role == craft_ui::a11y::Role::ProgressBar && node.name == "Tasks")
            .expect("Tasks progress bar");
        assert_eq!(bar.value_text.as_deref(), Some(label.as_str()));
        let [value, min, max] = bar.value.unwrap();
        assert_eq!([min, max], [0., 100.]);
        assert!((value - 100. * count as f32 / total as f32).abs() < 0.01);

        // The progress bar and its existing caption must move onto the
        // correct axis, including the requested gap, on the very first frame.
        let group = h.bounds("#Ids::Progress");
        let text = h.bounds(label.as_str());
        let bar = bar.bounds;
        assert!(text.width > 0. && bar.width > 0.);
        if column {
            let extra = h.bounds(EXTRA);
            assert!(extra.width > 0. && extra.height > 0. && extra.y + extra.height <= 820.);
            assert!(
                (text.y - bar.y - bar.height - 16.).abs() < 1.,
                "{bar:?} {text:?}"
            );
            assert!(
                (extra.y - text.y - text.height - 16.).abs() < 1.,
                "{text:?} {extra:?}"
            );
            assert!(group.height >= bar.height + text.height + extra.height + 31.);
        } else {
            assert!(
                (text.x - bar.x - bar.width - 12.).abs() < 1.,
                "{bar:?} {text:?}"
            );
            assert!(group.width >= bar.width + text.width + 11.);
        }
    }

    fn submit(&mut self, frame: f64, expected: &str, next: &'static str) {
        let h = self.app.harness();
        h.click("#Ids::Add");
        assert!(h.exists(expected), "mounted Add did not insert {expected}");
        assert_eq!(h.value("#Ids::NewTask"), "");
        h.click("#Ids::NewTask").type_text(next);
        self.draft = next;
        self.app.frame(frame);
    }
}

fn main() {
    use std::time::Duration;
    let watcher = watch_gallery().unwrap();
    let pid = std::process::id();
    let catalog = tests::all();
    assert!(catalog.len() >= 1467);
    let probes = gallery_probes();
    let mut peer = TasksWindow::new("Peer draft");
    let mut window = TasksWindow::new("Unsent draft");
    let mut siblings = probes.reads();
    assert!(siblings.0 >= 2 && siblings.1 >= 10, "missing Tasks probes");
    let mut generation = 0;
    let mut frame = 16.;
    for stage in [
        "COUNT",
        "UNDO_COUNT",
        "LAYOUT",
        "UNDO_LAYOUT",
        "MIXED",
        "REJECT_CAPTURE",
        "REJECT_LOGIC",
        "RESTORE",
        "ACTION",
        "UNDO_ACTION",
    ] {
        println!("GALLERY_EDIT pid={pid} stage={stage}");
        let report = watcher
            .recv_timeout(Duration::from_secs(120))
            .expect("missing edit");
        let rejected = stage.starts_with("REJECT_");
        if rejected {
            let error = report.expect_err("unsafe partial edit accepted");
            eprintln!("GALLERY_REJECTED {stage} {error}");
        } else {
            let updated = report.unwrap_or_else(|error| panic!("{stage}: {error}"));
            assert!(updated > generation, "stale generation for {stage}");
            generation = updated;
        }

        // Do not query or settle either graph until the actual frame.
        frame += 16.;
        let painted = window.app.frame(frame).is_some();
        let action_only = matches!(stage, "ACTION" | "UNDO_ACTION");
        assert!(
            painted || rejected || action_only,
            "missed first paint for {stage}"
        );
        let count = if matches!(stage, "COUNT" | "MIXED") || rejected {
            4
        } else {
            1
        };
        let total = match stage {
            "RESTORE" => 6,
            "ACTION" => 7,
            "UNDO_ACTION" => 8,
            _ => 5,
        };
        let column = matches!(stage, "LAYOUT" | "MIXED") || rejected;
        window.check(count, total, column);
        assert_eq!(probes.reads(), siblings, "sibling work after {stage}");

        // The peer slept through several generations. Both graphs must
        // still have the complete last good edit after rejected saves.
        if matches!(stage, "REJECT_LOGIC" | "RESTORE") {
            peer.app.frame(frame);
            peer.check(count, total, column);
            assert_eq!(probes.reads(), siblings, "sleeping graph rebuilt rows");
            if rejected {
                window.submit(frame, "UNSENT DRAFT", "Last draft");
                peer.submit(frame, "PEER DRAFT", "Peer last");
                window.check(5, 6, true);
                peer.check(5, 6, true);
            } else {
                window.submit(frame, "Last draft", "Next draft");
                peer.submit(frame, "Peer last", "Next peer");
                window.check(1, 7, false);
                peer.check(1, 7, false);
            }
            siblings = probes.reads();
        }
        if action_only {
            // Editing just the shared closure need not invalidate paint.
            // Dispatch through the already focused field's Enter listener.
            let h = window.app.harness();
            let expected = if stage == "ACTION" {
                "NEXT DRAFT"
            } else {
                "After undo"
            };
            h.press(craft_ui::events::Key::Enter);
            assert_eq!(h.value("#Ids::NewTask"), "");
            assert!(h.exists(expected), "Enter did not insert {expected}");
            window.draft = "After undo";
            h.click("#Ids::NewTask").type_text(window.draft);
            window.app.frame(frame);
            window.check(1, total + 1, false);
            siblings = probes.reads();
        }
        println!("GALLERY_CHECKED pid={pid} stage={stage} generation={generation}");
    }
    drop(watcher);
    let h = window.app.harness();
    assert!(h.exists("UNSENT DRAFT") && h.exists("Last draft"));
    h.click("#Ids::Toggle(5)");
    assert!(h.exists("2 of 9 done"));
    h.click(Page::Dashboard).click(Page::Tasks);
    assert!(h.exists("Keep this order") && h.exists("2 of 9 done"));
    window.app.frame(frame + 16.);
    window.app.resize(620., 820.);
    window.app.frame(frame + 32.);
    window.app.resize(1280., 820.);
    window.app.frame(frame + 48.);
    assert!(peer.app.harness().exists("1 of 7 done"));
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
    assert!(window.app.harness().exists("Keep this order"));
    assert!(peer.app.harness().exists("PEER DRAFT"));
    println!("GALLERY_PASS pid={pid} cases={}", catalog.len());
}
