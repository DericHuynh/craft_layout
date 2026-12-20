//! Shared project-editor workload and correctness checks for each adapter.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const WIDTH: f32 = 1024.0;
pub const HEIGHT: f32 = 768.0;
pub const SIDEBAR: f32 = 234.0;
pub const HEADER: f32 = 44.0;
pub const ROW: f32 = 24.0;
pub const LINE: f32 = 20.0;
pub const LINES: usize = 33;
pub const EDITOR_HEIGHT: f32 = LINES as f32 * LINE + 16.0;
const EDIT: &str = "/* replay edit */";
const WHEEL_INPUTS: usize = 6;
const WHEEL_DELTA: f32 = 120.0;

#[derive(Clone, Copy, Debug)]
pub enum Tree {
    Ui,
    Reactive,
}

impl Tree {
    pub fn path(self) -> &'static str {
        match self {
            Self::Ui => "ui/src",
            Self::Reactive => "reactive/planes/src",
        }
    }

    pub fn featured(self) -> [&'static str; 2] {
        match self {
            Self::Ui => ["rx/text_input.rs", "web/mod.rs"],
            Self::Reactive => ["lib.rs", "par.rs"],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ui => "UI project",
            Self::Reactive => "Reactive project",
        }
    }
}

pub struct Project {
    root: PathBuf,
    pub tree: Tree,
    pub files: Vec<String>,
    pub active: Option<usize>,
    unsaved: HashMap<usize, String>,
}

impl Project {
    pub fn open(root: &Path, tree: Tree) -> Self {
        fn walk(base: &Path, directory: &Path, files: &mut Vec<String>) {
            for entry in directory.read_dir().expect("read project directory") {
                let entry = entry.expect("read directory entry");
                let path = entry.path();
                let kind = entry.file_type().unwrap();
                if kind.is_dir() {
                    walk(base, &path, files);
                } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "rs") {
                    files.push(
                        path.strip_prefix(base)
                            .unwrap()
                            .to_str()
                            .unwrap()
                            .to_owned(),
                    );
                }
            }
        }
        let root = root.join(tree.path());
        let mut files = Vec::new();
        walk(&root, &root, &mut files);
        files.sort_unstable();
        for (position, name) in tree.featured().into_iter().enumerate() {
            let index = files[position..]
                .binary_search_by(|path| path.as_str().cmp(name))
                .expect("featured source file")
                + position;
            let name = files.remove(index);
            files.insert(position, name);
        }
        Self {
            root,
            tree,
            files,
            active: None,
            unsaved: HashMap::new(),
        }
    }

    pub fn select(&mut self, index: usize, current: &mut String) {
        if self.active == Some(index) {
            return;
        }
        let loaded = self.unsaved.remove(&index).unwrap_or_else(|| {
            std::fs::read_to_string(self.root.join(&self.files[index])).expect("open source file")
        });
        let previous = std::mem::replace(current, loaded);
        if let Some(previous_index) = self.active.replace(index) {
            self.unsaved.insert(previous_index, previous);
        }
    }

    pub fn name(&self) -> &str {
        self.active
            .map_or(self.tree.label(), |index| self.files[index].as_str())
    }
}

#[derive(Debug)]
pub struct State {
    pub name: String,
    pub text: String,
    pub scroll: f32,
}

pub trait Editor {
    fn click(&mut self, x: f32, y: f32) -> usize;
    fn scroll(&mut self, pixels: f32) -> usize;
    fn select_caret(&mut self, byte: usize, utf16: usize);
    fn type_text(&mut self, text: &str) -> usize;
    fn state(&mut self) -> State;
}

fn edit_offset(original: &str, edited: &str) -> usize {
    assert_eq!(
        edited.len(),
        original.len() + EDIT.len(),
        "one committed edit"
    );
    let at = edited.find(EDIT).expect("edit text");
    assert_eq!(edited.get(..at), original.get(..at), "prefix preserved");
    assert_eq!(
        edited.get(at + EDIT.len()..),
        original.get(at..),
        "rest of buffer preserved"
    );
    at
}

