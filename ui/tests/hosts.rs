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
