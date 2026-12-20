//! One input vocabulary (`ui/docs/design/REDESIGN.md` 3.8): every host takes `Input`
//! through `Host::send`, every input has a text form, and a session
//! recorded in one host replays in another.

use craft_ui::input::{Host, Input, Recorder, replay};
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Field, Count, Add }
impl Names<kind::Id> for Ids {}

#[view]
fn app(cx: &mut Ui) {
    let draft = cx.input(String::new());
    let count = cx.input(0u32);
    column()
        .child(TextInput::new(draft).id(Ids::Field))
        .child(craft_ui::rx::button().id(Ids::Add).size(Axes::BOTH, px(30.0)).on(Click, move |cx, _| cx[count] += 1))
        .child(text(move |cx| Text::data(format!("{} {}", cx[count], cx[draft]))).id(Ids::Count))
}

#[test]
fn every_input_reads_back_from_its_text() {
    for line in [
        "click:#Ids::Add", "right-click:10,20", "hover:Save", "key:shift-Tab", "type:Hello", "scroll:#Ids::Field:40",
        "wait:16", "resize:800x600", "move:12,30", "move:12,30:shift", "down:12,30:left", "up:12,30:right:ctrl+cmd",
        "wheel:5,6:0,40", "touch:start:3,4:100", "touch:cancel:0,0:0", "compose:に", "commit:日本", "paste:copied text",
        "drop:10,10:/tmp/a.txt|/tmp/b.png",
        "drag:@Source -> @Target @left", "drag-hold:@Source -> @Target @right",
        "drop-on:/tmp/a.txt -> @Target @left", "drop-on:/tmp/a.txt -> @Target @right",
        "file-drag-preview:move:text/plain|text/html -> @Target",
    ] {
        let input = Input::parse(line).unwrap_or_else(|e| panic!("{line}: {e}"));
        assert_eq!(input.to_string(), line);
    }
}

#[test]
fn a_session_recorded_in_one_host_replays_in_another() {
    let mut recorder = Recorder::new(Harness::rx(400.0, 300.0, app));
    recorder.send(Input::Click(Target::from(Ids::Field))).unwrap();
    recorder.send(Input::Type("hi".into())).unwrap();
    recorder.send(Input::Click(Target::from(Ids::Add))).unwrap();
    recorder.send(Input::Click(Target::from(Ids::Add))).unwrap();
    let (harness, lines) = recorder.into_parts();
    assert_eq!(harness.text(Ids::Count), "2 hi");

    let mut native = Harness::rx(400.0, 300.0, app);
    replay(&mut native, &lines).unwrap();
    assert_eq!(native.text(Ids::Count), "2 hi");

    let mut web = WebApp::rx(400.0, 300.0, app);
    replay(&mut web, &lines).unwrap();
    assert_eq!(web.harness().text(Ids::Count), "2 hi");
}

#[test]
fn an_input_naming_no_element_says_so() {
    let mut app = Harness::rx(200.0, 100.0, app);
    let error = app.send(Input::parse("click:#Missing").unwrap()).unwrap_err();
    assert!(error.contains("no element matches"), "{error}");
    let error = replay(&mut app, &["type:a", "click:Nowhere"]).unwrap_err();
    assert!(error.starts_with("line 2:"), "{error}");
}


#[cfg(unix)]
#[test]
fn the_web_file_drag_negotiates_from_mime_types_before_delivering_names() {
    use craft_ui::rx::collection::DropOperation;
    use craft_ui::rx::components::DropZone;
    use craft_ui::web::host;
    use std::{cell::RefCell, rc::Rc};

    // The browser host keeps its app installed for the module's lifetime.
    // The child exits after the assertions while the host is still installed.
    const CHILD: &str = "CRAFT_FILE_DRAG_HOST_TEST";
    if std::env::var_os(CHILD).is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "the_web_file_drag_negotiates_from_mime_types_before_delivering_names", "--nocapture"])
            .env(CHILD, "1").status().unwrap();
        assert!(status.success(), "browser host test exited with {status}");
        return;
    }

    fn send(kind: u32, at: (f32, f32), payload: &str) -> u32 {
        let buffer = host::text_buffer(payload.len());
        // The host's bridge exposes a writable buffer to its browser caller.
        unsafe { std::ptr::copy_nonoverlapping(payload.as_ptr(), buffer, payload.len()); }
        host::file_drag(kind, at.0, at.1, 7, 0)
    }

    let offers = Rc::new(RefCell::new(Vec::new()));
    let delivered = Rc::new(RefCell::new(Vec::new()));
    let seen = (offers.clone(), delivered.clone());
    host::start(480.0, 320.0, move |_| {
        let (offers, delivered) = seen;
        DropZone::new(Text::untranslated("Drop here")).id(Ids::Add)
            .drop_operation(move |_, offer| {
                offers.borrow_mut().push((offer.has_files, offer.has_text, offer.file_types.to_vec()));
                if offer.file_types.iter().map(String::as_str).eq(["text/plain"]) { DropOperation::Move }
                else { DropOperation::Cancel }
            })
            .on_drop(move |_, drop| delivered.borrow_mut().push((drop.items.files.clone(), drop.operation)))
            .into()
    });
    let at = host::app(|app| app.harness().bounds(Ids::Add).center()).unwrap();

    assert_eq!(send(0, at, r#"{"types":["text/plain"]}"#), 1);
    assert_eq!(*offers.borrow(), vec![(true, false, vec![String::from("text/plain")])]);
    assert!(delivered.borrow().is_empty());

    assert_eq!(send(0, at, r#"{"types":["text/html"]}"#), 0);
    assert!(delivered.borrow().is_empty());
    assert_eq!(send(1, at, r#"{"types":["text/plain"],"names":["note|sample.txt"]}"#), 1);
    assert_eq!(*delivered.borrow(), vec![(vec![String::from("note|sample.txt")], DropOperation::Move)]);
    assert_eq!(send(2, at, ""), 0);
    println!("The web host negotiated from MIME types and delivered the file name only at drop.");
    unsafe extern "C" { fn _exit(status: i32) -> !; }
    // This is the dedicated subprocess. Skip teardown of its browser singleton.
    unsafe { _exit(0) };
}
