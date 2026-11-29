//! A single-line text field.
//!
//! It keeps a caret and a selection (in bytes, on character boundaries):
//! typing replaces the selection, Backspace and Delete remove a character
//! or the selection, arrows move by character (with Ctrl or Alt by word),
//! Home and End to the ends, Shift extends the selection, and Ctrl/Cmd+A
//! selects everything. A press places the caret where it lands and a drag
//! selects. Copy, cut, paste and input-method composition come from the
//! host through `crate::editing` while the field has focus; the caret's
//! place goes back to the host (`WebApp::ime_rect`) for the input method's
//! candidate window. Assistive technology sees a textbox named by the
//! placeholder or label.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::a11y::Role;
use crate::editing::{self, Editor, caret_of, next_boundary, prev_boundary, word_after, word_before};
use crate::events::{Key, MouseButton};
use crate::graph;
use crate::reactive::Signal;
use crate::style::{Styled, px};
use crate::theme::colors;
use crate::view::{InteractiveElement, IntoView, ParentElement, Text, View, div, scoped, text};

/// A text field editing `value`.
/// Its strings are [`Text`]: borrowed text is never copied.
pub struct TextInput<'a> {
    id: Text<'a>,
    value: &'a Signal<String>,
    placeholder: Text<'a>,
    label: Option<Text<'a>>,
}

impl<'a> TextInput<'a> {
    pub fn new(id: impl Into<Text<'a>>, value: &'a Signal<String>) -> Self {
        Self { id: id.into(), value, placeholder: Text::Borrowed(""), label: None }
    }

