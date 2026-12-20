//! A template's holes (`docs/design/HoleComponentRearchictecture.md`, step
//! 1), checked against a hand count of the inbox row (`tests/memory.rs`'s
//! list). `--nocapture` prints the analysis.
use craft_ui::prelude::*;
use craft_ui::rx::holes::{HoleKind, record_holes, take_holes};

#[derive(Clone, PartialEq)]
struct Msg { sender: String, subject: String, preview: String, time: String, unread: bool, starred: bool, tags: u32 }

fn inbox(n: u32) -> Harness {
    Harness::rx(800.0, 600.0, move |cx| {
        let msgs = cx.keyed::<u32, Msg>();
        for i in 0..n {
            cx.insert(msgs, i, Msg { sender: format!("Sender {i}"), subject: format!("Subject {i}"), preview: format!("Preview {i}"), time: format!("{}:00", i % 24), unread: i % 3 == 0, starred: i % 5 == 0, tags: i % 8 });
        }
        let shown = cx.filter(msgs, |_, _| true);
        column().child(for_each_in(shown).template(move |Template { item, .. }| {
            let tag = move |b: u32| row().px(px(6.0)).rounded_sm().bg(rgb(0xeef2ff))
                .style_with(move |cx, s| if cx[item].tags & (1 << b) != 0 { s } else { s.hidden() })
                .child(label(Text::untranslated("tag")).text_xs());
            let button = |w: &'static str| row().px_2().rounded_md().border_1().child(label(Text::data(w)).text_xs());
            row().p_3().gap_3().border_1()
                .style_with(move |cx, s| s.bg(if cx[item].starred { rgb(0xeff6ff) } else { rgb(0xffffff) }))
                .child(column().size_10().rounded_full().bg(rgb(0x4f46e5)).items_center().justify_center()
                    .child(text(move |cx| Text::data(format!("S{}", cx[item].tags))).text_sm().font_bold()))
                .child(column().min_w_0().gap_1()
                    .child(row().items_center().gap_2()
                        .child(column().size_2().rounded_full().bg(rgb(0x2563eb)).style_with(move |cx, s| if cx[item].unread { s } else { s.hidden() }))
                        .child(text(move |cx| Text::data(cx[item].sender.clone())).text_sm().style_with(move |cx, s| if cx[item].unread { s.font_bold() } else { s.font_normal() }))
                        .child(column())
                        .child(text(move |cx| Text::data(cx[item].time.clone())).text_xs()))
                    .child(text(move |cx| Text::data(cx[item].subject.clone())).text_sm())
                    .child(text(move |cx| Text::data(cx[item].preview.clone())).text_sm())
                    .child(row().gap_1p5().child(tag(0)).child(tag(1)).child(tag(2)))
                    .child(row().gap_2().child(button("Reply")).child(button("Archive")).child(button("Star"))))
                .into()
        })).into()
    })
}

#[test]
fn inbox_row_holes_match_a_hand_count() {
    record_holes(true);
    let mut app = inbox(20);
    let _ = app.frame();
    record_holes(false);
    let templates = take_holes();
    assert_eq!(templates.len(), 1, "one template compiled, whatever the rows");
    let t = &templates[0];
    println!("{}", t.render());
    // By hand: the row, its avatar and text; the middle column; the
    // sender line (dot, sender, spacer, time); subject; preview; the tags
    // row and three tags with their labels; the buttons row and three
    // buttons with their labels.
    assert_eq!(t.sites.len(), 25);
    // Texts read per row: avatar, sender, time, subject, preview. The six
    // labels ("tag", "Reply", ...) are the same in every row.
    assert_eq!(t.count(HoleKind::Text), 5);
    assert_eq!(t.sites.iter().filter(|s| s.fixed_text).count(), 6);
    // Styles computed per row: the row (starred), the dot (unread), the
    // sender (unread) and the three tags (their bits).
    assert_eq!(t.count(HoleKind::Style), 6);
    for kind in [HoleKind::Conditions, HoleKind::State, HoleKind::Input, HoleKind::Semantics] { assert_eq!(t.count(kind), 0, "{kind:?}"); }
    // Every hole here can change a layout.
    assert_eq!(t.holes.iter().filter(|h| h.layout).count(), 11);
    // The subtrees reading no hole, laid out once for every row: the
    // spacer, the six labels, the buttons row and its three buttons.
    assert_eq!(t.fixed_subtrees(), 11);
    // A tag's subtree reads its own style alone; the tags row reads three.
    let tags_row = t.sites.iter().position(|s| s.depth == 2 && t.reads(t.sites.iter().position(|x| core::ptr::eq(x, s)).unwrap()).count() == 3).expect("the tags row");
    assert!(t.reads(tags_row).all(|h| h.kind == HoleKind::Style));
    assert_eq!(t.layout_reads(0).count(), 11, "the row reads every hole");
}

