//! Fifth simulated project: a mail client written against the engine as an
//! app would use it (`App`, events, a fake server, a "screen" log). See
//! docs/history/ComptuationEngineDesignDoc.md, Appendix F, for what it found.

use craft_reactive::Chain;
use craft_reactive::{App, Cx, Keyed, Resource};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

// ---------------------------------------------------------------- server

/// A server whose requests the test answers by hand.
#[derive(Clone, Default)]
struct Server { answers: Rc<RefCell<BTreeMap<String, Result<String, String>>>>, log: Rc<RefCell<Vec<String>>> }

struct Request { server: Server, key: String }
impl Future for Request {
    type Output = Result<String, String>;
    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Self::Output> {
        match self.server.answers.borrow_mut().remove(&self.key) { Some(a) => Poll::Ready(a), None => Poll::Pending }
    }
}

impl Server {
    fn request(&self, key: String) -> Request { self.log.borrow_mut().push(key.clone()); Request { server: self.clone(), key } }
    fn answer(&self, key: &str, answer: Result<&str, &str>) { self.answers.borrow_mut().insert(key.into(), answer.map(Into::into).map_err(Into::into)); }
    fn requests(&self) -> Vec<String> { self.log.borrow().clone() }
}

// ----------------------------------------------------------------- model

#[derive(Clone, PartialEq, Debug)]
struct Message { folder: &'static str, from: &'static str, subject: String, read: bool }

fn msg(folder: &'static str, from: &'static str, subject: &str, read: bool) -> Message {
    Message { folder, from, subject: subject.into(), read }
}

