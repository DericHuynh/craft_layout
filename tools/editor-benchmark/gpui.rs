mod workload;

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyWindowHandle, App, Bounds, Context, ElementInputHandler, EntityInputHandler, FocusHandle,
    HeadlessAppContext, HighlightStyle, Keystroke, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, PlatformTextSystem, Point, Render,
    ScrollDelta, ScrollEvent, StyledText, UTF16Selection, UniformListScrollHandle, Window, canvas,
    div, point, prelude::*, px, rgb, size, uniform_list,
};
use rune_highlights::{HighlightSession, Lang, LineBytePos, SessionEdit};
use workload::{
    EDITOR_HEIGHT, Editor, HEADER, HEIGHT, LINE, Project, ROW, SIDEBAR, State, Tree, WIDTH,
};

static INTER: &[u8] = include_bytes!(env!("EDITOR_FONT"));

thread_local! {
    static TEXT: Arc<dyn PlatformTextSystem> = {
        let system = gpui_wgpu::CosmicTextSystem::new_without_system_fonts("Inter Variable");
        system.add_fonts(vec![Cow::Borrowed(INTER)]).expect("Inter loads");
        Arc::new(system)
    };
}

#[derive(Default)]
struct Presented {
    scenes: Cell<usize>,
    view: RefCell<Option<gpui::WeakEntity<BufferView>>>,
}

struct BufferView {
    root: PathBuf,
    project: Option<Project>,
    code: String,
    starts: Vec<usize>,
    syntax: RefCell<HighlightSession>,
    editor_scroll: UniformListScrollHandle,
    explorer_scroll: UniformListScrollHandle,
    focus: FocusHandle,
    cursor: Range<usize>,
    marked: Option<Range<usize>>,
    presented: Rc<Presented>,
}

fn rust() -> Lang {
    Lang::from_name("rust").unwrap()
}

impl BufferView {
    fn new(root: PathBuf, presented: Rc<Presented>, cx: &mut Context<Self>) -> Self {
        Self {
            root,
            presented,
            project: None,
            code: String::new(),
            starts: vec![0],
            syntax: RefCell::new(HighlightSession::new(rust(), "")),
            editor_scroll: UniformListScrollHandle::new(),
            explorer_scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            cursor: 0..0,
            marked: None,
        }
    }

    fn name(&self) -> &str {
        self.project.as_ref().map_or("No project", Project::name)
    }

    fn index_lines(&mut self) {
        self.starts.clear();
        self.starts.push(0);
        self.starts
            .extend(self.code.match_indices('\n').map(|(i, _)| i + 1));
    }

    fn moved_to_file(&mut self) {
        self.index_lines();
        *self.syntax.get_mut() = HighlightSession::new(rust(), &self.code);
        self.cursor = 0..0;
        self.marked = None;
        self.editor_scroll
            .0
            .borrow()
            .base_handle
            .set_offset(point(px(0.), px(0.)));
    }

    fn position(&self, offset: usize) -> LineBytePos {
        let line = self.starts.partition_point(|start| *start <= offset) - 1;
        LineBytePos::new(line, offset - self.starts[line])
    }

    fn replace_code(&mut self, range: Option<Range<usize>>, text: &str) -> Range<usize> {
        let range = range
            .map(|range| self.from_utf16(range))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.cursor.clone());
        let edit = SessionEdit::from_line_bytes(
            self.position(range.start),
            self.position(range.end),
            text,
        );
        self.syntax
            .get_mut()
            .apply_edit(edit)
            .expect("edit a UTF-8 range");
        let inserted = range.start..range.start + text.len();
        self.code.replace_range(range, text);
        self.cursor = inserted.end..inserted.end;
        self.index_lines();
        inserted
    }

    fn from_utf16(&self, range: Range<usize>) -> Range<usize> {
        let offset = |units| {
            let mut count = 0;
            for (index, character) in self.code.char_indices() {
                if count >= units {
                    return index;
                }
                count += character.len_utf16();
            }
            self.code.len()
        };
        offset(range.start)..offset(range.end)
    }

    fn to_utf16(&self, range: Range<usize>) -> Range<usize> {
        let offset = |index| self.code[..index].encode_utf16().count();
        offset(range.start)..offset(range.end)
    }
}

impl EntityInputHandler for BufferView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.from_utf16(range);
        *actual = Some(self.to_utf16(range.clone()));
        Some(self.code[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.to_utf16(self.cursor.clone()),
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.clone().map(|range| self.to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace_code(range, text);
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let inserted = self.replace_code(range, text);
        self.marked = (!inserted.is_empty()).then_some(inserted.clone());
        if let Some(selection) = selection {
            let start = self.code[..inserted.start].encode_utf16().count();
            let end = self.code[..inserted.end].encode_utf16().count();
            self.cursor = self
                .from_utf16((start + selection.start).min(end)..(start + selection.end).min(end));
        }
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(bounds)
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.code.encode_utf16().count())
    }
}

