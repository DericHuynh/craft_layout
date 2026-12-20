mod workload;

use std::borrow::Cow;
use std::path::PathBuf;

use rune::text::TextSystem;
use rune::{
    Color, Cx, El, Env, GrowthSpec, Ime, Runtime, ScrollSpec, TextEdit, TextStyle, col, row, text,
};
use rune_kit_core::{Kit, code_editor::CodeEditor};
use workload::{
    EDITOR_HEIGHT, Editor, HEADER, HEIGHT, LINE, LINES, Project, ROW, SIDEBAR, State, Tree, WIDTH,
};

static INTER: &[u8] = include_bytes!(env!("EDITOR_FONT"));

fn color(value: u32) -> Color {
    let channel = |shift| ((value >> shift) & 255u32) as f32 / 255.0;
    Color {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.0,
    }
}

struct Model {
    root: PathBuf,
    kit: Kit,
    code: TextEdit,
    project: Option<Project>,
}

impl Model {
    fn name(&self) -> &str {
        self.project.as_ref().map_or("No project", Project::name)
    }

    fn select(&mut self, index: usize) {
        let project = self.project.as_mut().unwrap();
        if project.active == Some(index) {
            return;
        }
        let mut buffer = std::mem::take(&mut self.code.text);
        project.select(index, &mut buffer);
        self.code = TextEdit::new("");
        self.code.text = buffer;
    }
}

fn view(model: &Model, _: &mut Cx<Model>) -> El {
    let toolbar = row()
        .w_full()
        .h(HEADER)
        .center_y()
        .fill(color(0xe9edf1))
        .children([Tree::Ui, Tree::Reactive].into_iter().map(|tree| {
            row()
                .w(120.0)
                .h_full()
                .px(8.0)
                .center_y()
                .child(text(tree.label()))
                .on_press(move |model: &mut Model| {
                    model.project = Some(Project::open(&model.root, tree));
                    model.code = TextEdit::new("");
                })
        }))
        .child(text(model.name()));
    let files = model
        .project
        .as_ref()
        .map_or(0, |project| project.files.len());
    let explorer = col()
        .key("explorer")
        .w(SIDEBAR)
        .h(HEIGHT - HEADER)
        .fill(color(0xf2f4f7))
        .scroll(ScrollSpec::default())
        .scroll_anchor_off_top()
        .child(
            col()
                .key("file-rows")
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows(
                    files,
                    ROW,
                    |model: &Model, index| {
                        Cow::Borrowed(model.project.as_ref().unwrap().files[index].as_str())
                    },
                    |model: &Model, index| {
                        row()
                            .w_full()
                            .h(ROW)
                            .px(8.0)
                            .center_y()
                            .child(text(model.project.as_ref().unwrap().files[index].as_str()))
                            .on_press(move |model: &mut Model| model.select(index))
                    },
                ),
        );
    let style = TextStyle {
        line_height: LINE,
        ..model.kit.ty.mono
    };
    let editor = CodeEditor::new(&model.code)
        .key("editor")
        .rows(LINES)
        .height(EDITOR_HEIGHT)
        .style(style)
        .language("rust")
        .caret_blink(false)
        .on_edit(|model: &mut Model| &mut model.code)
        .build(&model.kit);
    col()
        .w_full()
        .h_full()
        .fill(Color::WHITE)
        .color(color(0x24292f))
        .child(toolbar)
        .child(
            row()
                .w_full()
                .h(HEIGHT - HEADER)
                .child(explorer)
                .child(col().grow(1.0).min_w(0.0).child(editor)),
        )
}

struct App {
    runtime: Runtime<Model>,
}

impl App {
    fn start(root: PathBuf) -> (Self, usize) {
        let mut fonts = TextSystem::new(&[INTER], ("Inter Variable", "Inter Variable"));
        fonts.set_respect_user_font_smoothing(false);
        let model = Model {
            root,
            kit: Kit::neutral(false),
            code: TextEdit::new(""),
            project: None,
        };
        let mut runtime =
            Runtime::with_text(model, view, (WIDTH, HEIGHT), Env::new(false, 1.0), fonts);
        runtime.set_wheel_glide(false);
        runtime.set_trackpad_momentum(false);
        let mut app = Self { runtime };
        let frames = app.present();
        (app, frames)
    }

    fn present(&mut self) -> usize {
        let before = self.runtime.paint_count();
        for _ in 0..240 {
            let animating = self.runtime.frame(1.0 / 60.0);
            std::hint::black_box(self.runtime.instances());
            if !animating && !self.runtime.has_pending_input() {
                return self.runtime.paint_count().wrapping_sub(before) as usize;
            }
        }
        panic!("Rune did not settle");
    }
}

impl Editor for App {
    fn click(&mut self, x: f32, y: f32) -> usize {
        self.runtime.pointer_move(x, y);
        self.runtime.pointer_down(x, y);
        self.runtime.pointer_up(x, y);
        self.present()
    }

    fn scroll(&mut self, pixels: f32) -> usize {
        self.runtime
            .wheel_xy(SIDEBAR + 86.0, HEADER + 200.0, 0.0, -pixels);
        self.present()
    }

    fn select_caret(&mut self, byte: usize, _: usize) {
        self.runtime.state.code.anchor = byte;
        self.runtime.state.code.focus = byte;
        self.present();
    }

    fn type_text(&mut self, text: &str) -> usize {
        self.runtime.ime(Ime::Commit(text.into()));
        self.present()
    }

    fn state(&mut self) -> State {
        State {
            name: self.runtime.state.name().to_owned(),
            text: self.runtime.state.code.text.clone(),
            scroll: self
                .runtime
                .scroll_offset_f64("scroll")
                .map_or(0.0, |p| p.1.abs() as f32),
        }
    }
}

fn main() {
    workload::run(App::start, None);
}