    /// Text shown while the field is empty.
    pub fn placeholder(mut self, placeholder: impl Into<Text<'a>>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// The field's accessible name, when the placeholder does not say it.
    pub fn label(mut self, label: impl Into<Text<'a>>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl<'a> IntoView<'a> for TextInput<'a> {
    fn into_view(self) -> View<'a> {
        let TextInput { id, value, placeholder, label } = self;
        scoped(move |cx| {
        let len = value.with_untracked(String::len);
        let caret = cx.signal(len);
        let anchor = cx.signal(len);
        let preedit = cx.signal(String::new());
        let focused = cx.signal(false);
        let text_ref = cx.node_ref();
        let editor = Editor { value, caret, anchor, preedit, editable: true, text: text_ref, scope: cx };
        // What the field shows: the value with the composition at the caret.
        let shown = move || {
            let mut shown = value.get();
            preedit.with(|composing| {
                if !composing.is_empty() {
                    let at = editor.caret();
                    shown.insert_str(at, composing);
                }
            });
            shown
        };
        // A position in the shown text, relative to the field.
        // A position in the shown text, in the field's content box: what
        // the caret and selection, absolutely placed children of the
        // field, are offset from. The text sits at that box's origin.
        let place = move |byte: usize| {
            let origin = text_ref.get()?.bounds();
            let rect = caret_of(text_ref, byte)?;
            Some((rect.x - origin.x, rect.y - origin.y, rect.height))
        };
        let caret_place = move || place(editor.caret() + preedit.with(String::len));
        let selection = {
            move || {
                let (a, c) = editor.selection();
                if a == c || !focused.get() {
                    return None;
                }
                let (start, end) = (place(a.min(c))?, place(a.max(c))?);
                Some((start.0, start.1, end.0 - start.0, start.2))
            }
        };
        let on_key = {
            move |event: &crate::events::KeyEvent| {
                let m = event.modifiers;
                let command = m.control || m.platform;
                let word = m.control || m.alt;
                let at = editor.latest().1;
                let handled = match &event.key {
                    Key::Char(c) if command => {
                        if c.eq_ignore_ascii_case(&'a') {
                            editor.select_all();
                            true
                        } else {
                            false
                        }
                    }
                    Key::Char(c) if !c.is_control() => {
                        editor.insert(c.encode_utf8(&mut [0; 4]));
                        true
                    }
                    Key::Space => {
                        editor.insert(" ");
                        true
                    }
                    Key::Backspace => {
                        editor.delete(false);
                        true
                    }
                    Key::Delete => {
                        editor.delete(true);
                        true
                    }
                    Key::Left => {
                        let (start, end) = editor.range();
                        let to = if start != end && !m.shift { start } else { value.with_untracked(|text| if word { word_before(text, at) } else { prev_boundary(text, at) }) };
                        editor.set_caret(to, m.shift);
                        true
                    }
                    Key::Right => {
                        let (start, end) = editor.range();
                        let to = if start != end && !m.shift { end } else { value.with_untracked(|text| if word { word_after(text, at) } else { next_boundary(text, at) }) };
                        editor.set_caret(to, m.shift);
                        true
                    }
                    Key::Home => {
                        editor.set_caret(0, m.shift);
                        true
                    }
                    Key::End => {
                        editor.set_caret(value.with_untracked(String::len), m.shift);
                        true
                    }
                    _ => false,
                };
                if handled {
                    event.stop_propagation();
                }
            }
        };
        let press = {
            move |event: &crate::events::PointerEvent| {
                let Some(el) = text_ref.get() else { return };
                let (x, y) = event.position;
                if let Some(byte) = graph::with(|graph| graph.text_byte_at(el.0, x, y)).flatten() {
                    editor.set_caret(byte, event.modifiers.shift);
                }
            }
        };
        let drag = {
            move |event: &crate::events::PointerEvent| {
                if !event.pressed {
                    return;
                }
                let Some(el) = text_ref.get() else { return };
                let (x, y) = event.position;
                if let Some(byte) = graph::with(|graph| graph.text_byte_at(el.0, x, y)).flatten() {
                    editor.set_caret(byte, true);
                }
            }
        };
        let focus = {
            move |on: bool| {
                focused.set(on);
                if on {
                    editing::activate(Some(editor));
                } else if editing::is_active(editor) {
                    editor.preedit.set(String::new());
                    editing::activate(None);
                }
            }
        };
        let caret_place2 = caret_place;
        // The accessible name: the label, else the placeholder (a borrowed
        // one is shared, not copied).
        let aria_name: Option<Text<'a>> = Some(label.unwrap_or_else(|| placeholder.clone())).filter(|name| !name.is_empty());
        let empty = move || value.with(String::is_empty) && preedit.with(String::is_empty);
        let mut root = div()
            .id(id)
            .focusable()
            .role(Role::TextInput)
            .relative()
            .overflow_hidden()
            .px_3()
            .py_2()
            .text_sm()
            .line_height(px(20.0))
            .border_1()
            .rounded_md()
            .border_color(colors().input)
            .bg(colors().background)
            .on_key_down(on_key)
            .on_text_input({
                move |typed| editor.insert(typed)
            })
            .on_mouse_down(MouseButton::Left, press)
            .on_mouse_move(drag)
            .on_focus_change(focus)
            .child(
                div()
                    .absolute()
                    .bg(colors().selection)
                    .reactive(move |s| match selection() {
                        Some((x, y, w, h)) => s.left(px(x)).top(px(y)).w(px(w)).h(px(h)),
                        None => s.invisible().w(px(0.0)).h(px(0.0)),
                    }),
            )
            // One line tall even while empty; the placeholder overlays it.
            .child(text(shown).whitespace_nowrap().min_h(px(20.0)).node_ref(text_ref))
            .child(
                text(placeholder)
                    .absolute()
                    .left(px(0.0))
                    .top(px(0.0))
                    .whitespace_nowrap()
                    .text_color(colors().muted_foreground)
                    .reactive(move |s| if empty() { s } else { s.hidden() }),
            )
            .child(
                div()
                    .absolute()
                    .w(px(1.0))
                    .bg(colors().caret)
                    .reactive(move |s| match (focused.get(), caret_place2()) {
                        (true, Some((x, y, h))) => s.left(px(x)).top(px(y)).h(px(h)),
                        _ => s.invisible().h(px(0.0)),
                    }),
            );
        if let Some(name) = aria_name {
            root = root.aria_label(name);
        }
        let _ = caret_place;
        root.into_view()
        })
    }
}

/// Text the reader can select and copy: a press places the start, a drag
/// extends it, Ctrl/Cmd+A selects all of it, and the host's copy reads it
/// (`crate::editing::copy_text`).
pub fn selectable_text<'a>(content: impl Into<String>) -> View<'a> {
    let content = content.into();
    scoped(move |cx| {
    let value = cx.signal(content);
    let caret = cx.signal(0usize);
    let anchor = cx.signal(0usize);
    let text_ref = cx.node_ref();
    let root_ref = cx.node_ref();
    let editor = Editor { value, caret, anchor, preedit: cx.signal(String::new()), editable: false, text: text_ref, scope: cx };
    let hit = {
        move |event: &crate::events::PointerEvent| {
            let el = text_ref.get()?;
            let (x, y) = event.position;
            graph::with(|graph| graph.text_byte_at(el.0, x, y)).flatten()
        }
    };
    // The selection's rectangles, one per line it touches, in the box:
    // computed once per change, read by every line's highlight.
    let rects = cx.memo(
        move || -> Vec<(f32, f32, f32, f32)> {
            let (a, c) = editor.selection();
            if a == c {
                return Vec::new();
            }
            let (Some(root), Some(el)) = (root_ref.get(), text_ref.get()) else { return Vec::new() };
            let (root, text_box) = (root.bounds(), el.bounds());
            let (Some(start), Some(end)) = (caret_of(text_ref, a.min(c)), caret_of(text_ref, a.max(c))) else { return Vec::new() };
            let (left, right) = (text_box.x - root.x, text_box.x + text_box.width - root.x);
            let (sx, sy, ex, ey, h) = (start.x - root.x, start.y - root.y, end.x - root.x, end.y - root.y, start.height);
            if (sy - ey).abs() < 0.5 {
                return vec![(sx, sy, ex - sx, h)];
            }
            let mut out = vec![(sx, sy, right - sx, h)];
            let mut y = sy + h;
            while y + 0.5 < ey {
                out.push((left, y, right - left, h));
                y += h;
            }
            out.push((left, ey, ex - left, h));
            out
        },
    );
    let highlight = move |line: usize| {
        div().absolute().bg(colors().selection).reactive(move |s| match rects.with(|rects| rects.get(line).copied()) {
            Some((x, y, w, h)) => s.left(px(x)).top(px(y)).w(px(w)).h(px(h)),
            None => s.invisible().w(px(0.0)).h(px(0.0)),
        })
    };
    let mut root = div()
        .relative()
        .focusable()
        .role(Role::Text)
        .node_ref(root_ref)
        .on_mouse_down(MouseButton::Left, {
            move |event| {
                editing::activate(Some(editor));
                if let Some(byte) = hit(event) {
                    editor.set_caret(byte, event.modifiers.shift);
                }
            }
        })
        .on_mouse_move({
            move |event| {
                if event.pressed
                    && let Some(byte) = hit(event)
                {
                    editor.set_caret(byte, true);
                }
            }
        })
        .on_key_down({
            move |event| {
                if let Key::Char(c) = &event.key
                    && (event.modifiers.control || event.modifiers.platform)
                    && c.eq_ignore_ascii_case(&'a')
                {
                    editing::activate(Some(editor));
                    editor.select_all();
                    event.stop_propagation();
                }
            }
        })
        .on_focus_change({
            move |on| if on { editing::activate(Some(editor)) }
        });
    // One highlight per line the selection touches.
    let count = cx.memo(move || rects.with(Vec::len));
    root = root.child(crate::view::for_each(move || (0..count.get()).collect::<Vec<usize>>(), |line| *line, move |_, line, _| highlight(line.get_untracked()).into_view()));
    root.child(text(move || value.get()).node_ref(text_ref)).into_view()
    })
}