enum Event {
    Folder(&'static str),
    Search(String),
    Select(Option<u32>),
    Type(String),
    MarkRead(u32),
    Arrived(u32, Message),
    Reload,
}

/// What the screen shows, one line per region, written by effects.
type Screen = Rc<RefCell<BTreeMap<&'static str, String>>>;

fn app<'env>(server: Server, screen: Screen) -> App<'env, Event> {
    App::new(move |cx| {
        let messages: &Keyed<u32, Message> = cx.keyed();
        for (id, m) in [
            (1, msg("inbox", "ada", "Engines", false)),
            (2, msg("inbox", "grace", "Compilers", true)),
            (3, msg("work", "linus", "Patches", false)),
            (4, msg("inbox", "alan", "Machines", false)),
        ] { cx.insert(messages, id, m); }
        let folder = cx.input("inbox");
        let query = cx.input(String::new());
        let selected = cx.input(None::<u32>);

        // The folder's messages, kept per entry.
        let in_folder = messages.incremental().filter_map(move |cx, _, m| (m.folder == cx[folder]).then(|| m.clone())).collect(cx);

        // Unread counts per folder: one fold per folder would need a fold
        // keyed by folder (friction 1); a projection re-run per change.
        let unread = cx.project(|cx, out| {
            let mut counts = BTreeMap::<&'static str, usize>::new();
            for (_, m) in cx.iter(messages) { if !m.read { *counts.entry(m.folder).or_default() += 1; } }
            out.reconcile(counts);
        });

        // Server-side search: the list shows its hits, in the folder.
        let s = server.clone();
        let hits: &Resource<Result<String, String>> = cx.resource(
            move |cx| (cx[folder], cx[query].clone()),
            move |(f, q)| s.request(format!("search {f} {q}")),
        );

        // The selected message's body, and a reply draft reset on selection.
        let s = server.clone();
        let body = cx.resource(move |cx| cx[selected], move |id| s.request(format!("body {id:?}")));
        // `latest`: the draft follows the selection at once, ahead of the
        // hold the selection's body fetch starts (friction 2).
        let draft = cx.writable(move |cx| match cx.latest(selected).and_then(|id| cx.get(messages, &id)) {
            Some(m) => format!("Re: {}", m.subject),
            None => String::new(),
        });

        // Regions, each behind boundaries as a component would be.
        let list = cx.loading(move |cx| match &cx[hits] {
            Some(Ok(text)) => {
                let wanted: Vec<u32> = text.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                cx.iter(in_folder).filter(|(id, _)| wanted.contains(id)).map(|(id, m)| format!("{id}:{}{}", if m.read { "" } else { "*" }, m.subject)).collect::<Vec<_>>().join(" ")
            }
            Some(Err(e)) => format!("search failed: {e}"),
            None => String::new(),
        }, |_| "loading list".into());
        let detail = cx.catch(move |cx| {
            let Some(id) = cx[selected] else { return Ok("nothing selected".to_string()) };
            match &cx[body] {
                Some(Ok(text)) => Ok(format!("#{id}: {text}")),
                Some(Err(e)) => Err(e.clone()),
                None => Ok("loading body".into()),
            }
        }, |_, e| format!("error: {e} [retry]"));
        let badge = cx.derive(move |cx| {
            let n = cx.get(unread, &cx[folder]).copied().unwrap_or(0);
            format!("{} ({n})", cx[folder])
        });

        // The screen: one effect per region.
        let paint = |screen: &Screen, region: &'static str| { let screen = screen.clone(); move |_: &mut Cx<'_, '_>, text: String| { screen.borrow_mut().insert(region, text); } };
        cx.effect(move |cx| cx[list].clone(), paint(&screen, "list"));
        cx.effect(move |cx| cx[detail].clone(), paint(&screen, "detail"));
        cx.effect(move |cx| cx[badge].clone(), paint(&screen, "badge"));
        cx.effect(move |cx| cx[draft].clone(), paint(&screen, "draft"));
        cx.effect(move |cx| if cx.is_pending(hits) { "searching…".to_string() } else { String::new() }, paint(&screen, "spinner"));

        let s = server.clone();
        Box::new(move |cx: &mut Cx<'_, '_>, event: Event| match event {
            Event::Folder(f) => cx[folder] = f,
            Event::Search(q) => cx[query] = q,
            Event::Select(id) => cx[selected] = id,
            Event::Type(text) => cx[draft] = text,
            Event::MarkRead(id) => {
                // Optimistic: flip now, undo if the server refuses
                // (friction 4: no optimistic primitive; a task by hand).
                let Some(m) = cx.get_mut(messages, &id) else { return };
                m.read = true;
                cx.task(s.request(format!("read {id}")), move |cx, answer| {
                    if answer.is_err() && let Some(m) = cx.get_mut(messages, &id) { m.read = false; }
                });
            }
            Event::Arrived(id, m) => { cx.insert(messages, id, m); }
            Event::Reload => cx.reload(hits),
        })
    })
}

fn waker() -> Context<'static> { Context::from_waker(Waker::noop()) }

fn shown(screen: &Screen) -> BTreeMap<&'static str, String> { screen.borrow().clone() }

#[test]
fn a_session() {
    let server = Server::default();
    let screen: Screen = Rc::default();
    let mut app = app(server.clone(), screen.clone());
    let get = |region: &str| screen.borrow().get(region).cloned().unwrap_or_default();

    // First paint: the list is loading behind its boundary; the rest shows.
    assert_eq!(get("list"), "loading list");
    assert_eq!(get("badge"), "inbox (2)");
    assert_eq!(get("detail"), "nothing selected");
    assert_eq!(get("spinner"), "", "a first load is not pending");
    assert_eq!(server.requests(), ["search inbox ", "body None"]);

    server.answer("search inbox ", Ok("1, 2, 4"));
    server.answer("body None", Ok(""));
    app.poll(&mut waker());
    assert_eq!(get("list"), "1:*Engines 2:Compilers 4:*Machines");

    // Typing a query: the list holds its old hits, the spinner shows.
    app.send(Event::Search("ma".into()));
    assert_eq!(get("list"), "1:*Engines 2:Compilers 4:*Machines");
    assert_eq!(get("spinner"), "searching…");
    server.answer("search inbox ma", Ok("4"));
    app.poll(&mut waker());
    assert_eq!((get("list").as_str(), get("spinner").as_str()), ("4:*Machines", ""));

    // Selecting: the body loads, the draft resets to the subject.
    app.send(Event::Select(Some(4)));
    assert_eq!(get("draft"), "Re: Machines");
    assert_eq!(get("detail"), "nothing selected", "held until the body arrives");
    server.answer("body Some(4)", Ok("Can machines think?"));
    app.poll(&mut waker());
    assert_eq!(get("detail"), "#4: Can machines think?");

    // Typing in the draft, then selecting elsewhere resets it.
    app.send(Event::Type("Re: Machines — yes".into()));
    assert_eq!(get("draft"), "Re: Machines — yes");

    // Optimistic read: the badge drops at once; the server refuses; undone.
    app.send(Event::MarkRead(4));
    assert_eq!(get("badge"), "inbox (1)");
    assert_eq!(get("list"), "4:Machines");
    server.answer("read 4", Err("offline"));
    app.poll(&mut waker());
    assert_eq!(get("badge"), "inbox (2)");
    assert_eq!(get("list"), "4:*Machines");

    // New mail arrives while a search is in flight: the badge updates now
    // (an unrelated change), the list waits for its search.
    app.send(Event::Search("".into()));
    app.send(Event::Arrived(5, msg("inbox", "barbara", "Abstractions", false)));
    assert_eq!(get("badge"), "inbox (3)");
    assert_eq!(get("list"), "4:*Machines");
    server.answer("search inbox ", Ok("1, 2, 4, 5"));
    app.poll(&mut waker());
    assert_eq!(get("list"), "1:*Engines 2:Compilers 4:*Machines 5:*Abstractions");

    // A failing body: the error boundary; reload asks again quietly.
    app.send(Event::Select(Some(1)));
    assert_eq!(get("draft"), "Re: Engines", "a new selection resets the draft");
    server.answer("body Some(1)", Err("timeout"));
    app.poll(&mut waker());
    assert_eq!(get("detail"), "error: timeout [retry]");

    // Switching folders: the folder change and its search are one change;
    // the badge (which reads the folder) holds with the list.
    app.send(Event::Folder("work"));
    assert_eq!(get("badge"), "inbox (3)", "held with the search the folder asked");
    server.answer("search work ", Ok("3"));
    app.poll(&mut waker());
    assert_eq!((get("badge").as_str(), get("list").as_str()), ("work (1)", "3:*Patches"));

    // Reload is quiet: no spinner.
    app.send(Event::Reload);
    assert_eq!(get("spinner"), "");
    let _ = shown(&screen);
}
