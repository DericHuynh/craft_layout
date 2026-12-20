//! The developer-feedback workbook's "Desktop, mobile and hosts" rows
//! (sheet rows 60 to 70), each its row's "Suggested test" run headlessly
//! through the calls a host makes. `FEEDBACK.md` lists every row,
//! including those out of scope here.

use craft_ui::a11y::Role;
use craft_ui::events::{DragData, MouseButton};
use craft_ui::rx::components::{Button, ContextMenu, Dialog};
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use craft_ui::web::WebApp;
use craft_ui::window::{self, OpenRequest};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Ids { Docs, Pane(u8), File(u32), Draft, Area, Rect, Status, Editor }
impl Names<kind::Id> for Ids {}

/// Sheet row 60, "Integrate external files and deep links with a running
/// app": with a document open, a document opened from the desktop and then
/// a deep link reach the running app, which opens both beside the first.
#[test]
fn row60_a_document_and_a_deep_link_reach_the_running_app() {
    let mut app = Harness::rx(500.0, 300.0, |cx| {
        let docs = cx.input(vec![String::from("notes.md")]);
        cx.on_open(move |cx, request| {
            let cx = cx;
            match request {
                OpenRequest::File(path) => cx[docs].push(path.rsplit('/').next().unwrap_or(path).to_string()),
                OpenRequest::Url(url) => if let Some(id) = url.strip_prefix("craft://doc/") { cx[docs].push(format!("doc {id}")) },
            }
        });
        column().child(text(move |cx| Text::data(cx[docs].join(", "))).id(Ids::Docs)).into()
    });
    assert!(window::open(OpenRequest::File(String::from("/home/ada/report.pdf"))), "the running app takes the document");
    assert!(window::open(OpenRequest::Url(String::from("craft://doc/42"))));
    assert_eq!(app.text(Ids::Docs), "notes.md, report.pdf, doc 42", "both open beside the first");
    drop(app);
    assert!(!window::open(OpenRequest::File(String::from("/tmp/x"))), "with the app gone, nothing takes it");
}

/// Sheet row 61, "Manage multiple real windows and reject destructive
/// closes": with an unsaved document and a modal child open, closing the
/// window is refused and asks to save; Cancel keeps everything as it was;
/// after saving, closing goes through.
#[test]
fn row61_closing_with_unsaved_changes_asks_and_cancel_keeps_the_document() {
    env::set(env::ReducedMotion, true);
    let mut app = Harness::rx(600.0, 400.0, |cx| {
        let dirty = cx.input(true);
        let asking = cx.input(false);
        let properties = cx.input(true);
        cx.on_close_request(move |cx| {
            let cx = cx;
            if cx[dirty] { cx[asking] = true; false } else { true }
        });
        column()
            .child(text(move |cx| Text::data(String::from(if cx[dirty] { "report.md (unsaved)" } else { "report.md" }))).id(Ids::Docs))
            .child(Dialog::new(properties).title(Text::untranslated("Properties")).content(|_| column().child(Text::untranslated("Size: 2 KB")).into()))
            .child(Dialog::new(asking).title(Text::untranslated("Save changes to report.md?"))
                .footer(move |_| row().gap_2()
                    .child(Button::new(Text::untranslated("Cancel")).on_click(move |cx| cx[asking] = false))
                    .child(Button::new(Text::untranslated("Save")).primary().on_click(move |cx| { let cx = cx; cx[dirty] = false; cx[asking] = false; }))
                    .into()))
            .into()
    });
    assert!(!window::request_close(), "the close is refused");
    assert!(app.exists("Save changes to report.md?"), "and asks to save");
    app.click("Cancel");
    assert!(!app.exists("Save changes to report.md?"));
    assert_eq!(app.text(Ids::Docs), "report.md (unsaved)", "the document is as it was");
    assert!(app.exists("Properties"), "and so is the modal child");
    assert!(!window::request_close());
    app.click("Save");
    assert!(window::request_close(), "saved, the window may close");
}

/// Sheet row 62, "Support drag and drop across application boundaries":
/// a file dragged from one pane into another inside the app, and a file
/// dropped on the window from the desktop, each land in the pane under the
/// pointer. (Dragging out to the desktop needs an OS drag source the
/// windowing layer does not offer; see `FEEDBACK.md`.)
#[test]
fn row62_files_drag_between_panes_and_drop_in_from_the_desktop() {
    let got: Rc<RefCell<Vec<(u8, Vec<String>)>>> = Rc::new(RefCell::new(Vec::new()));
    let g = got.clone();
    let mut app = Harness::rx(600.0, 300.0, move |_| {
        let pane = |i: u8, files: &'static [&'static str]| {
            let g = g.clone();
            column().id(Ids::Pane(i)).w(px(280.0)).h(px(280.0)).p(px(8.0)).gap_1()
                .on(Dropped, move |_, e| if let DragData::Files(paths) = &e.data { g.borrow_mut().push((i, paths.clone())) })
                .children(files.iter().enumerate().map(move |(n, f)| column().id(Ids::File(i as u32 * 10 + n as u32)).h(px(24.0)).child(Text::data(*f))
                    .drag_data(move |_| DragData::Files(vec![format!("/data/{f}")]))))
        };
        row().gap_4().child(pane(0, &["a.txt", "b.txt"])).child(pane(1, &[])).into()
    });
    let to = app.bounds(Ids::Pane(1));
    app.drag(Ids::File(1), (to.x + 100.0, to.y + 100.0));
    assert_eq!(*got.borrow(), [(1u8, vec![String::from("/data/b.txt")])], "dragged within the app into the second pane");
    assert!(app.drop_files(Ids::Pane(0), &["/home/ada/photo.png"]), "a file from the desktop");
    assert_eq!(got.borrow()[1], (0u8, vec![String::from("/home/ada/photo.png")]), "lands in the pane under the pointer");
}