#[test]
fn analysis_is_off_unless_asked() {
    let mut app = inbox(3);
    let _ = app.frame();
    assert!(take_holes().is_empty());
}

// Step 2: fragments beside elements.

use craft_ui::rx::holes::{check_fragments, fragments};

/// The inbox's rows, kept for `fragments`.
fn checked(n: u32) -> Harness {
    check_fragments(true);
    let mut app = inbox(n);
    let _ = app.frame();
    check_fragments(false);
    app
}

#[test]
fn rows_with_one_key_are_laid_out_alike() {
    let _app = checked(60);
    let all = fragments(true);
    assert_eq!(all.len(), 1);
    let t = &all[0];
    println!("rows {} sites {} row fragments {} fragments {} (elements {}) hits {:.1}%", t.rows, t.sites, t.row_fragments, t.fragments, t.rows * t.sites, t.hit_rate() * 100.0);
    assert_eq!((t.rows, t.sites), (60, 25));
    assert!(t.mismatches.is_empty(), "{:#?}", t.mismatches);
    // Shared: the labels, buttons and avatars of every row are one
    // fragment each, so far fewer fragments than elements.
    assert!(t.fragments * 2 < t.rows * t.sites, "{} fragments for {} elements", t.fragments, t.rows * t.sites);
    assert!(t.hits > 0);
}

#[test]
fn a_key_without_text_sizes_is_caught() {
    let _app = checked(60);
    let t = &fragments(false)[0];
    assert!(!t.mismatches.is_empty(), "texts of different widths move what follows them");
    println!("{}", t.mismatches[0]);
}

#[test]
fn wrapping_texts_key_by_their_size() {
    check_fragments(true);
    let mut app = Harness::rx(300.0, 600.0, move |cx| {
        let notes = cx.keyed::<u32, String>();
        for i in 0..30u32 { cx.insert(notes, i, "word ".repeat((i % 7 + 1) as usize * 6)); }
        let shown = cx.filter(notes, |_, _| true);
        column().w(px(300.0)).child(for_each_in(shown).template(move |Template { item, .. }| {
            row().p_2().gap_2()
                .child(column().size_4().bg(rgb(0x2563eb)))
                .child(text(move |cx| Text::data(cx[item].clone())).text_sm())
                .child(label(Text::untranslated("end")))
                .into()
        })).into()
    });
    let _ = app.frame();
    check_fragments(false);
    let t = &fragments(true)[0];
    assert!(t.mismatches.is_empty(), "{:#?}", t.mismatches);
    // Seven lengths: seven row fragments, whatever the rows.
    assert_eq!(t.row_fragments, 7);
}

#[test]
fn fragments_are_only_kept_when_asked() {
    let _app = inbox(5);
    assert!(fragments(true).iter().all(|t| t.rows == 0 || t.rows != 5), "a template compiled with the check off keeps no rows");
}

// Messages in a template: the same in every row, not in every locale.

#[messages]
pub enum RowMsg {
    #[text("Reply")] Reply,
}

fn replies(n: u32) -> Harness {
    Harness::rx(400.0, 600.0, move |cx| {
        let items = cx.keyed::<u32, u32>();
        for i in 0..n { cx.insert(items, i, i); }
        let shown = cx.filter(items, |_, _| true);
        column().child(for_each_in(shown).template(move |Template { item, .. }| {
            row().gap_2().child(text(move |cx| Text::data(format!("#{}", cx[item])))).child(label(RowMsg::Reply)).into()
        })).into()
    })
}

#[test]
fn a_fixed_message_is_marked() {
    record_holes(true);
    let mut app = replies(3);
    let _ = app.frame();
    record_holes(false);
    let t = &take_holes()[0];
    print!("{}", t.render());
    assert_eq!(t.sites.iter().filter(|s| s.message).count(), 1);
    assert_eq!(t.count(HoleKind::Text), 1, "the message is not a hole");
}

