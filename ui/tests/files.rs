//! Accessible selection, native and in-memory handles, cancellable transfers.
use craft_ui::{
    a11y::Role,
    platform::Platform,
    prelude::*,
    rx::components::{
        Button, FileDialog, FileError, FileHandle, FileOptions, FileTrigger, Progress, Upload,
    },
    web::WebApp,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    task::{Context, Poll, Wake, Waker},
    thread,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Id {
    Trigger,
    Status,
}
impl Names<kind::Id> for Id {}

fn example() -> FileHandle {
    FileHandle::from_bytes("レポート.TXT", "text/plain", b"test".to_vec())
}

struct Notify(thread::Thread);
impl Wake for Notify {
    fn wake(self: std::sync::Arc<Self>) {
        self.0.unpark()
    }
}
fn wait<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let waker = Waker::from(std::sync::Arc::new(Notify(thread::current())));
    let mut cx = Context::from_waker(&waker);
    for _ in 0..20 {
        if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
        thread::park_timeout(std::time::Duration::from_millis(100));
    }
    panic!("file read did not complete")
}

#[test]
fn filters_are_case_insensitive_and_apply_to_the_entire_batch() {
    let txt = example();
    let img = FileHandle::from_bytes("image.jpeg", "image/jpeg", vec![]);
    let opts = FileOptions::new().accept([".txt", "IMAGE/*"]);
    assert_eq!(opts.validate(vec![]), Err(FileError::Cancelled));
    assert_eq!(
        opts.validate(vec![txt.clone(), img.clone()]),
        Err(FileError::Multiple)
    );
    let opts = opts.multiple(true);
    assert_eq!(opts.validate(vec![txt.clone(), img]).unwrap().len(), 2);
    assert_eq!(
        opts.validate(vec![
            txt,
            FileHandle::from_bytes("file.txt.exe", "", vec![])
        ]),
        Err(FileError::Rejected)
    );
}

#[test]
fn byte_ranges_are_bounded_and_debug_is_redacted() {
    let file = example();
    assert_eq!(wait(file.read()).unwrap(), b"test");
    assert_eq!(wait(file.read_range(2, usize::MAX)).unwrap(), b"st");
    assert!(wait(file.read_range(u64::MAX, 1)).unwrap().is_empty());
    assert!(!format!("{file:?}").contains(file.name()));
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files.rs");
    let file = FileHandle::from_path(path, "text/plain").unwrap();
    assert_eq!(wait(file.read_range(0, 3)).unwrap(), b"//!");
    assert_eq!(file.name(), "files.rs");
}

struct Dialog(Rc<Cell<usize>>);
impl Platform for Dialog {
    fn open_url(&self, _: &craft_ui::url::Url<'_>) {}
    fn pick_files(&self, opts: FileOptions) -> FileDialog {
        assert_eq!(opts.accept, [".txt"]);
        self.0.set(self.0.get() + 1);
        let count = self.0.get();
        Box::pin(async move {
            craft_ui::tasks::sleep(15.0).await;
            if count == 1 {
                Err(FileError::Cancelled)
            } else {
                Ok(vec![example()])
            }
        })
    }
}

#[test]
fn keyboard_activation_and_cancellation_preserve_the_named_trigger() {
    let count = Rc::new(Cell::new(0));
    env::set(env::Platform, Some(Rc::new(Dialog(count.clone()))));
    let mut app = Harness::rx(420.0, 260.0, |cx| {
        let status = cx.input(String::new());
        div()
            .child(
                FileTrigger::new(Text::untranslated("Choose files"), move |cx, result| {
                    cx[status] = match result {
                        Ok(files) => files[0].name().to_owned(),
                        Err(error) => format!("{error:?}"),
                    };
                })
                .options(FileOptions::new().accept([".txt"]))
                .id(Id::Trigger),
            )
            .child(
                div()
                    .id(Id::Status)
                    .child(text(move |cx| Text::data(cx[status].clone()))),
            )
            .into()
    });
    let button = app
        .accessibility()
        .into_iter()
        .find(|n| n.role == Role::Button)
        .unwrap();
    assert_eq!(button.name, "Choose files");
    assert!(button.focusable);
    app.press(Key::Tab).press(Key::Enter).press(Key::Enter);
    assert_eq!(count.get(), 1);
    app.advance(20.0);
    assert_eq!(app.text(Id::Status), "Cancelled");
    assert!(app.is_focused(Id::Trigger));
    app.focus(Id::Trigger).press(Key::Space).advance(20.0);
    assert_eq!(app.text(Id::Status), example().name());
    env::set(env::Platform, None);
}

#[test]
fn trusted_drop_uses_the_same_validation_and_scripts_do_not_grant_access() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let record = log.clone();
    let mut app = WebApp::rx(420.0, 240.0, move |_| {
        div()
            .child(
                FileTrigger::new(Text::untranslated("Choose"), move |_, result| {
                    record.borrow_mut().push(result)
                })
                .id(Id::Trigger)
                .drop_zone(Text::untranslated("Drop files"))
                .options(FileOptions::new().accept([".txt"])),
            )
            .into()
    });
    let bounds = app.harness().bounds(Id::Trigger);
    let file = example();
    let (x, y) = (bounds.x + 3.0, bounds.y + 3.0);
    assert!(app.drop_file_handles(x, y, vec![("trusted".to_owned(), file.clone())]));
    assert_eq!(log.borrow_mut().pop(), Some(Ok(vec![file])));
    assert!(app.drop_file_handles(
        x,
        y,
        vec![(
            "denied".to_owned(),
            FileHandle::from_bytes("image.png", "image/png", vec![0])
        )]
    ));
    assert_eq!(log.borrow_mut().pop(), Some(Err(FileError::Rejected)));
    assert!(app.harness().drop_files(Id::Trigger, &["private.txt"]));
    assert_eq!(log.borrow_mut().pop(), Some(Err(FileError::Unavailable)));
}

