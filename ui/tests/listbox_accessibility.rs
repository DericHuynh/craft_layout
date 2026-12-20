use craft_ui::a11y::Role;
use craft_ui::events::Key;
use craft_ui::prelude::*;
use craft_ui::rx::components::{ListSection, Listbox};

fn active_option(app: &Harness) -> Option<String> {
    let tree = app.accessibility();
    let input = tree.iter().find(|node| node.role == Role::Searchbox && node.focused).expect("focused searchbox");
    let id = input.active_descendant?;
    tree.iter().find(|node| node.id == id).map(|node| node.name.clone())
}

#[test]
fn typing_announces_the_first_match_after_a_delay_without_overriding_arrows() {
    let mut app = Harness::rx(280.0, 220.0, |cx| {
        let query = cx.input(String::new());
        Listbox::labeled(|_, item: &&str| Text::data(*item))
            .label(Text::untranslated("Options"))
            .items(["Foo", "Bar", "Baz"])
            .search(query)
            .autocomplete()
            .into()
    });

    app.press(Key::Tab);
    assert_eq!(active_option(&app), None);
    app.type_text("b");
    assert_eq!(active_option(&app), None);
    app.advance(100.0);
    assert_eq!(active_option(&app), None);
    app.advance(300.0);
    assert_eq!(active_option(&app).as_deref(), Some("Bar"));

    app.press(Key::Backspace);
    app.type_text("b");
    assert_eq!(active_option(&app), None);
    app.press(Key::Down);
    assert_eq!(active_option(&app).as_deref(), Some("Baz"));
    app.advance(400.0);
    assert_eq!(active_option(&app).as_deref(), Some("Baz"));
}

#[test]
fn externally_filtered_autocomplete_waits_for_the_new_options_before_announcing() {
    let mut app = Harness::rx(280.0, 220.0, |cx| {
        let query = cx.input(String::new());
        let result = cx.resource(move |cx| cx[query].clone(), |query| async move {
            craft_ui::tasks::sleep(100.0).await;
            if query.is_empty() { vec!["Foo", "Bar", "Baz"] } else { vec!["Bar", "Baz"] }
        });
        Listbox::labeled(|_, item: &&str| Text::data(*item))
            .label(Text::untranslated("Search results"))
            .sections(move |cx| vec![ListSection::new(cx[result.value].clone().unwrap_or_default())])
            .search(query)
            .matching(|_, _, _| true)
            .loading(move |cx| cx[result.pending])
            .autocomplete()
            .into()
    });

    app.advance(150.0);
    assert!(app.exists("@Foo"));
    app.press(Key::Tab);
    app.type_text("b");
    assert!(app.exists("@Foo"));
    assert_eq!(active_option(&app), None);

    app.advance(150.0);
    assert!(!app.exists("@Foo"));
    assert!(app.exists("@Bar"));
    assert_eq!(active_option(&app), None);
    app.advance(260.0);
    assert_eq!(active_option(&app).as_deref(), Some("Bar"));
}

#[test]
fn virtual_grid_reserves_space_for_first_page_status_and_empty_row() {
    use craft_ui::rx::components::GridList;
    use craft_ui::strings::KitMessage;

    let app = Harness::rx(320., 180., |_| {
        GridList::<usize>::new()
            .label(Text::data("Results"))
            .items(Vec::new())
            .loading(|_| true)
            .empty(Text::data("No matches"))
            .virtualized(42.)
            .h(px(160.))
            .into()
    });
    let loading = app.bounds(Role::Row.named(KitMessage::LoadingMore));
    let empty = app.bounds(Role::Row.labeled("No matches"));
    assert!(loading.height > 0.0 && empty.height > 0.0);
    assert!(loading.y + loading.height <= empty.y + 0.5, "{loading:?} {empty:?}");
    assert!(empty.y + empty.height <= 160.5, "{empty:?}");
}