#[test]
fn a_locale_change_reaches_a_templates_messages() {
    use craft_ui::strings::{self, Locale};
    let mut app = replies(3);
    let _ = app.frame();
    assert_eq!(app.texts().iter().filter(|t| *t == "Reply").count(), 3);
    env::set(env::Locale, Locale::Pseudo);
    let _ = app.frame();
    let pseudo = strings::text(&RowMsg::Reply);
    let texts = app.texts();
    env::set(env::Locale, Locale::Translated);
    assert_ne!(pseudo, "Reply");
    assert_eq!(texts.iter().filter(|t| **t == pseudo).count(), 3, "{texts:?}");
}

#[test]
fn a_locale_change_reaches_a_plain_label() {
    use craft_ui::strings::{self, Locale};
    let mut app = Harness::rx(400.0, 300.0, |_cx| column().child(label(RowMsg::Reply)).into());
    let _ = app.frame();
    env::set(env::Locale, Locale::Pseudo);
    let _ = app.frame();
    let (pseudo, texts) = (strings::text(&RowMsg::Reply), app.texts());
    env::set(env::Locale, Locale::Translated);
    let _ = app.frame();
    assert_eq!(texts, [pseudo]);
    assert_eq!(app.texts(), ["Reply"], "and back");
}

#[messages]
pub enum Greet {
    #[text("Hello {0}")] Hello(String),
}

/// French puts the name first.
struct French;
impl craft_ui::strings::Strings<Greet> for French {
    fn text(&self, message: &Greet) -> String {
        match message { Greet::Hello(name) => format!("{}, bonjour", craft_ui::strings::isolate(name)) }
    }
}

#[test]
fn a_styled_argument_keeps_its_style_in_a_new_language() {
    let red = rgb(0xdc2626);
    let mut app = Harness::rx(600.0, 100.0, move |_| column().child(label(Text::from(Greet::Hello("Ana".into())).style_arg(0, move |s| s.text_color(red)))).into());
    // The red glyphs' left edges.
    let reds = |app: &Harness| {
        let scene = app.paint();
        scene.ops.iter().filter_map(|op| match op {
            craft_ui::render::PaintOp::Glyphs { color, start, end, .. } if *color == craft_ui::style::Rgba::from(red) => Some((*start..*end).map(|i| scene.glyphs.get(i as usize).x).collect::<Vec<_>>()),
            _ => None,
        }).flatten().collect::<Vec<f32>>()
    };
    let _ = app.frame();
    let before = reds(&app);
    assert_eq!(before.len(), 3);
    env::set(env::Messages::<Greet>::KEY, std::rc::Rc::new(French));
    let _ = app.frame();
    let (texts, after) = (app.texts(), reds(&app));
    env::set(env::Messages::<Greet>::KEY, std::rc::Rc::new(craft_ui::strings::English));
    let _ = app.frame();
    assert_eq!(texts, ["Ana, bonjour"], "translated again in the new strings");
    assert_eq!(after.len(), 3, "the name is still red");
    assert!(after[0] < before[0], "where French puts it, first: {before:?} {after:?}");
    assert_eq!(app.texts(), ["Hello Ana"], "and back");
}

#[messages]
pub enum EditorMsg {
    #[text("Save", Tooltip = "Save this file")] Save,
    #[text("Command")] Command,
}

#[test]
fn a_locale_change_refreshes_captured_words_parts_spans_and_accessible_text() {
    use craft_ui::strings::{self, Locale, MessagePart};
    let mut app = Harness::rx(600.0, 300.0, |_| {
        let captured = Text::from(EditorMsg::Save);
        let part = Text::part(EditorMsg::Save, MessagePart::Tooltip).unwrap();
        let joined = Text::spans([span(captured.clone()).font_bold(), span(Text::data(" README.md"))]);
        let value = captured.clone();
        column()
            .child(text(move |_| captured.clone()))
            .child(label(joined))
            .child(label(part.clone()))
            .child(div().size_8().role(Role::Button)
                .aria_label(EditorMsg::Save)
                .aria_description(part)
                .aria_role_description(EditorMsg::Command)
                .aria_value_text(move |_| value.clone()))
            .into()
    });
    let _ = app.frame();
    let button = |app: &Harness| app.accessibility().into_iter().find(|n| n.role == Role::Button).unwrap();
    let initial = button(&app);
    env::set(env::Locale, Locale::Pseudo);
    let _ = app.frame();
    let changed = button(&app);
    let texts = app.texts();
    let name = strings::text(&EditorMsg::Save);
    let hint = strings::part(&EditorMsg::Save, MessagePart::Tooltip).unwrap();
    let role = strings::text(&EditorMsg::Command);
    env::set(env::Locale, Locale::Translated);
    let _ = app.frame();
    assert_eq!(texts, [name.clone(), format!("{name} README.md"), hint.clone()]);
    assert_eq!(initial.id, changed.id);
    assert_eq!(changed.name, name);
    assert_eq!(changed.description, hint);
    assert_eq!(changed.role_description, role);
    assert_eq!(changed.value_text, Some(name));
    assert_eq!(button(&app).name, "Save");
    assert_eq!(app.texts(), ["Save", "Save README.md", "Save this file"]);
}