impl Render for BufferView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let toolbar = div()
            .w_full()
            .h(px(HEADER))
            .flex()
            .items_center()
            .bg(rgb(0xe9edf1))
            .children([Tree::Ui, Tree::Reactive].into_iter().map(|tree| {
                div()
                    .id(tree.label())
                    .w(px(120.))
                    .h_full()
                    .px_2()
                    .flex()
                    .items_center()
                    .child(tree.label())
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.project = Some(Project::open(&view.root, tree));
                        view.code.clear();
                        view.moved_to_file();
                        view.explorer_scroll
                            .0
                            .borrow()
                            .base_handle
                            .set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    }))
            }))
            .child(self.name().to_owned());
        let files = self
            .project
            .as_ref()
            .map_or(0, |project| project.files.len());
        let files_view = entity.clone();
        let explorer = uniform_list("explorer", files, move |visible, _, cx| {
            let model = files_view.read(cx);
            visible
                .map(|index| {
                    let title = model.project.as_ref().unwrap().files[index].clone();
                    let view = files_view.clone();
                    div()
                        .id(("file", index))
                        .h(px(ROW))
                        .w_full()
                        .px_2()
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .child(title)
                        .on_click(move |_, _, cx| {
                            view.update(cx, |view, cx| {
                                view.project.as_mut().unwrap().select(index, &mut view.code);
                                view.moved_to_file();
                                cx.notify();
                            });
                        })
                })
                .collect::<Vec<_>>()
        })
        .track_scroll(&self.explorer_scroll)
        .flex_none()
        .w(px(SIDEBAR))
        .h(px(HEIGHT - HEADER))
        .bg(rgb(0xf2f4f7));
        let content = entity.clone();
        let editor = uniform_list("editor-lines", self.starts.len(), move |visible, _, cx| {
            let view = content.read(cx);
            let mut syntax = view.syntax.borrow_mut();
            syntax.flush_through(visible.end);
            let mut tokens = Vec::new();
            visible
                .map(|line| {
                    let start = view.starts[line];
                    let end = view
                        .starts
                        .get(line + 1)
                        .map_or(view.code.len(), |next| next - 1);
                    let source = &view.code[start..end];
                    syntax.line_tokens_into(line, &mut tokens);
                    let highlights = tokens
                        .iter()
                        .filter(|(range, _)| range.end <= source.len())
                        .map(|(range, token)| {
                            let category = token.name().split('.').next().unwrap_or("");
                            let ink = match category {
                                "comment" => 0x657489,
                                "keyword" => 0x7238ad,
                                "string" => 0x257449,
                                "number" => 0x98430d,
                                "type" => 0x1a688d,
                                _ => 0x24292f,
                            };
                            (
                                range.clone(),
                                HighlightStyle {
                                    color: Some(rgb(ink).into()),
                                    ..Default::default()
                                },
                            )
                        });
                    let styled = StyledText::new(source.to_owned()).with_highlights(highlights);
                    let layout = styled.layout().clone();
                    let caret_layout = layout.clone();
                    let view_entity = content.clone();
                    let active = view.cursor.end >= start && view.cursor.end <= end;
                    let mut row = div()
                        .id(("line", line))
                        .relative()
                        .h(px(LINE))
                        .w_full()
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .w(px(54.))
                                .flex_none()
                                .px_2()
                                .text_color(rgb(0x657489))
                                .child((line + 1).to_string()),
                        )
                        .child(div().whitespace_nowrap().child(styled))
                        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                            view_entity.update(cx, |view, cx| {
                                let index = layout
                                    .index_for_position(event.position)
                                    .unwrap_or_else(|nearest| nearest);
                                let byte = start + index.min(end - start);
                                view.cursor = byte..byte;
                                view.focus.focus(window, cx);
                                cx.notify();
                            });
                        });
                    if active {
                        let byte = view.cursor.end - start;
                        let empty = source.is_empty();
                        let focus = view.focus.clone();
                        row = row.bg(rgb(0xf4f6f8)).child(
                            canvas(
                                |_, _, _| (),
                                move |bounds, (), window, _| {
                                    if !focus.is_focused(window) {
                                        return;
                                    }
                                    let at = if empty {
                                        Some(point(bounds.origin.x + px(54.0), bounds.origin.y))
                                    } else {
                                        caret_layout.position_for_index(byte)
                                    };
                                    if let Some(at) = at {
                                        let bar = Bounds::new(at, size(px(1.0), px(LINE)));
                                        window.paint_quad(gpui::fill(bar, rgb(0x24292f)));
                                    }
                                },
                            )
                            .absolute()
                            .left_0()
                            .top_0()
                            .size_full(),
                        );
                    }
                    row
                })
                .collect::<Vec<_>>()
        })
        .track_scroll(&self.editor_scroll)
        .size_full();
        let focus = self.focus.clone();
        let input_view = entity.clone();
        let presented = self.presented.clone();
        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .font_family("Inter Variable")
            .text_size(px(14.))
            .line_height(px(LINE))
            .bg(rgb(0xffffff))
            .child(toolbar)
            .child(
                div().flex().size_full().min_h_0().child(explorer).child(
                    div()
                        .relative()
                        .min_w_0()
                        .flex_1()
                        .h(px(EDITOR_HEIGHT))
                        .track_focus(&self.focus)
                        .child(editor)
                        .child(
                            canvas(
                                |_, _, _| (),
                                move |bounds, (), window, cx| {
                                    window.handle_input(
                                        &focus,
                                        ElementInputHandler::new(bounds, input_view),
                                        cx,
                                    );
                                },
                            )
                            .absolute()
                            .top_0()
                            .left_0()
                            .size(px(1.)),
                        ),
                ),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, (), _, _| {
                        presented.scenes.set(presented.scenes.get() + 1);
                        *presented.view.borrow_mut() = Some(entity.downgrade());
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size(px(1.)),
            )
    }
}

