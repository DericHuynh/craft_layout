//! Collection APIs exercise the same controls mounted by applications.
use craft_ui::a11y::{Role, State};
use craft_ui::components::IconName;
use craft_ui::prelude::*;
use craft_ui::rx::components::*;
use std::cell::Cell;
use std::rc::Rc;

fn title(t: &'static str) -> Text {
    Text::untranslated(t)
}

#[test]
fn a_zero_sized_destination_activates_without_a_change_to_synchronize() {
    let activations = Rc::new(Cell::new(0));
    let presses = activations.clone();
    let mut app = Harness::rx(600., 300., move |_| {
        Sidebar::new()
            .selection(Binding::split(|_| (), |_, ()| panic!("unchanged key")))
            .on_select(move |_, _| presses.set(presses.get() + 1))
            .child(SidebarItem::new(title("Home")).value(()))
            .into()
    });
    let home = Role::Button.labeled("Home");
    assert_eq!(app.in_state(home, State::Selected), Some(true));
    app.click(home);
    assert_eq!(activations.get(), 1);
}

#[test]
fn sidebar_selection_stays_in_sync_and_activation_differs_from_a_change() {
    let changed = Rc::new(Cell::new(0));
    let activated = Rc::new(Cell::new(0));
    let (writes, presses) = (changed.clone(), activated.clone());
    let mut app = Harness::rx(900., 500., move |cx| {
        let page = cx.input(1_i32);
        let rail = cx.input(false);
        let nav = Sidebar::new()
            .label(title("Navigation"))
            .items([1, 2])
            .selection(page.observed(move |_, _| writes.set(writes.get() + 1)))
            .label_by(|p| title(if p == 1 { "Inbox" } else { "Sent" }))
            .icon_by(|p| {
                if p == 1 {
                    IconName::Inbox
                } else {
                    IconName::Send
                }
            })
            .on_select(move |_, _| presses.set(presses.get() + 1))
            .child(SidebarItem::new(title("Archive")).value(3).disabled())
            .rail(rail)
            .overlay_below(700.);
        row()
            .size_full()
            .child(nav)
            .child(Button::new(title("Reset")).on_click(move |cx| cx[page] = 1))
            .into()
    });
    let inbox = Role::Button.labeled("Inbox");
    let sent = Role::Button.labeled("Sent");
    assert_eq!(app.in_state(inbox, State::Selected), Some(true));
    app.click(sent).press(Key::Enter);
    assert_eq!((changed.get(), activated.get()), (1, 2));
    assert_eq!(app.in_state(sent, State::Selected), Some(true));
    app.click("Archive");
    assert_eq!((changed.get(), activated.get()), (1, 2));
    app.click("Reset");
    assert_eq!(changed.get(), 1);
    assert_eq!(app.in_state(inbox, State::Selected), Some(true));
    app.resize(400., 500.).click(sent);
    assert_eq!(
        app.bounds(Role::Navigation.labeled("Navigation")).width,
        56.
    );
}

#[test]
fn sidebar_search_exposes_matching_descendants_and_preserves_the_original_folder_state() {
    let mut app = Harness::rx(900., 500., |cx| {
        let q = cx.input(String::new());
        row()
            .size_full()
            .child(
                Sidebar::new()
                    .selection(1_i32)
                    .search(q)
                    .empty(label(title("No results")))
                    .group(SidebarGroup::new(title("Places")).child(
                        SidebarItem::new(title("France")).children([
                            SidebarItem::new(title("Café")).value(1).keyword("Coffee"),
                            SidebarItem::new(title("Paris")).value(2),
                        ]),
                    ))
                    .group(
                        SidebarGroup::new(title("Locations"))
                            .items([3, 4])
                            .render_item(|id| {
                                SidebarItem::new(title(if id == 3 { "Tokyo" } else { "London" }))
                            }),
                    ),
            )
            .child(
                column()
                    .child(Button::new(title("Accent")).on_click(move |cx| cx[q] = " CAFE ".into()))
                    .child(Button::new(title("Alias")).on_click(move |cx| cx[q] = "coffee".into()))
                    .child(
                        Button::new(title("Missing")).on_click(move |cx| cx[q] = "missing".into()),
                    )
                    .child(Button::new(title("Clear")).on_click(move |cx| cx[q].clear())),
            )
            .into()
    });
    assert!(!app.exists("Café"));
    for trigger in ["Accent", "Alias"] {
        app.click(trigger);
        assert!(app.exists("Café") && app.exists("France"));
        assert!(!app.exists("Paris") && !app.exists("Locations"));
    }
    app.click("Missing");
    assert!(app.exists("No results"));
    app.click("Clear");
    assert!(app.exists("Tokyo") && !app.exists("Café"));
}

#[test]
fn a_shared_helper_accepts_the_collection_capabilities() {
    fn bind<'b, C>(control: C, query: Input<'b, String>, current: Input<'b, Option<i32>>) -> C
    where
        C: Navigable<'b, Key = i32, Selection = Option<i32>> + Searchable<'b>,
    {
        control.selection(current).search(query)
    }
    let mut app = Harness::rx(800., 500., |cx| {
        let q = cx.input("cafe".to_string());
        let current = cx.input(None::<i32>);
        let name = |k: &i32| title(if *k == 1 { "Café" } else { "Lunch" });
        let list = bind(Listbox::new().items([1, 2]).label_by(name), q, current);
        let grid = bind(GridList::new().items(vec![1, 2]).label_by(name), q, current);
        let _ = bind(Table::new(cx.keyed::<i32, String>()), q, current);
        let _ = Combobox::new(current)
            .items([1, 2])
            .label_by(name)
            .search(q);
        row()
            .size_full()
            .child(div().w(px(300.)).child(list))
            .child(div().w(px(300.)).child(grid))
            .child(Button::new(title("Clear")).on_click(move |cx| cx[q].clear()))
            .into()
    });
    let count = |app: &Harness, name: &str| app.texts().iter().filter(|s| *s == name).count();
    assert_eq!(count(&app, "Café"), 2);
    assert_eq!(count(&app, "Lunch"), 0);
    app.click("Clear");
    assert_eq!(count(&app, "Lunch"), 2);
}

#[test]
fn table_filter_preserves_parent_paths_and_returns_to_the_original_order() {
    for tree in [false, true] {
        let mut app = Harness::rx(600., 500., move |cx| {
            let query = cx.input(String::new());
            let rows = cx.keyed::<i32, &'static str>();
            for (i, name) in ["Food", "Drinks", "Café", "Other"].into_iter().enumerate() {
                cx.insert(rows, i as i32, name);
            }
            let mut table = Table::new(rows)
                .search(query)
                .column(|c| c.text(title("Name"), |_, value| Text::data(*value)));
            if tree {
                table = table.tree(TableTree::new(0, |_| {
                    vec![(0, None), (1, Some(0)), (2, Some(1)), (3, None)]
                }));
            }
            column()
                .size_full()
                .child(Button::new(title("Filter")).on_click(move |cx| cx[query] = "cafe".into()))
                .child(Button::new(title("Clear")).on_click(move |cx| cx[query].clear()))
                .child(div().h(px(300.)).child(table))
                .into()
        });
        assert_eq!(app.exists("Café"), !tree);
        app.click("Filter");
        assert!(app.exists("Café") && !app.exists("Other"));
        assert_eq!(app.exists("Food"), tree);
        assert_eq!(app.exists("Drinks"), tree);
        app.click("Clear");
        assert!(app.exists("Food") && app.exists("Other"));
        assert_eq!(app.exists("Café"), !tree);
    }
}