#[test]
fn a_catalog_change_refreshes_template_semantics_and_snapshot_rules() {
    let mut app = Harness::rx(600.0, 300.0, |cx| {
        let items = cx.keyed::<u32, u32>();
        for i in 0..2 { cx.insert(items, i, i); }
        let shown = cx.filter(items, |_, _| true);
        column().child(for_each_in(shown).template(move |_| {
            let name = Text::from(Greet::Hello("Ana".into()));
            let hint = name.clone();
            let value = name.clone();
            row().role(Role::Button)
                .aria_label_with(move |_| name.clone())
                .aria_description_with(move |_| hint.clone())
                .aria_role_description(Greet::Hello("Ana".into()))
                .child(text(move |_| value.clone()))
                .into()
        })).into()
    });
    let _ = app.frame();
    env::set(env::Messages::<Greet>::KEY, std::rc::Rc::new(French));
    let _ = app.frame();
    let texts = app.texts();
    let buttons: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::Button).collect();
    env::set(env::Messages::<Greet>::KEY, std::rc::Rc::new(craft_ui::strings::English));
    let _ = app.frame();
    assert_eq!(texts, ["Ana, bonjour", "Ana, bonjour"]);
    assert_eq!(buttons.len(), 2);
    for button in buttons {
        assert_eq!(button.name, "Ana, bonjour");
        assert_eq!(button.description, "Ana, bonjour");
        assert_eq!(button.role_description, "Ana, bonjour");
    }
    assert_eq!(app.texts(), ["Hello Ana", "Hello Ana"]);
}

#[test]
fn a_live_language_scope_updates_text_and_template_rows_without_remounting() {
    use craft_ui::{intl::Language, strings::{Locales, MessagePart}};
    let language = HostCell::new(Language::parse("en").unwrap());
    let selected = language.clone();
    let locales = Locales::<EditorMsg>::new("en")
        .include("es", "# catalog EditorMsg es version 1\nSave = Guardar\nSave.tooltip = Guardar este archivo\nCommand = Comando\n")
        .include("ar", "# catalog EditorMsg ar version 1\nSave = حفظ\nSave.tooltip = حفظ هذا الملف\nCommand = أمر\n");
    let mut app = Harness::rx(600.0, 300.0, move |_| {
        let snapshot = Text::from(EditorMsg::Save);
        let part = Text::part(EditorMsg::Save, MessagePart::Tooltip).unwrap();
        locales.provide(move |cx| selected.get(cx), move |cx| {
            let items = cx.keyed::<u32, u32>();
            cx.insert(items, 1, 1);
            let shown = cx.filter(items, |_, _| true);
            column()
                .child(text(move |_| snapshot.clone()))
                .child(for_each_in(shown).template(move |_| {
                    row().role(Role::Button)
                        .aria_label(EditorMsg::Save)
                        .aria_description(part.clone())
                        .aria_role_description(EditorMsg::Command)
                        .child(label(EditorMsg::Save))
                        .child(label(Text::data(" README.md")))
                        .into()
                }))
        })
    });
    let mut id = None;
    for (tag, name, hint, role) in [
        ("en", "Save", "Save this file", "Command"),
        ("es", "Guardar", "Guardar este archivo", "Comando"),
        ("ar", "حفظ", "حفظ هذا الملف", "أمر"),
        ("en", "Save", "Save this file", "Command"),
    ] {
        language.set(Language::parse(tag).unwrap());
        let _ = app.frame();
        assert_eq!(app.texts(), [name, name, " README.md"], "{tag}");
        let node = app.accessibility().into_iter().find(|n| n.role == Role::Button).unwrap();
        assert_eq!(node.id, *id.get_or_insert(node.id));
        assert_eq!(node.name, name);
        assert_eq!(node.description, hint);
        assert_eq!(node.role_description, role);
    }
}
