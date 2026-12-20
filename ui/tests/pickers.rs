//! Selection, filtering, composition and focus across the composite pickers.
use craft_ui::a11y::Role;
use craft_ui::prelude::*;
use craft_ui::rx::{
    self,
    components::{
        MentionOption, MentionQuery, Mentions, Segment, TokenField, TransferList, TransferSide,
        TreeItem, TreeSelect,
    },
};
use craft_ui::web::WebApp;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Id {
    Field,
    Value,
}
impl Names<kind::Id> for Id {}

fn name(value: &'static str) -> Text {
    Text::untranslated(value)
}
fn exposed(app: &Harness, role: Role, label: &str) -> bool {
    app.accessibility()
        .iter()
        .any(|node| node.role == role && node.name == label)
}

#[test]
fn query_respects_graphemes_existing_atoms_and_the_word_at_the_caret() {
    let text = "To @か\u{3099}く";
    let q = MentionQuery::at(text, text.len() - 3, &[], &['@']).unwrap();
    assert_eq!(q.prefix, "か\u{3099}");
    assert_eq!(q.range, 3..text.len());
    assert!(MentionQuery::at(text, text.len(), &[(3, text.len())], &['@']).is_none());
    assert!(MentionQuery::at(text, 5, &[], &['@']).is_none());
    assert!(MentionQuery::at("dev@abc", 7, &[], &['@']).is_none());
    assert_eq!(
        MentionQuery::at("(#dev)", 5, &[], &['@', '#'])
            .unwrap()
            .range,
        1..5
    );
}

fn editor<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    let value = cx.input(Vec::<Segment>::new());
    let source = Mentions::new(name("People"), ['@'], |_, query| {
        ["@ada", "@aya"]
            .into_iter()
            .filter(|tag| tag[1..].starts_with(&query.prefix))
            .map(|tag| MentionOption::new(name(tag), tag))
            .collect()
    });
    rx::column()
        .p_3()
        .child(
            TokenField::new(value)
                .id(Id::Field)
                .label(name("Message"))
                .mentions(source)
                .mac_keys(false),
        )
        .child(
            rx::div()
                .id(Id::Value)
                .child(rx::text(move |cx| Text::data(format!("{:?}", cx[value])))),
        )
        .into()
}

