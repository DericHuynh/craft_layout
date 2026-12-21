//! The window owns the commands. Rows emit them so files and tasks outlive a picker.
use super::*;
use craft_ui::{
    components::IconName as I,
    events::DragPhase,
    rx::{
        self,
        components::{CodeEditor, DiffView, TextInput},
    },
};
use std::cell::Cell;

const BASE: u32 = 0x20232b;
const BAR: u32 = 0x191c22;
const PANEL: u32 = 0x1b1e25;
const LINE: u32 = 0x30343e;
const TEXT: u32 = 0xd9dfe9;
const MUTED: u32 = 0x9ca7ba;
const HOVER: u32 = 0x323845;
const SELECT: u32 = 0x30425c;
const BLUE: u32 = 0x91baff;
const GREEN: u32 = 0x8adbb7;
const GOLD: u32 = 0xf3b782;

#[derive(Clone, Copy, Hash, PartialEq, Eq, Debug)]
pub enum Tag {
    Tree,
    Editor(Id, usize),
    Tab(Id),
    Picker,
    Results,
    Term,
    Status,
    Split,
    Side,
    Save,
    Find,
    Files,
    Commands,
}
impl Names<kind::Id> for Tag {}

fn label_(s: &'static str) -> Text {
    Text::untranslated(s)
}
fn glyph<'b>(i: I) -> Element<'b> {
    rx::icon(i).size_4().flex_none()
}
fn fill<'b>() -> Element<'b> {
    div().flex_1().min_w(px(0.))
}
fn clickable<'b>(a: Cmd) -> Element<'b> {
    rx::button()
        .flex_row()
        .items_center()
        .gap_1p5()
        .text_no_wrap()
        .rounded_md()
        .when(State::Hover, |s| s.bg(rgb(HOVER)))
        .when(State::Focus, |s| s.bg(rgb(SELECT)))
        .on(Click, move |cx, e| {
            e.stop_propagation();
            cx.emit(a.clone())
        })
}
fn icon<'b>(i: I, t: &'static str, a: Cmd) -> Element<'b> {
    clickable(a)
        .size_7()
        .flex_none()
        .justify_center()
        .aria_label(label_(t))
        .child(glyph(i))
}
fn pill<'b>(t: &'static str, a: Cmd) -> Element<'b> {
    clickable(a).px_2().h_7().child(label_(t))
}
fn file_icon<'b>(p: &Path) -> Element<'b> {
    let (i, color) = match Language::from_name(&name(p)) {
        Language::Rust => (I::Code, GOLD),
        Language::Json | Language::Toml | Language::Yaml => (I::Settings, 0xc4acf3),
        Language::JavaScript => (I::Code, 0xf4d35e),
        Language::Markdown => (I::BookOpen, BLUE),
        Language::Plain => (I::File, MUTED),
        _ => (I::Code, GREEN),
    };
    glyph(i).text_color(rgb(color))
}
fn title<'b>(s: Studio<'b>) -> Element<'b> {
    row()
        .w_full()
        .h(px(40.))
        .flex_none()
        .bg(rgb(BAR))
        .items_center()
        .gap_1()
        .px_2()
        .border_b_1()
        .border_color(Sides::ALL, rgb(LINE))
        .child(icon(I::PanelLeft, "Toggle sidebar", Cmd::TogglePanel))
        .child(
            clickable(Cmd::Folder)
                .px_2()
                .h_7()
                .max_w(px(240.))
                .font_semibold()
                .child(glyph(I::FolderOpen).text_color(rgb(GREEN)))
                .child(Text::data(name(s.root)).element().truncate())
                .child(glyph(I::ChevronDown).size_3()),
        )
        .child(icon(I::ChevronLeft, "Go back", Cmd::History(true)))
        .child(icon(I::ChevronRight, "Go forward", Cmd::History(false)))
        .child(fill())
        .child(
            clickable(Cmd::Mode(Mode::Files))
                .id(Tag::Files)
                .h_7()
                .w(px(320.))
                .px_2()
                .bg(rgb(BASE))
                .border_1()
                .border_color(Sides::ALL, rgb(LINE))
                .text_color(rgb(MUTED))
                .child(glyph(I::Search).size_3p5())
                .child(label_("Go to file…"))
                .child(fill())
                .child(label_("Ctrl P").element().text_xs()),
        )
        .child(fill())
        .child(icon(I::Play, "Run project", Cmd::Run("cargo run")).text_color(rgb(GREEN)))
        .child(icon(I::CircleCheck, "Check saved files", Cmd::Check))
        .child(icon(I::PanelRight, "Toggle split editor", Cmd::Split).id(Tag::Split))
        .child(icon(
            I::Terminal,
            "Toggle terminal",
            Cmd::Bottom(Bottom::Terminal),
        ))
        .child(icon(
            I::LayoutDashboard,
            "Extensions",
            Cmd::Mode(Mode::Extensions),
        ))
        .child(icon(I::Menu, "Command palette", Cmd::Mode(Mode::Commands)).id(Tag::Commands))
}
fn welcome<'b>() -> Element<'b> {
    let mut actions = column().w(px(350.)).max_w_full().gap_1();
    for (i, title, keys, cmd) in [
        (I::File, "New file", "Ctrl N", Cmd::Mode(Mode::New)),
        (I::FolderOpen, "Open project", "Ctrl O", Cmd::Folder),
        (I::Search, "Go to file", "Ctrl P", Cmd::Mode(Mode::Files)),
        (
            I::Terminal,
            "Toggle terminal",
            "Ctrl `",
            Cmd::Bottom(Bottom::Terminal),
        ),
        (
            I::Keyboard,
            "Command palette",
            "Ctrl Shift P",
            Cmd::Mode(Mode::Commands),
        ),
    ] {
        actions = actions.child(
            clickable(cmd)
                .w_full()
                .h_9()
                .px_3()
                .gap_3()
                .child(glyph(i).text_color(rgb(MUTED)))
                .child(label_(title))
                .child(fill())
                .child(label_(keys).element().text_xs().text_color(rgb(MUTED))),
        );
    }
    column()
        .focusable()
        .auto_focus()
        .aria_label(label_("Welcome"))
        .flex_1()
        .w_full()
        .items_center()
        .justify_center()
        .gap_5()
        .child(
            row()
                .items_center()
                .gap_2()
                .child(glyph(I::Code).size_8().text_color(rgb(GREEN)))
                .child(label_("Craft").element().text_2xl().font_semibold()),
        )
        .child(actions)
}
fn tree<'b: 'c, 'c>(s: Studio<'b>) -> View<'c> {
    fn add(root: &Path, dir: &Path, expanded: &BTreeSet<PathBuf>, items: &mut Vec<project::Entry>) {
        for e in project::children(root, dir) {
            let open = e.dir && expanded.contains(&e.path);
            items.push(e.clone());
            if open {
                add(root, &e.path, expanded, items)
            }
        }
    }
    let items = for_each(move |cx| {
        let _ = cx[s.workspace.generation];
        let mut rows = vec![];
        add(s.root, Path::new(""), &cx[s.workspace.expanded], &mut rows);
        rows
    })
    .key(|e| e.path.clone())
    .row(move |r| {
        let entry = r.cx[r.item].clone();
        let path = &entry.path;
        let depth = path.components().count() - 1;
        let p = path.clone();
        let f = path.clone();
        let status = r.cx.derive(move |cx| {
            cx[s.workspace.repo]
                .changes
                .iter()
                .find(|(_, p)| *p == cx[r.item].path)
                .map(|(xy, _)| xy.trim().to_owned())
                .unwrap_or_default()
        });
        let mut line = rx::button()
            .aria_label(Text::data(name(path)))
            .aria_description_with(move |cx| {
                Text::data(match cx[status].as_str() {
                    "" => String::new(),
                    "??" => "Untracked".into(),
                    "A" => "Added".into(),
                    "M" => "Modified".into(),
                    other => format!("Git status {other}"),
                })
            })
            .flex_row()
            .items_center()
            .gap_1p5()
            .h(px(26.))
            .flex_none()
            .w_full()
            .rounded_md()
            .pr_1()
            .pl(px(6. + 14. * depth as f32))
            .when(State::Hover, |s| s.bg(rgb(HOVER)))
            .when(State::Focus, |s| s.bg(rgb(SELECT)));
        if entry.dir {
            line = line
                .child(dynamic(
                    move |cx| cx[s.workspace.expanded].contains(&f),
                    move |_, on| {
                        glyph(if on { I::ChevronDown } else { I::ChevronRight })
                            .text_color(rgb(MUTED))
                            .size_3()
                            .into()
                    },
                ))
                .child(glyph(I::Folder).text_color(rgb(0x91a3be)))
                .state(State::Expanded, move |cx| {
                    cx[s.workspace.expanded].contains(&p)
                })
                .on(Click, move |cx, _| {
                    if !cx[s.workspace.expanded].remove(&entry.path) {
                        cx[s.workspace.expanded].insert(entry.path.clone());
                    }
                });
        } else {
            line = line
                .child(div().w_3().flex_none())
                .child(file_icon(path))
                .style_with(move |cx, st| {
                    if s.active(rx::outer(cx)).is_some_and(|d| d.path == p) {
                        st.bg(rgb(SELECT))
                    } else {
                        st
                    }
                })
                .on(Click, move |cx, _| cx.emit(Cmd::Open(entry.path.clone())));
        }
        line.child(
            Text::data(name(&r.cx[r.item].path))
                .element()
                .truncate()
                .flex_1(),
        )
        .child(
            text(move |cx| {
                Text::data(match cx[status].as_str() {
                    "??" => "U",
                    code => code,
                })
            })
            .text_color(rgb(GREEN))
            .text_xs(),
        )
        .into()
    });
    column()
        .id(Tag::Tree)
        .w_full()
        .flex_1()
        .min_h(px(0.))
        .scroll_y()
        .p_1()
        .child(items)
        .into()
}
fn git_panel<'b: 'c, 'c>(s: Studio<'b>) -> Element<'c> {
    column()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .p_2()
        .gap_2()
        .child(pill("Commit staged…", Cmd::Mode(Mode::Commit)).bg(rgb(SELECT)))
        .child(
            column().w_full().flex_1().min_h(px(0.)).scroll_y().child(
                for_each(move |cx| cx[s.workspace.repo].changes.clone())
                    .key(|v| v.clone())
                    .empty(move |_| {
                        label_("No changes in this project")
                            .element()
                            .text_color(rgb(MUTED))
                            .into()
                    })
                    .row(|r| {
                        let (xy, p) = r.cx[r.item].clone();
                        let staged = xy.as_bytes()[0] != b' ' && xy != "??";
                        let mut line = row()
                            .w_full()
                            .items_center()
                            .h_8()
                            .flex_none()
                            .child(
                                Text::data(xy.clone())
                                    .element()
                                    .text_color(rgb(GREEN))
                                    .font_mono(),
                            )
                            .child(
                                clickable(Cmd::Diff(p.clone()))
                                    .flex_1()
                                    .min_w(px(0.))
                                    .h_7()
                                    .px_1()
                                    .child(
                                        Text::data(p.to_string_lossy()).element().truncate_middle(),
                                    ),
                            );
                        if staged {
                            line =
                                line.child(icon(I::Minus, "Unstage", Cmd::Stage(p.clone(), false)))
                        }
                        if xy.as_bytes()[1] != b' ' {
                            line = line.child(icon(I::Plus, "Stage", Cmd::Stage(p.clone(), true)))
                        }
                        line.child(icon(I::File, "Edit file", Cmd::Open(p))).into()
                    }),
            ),
        )
}
fn side<'b>(s: Studio<'b>) -> Element<'b> {
    let mut bar = row()
        .w_full()
        .items_center()
        .flex_none()
        .h_9()
        .px_1()
        .gap_1();
    for (p, i, t) in [
        (Panel::Files, I::Folder, "Project"),
        (Panel::Git, I::Github, "Git changes"),
        (Panel::Outline, I::Menu, "Outline"),
    ] {
        bar = bar.child(icon(i, t, Cmd::Panel(p)).style_with(move |cx, st| {
            if cx[s.panels.panel] == Some(p) {
                st.bg(rgb(HOVER)).text_color(rgb(BLUE))
            } else {
                st
            }
        }));
    }
    let bar = bar
        .child(fill())
        .child(icon(
            I::Search,
            "Search project",
            Cmd::Mode(Mode::ProjectSearch),
        ))
        .child(icon(I::Plus, "New file", Cmd::Mode(Mode::New)))
        .child(icon(I::Refresh, "Refresh", Cmd::Refresh));
    column()
        .id(Tag::Side)
        .flex_none()
        .h_full()
        .overflow_hidden()
        .bg(rgb(PANEL))
        .style_with(move |cx, st| {
            if cx[s.panels.panel].is_none() {
                st.hidden()
            } else {
                st.w(px(cx[s.panels.sidebar]))
            }
        })
        .child(bar)
        .child(
            row()
                .w_full()
                .flex_none()
                .px_3()
                .h_7()
                .items_center()
                .child(
                    text(move |cx| {
                        Text::data(match cx[s.panels.panel] {
                            Some(Panel::Git) => {
                                format!("CHANGES   {}", cx[s.workspace.repo].changes.len())
                            }
                            Some(Panel::Outline) => "OUTLINE".to_owned(),
                            _ => name(s.root).to_uppercase(),
                        })
                    })
                    .text_size(px(11.))
                    .text_color(rgb(MUTED))
                    .font_semibold()
                    .truncate(),
                ),
        )
        .child(show(move |cx| cx[s.panels.panel] == Some(Panel::Files)).then(move |_| tree(s)))
        .child(
            show(move |cx| cx[s.panels.panel] == Some(Panel::Git))
                .then(move |_| git_panel(s).into()),
        )
        .child(
            show(move |cx| cx[s.panels.panel] == Some(Panel::Outline)).then(move |_| {
                column()
                    .flex_1()
                    .w_full()
                    .scroll_y()
                    .p_1()
                    .child(
                        for_each(move |cx| {
                            let cx = rx::outer(cx);
                            s.active(cx)
                                .map_or(vec![], |d| project::outline(&cx[d.buffer.text], d.path))
                        })
                        .key(|h| h.line)
                        .row(|r| {
                            clickable(Cmd::Jump(r.cx[r.item].clone()))
                                .w_full()
                                .h_7()
                                .flex_none()
                                .px_2()
                                .child(
                                    text(move |cx| Text::data(cx[r.item].label.clone())).truncate(),
                                )
                                .into()
                        }),
                    )
                    .into()
            }),
        )
}
fn tabs<'b>(s: Studio<'b>) -> Element<'b> {
    row()
        .h_9()
        .w_full()
        .flex_none()
        .items_center()
        .bg(rgb(PANEL))
        .child(
            row().h_full().flex_1().min_w(px(0.)).scroll_x().child(
                for_each(move |cx| cx[s.workspace.tabs].clone())
                    .key(|i| *i)
                    .row(move |r| {
                        let id = r.cx[r.item];
                        let d = s.doc(rx::outer(r.cx), id).unwrap();
                        row()
                            .h_full()
                            .flex_none()
                            .items_center()
                            .gap_1()
                            .pl_1()
                            .pr_1()
                            .border_r_1()
                            .border_color(Sides::ALL, rgb(LINE))
                            .style_with(move |cx, st| {
                                if cx[s.workspace.panes][cx[s.workspace.side]] == Some(id) {
                                    st.bg(rgb(BASE))
                                        .border_t_2()
                                        .border_color(Sides::TOP, rgb(BLUE))
                                } else {
                                    st.text_color(rgb(MUTED))
                                }
                            })
                            .child(
                                clickable(Cmd::Select(id))
                                    .id(Tag::Tab(id))
                                    .px_2()
                                    .h_7()
                                    .child(file_icon(d.path))
                                    .child(
                                        Text::data(name(d.path))
                                            .element()
                                            .max_w(px(160.))
                                            .truncate_middle(),
                                    )
                                    .child(
                                        text(move |cx| {
                                            Text::data(if d.dirty(rx::outer(cx)) {
                                                "•"
                                            } else {
                                                ""
                                            })
                                        })
                                        .text_color(rgb(GOLD)),
                                    ),
                            )
                            .child(icon(I::Close, "Close tab", Cmd::Close(id)).size_5())
                            .into()
                    }),
            ),
        )
        .child(icon(I::Plus, "New file", Cmd::Mode(Mode::New)))
        .child(icon(I::Search, "Find in file", Cmd::Mode(Mode::Find)).id(Tag::Find))
        .child(icon(I::Download, "Save", Cmd::Save).id(Tag::Save))
}
fn pane<'b>(s: Studio<'b>, side: usize) -> Element<'b> {
    let editors = for_each(move |cx| {
        if side == 0 {
            cx[s.workspace.tabs].clone()
        } else {
            cx[s.workspace.panes][1].into_iter().collect()
        }
    })
    .key(|id| *id)
    .row(move |r| {
        let id = r.cx[r.item];
        let d = s.doc(rx::outer(r.cx), id).unwrap();
        let pane = d.pane(side);
        let field = CodeEditor::new(d.buffer.text)
            .language(d.language())
            .caret(pane.caret)
            .anchor(pane.anchor)
            .scroll_row(pane.top)
            .label(Text::data(name(d.path)))
            .id(Tag::Editor(id, side))
            .fill_pane()
            .auto_indent(4)
            .replacements(pane.edits)
            .focus_handle(d.focus[side].within());
        column()
            .w_full()
            .h_full()
            .overflow_hidden()
            .style_with(move |cx, st| {
                if cx[s.workspace.panes][side] == Some(id) {
                    st
                } else {
                    st.hidden()
                }
            })
            .child(field)
            .into()
    });
    column()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .overflow_hidden()
        .style_with(move |cx, st| {
            if side == 1 && cx[s.workspace.panes][1].is_none() {
                st.hidden()
            } else {
                st
            }
        })
        .on(FocusWithin, move |cx, on| {
            if *on {
                cx[s.workspace.side] = side
            }
        })
        .child(
            show(move |cx| cx[s.workspace.panes][side].is_some()).then(move |_| {
                row()
                    .w_full()
                    .h_7()
                    .flex_none()
                    .px_3()
                    .gap_2()
                    .items_center()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(glyph(I::ChevronRight).size_3())
                    .child(
                        text(move |cx| {
                            let cx = rx::outer(cx);
                            Text::data(
                                cx[s.workspace.panes][side]
                                    .and_then(|id| s.doc(cx, id))
                                    .map_or(String::new(), |d| {
                                        d.path.to_string_lossy().replace('/', "  /  ")
                                    }),
                            )
                        })
                        .truncate()
                        .flex_1(),
                    )
                    .child(
                        text(move |cx| {
                            Text::data(
                                if cx[s.workspace.side] == side
                                    && cx[s.workspace.panes][1].is_some()
                                {
                                    "Active"
                                } else {
                                    ""
                                },
                            )
                        })
                        .text_color(rgb(BLUE)),
                    )
                    .into()
            }),
        )
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_hidden()
                .child(editors),
        )
}
fn divider<'b: 'c, 'c>(s: Studio<'b>, vertical: bool) -> Element<'c> {
    let start = Cell::new(0.);
    let mut bar = div()
        .flex_none()
        .bg(rgb(LINE))
        .when(State::Hover, |st| st.bg(rgb(BLUE)));
    bar = if vertical {
        bar.w(px(3.))
            .h_full()
            .cursor_col_resize()
            .style_with(move |cx, st| {
                if cx[s.panels.panel].is_none() {
                    st.hidden()
                } else {
                    st
                }
            })
    } else {
        bar.h(px(3.)).w_full().cursor_row_resize()
    };
    bar.on(Drag, move |cx, e| {
        let n = if vertical {
            s.panels.sidebar
        } else {
            s.panels.height
        };
        if e.phase == DragPhase::Start {
            start.set(cx[n]);
        }
        cx[n] = if vertical {
            (start.get() + e.delta.0).clamp(170., 480.)
        } else {
            (start.get() - e.delta.1).clamp(130., 600.)
        }
    })
}
fn bottom<'b: 'c, 'c>(cx: &mut Ui<'c>, s: Studio<'b>) -> Element<'c> {
    let bounds = cx.bounds_cell();
    cx.effect(
        move |cx| (cx[bounds], cx[s.panels.term_id]),
        move |cx, (b, _)| {
            if b.width > 30.
                && b.height > 50.
                && let Some(t) = s.terminal.borrow_mut().as_mut()
            {
                t.resize(
                    ((b.height - 10.) / 20.).max(2.) as u16,
                    ((b.width - 24.) / 8.5).max(8.) as u16,
                );
                cx[s.panels.screen] = t.display();
            }
        },
    );
    let mut strip = row()
        .flex_none()
        .h_8()
        .w_full()
        .items_center()
        .px_2()
        .gap_2()
        .text_xs();
    for (b, t) in [
        (Bottom::Terminal, "Terminal"),
        (Bottom::Problems, "Problems"),
        (Bottom::Output, "Output"),
    ] {
        strip = strip.child(pill(t, Cmd::Bottom(b)).style_with(move |cx, st| {
            if cx[s.panels.bottom] == Some(b) {
                st.bg(rgb(HOVER)).text_color(rgb(BLUE))
            } else {
                st.text_color(rgb(MUTED))
            }
        }))
    }
    let strip = strip
        .child(fill())
        .child(icon(I::Trash, "End shell", Cmd::StopTerminal))
        .child(
            rx::button()
                .size_6()
                .aria_label(label_("Close panel"))
                .child(glyph(I::Close))
                .on(Click, move |cx, _| {
                    if let Some(current) = cx[s.panels.bottom] {
                        cx.emit(Cmd::Bottom(current));
                    }
                }),
        );
    let terminal = div()
        .id(Tag::Term)
        .focusable()
        .node_ref(s.term_focus)
        .bounds(bounds)
        .aria_label(label_("Shell"))
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .px_3()
        .py_1()
        .overflow_hidden()
        .style_with(move |cx, st| {
            if cx[s.panels.bottom] == Some(Bottom::Terminal) {
                st
            } else {
                st.hidden()
            }
        })
        .on(KeyDown, move |cx, e| {
            if e.modifiers.control && matches!(e.key, Key::Char('`')) {
                return;
            }
            if let Some(bytes) = terminal::input(e) {
                e.stop_propagation();
                if let Err(e) = s.send(&bytes) {
                    cx[s.panels.note] = e
                }
            }
        })
        .clipboard(rx::Clipboard::new().on_paste(move |cx, body| {
            if let Err(e) = s.send(body) {
                cx[s.panels.note] = e
            }
        }))
        .child(
            text(move |cx| Text::data(cx[s.panels.screen].clone()))
                .font_mono()
                .text_sm()
                .text_no_wrap(),
        );
    column()
        .w_full()
        .bg(rgb(BAR))
        .flex_none()
        .max_h(relative(0.65))
        .style_with(move |cx, st| st.h(px(cx[s.panels.height])))
        .child(divider(s, false))
        .child(strip)
        .child(terminal)
        .child(
            show(move |cx| cx[s.panels.bottom] == Some(Bottom::Output)).then(move |_| {
                div()
                    .w_full()
                    .flex_1()
                    .min_h(px(0.))
                    .scroll_both()
                    .p_2()
                    .child(
                        text(move |cx| Text::data(cx[s.panels.output].clone()))
                            .font_mono()
                            .text_sm()
                            .text_no_wrap(),
                    )
                    .into()
            }),
        )
        .child(
            show(move |cx| cx[s.panels.bottom] == Some(Bottom::Problems)).then(move |_| {
                column()
                    .w_full()
                    .flex_1()
                    .min_h(px(0.))
                    .scroll_y()
                    .p_2()
                    .child(
                        for_each(move |cx| cx[s.panels.problems].clone())
                            .key(|h| (h.path.clone(), h.line, h.column, h.label.clone()))
                            .empty(|_| label_("No diagnostics").element().into())
                            .row(|r| {
                                let h = &r.cx[r.item];
                                clickable(Cmd::Jump(h.clone()))
                                    .h_7()
                                    .px_2()
                                    .flex_none()
                                    .w_full()
                                    .child(glyph(I::TriangleAlert).text_color(rgb(GOLD)))
                                    .child(
                                        Text::data(h.label.clone()).element().flex_1().truncate(),
                                    )
                                    .child(
                                        Text::data(format!("{}:{}", h.path.display(), h.line + 1))
                                            .element()
                                            .text_color(rgb(MUTED)),
                                    )
                                    .into()
                            }),
                    )
                    .into()
            }),
        )
}
fn footer<'b>(s: Studio<'b>) -> Element<'b> {
    row()
        .id(Tag::Status)
        .bg(rgb(BAR))
        .h(px(28.))
        .w_full()
        .flex_none()
        .items_center()
        .px_2()
        .gap_2()
        .text_color(rgb(MUTED))
        .text_xs()
        .border_t_1()
        .border_color(Sides::ALL, rgb(LINE))
        .child(
            clickable(Cmd::Panel(Panel::Git))
                .h_6()
                .px_1()
                .child(glyph(I::Github).size_3p5())
                .child(
                    text(move |cx| Text::data(cx[s.workspace.repo].branch.clone()))
                        .truncate()
                        .max_w(px(150.)),
                ),
        )
        .child(
            clickable(Cmd::Bottom(Bottom::Problems))
                .h_6()
                .px_1()
                .child(glyph(I::TriangleAlert).size_3p5())
                .child(text(move |cx| {
                    Text::data(cx[s.panels.problems].len().to_string())
                })),
        )
        .child(
            clickable(Cmd::Bottom(Bottom::Output))
                .h_6()
                .flex_1()
                .min_w(px(0.))
                .child(text(move |cx| Text::data(cx[s.panels.note].clone())).truncate()),
        )
        .child(
            clickable(Cmd::Mode(Mode::Line))
                .h_6()
                .px_1()
                .child(text(move |cx| {
                    Text::data(s.active(cx).map_or(String::new(), |d| {
                        let (l, c) = project::location(
                            &cx[d.buffer.text],
                            cx[d.pane(cx[s.workspace.side]).caret],
                        );
                        format!("Ln {}, Col {}", l + 1, c + 1)
                    }))
                })),
        )
        .child(text(move |cx| {
            Text::data(s.active(cx).map_or("", |d| {
                if cx[d.buffer.text].contains("\r\n") {
                    "CRLF"
                } else {
                    "LF"
                }
            }))
        }))
        .child(label_("UTF-8"))
        .child(
            clickable(Cmd::Mode(Mode::Symbols))
                .h_6()
                .px_1()
                .child(glyph(I::Code).size_3p5().text_color(rgb(BLUE)))
                .child(text(move |cx| {
                    Text::data(s.active(cx).map_or("Craft", |d| d.language().name()))
                })),
        )
}
fn picker<'b>(s: Studio<'b>) -> View<'b> {
    dynamic(
        move |cx| cx[s.palette.mode],
        move |cx, mode| {
            let Some(m) = mode else {
                return div().hidden().into();
            };
            let title = match m {
                Mode::Extensions => "Extensions",
                Mode::Trust => "Trust this project and these extensions?",
                Mode::Remove(_) => "Uninstall extension?",
                Mode::Commands => "Command palette",
                Mode::Files => "Go to file",
                Mode::New => "New file · project-relative path",
                Mode::SaveAs => "Save a copy · project-relative path",
                Mode::Line => "Go to line · line:column",
                Mode::Symbols => "Go to symbol",
                Mode::ProjectSearch => "Search project",
                Mode::Find => "Find and replace",
                Mode::Commit => "Commit staged changes",
                Mode::Diff => "Changes since HEAD",
                Mode::Completion => "Complete word",
                Mode::Confirm(_) => "Save changes before closing?",
                Mode::Reload(_) => "Reload and discard local edits?",
            };
            let mut dialog = column()
                .w(px(if m == Mode::Diff { 920. } else { 560. }))
                .max_w(relative(0.94))
                .max_h(relative(0.86))
                .gap_2()
                .p_3()
                .bg(rgb(0x252a34))
                .text_color(rgb(TEXT))
                .border_1()
                .border_color(Sides::ALL, rgb(0x465061))
                .rounded_lg()
                .role(Role::Dialog)
                .aria_label(label_(title))
                .modal()
                .place(At::window_center())
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(label_(title).element().font_semibold())
                        .child(icon(I::Close, "Dismiss", Cmd::Cancel)),
                );
            match m {
                Mode::Extensions => {
                    let a = s.addons.state;
                    dialog = dialog
                        .child(
                            row()
                                .items_center()
                                .gap_2()
                                .child(pill("Install VSIX…", Cmd::Install).bg(rgb(SELECT)))
                                .child(dynamic(
                                    move |cx| (cx[a.enabled], cx[a.installed].is_empty()),
                                    |_, (enabled, empty)| {
                                        if empty {
                                            return div().hidden().into();
                                        }
                                        if enabled {
                                            pill("Disable extensions", Cmd::Disable).into()
                                        } else {
                                            pill("Enable for this project…", Cmd::Mode(Mode::Trust))
                                                .into()
                                        }
                                    },
                                )),
                        )
                        .child(
                            column().w_full().max_h(px(300.)).scroll_y().child(
                                for_each(move |cx| {
                                    cx[a.installed]
                                        .iter()
                                        .enumerate()
                                        .map(|(i, e)| (i, e.id.clone(), e.has_code()))
                                        .collect::<Vec<_>>()
                                })
                                .key(|x| x.clone())
                                .empty(|_| {
                                    label_("Install a local VSIX to add VS Code commands.")
                                        .element()
                                        .text_color(rgb(MUTED))
                                        .into()
                                })
                                .row(move |r| {
                                    let (i, id, code) = r.cx[r.item].clone();
                                    row()
                                        .h_9()
                                        .w_full()
                                        .items_center()
                                        .gap_2()
                                        .child(glyph(I::LayoutDashboard).text_color(rgb(BLUE)))
                                        .child(Text::data(id).element().truncate().flex_1())
                                        .child(
                                            label_(if code { "Node" } else { "No Node entry" })
                                                .element()
                                                .text_xs()
                                                .text_color(rgb(MUTED)),
                                        )
                                        .child(icon(
                                            I::Trash,
                                            "Uninstall",
                                            Cmd::Mode(Mode::Remove(i)),
                                        ))
                                        .into()
                                }),
                            ),
                        );
                }
                Mode::Trust => {
                    dialog=dialog.child(Text::data(s.root.display().to_string())).child(label_("Extensions run with your account’s file, process and network access. Only continue if you trust the project and all listed extensions."))
                    .child(Text::data(cx[s.addons.state.installed].iter().map(|e|e.id.clone()).collect::<Vec<_>>().join(", ")))
                    .child(row().gap_2().child(pill("Cancel",Cmd::Cancel).auto_focus()).child(pill("Trust and enable",Cmd::Enable).bg(rgb(SELECT))));
                }
                Mode::Remove(i) => {
                    if let Some(e) = cx[s.addons.state.installed].get(i) {
                        dialog = dialog.child(Text::data(e.id.clone()));
                    }
                    dialog = dialog.child(
                        row()
                            .gap_2()
                            .child(pill("Cancel", Cmd::Cancel).auto_focus())
                            .child(pill("Uninstall", Cmd::Remove(i)).text_color(rgb(GOLD))),
                    );
                }
                Mode::Confirm(id) | Mode::Reload(id) => {
                    if let Some(d) = s.doc(rx::outer(cx), id) {
                        dialog = dialog.child(Text::data(d.path.to_string_lossy()));
                    }
                    let mut actions = row()
                        .items_center()
                        .gap_2()
                        .child(pill("Cancel", Cmd::Cancel).auto_focus());
                    if m == Mode::Confirm(id) {
                        actions = actions
                            .child(pill("Discard", Cmd::Discard(id)).text_color(rgb(GOLD)))
                            .child(pill("Save", Cmd::SaveClose(id)).bg(rgb(SELECT)))
                    } else {
                        actions =
                            actions.child(pill("Reload", Cmd::ReloadDoc(id)).text_color(rgb(GOLD)))
                    }
                    dialog = dialog.child(actions)
                }
                Mode::Diff => {
                    let (before, after, path) = cx[s.palette.diff].clone();
                    dialog = dialog
                        .child(Text::data(path.to_string_lossy()))
                        .child(
                            DiffView::new(before, after)
                                .language(Language::from_name(&name(&path)))
                                .rows(18),
                        )
                        .child(pill("Open file", Cmd::Open(path)));
                }
                _ => {
                    let field = TextInput::new(s.palette.query)
                        .id(Tag::Picker)
                        .label(label_(title))
                        .placeholder(label_(title))
                        .w_full()
                        .auto_focus()
                        .leave_up_down()
                        .on_submit(|cx| cx.emit(Cmd::Accept));
                    dialog = dialog.child(field);
                    if m == Mode::Find {
                        dialog = dialog.child(
                            row()
                                .w_full()
                                .gap_2()
                                .items_center()
                                .child(
                                    TextInput::new(s.palette.replacement)
                                        .label(label_("Replace with"))
                                        .placeholder(label_("Replace with"))
                                        .flex_1()
                                        .on_submit(|cx| cx.emit(Cmd::Replace(false))),
                                )
                                .child(pill("Replace", Cmd::Replace(false)))
                                .child(pill("All", Cmd::Replace(true))),
                        );
                    }
                    if matches!(m, Mode::New | Mode::SaveAs | Mode::Line | Mode::Commit) {
                        dialog = dialog.child(pill("Confirm", Cmd::Accept).bg(rgb(SELECT)))
                    } else {
                        const ROW: f32 = 32.;
                        // Preserve the full scroll range while mounting only nearby results.
                        let results = for_each(move |cx| 0..cx[s.palette.choices].len())
                            .virtualized(cx, ROW, move |r| {
                                let idx = r.cx[r.item];
                                rx::button()
                                    .flex_row()
                                    .items_center()
                                    .w_full()
                                    .h(px(ROW))
                                    .flex_none()
                                    .rounded_md()
                                    .px_2()
                                    .gap_3()
                                    .when(State::Hover, |st| st.bg(rgb(HOVER)))
                                    .style_with(move |cx, st| {
                                        if cx[s.palette.picked] == idx {
                                            st.bg(rgb(SELECT))
                                        } else {
                                            st
                                        }
                                    })
                                    .on(Click, move |cx, _| {
                                        cx[s.palette.picked] = idx;
                                        cx.emit(Cmd::Accept)
                                    })
                                    .child(
                                        text(move |cx| {
                                            Text::data(
                                                cx[s.palette.choices]
                                                    .get(idx)
                                                    .map_or(String::new(), |c| c.title.clone()),
                                            )
                                        })
                                        .flex_1()
                                        .truncate(),
                                    )
                                    .child(
                                        text(move |cx| {
                                            Text::data(
                                                cx[s.palette.choices]
                                                    .get(idx)
                                                    .map_or(String::new(), |c| c.detail.clone()),
                                            )
                                        })
                                        .max_w(relative(0.55))
                                        .truncate_middle()
                                        .text_xs()
                                        .text_color(rgb(MUTED)),
                                    )
                                    .into()
                            })
                            .id(Tag::Results)
                            .w_full()
                            .max_h(px(316.));
                        let handle = results.handle();
                        cx.effect(
                            move |cx| (cx[s.palette.picked], cx[s.palette.query].clone()),
                            move |cx, (idx, _)| {
                                handle.scroll_to(cx, &idx, rx::Align::Nearest);
                            },
                        );
                        dialog = dialog.child(results);
                    }
                }
            }
            dialog
                .child(
                    text(move |cx| Text::data(cx[s.panels.note].clone()))
                        .truncate()
                        .text_xs()
                        .text_color(rgb(GOLD)),
                )
                .into()
        },
    )
}
pub fn workspace<'b>(cx: &mut Ui<'b>, s: Studio<'b>) -> View<'b> {
    use craft_ui::theme::{FontStack, FontToken};
    let mono = FontStack(
        [
            "JetBrains Mono",
            "DejaVu Sans Mono",
            "Menlo",
            "Consolas",
            "monospace",
        ]
        .map(String::from)
        .into(),
    );
    let theme = Theme::dark()
        .with_font(FontToken::Mono, mono)
        .with(ColorToken::Background, rgb(BASE).into())
        .with(ColorToken::Muted, rgb(0x303744).into())
        .with_accent(rgb(BLUE).into());
    env::set(env::Theme, theme.into());
    s.watch_palette(cx);
    s.watch_lookup(cx);
    // Terminal sessions belong to the workspace. Mount their controls only
    // while the panel is visible.
    let bottom =
        show(move |cx| cx[s.panels.bottom].is_some()).then(move |r| bottom(r.cx, s).into());
    let editors = row()
        .flex_1()
        .w_full()
        .min_h(px(0.))
        .overflow_hidden()
        .style_with(move |cx, st| {
            if cx[s.workspace.tabs].is_empty() {
                st.hidden()
            } else {
                st
            }
        })
        .child(pane(s, 0))
        .child(
            show(move |cx| cx[s.workspace.panes][1].is_some())
                .then(|_| div().w(px(2.)).h_full().bg(rgb(LINE)).into()),
        )
        .child(pane(s, 1));
    column()
        .w_full()
        .h_full()
        .bg(rgb(BASE))
        .text_color(rgb(TEXT))
        .text_size(px(13.))
        .overflow_hidden()
        .on(listen::<Cmd>(), move |cx, cmd| s.dispatch(cx, cmd.clone()))
        .on(KeyDown, move |cx, e| s.key(cx, e))
        .child(title(s))
        .child(
            row()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_hidden()
                .child(side(s))
                .child(divider(s, true))
                .child(
                    column()
                        .flex_1()
                        .min_w(px(0.))
                        .h_full()
                        .overflow_hidden()
                        .child(tabs(s))
                        .child(
                            show(move |cx| cx[s.workspace.tabs].is_empty())
                                .then(|_| welcome().into()),
                        )
                        .child(editors)
                        .child(bottom),
                ),
        )
        .child(footer(s))
        .child(picker(s))
        .into()
}