pub type Trace = fn() -> Vec<(&'static str, f64, u64)>;

pub fn run<E: Editor>(mut start: impl FnMut(PathBuf) -> (E, usize), trace: Option<Trace>) {
    let root = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .expect("pass the Craft checkout as the fixture root");
    let count = |key, fallback| {
        std::env::var(key)
            .ok()
            .map_or(fallback, |n| n.parse::<usize>().unwrap())
    };
    let warmup = count("EDITOR_WARMUP", 4);
    let samples = count("EDITOR_SAMPLES", 25);
    let source = |tree: Tree, index: usize| {
        std::fs::read_to_string(root.join(tree.path()).join(tree.featured()[index])).unwrap()
    };
    let original = source(Tree::Ui, 0);
    let alternate = source(Tree::Ui, 1);
    let large = source(Tree::Reactive, 0);
    for index in 0..warmup + samples {
        let mut series = Vec::<(&str, Duration, usize)>::new();
        let now = Instant::now();
        let (mut app, frames) = start(root.clone());
        series.push(("startup", now.elapsed(), frames));
        let emit_trace = |name: &str| {
            if let Some(take) = trace {
                for (stage, ms, calls) in take() {
                    println!("TRACE {name} {stage} {ms:.6} {calls}");
                }
            }
        };
        emit_trace("startup");

        let mut record = |name, op: &mut dyn FnMut() -> usize| {
            if let Some(take) = trace {
                take();
            }
            let now = Instant::now();
            let frames = op();
            series.push((name, now.elapsed(), frames));
            emit_trace(name);
        };
        let file_y = |row: usize| HEADER + ROW * (row as f32 + 0.5);

        record("open_project", &mut || app.click(48.0, HEADER / 2.0));
        assert_eq!(app.state().name, Tree::Ui.label());
        record("open_file", &mut || app.click(48.0, file_y(0)));
        let opened = app.state();
        assert_eq!(opened.name, Tree::Ui.featured()[0]);
        assert_eq!(opened.text, original, "open first file");

        for _ in 0..WHEEL_INPUTS {
            record("wheel_frame", &mut || app.scroll(WHEEL_DELTA));
        }
        let after_scroll = app.state().scroll;
        assert!(
            after_scroll >= opened.scroll + 3.0 * LINE,
            "wheel moved the editor: {} -> {after_scroll}",
            opened.scroll
        );

        // Place the caret in the scrolled viewport, then record each committed
        // character and the frame it produces, as a typing burst.
        app.click(SIDEBAR + 86.0, HEADER + 4.5 * LINE);
        let at = original.match_indices('\n').nth(38).unwrap().0 + 1;
        app.select_caret(at, original[..at].encode_utf16().count());
        for character in EDIT.chars() {
            let mut utf8 = [0u8; 4];
            let typed = character.encode_utf8(&mut utf8);
            record("edit_key", &mut || app.type_text(typed));
        }
        let edited = app.state().text;
        assert_eq!(
            edit_offset(&original, &edited),
            at,
            "edit was placed at the same byte"
        );

        record("switch_file", &mut || app.click(48.0, file_y(1)));
        assert_eq!(app.state().text, alternate, "second file loaded");
        record("reopen_file", &mut || app.click(48.0, file_y(0)));
        assert_eq!(
            app.state().text,
            edited,
            "unsaved edit survived switching buffers"
        );

        record("switch_project", &mut || app.click(168.0, HEADER / 2.0));
        assert_eq!(app.state().name, Tree::Reactive.label());
        record("open_large_file", &mut || app.click(48.0, file_y(0)));
        assert_eq!(app.state().text, large, "large file loaded");

        if index >= warmup {
            for (name, elapsed, emitted) in series {
                assert!(emitted > 0, "{name} must produce a frame");
                println!(
                    "SAMPLE {name} {} {} {emitted}",
                    index - warmup + 1,
                    elapsed.as_nanos()
                );
            }
        }
    }
}