#[test]
fn accepting_a_suggestion_is_one_undoable_atomic_edit() {
    let mut app = Harness::rx(480., 320., editor);
    app.click(Id::Field).type_text("Hi @a");
    assert!(exposed(&app, Role::Listbox, "People"));
    app.press(Key::Down);
    assert!(app.is_focused(Id::Field));
    assert!(
        app.accessibility()
            .iter()
            .any(|node| node.role == Role::Option
                && node.is_active_descendant
                && node.name == "@aya")
    );
    app.press(Key::Enter);
    assert_eq!(app.text(Id::Value), r#"[Text("Hi "), Token("@aya")]"#);
    assert!(!exposed(&app, Role::Listbox, "People"));
    app.press_with(
        Key::Char('z'),
        Modifiers {
            control: true,
            ..Default::default()
        },
    );
    assert_eq!(app.text(Id::Value), r#"[Text("Hi @a")]"#);
    app.click(Role::Option.labeled("@ada"))
        .press(Key::Backspace);
    assert_eq!(app.text(Id::Value), r#"[Text("Hi ")]"#);
}

#[test]
fn escape_dismisses_until_the_query_changes_and_ime_suspends_suggestions() {
    let mut web = WebApp::rx(480., 320., editor);
    web.frame(16.);
    web.harness()
        .click(Id::Field)
        .type_text("@")
        .press(Key::Escape);
    assert!(!exposed(web.harness(), Role::Listbox, "People"));
    web.harness().type_text("a");
    assert!(exposed(web.harness(), Role::Listbox, "People"));
    web.compose("あ");
    assert!(!exposed(web.harness(), Role::Listbox, "People"));
    web.commit("あ");
    assert_eq!(web.harness().text(Id::Value), r#"[Text("@aあ")]"#);
}

fn teams() -> Vec<TreeItem<u8>> {
    vec![
        TreeItem::new(0, name("Engineering"))
            .expanded(true)
            .child(TreeItem::new(1, name("Platform")))
            .child(TreeItem::new(2, name("Mobile")))
            .child(TreeItem::new(3, name("Locked")).disabled(true)),
        TreeItem::new(4, name("Design")).child(TreeItem::new(5, name("Art"))),
    ]
}
fn tree() -> Harness {
    Harness::rx(480., 500., |cx| {
        let picked = cx.input(BTreeSet::from([1u8]));
        rx::column()
            .p_3()
            .child(TreeSelect::multiple(name("Teams"), picked, |_| teams()))
            .child(
                rx::div()
                    .id(Id::Value)
                    .child(rx::text(move |cx| Text::data(format!("{:?}", cx[picked])))),
            )
            .into()
    })
}
#[test]
fn opening_a_branch_preserves_selection_and_checking_it_skips_disabled_keys() {
    let mut app = tree();
    app.click(Role::Button.labeled("Teams"));
    assert!(exposed(&app, Role::Dialog, "Teams"));
    assert!(app.audit().is_empty(), "{:?}", app.audit());
    assert!(
        app.accessibility()
            .iter()
            .any(|node| node.role == Role::Checkbox && node.mixed)
    );
    app.focus(Role::TreeGrid.labeled("Teams"))
        .press(Key::Home)
        .press(Key::Left);
    assert_eq!(app.text(Id::Value), "{1}");
    app.press(Key::Right).press(Key::Space);
    assert_eq!(app.text(Id::Value), "{1, 2}");
    app.press(Key::Space);
    assert_eq!(app.text(Id::Value), "{}");
    app.press(Key::Escape);
    assert!(app.is_focused(Role::Button.labeled("Teams")));
}

#[test]
fn a_matching_ancestor_keeps_its_children_and_a_matching_child_reveals_its_path() {
    let mut app = tree();
    app.click(Role::Button.labeled("Teams")).type_text("design");
    assert!(app.texts().iter().any(|t| t == "Art"));
    assert!(!app.texts().iter().any(|t| t == "Mobile"));
    app.press(Key::Escape).type_text("art");
    assert!(app.texts().iter().any(|t| t == "Design"));
    assert!(app.texts().iter().any(|t| t == "Art"));
    app.press(Key::Escape);
    assert!(!app.texts().iter().any(|t| t == "Art"));
    assert_eq!(app.text(Id::Value), "{1}");
}

#[test]
fn choosing_a_single_item_closes_the_dialog() {
    let mut app = Harness::rx(480., 500., |cx| {
        let one = cx.input(None::<u8>);
        rx::column()
            .p_3()
            .child(TreeSelect::new(name("Team"), one, |_| teams()))
            .child(
                rx::div()
                    .id(Id::Value)
                    .child(rx::text(move |cx| Text::data(format!("{:?}", cx[one])))),
            )
            .into()
    });
    app.click(Role::Button.labeled("Team"))
        .click(Role::TreeItem.labeled("Mobile"));
    assert_eq!(app.text(Id::Value), "Some(2)");
    assert!(app.texts().iter().any(|text| text == "Mobile"));
    assert!(!exposed(&app, Role::Dialog, "Team"));
}

#[test]
fn transfers_by_keyboard_return_focus_to_destination_and_announce_the_change() {
    let mut app = Harness::rx(340., 600., |cx| {
        let assigned = cx.input(BTreeSet::from([3u8]));
        let lists = TransferList::new(
            assigned,
            |_| vec![1u8, 2, 3],
            |_, &i| name(["A", "B", "C"][i as usize - 1]),
            [
                TransferSide::new(name("Available"), name("Add")),
                TransferSide::new(name("Assigned"), name("Remove")),
            ],
            |to, n| Text::data(format!("moved {n} {to}")),
        )
        .disabled_items(|_, &key| key == 2);
        rx::column()
            .p_3()
            .child(lists)
            .child(rx::div().id(Id::Value).child(rx::text(move |cx| {
                Text::data(format!("{:?}", cx[assigned]))
            })))
            .into()
    });
    app.focus(Role::Listbox.labeled("Available"))
        .press(Key::Home)
        .press(Key::Space);
    app.focus(Role::Button.labeled("Add")).press(Key::Enter);
    assert_eq!(app.text(Id::Value), "{1, 3}");
    assert!(app.is_focused(Role::Listbox.labeled("Assigned")));
    assert!(app.texts().iter().any(|t| t == "moved 1 true"));
    app.press(Key::Space).click(Role::Button.labeled("Remove"));
    assert_eq!(app.text(Id::Value), "{3}");
    assert!(app.is_focused(Role::Listbox.labeled("Available")));
}

#[test]
fn the_field_owns_the_highlighted_option_and_popover_tracks_caret() {
    let mut app = Harness::rx(520., 320., editor);
    app.click(Id::Field).type_text("@");
    let check = |app: &Harness| {
        let all = app.accessibility();
        let field = all.iter().find(|node| node.role == Role::Combobox).unwrap();
        let first = all
            .iter()
            .find(|node| node.role == Role::Option && node.name == "@ada")
            .unwrap();
        let menu = all.iter().find(|node| node.role == Role::Listbox).unwrap();
        assert_eq!(field.active_descendant, Some(first.id));
        assert_eq!(field.controls, Some(menu.id));
        assert_eq!(field.expanded, Some(true));
        menu.bounds.x
    };
    let start = check(&app);
    app.type_text("a");
    assert!(check(&app) > start);
}

#[test]
fn filtered_branch_selection_preserves_unmatched_leaves() {
    let mut app = tree();
    app.click(Role::Button.labeled("Teams")).type_text("mobile");
    app.focus(Role::TreeGrid.labeled("Teams"))
        .press(Key::Home)
        .press(Key::Space);
    assert_eq!(app.text(Id::Value), "{1, 2}");
    app.press(Key::Space);
    assert_eq!(app.text(Id::Value), "{1}");
}

#[test]
fn a_disabled_trigger_cannot_open_its_popover() {
    let mut app = Harness::rx(400., 400., |cx| {
        let value = cx.input(None::<u8>);
        rx::column()
            .child(TreeSelect::new(name("Team"), value, |_| teams()).disabled(|_| true))
            .into()
    });
    app.click(Role::Button.labeled("Team"));
    assert!(!exposed(&app, Role::Dialog, "Team"));
}

#[test]
fn a_long_transfer_list_reveals_the_last_option_and_keeps_its_empty_message_above_the_button() {
    let mut app = Harness::rx(560., 600., |cx| {
        let assigned = cx.input(BTreeSet::<u8>::new());
        let lists = TransferList::new(
            assigned,
            |_| (0u8..32).collect(),
            |_, &i| Text::data(format!("#{i}")),
            [
                TransferSide::new(name("Available"), name("Add")),
                TransferSide::new(name("Assigned"), name("Remove")),
            ],
            |to, n| Text::data(format!("moved {n} {to}")),
        );
        rx::column().p_3().child(lists).into()
    });
    app.focus(Role::Listbox.labeled("Available"))
        .press(Key::End)
        .advance(300.);
    let last = app.bounds(Role::Option.labeled("#31"));
    let button = app.bounds(Role::Button.labeled("Add"));
    assert!(last.y + last.height <= button.y);
    let empty = app.bounds("No rows");
    let remove = app.bounds(Role::Button.labeled("Remove"));
    assert!(empty.y + empty.height <= remove.y);
    app.press(Key::Space)
        .click(Role::Button.labeled("Add"))
        .advance(300.);
    assert!(!app.exists("No rows"));
    assert!(app.is_focused(Role::Listbox.labeled("Assigned")));
}

#[test]
fn the_last_mention_is_visible_after_wrapping_above_the_first() {
    let mut app = Harness::rx(480., 480., |cx| {
        let value = cx.input(Vec::<Segment>::new());
        let source = Mentions::new(name("People"), ['@'], |_, _| {
            (0..24)
                .map(|i| MentionOption::new(Text::data(format!("@{i}")), format!("@{i}")))
                .collect()
        });
        rx::column()
            .p_3()
            .child(
                TokenField::new(value)
                    .label(name("Message"))
                    .mentions(source),
            )
            .into()
    });
    app.click(Role::Combobox.labeled("Message"))
        .type_text("@")
        .press(Key::Up)
        .advance(320.);
    let menu = app.bounds(Role::Listbox.labeled("People"));
    let last = app.bounds(Role::Option.labeled("@23"));
    assert!(menu.y >= 0. && menu.y + menu.height <= 480.);
    assert!(last.y >= menu.y && last.y + last.height <= menu.y + menu.height + 1.);
    app.press(Key::Enter);
    assert!(app.texts().iter().any(|text| text == "@23"));
}