struct GpuiEditor {
    headless: HeadlessAppContext,
    window: AnyWindowHandle,
    presented: Rc<Presented>,
}

impl GpuiEditor {
    fn open(root: PathBuf) -> (Self, usize) {
        let presented = Rc::new(Presented::default());
        let rendered = presented.clone();
        let mut headless = HeadlessAppContext::new(TEXT.with(Arc::clone));
        let window = headless
            .open_window(size(px(WIDTH), px(HEIGHT)), move |window, cx| {
                window.set_scale_factor(1.0);
                cx.new(move |cx| BufferView::new(root, rendered, cx))
            })
            .expect("open headless editor")
            .into();
        headless.run_until_parked();
        let scenes = presented.scenes.get();
        (
            Self {
                headless,
                window,
                presented,
            },
            scenes,
        )
    }

    fn dispatch(&mut self, apply: impl FnOnce(&mut Window, &mut App)) -> usize {
        let before = self.presented.scenes.get();
        self.headless
            .update_window(self.window, |_, window, cx| apply(window, cx))
            .expect("editor open");
        self.headless.run_until_parked();
        self.presented.scenes.get() - before
    }
}

impl Editor for GpuiEditor {
    fn click(&mut self, x: f32, y: f32) -> usize {
        self.dispatch(|window, cx| {
            let position = point(px(x), px(y));
            let modifiers = Modifiers::default();
            window.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    modifiers,
                    pressed_button: None,
                }),
                cx,
            );
            window.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers,
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            window.dispatch_event(
                PlatformInput::MouseUp(MouseUpEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers,
                    click_count: 1,
                }),
                cx,
            );
        })
    }

    fn select_caret(&mut self, byte: usize, _: usize) {
        let view = self.presented.view.borrow().as_ref().unwrap().clone();
        self.dispatch(|window, cx| {
            view.upgrade().unwrap().update(cx, |view, cx| {
                view.cursor = byte..byte;
                view.focus.focus(window, cx);
                window.notify_text_input_changed(&view.focus);
                cx.notify();
            });
        });
    }

    fn type_text(&mut self, text: &str) -> usize {
        self.dispatch(|window, cx| {
            // GPUI's simulated keystroke forwards committed text to the focused input handler.
            let handled = window.dispatch_keystroke(
                Keystroke {
                    key_char: Some(text.to_owned()),
                    ..Default::default()
                },
                cx,
            );
            assert!(handled, "the GPUI editor input must consume committed text");
        })
    }

    fn scroll(&mut self, amount: f32) -> usize {
        self.dispatch(|window, cx| {
            window.dispatch_event(
                PlatformInput::Scroll(ScrollEvent {
                    position: point(px(SIDEBAR + 86.0), px(HEADER + 200.0)),
                    delta: ScrollDelta::Pixels(point(px(0.), px(-amount))),
                    ..Default::default()
                }),
                cx,
            );
        })
    }

    fn state(&mut self) -> State {
        let view = self.presented.view.borrow().as_ref().unwrap().clone();
        self.headless
            .update_window(self.window, |_, _, cx| {
                let view = view.upgrade().expect("editor drawn");
                let view = view.read(cx);
                let scroll = -f32::from(view.editor_scroll.0.borrow().base_handle.offset().y);
                State {
                    name: view.name().to_owned(),
                    text: view.code.clone(),
                    scroll,
                }
            })
            .unwrap()
    }
}

fn main() {
    workload::run(GpuiEditor::open, None);
}
