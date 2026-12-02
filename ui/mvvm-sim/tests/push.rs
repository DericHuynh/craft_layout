//! The Model pushing changes (a socket, a watcher): a ViewModel listens
//! for as long as its screen is open.
use mvvm_sim::*;
use std::cell::RefCell;
use std::collections::VecDeque;

pub struct Feed { pub queue: RefCell<VecDeque<String>> }
impl Feed {
    /// The next event, when there is one.
    pub fn next(&self) -> impl std::future::Future<Output = String> + '_ {
        std::future::poll_fn(move |_| match self.queue.borrow_mut().pop_front() { Some(s) => std::task::Poll::Ready(s), None => std::task::Poll::Pending })
    }
}

pub struct TickerVm<'b> { pub lines: &'b craft_reactive::Input<'static, Vec<String>>, feed: &'b Feed, this: craft_reactive::Scope<'b> }
impl<'b> TickerVm<'b> {
    pub fn new(cx: &mut Ui<'b>, feed: &'b Feed) -> &'b Self {
        let lines = cx.input(Vec::<String>::new());
        let this = cx.this();
        let vm = cx.alloc(TickerVm { lines, feed, this });
        vm.listen(cx);
        vm
    }
    // ESCAPE HATCH: no stream primitive; each event's task re-arms the
    // next by re-entering the scope.
    fn listen(&'b self, cx: &mut Ui<'b>) {
        cx.task(self.feed.next(), move |cx, line| { cx[self.lines].push(line); enter(cx, self.this, |s| self.listen(s)); });
    }
}

#[test]
fn a_screen_listens_while_open() {
    let feed: &'static Feed = Box::leak(Box::new(Feed { queue: RefCell::new(VecDeque::new()) }));
    run(move |cx| {
        let open = cx.input(true);
        cx.add(column().id("app")
            .child(show(move |cx| cx[open], move |cx| { let vm = TickerVm::new(cx, feed); column().id("ticker").child(text(move |cx| cx[vm.lines].join(","))) }))
            .child(button("close").id("close").on_click(move |cx| cx[open] = false)));
    });
    feed.queue.borrow_mut().extend(["a".to_string(), "b".to_string()]);
    settle();
    assert_eq!(text_of("ticker"), "a,b");
    click("close");
    feed.queue.borrow_mut().push_back("c".into());
    settle();
    assert_eq!(feed.queue.borrow().len(), 1, "a closed screen no longer listens");
}