#[test]
fn cancel_drops_the_send_future_and_retry_resumes_at_the_failed_offset() {
    let sent = Rc::new(RefCell::new(Vec::new()));
    let log = sent.clone();
    let mut app = Harness::rx(460.0, 320.0, move |cx| {
        let upload = Upload::new(cx, move |chunk| {
            let log = log.clone();
            async move {
                craft_ui::tasks::sleep(40.0).await;
                log.borrow_mut()
                    .push((chunk.index, chunk.offset, chunk.is_last()));
                if log.borrow().len() == 2 {
                    Err(FileError::Transfer)
                } else {
                    Ok(())
                }
            }
        });
        div()
            .gap_2()
            .child(
                Button::new(Text::untranslated("Start")).on_click(move |cx| {
                    upload.start(
                        cx,
                        vec![
                            FileHandle::from_bytes("a", "", vec![1; 512 * 1024]),
                            FileHandle::from_bytes("b", "", vec![]),
                        ],
                    )
                }),
            )
            .child(Button::new(Text::untranslated("Cancel")).on_click(move |cx| upload.cancel(cx)))
            .child(Button::new(Text::untranslated("Retry")).on_click(move |cx| upload.retry(cx)))
            .child(Progress::new(move |cx| upload.percent(cx)).label(Text::untranslated("Upload")))
            .child(div().id(Id::Status).child(text(move |cx| {
                Text::data(format!("{:?}", upload.state(cx)))
            })))
            .into()
    });
    let percent = |app: &Harness| {
        app.accessibility()
            .into_iter()
            .find(|n| n.role == Role::ProgressBar && n.name == "Upload")
            .unwrap()
            .value
            .unwrap()[0]
    };
    app.click("Start").click("Cancel").advance(120.0);
    assert!(sent.borrow().is_empty());
    assert_eq!(app.text(Id::Status), "Cancelled");
    app.click("Start").advance(85.0);
    assert_eq!(app.text(Id::Status), "Failed(Transfer)");
    assert_eq!(percent(&app), 50.0);
    app.click("Retry").advance(100.0);
    assert_eq!(app.text(Id::Status), "Complete");
    assert_eq!(percent(&app), 100.0);
    assert_eq!(
        *sent.borrow(),
        [
            (0, 0, false),
            (0, 262144, true),
            (0, 262144, true),
            (1, 0, true)
        ]
    );
}

#[test]
fn browser_requests_are_lazy_binary_and_release_on_the_last_handle() {
    use craft_ui::{
        json::{Value, parse},
        web::host,
    };
    fn next() -> Value {
        let len = host::file_request();
        assert_ne!(len, 0);
        // The host makes this byte span readable until the next host call.
        let data = unsafe { std::slice::from_raw_parts(host::text_ptr(), len) };
        parse(std::str::from_utf8(data).unwrap()).unwrap()
    }
    fn id(request: &Value) -> u32 {
        match request.get("id") {
            Some(Value::Number(v)) => *v as u32,
            _ => panic!("missing request id"),
        }
    }
    fn reply(id: u32, kind: u32, data: &[u8]) {
        let ptr = host::text_buffer(data.len());
        // The host allocated data.len() writable bytes for this message.
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len()) };
        host::file_result(id, kind);
    }
    let dialog = host::pick_files(
        FileOptions::new()
            .multiple(true)
            .accept([".txt", "image/*"]),
    );
    let request = next();
    assert_eq!(request.get("pick").unwrap().as_str(), Some(".txt,image/*"));
    assert_eq!(request.get("multiple"), Some(&Value::Bool(true)));
    let picker_response = br#"[{"name":"a.txt","type":"text/plain","size":4,"id":73}]"#;
    reply(id(&request), 1, picker_response);
    let files = wait(dialog).unwrap();
    let held = files[0].clone();
    drop(files);
    assert_eq!(host::file_request(), 0);
    {
        let mut read = std::pin::pin!(held.read_range(1, 2));
        assert!(
            read.as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
                .is_pending()
        );
        let request = next();
        assert_eq!(request.get("read"), Some(&Value::Number(73.0)));
        assert_eq!(request.get("offset"), Some(&Value::Number(1.0)));
        assert_eq!(request.get("length"), Some(&Value::Number(2.0)));
        reply(id(&request), 2, &[255, 0]);
        assert_eq!(wait(read).unwrap(), vec![255, 0]);
    }
    assert_eq!(host::file_request(), 0);
    drop(held);
    assert_eq!(next().get("release"), Some(&Value::Number(73.0)));
    let dialog = host::pick_files(FileOptions::new());
    let request = next();
    drop(dialog); // picker unmounted before the browser answered
    reply(id(&request), 1, picker_response);
    assert_eq!(next().get("release"), Some(&Value::Number(73.0)));
    assert_eq!(host::file_request(), 0);
}