/// A drop goes to the deepest element under the pointer with a drop
/// handler, not to an ancestor that also has one.
#[test]
fn a_drop_goes_to_the_deepest_handler() {
    let got: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    let (g0, g1) = (got.clone(), got.clone());
    let mut app = Harness::rx(400.0, 300.0, move |_| {
        let (g0, g1) = (g0.clone(), g1.clone());
        column().id(Ids::Pane(0)).w(px(300.0)).h(px(260.0)).p(px(20.0))
            .on(Dropped, move |_, _| g0.borrow_mut().push(0))
            .child(column().id(Ids::Pane(1)).w(px(120.0)).h(px(120.0)).on(Dropped, move |_, _| g1.borrow_mut().push(1)))
            .into()
    });
    assert!(app.drop_files(Ids::Pane(1), &["/home/ada/photo.png"]));
    assert_eq!(*got.borrow(), [1u8], "the inner pane takes it");
}

/// Sheet row 63, "Provide integrated desktop shell primitives": a file
/// browser's context menu copies a file's path to the system clipboard
/// and its rows carry file drag data.
#[test]
fn row63_a_file_browser_with_a_context_menu_clipboard_and_drag_data() {
    env::set(env::ReducedMotion, true);
    let _ = craft_ui::platform::take_clipboard_requests();
    let mut app = Harness::rx(500.0, 300.0, |_| column().children(["budget.xlsx", "plan.md"].iter().enumerate().map(|(i, name)| {
        let path = format!("/home/ada/{name}");
        let p2 = path.clone();
        ContextMenu::new().id(Ids::File(i as u32))
            .child(column().h(px(28.0)).child(Text::data(*name)).drag_data(move |_| DragData::Files(vec![p2.clone()])))
            .menu(move |m| { let path = path.clone(); m.item(Text::untranslated("Copy path"), move |_| craft_ui::platform::copy(&path)) })
    })).into());
    app.right_click("plan.md");
    app.click("Copy path");
    assert_eq!(craft_ui::platform::take_clipboard_requests(), ["/home/ada/plan.md"], "the path went to the clipboard");
}

/// Sheet row 64, "Preserve pointer capture and coordinates across display
/// scales": a selection rectangle dragged out past the window's edge while
/// the window moves to a display of another scale; moves keep coming to
/// the canvas that was pressed (capture), and the rectangle is in logical
/// pixels throughout, ending where the pointer was released.
#[test]
fn row64_a_drag_keeps_capture_and_logical_coordinates_across_scales() {
    let mut web = WebApp::rx(400.0, 300.0, |cx| {
        let rect = cx.input(None::<((f32, f32), (f32, f32))>);
        column().size_full()
            .child(column().id(Ids::Area).w(px(300.0)).h(px(200.0)).bg(rgb(0xf3f4f6))
                .on(MouseDown(MouseButton::Left), move |cx, e| cx[rect] = Some((e.position, e.position)))
                .on(MouseMove, move |cx, e| if e.pressed { let cx = cx; if let Some((a, _)) = cx[rect] { cx[rect] = Some((a, e.position)); } }))
            .child(text(move |cx| Text::data(cx[rect].map_or(String::new(), |(a, b)| format!("{:.0},{:.0} {:.0},{:.0}", a.0, a.1, b.0, b.1)))).id(Ids::Status))
            .into()
    });
    web.frame(0.0);
    web.set_pixel_scale(1.0);
    web.pointer_move(50.0, 50.0, Modifiers::default());
    web.pointer_down(50.0, 50.0, MouseButton::Left, Modifiers::default());
    web.pointer_move(200.0, 120.0, Modifiers::default());
    // The window moves to a display at twice the scale, mid-drag.
    web.set_pixel_scale(2.0);
    web.frame(16.0);
    web.pointer_move(398.0, 299.0, Modifiers::default());
    assert_eq!(web.harness().text(Ids::Status), "50,50 398,299", "moves outside the canvas still reach it, in logical pixels");
    web.pointer_move(450.0, 330.0, Modifiers::default());
    assert_eq!(web.harness().text(Ids::Status), "50,50 450,330", "and past the window's edge");
    web.pointer_up(399.0, 299.0, MouseButton::Left, Modifiers::default());
    web.pointer_move(10.0, 10.0, Modifiers::default());
    assert_eq!(web.harness().text(Ids::Status), "50,50 450,330", "released, the capture ends");
}

