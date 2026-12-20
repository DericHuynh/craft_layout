mod workload;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use craft_ui::events::{Modifiers, MouseButton};
use craft_ui::highlight::Language;
use craft_ui::prelude::*;
use craft_ui::rx::components::CodeEditor;
use craft_ui::style::rgb;
use craft_ui::web::WebApp;
use workload::{
    EDITOR_HEIGHT, Editor, HEADER, HEIGHT, LINE, LINES, Project, ROW, SIDEBAR, State, Tree, WIDTH,
};

const _: () = assert!(EDITOR_HEIGHT <= HEIGHT - HEADER);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Id {
    Name,
}
impl Names<kind::Id> for Id {}

fn view<'b>(cx: &mut Ui<'b>, root: PathBuf, position: Rc<Cell<usize>>) -> View<'b> {
    let project = Rc::new(RefCell::new(None::<Project>));
    let files = cx.input(Vec::<String>::new());
    let name = cx.input(String::from("No project"));
    let code = cx.input(String::new());
    let caret = cx.input(0usize);
    let top = cx.input(0usize);
    cx.effect(move |cx| cx[top], move |_, row| position.set(row));
    let toolbar = row()
        .h(px(HEADER))
        .w_full()
        .items_center()
        .bg(rgb(0xe9edf1))
        .children(
            [Tree::Ui, Tree::Reactive]
                .into_iter()
                .map(|tree| {
                    let model = project.clone();
                    let root = root.clone();
                    craft_ui::rx::div()
                        .w(px(120.0))
                        .h_full()
                        .px_2()
                        .justify_center()
                        .child(Text::data(tree.label()))
                        .on(Click, move |cx, _| {
                            let opened = Project::open(&root, tree);
                            cx[files].clone_from(&opened.files);
                            cx[name] = opened.name().to_owned();
                            cx[code].clear();
                            cx[caret] = 0;
                            cx[top] = 0;
                            *model.borrow_mut() = Some(opened);
                        })
                        .into()
                })
                .chain(std::iter::once(
                    text(move |cx| Text::data(cx[name].clone()))
                        .id(Id::Name)
                        .into(),
                ))
                .collect::<Vec<View<'b>>>(),
        );
    let explorer = for_each(move |cx| 0..cx[files].len())
        .virtualized(cx, ROW, move |entry| {
            let index = entry.cx[entry.item];
            let model = project.clone();
            craft_ui::rx::div()
                .h(px(ROW))
                .w_full()
                .px_2()
                .justify_center()
                .text_no_wrap()
                .overflow_hidden()
                .child(text(move |cx| {
                    Text::data(cx[files].get(index).cloned().unwrap_or_default())
                }))
                .on(Click, move |cx, _| {
                    if let Some(opened) = model.borrow_mut().as_mut() {
                        opened.select(index, &mut cx[code]);
                        cx[name] = opened.name().to_owned();
                        cx[caret] = 0;
                        cx[top] = 0;
                    }
                })
                .into()
        })
        .w(px(SIDEBAR))
        .h(px(HEIGHT - HEADER))
        .bg(rgb(0xf2f4f7));
    column()
        .w_full()
        .h_full()
        .child(toolbar)
        .child(
            row().h(px(HEIGHT - HEADER)).w_full().child(explorer).child(
                column().flex_1().min_w_0().child(
                    CodeEditor::new(code)
                        .language(Language::Rust)
                        .rows(LINES as u32)
                        .caret(caret)
                        .scroll_row(top),
                ),
            ),
        )
        .into()
}

struct App {
    web: WebApp,
    clock: f64,
    position: Rc<Cell<usize>>,
}

impl App {
    fn start(root: PathBuf) -> (Self, usize) {
        let position = Rc::new(Cell::new(0));
        let observed = position.clone();
        let mut web = WebApp::measured(WIDTH, HEIGHT, move |cx| view(cx, root, observed));
        if std::env::var_os("EDITOR_FRAME_CHECK").is_some() {
            web.check_frames();
        }
        let mut app = Self {
            web,
            clock: 0.0,
            position,
        };
        let frames = app.present();
        (app, frames)
    }

    fn present(&mut self) -> usize {
        let mut frames = 0;
        for _ in 0..240 {
            self.clock += 1000.0 / 60.0;
            frames += usize::from(self.web.frame(self.clock).is_some());
            if !matches!(self.web.next_wakeup(), craft_ui::app::Wakeup::Frame) {
                return frames;
            }
        }
        panic!("Craft did not settle");
    }
}

impl Editor for App {
    fn click(&mut self, x: f32, y: f32) -> usize {
        let modifiers = Modifiers::default();
        self.web.pointer_move(x, y, modifiers);
        self.web.pointer_down(x, y, MouseButton::Left, modifiers);
        self.web.pointer_up(x, y, MouseButton::Left, modifiers);
        self.present()
    }

    fn scroll(&mut self, pixels: f32) -> usize {
        self.web.wheel(
            SIDEBAR + 86.0,
            HEADER + 200.0,
            0.0,
            pixels,
            Modifiers::default(),
        );
        self.present()
    }

    fn select_caret(&mut self, _: usize, utf16: usize) {
        assert!(self.web.select_text(utf16, utf16), "editor focused");
        self.present();
    }

    fn type_text(&mut self, text: &str) -> usize {
        self.web.type_text(text);
        self.present()
    }

    fn state(&mut self) -> State {
        let harness = self.web.harness();
        let name = harness.text(Id::Name);
        let text = harness
            .accessibility()
            .into_iter()
            .find(|node| node.role == craft_ui::a11y::Role::TextInput)
            .expect("editor is exposed")
            .value_text
            .unwrap_or_default();
        State {
            name,
            text,
            scroll: self.position.get() as f32 * LINE,
        }
    }
}

fn main() {
    let trace = std::env::var_os("EDITOR_TRACE").is_some();
    craft_ui::debug::set_stages(trace);
    workload::run(App::start, trace.then_some(craft_ui::debug::take_stages));
}