/// A host's move with no button held while the app still holds a press
/// (the button let go outside the window, its release never seen) ends
/// the press there first: a later move with the button down does not
/// carry the drag on, and the press is not held any more.
#[test]
fn a_host_move_with_no_button_held_releases_the_press() {
    let mut web = WebApp::rx(400.0, 300.0, |cx| {
        let rect = cx.input(None::<((f32, f32), (f32, f32))>);
        let ups = cx.input(0u32);
        column().size_full()
            .child(column().id(Ids::Area).w(px(300.0)).h(px(200.0))
                .on(MouseDown(MouseButton::Left), move |cx, e| cx[rect] = Some((e.position, e.position)))
                .on(MouseUp(MouseButton::Left), move |cx, _| cx[ups] += 1)
                .on(MouseMove, move |cx, e| if e.pressed { let cx = cx; if let Some((a, _)) = cx[rect] { cx[rect] = Some((a, e.position)); } }))
            .child(text(move |cx| Text::data(format!("{} up {}", cx[rect].map_or(String::new(), |(a, b)| format!("{:.0},{:.0} {:.0},{:.0}", a.0, a.1, b.0, b.1)), cx[ups]))).id(Ids::Status))
            .into()
    });
    web.frame(0.0);
    let none = Modifiers::default();
    web.pointer_move(50.0, 50.0, none);
    web.pointer_down(50.0, 50.0, MouseButton::Left, none);
    web.pointer_move_held(120.0, 80.0, true, none);
    assert_eq!(web.harness().text(Ids::Status), "50,50 120,80 up 0", "a held move drags");
    web.pointer_move_held(150.0, 90.0, false, none);
    assert_eq!(web.harness().text(Ids::Status), "50,50 120,80 up 1", "the unseen release is delivered first, so the move drags no more");
    assert_eq!(craft_ui::events::held_button(), None, "and no press is held");
    web.pointer_move_held(200.0, 100.0, true, none);
    assert_eq!(web.harness().text(Ids::Status), "50,50 120,80 up 1", "nor does a later move with the button down");
}

/// Sheet row 66, "Embed under a host-owned window or event loop": the app
/// runs only when its host calls it (no event loop of its own). An editor
/// opened, closed and opened again in the same host process, resized by
/// the host, takes keyboard focus each time.
#[test]
fn row66_an_editor_opened_closed_and_reopened_by_its_host() {
    for round in 0..3 {
        let mut web = WebApp::rx(400.0, 300.0, |cx| {
            let gain = cx.input(String::from("0.5"));
            column().child(TextInput::new(gain).label(Text::untranslated("Gain")).id(Ids::Editor)).child(text(move |cx| Text::data(cx[gain].clone())).id(Ids::Status)).into()
        });
        web.frame(0.0);
        web.resize(640.0, 360.0);
        web.frame(16.0);
        assert!((web.harness().bounds(Ids::Editor).width - 640.0).abs() < 1.0, "round {round}: the host's size");
        web.harness().click(Ids::Editor);
        web.key_down(Key::End, Modifiers::default());
        web.key_down(Key::Char('1'), Modifiers::default());
        assert_eq!(web.harness().text(Ids::Status), "0.51", "round {round}: keyboard focus works after reopening");
    }
}

/// Sheet row 69, "Survive device configuration changes": a conversation
/// with an unsent draft, folded (narrow), split (half height) and moved to
/// another pixel density; the draft, its caret and focus survive, and
/// typing resumes.
#[test]
fn row69_a_draft_survives_fold_split_and_density_changes() {
    let mut web = WebApp::rx(800.0, 600.0, |cx| {
        let draft = cx.input(String::new());
        column().size_full().child(column().child(Text::untranslated("Conversation")))
            .child(TextInput::new(draft).label(Text::untranslated("Message")).id(Ids::Draft))
            .child(text(move |cx| Text::data(cx[draft].clone())).id(Ids::Status))
            .into()
    });
    web.frame(0.0);
    web.harness().click(Ids::Draft);
    web.type_text("See you at");
    for (w, h, scale) in [(360.0, 780.0, 3.0), (360.0, 390.0, 3.0), (800.0, 600.0, 1.5)] {
        web.resize(w, h);
        web.set_pixel_scale(scale);
        web.frame(16.0);
    }
    web.type_text(" six");
    assert_eq!(web.harness().text(Ids::Status), "See you at six", "the draft and its caret survived");
    let focused = web.harness().accessibility().into_iter().find(|n| n.focused).map(|n| n.role);
    assert_eq!(focused, Some(Role::TextInput));
}
