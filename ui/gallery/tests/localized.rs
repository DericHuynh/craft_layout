//! Exercise the real gallery through the web renderer, including locale
//! negotiation, the settings menu, translated search, and mirrored layout.
//! Set GALLERY_SCREENSHOTS to export SVGs. GALLERY_PREVIEW_LOCALE=fr
//! restricts the two render tests to one registered translation.
use craft_ui::{a11y::Role, env, events::Key, intl, render::{PaintOp, Scene}, strings, web::WebApp};
use craft_ui_gallery::{GalleryMessage, ControlsMsg, Language, Page, ShellMsg, Story, StoryMsg, app};

const HEIGHT: f32 = 1400.0;

fn gallery(tag: &str, width: f32, height: f32) -> WebApp {
    let mut web = WebApp::rx(width, height, |cx| {
        env::set_system_language(intl::Language::parse(tag).unwrap());
        app(cx)
    });
    web.check_frames();
    web.frame(0.0);
    web
}

fn settle(web: &mut WebApp, now: &mut f64) {
    *now += 600.0;
    web.harness().advance(600.0);
    web.frame(*now);
}

fn check_paint(web: &mut WebApp, at: &str, problems: &mut Vec<String>) {
    let harness = web.harness();
    let scene = harness.paint();
    let missing = (0..scene.glyphs.len()).filter(|&i| scene.glyphs.get(i).id == 0).count();
    if missing != 0 { problems.push(format!("{at}: {missing} missing glyphs")); }
    for op in &scene.ops {
        if let PaintOp::Glyphs { font, start, end, .. } = *op {
            for glyph in scene.glyphs_of(start, end) {
                if glyph.id == 0 || !glyph.x.is_finite() || !glyph.y.is_finite() {
                    problems.push(format!("{at}: font {font}, glyph {} at ({:.1}, {:.1})", glyph.id, glyph.x, glyph.y));
                }
            }
        }
    }
    let untranslated = harness.untranslated_texts();
    if !untranslated.is_empty() { problems.push(format!("{at}: {untranslated:?}")); }
    if let Ok(path) = std::env::var("GALLERY_SCREENSHOTS") {
        use craft_ui::name::Message;
        use std::fmt::Write;
        harness.save_svg(format!("{path}/{at}.svg"));
        // Resolve typed keys in the live window. Matching translated strings
        // would confuse duplicate labels and miss messages with arguments.
        let mut locations = String::new();
        let visible = harness.message_inks::<GalleryMessage>();
        let labels = harness.accessibility().into_iter().filter_map(|node| {
            let m = node.label_message::<GalleryMessage>()?;
            Some((m, node.bounds))
        });
        for (kind, items) in [("ink", visible), ("label", labels.collect())] {
            for (message, b) in items {
                if let Some((ns, key)) = message.catalog_key() {
                    writeln!(locations, "{ns}::{key} {kind} {:.2} {:.2} {:.2} {:.2}", b.x, b.y, b.width, b.height).unwrap();
                }
            }
        }
        std::fs::write(format!("{path}/{at}.messages"), locations).unwrap();
    }
}

fn check(web: &mut WebApp, at: &str, problems: &mut Vec<String>) {
    check_paint(web, at, problems);
    let inks = web.harness().text_inks();
    for (i, (a, ra)) in inks.iter().enumerate() {
        for (b, rb) in &inks[i + 1..] {
            let w = (ra.x + ra.width).min(rb.x + rb.width) - ra.x.max(rb.x);
            let h = (ra.y + ra.height).min(rb.y + rb.height) - ra.y.max(rb.y);
            if w > 0.5 && h > 0.5 {
                problems.push(format!("{at}: {a:?} at {ra:?} overlaps {b:?} at {rb:?} ({w:.1} × {h:.1})"));
            }
        }
    }
}

fn render_all(language: Language, width: f32, preview: bool, problems: &mut Vec<String>) {
    strings::clear_untranslated();
    // A new translation starts with English text. The translator must be
    // able to preview its layout while individual messages are still pending.
    let require_translation = !preview || matches!(language, Language::Spanish | Language::Arabic | Language::Other("ja"));
    let mut web = gallery(language.tag(), width, HEIGHT);
    let mut now = 0.0;
    let sidebar = web.harness().bounds("#Ids::Sidebar");
    let offset = if strings::right_to_left(language.tag()) { width - sidebar.width } else { 0.0 };
    assert!((sidebar.x - offset).abs() < 1.0, "{language:?} {sidebar:?}");
    for &story in Story::ALL {
        web.harness().click(story);
        settle(&mut web, &mut now);
        let at = format!("{}-{width}-{story:?}", language.tag());
        let stage = web.harness().bounds("#Ids::Stage");
        assert!(stage.width > 0.0 && stage.x >= 0.0 && stage.x + stage.width <= width + 0.5, "{at}: {stage:?}");
        check(&mut web, &at, problems);
        if story == Story::Form {
            web.harness().click(Role::Button.named(StoryMsg::SubmitForm));
            settle(&mut web, &mut now);
            assert!(web.harness().is_focused("#Ids::Subject"), "{at}: first invalid field");
            let fields = web.harness().accessibility();
            let field = fields.iter().find(|node| node.focused && node.invalid).expect("focused invalid field");
            assert!(!field.description.is_empty(), "{at}: {field:?}");
            if require_translation { assert!(!field.description.contains("Enter a username."), "{at}: {field:?}"); }
            check(&mut web, &format!("{at}-invalid"), problems);
        }
    }
    for page in Page::ALL {
        web.harness().click(page);
        settle(&mut web, &mut now);
        let at = format!("{}-{width}-page-{page:?}", language.tag());
        check(&mut web, &at, problems);
        if page == Page::Tasks {
            let texts = web.harness().texts();
            let nodes = web.harness().accessibility();
            let starter = nodes.iter().find(|node| node.role == Role::Checkbox).expect("first task");
            assert!(!starter.name.is_empty() && texts.contains(&starter.name), "{at}: {starter:?}");
            if require_translation { assert_ne!(starter.name, "Sketch the onboarding flow", "{at}"); }
            match language {
                Language::Arabic => assert_eq!(starter.name, "رسم خطوات تعريف المستخدمين الجدد"),
                Language::Spanish => assert_eq!(starter.name, "Esbozar los pasos de bienvenida"),
                Language::Other("ja") => assert_eq!(starter.name, "初回利用時の案内の流れを考える"),
                _ => {}
            }
            // The count can overflow a narrow card without overlapping any text.
            let row = web.harness().bounds("#Ids::FilterRow");
            for id in ["#Ids::Filters", "#Ids::Progress"] {
                let b = web.harness().bounds(id);
                assert!(b.width > 0.0 && b.x >= row.x - 0.5 && b.x + b.width <= row.x + row.width + 0.5,
                    "{at}: {id} {b:?} outside {row:?}");
            }
            let title = "Revisión 42 — مراجعة";
            web.harness().click("#Ids::NewTask").type_text(title).press(Key::Enter);
            settle(&mut web, &mut now);
            assert!(web.harness().exists(Role::Checkbox.labeled(title)), "{at}: user task");
            check(&mut web, &format!("{at}-added"), problems);
        }
        if page == Page::Data {
            let texts = web.harness().texts();
            if require_translation { assert!(!texts.iter().any(|text| text.contains("Attempt 1 succeeded")), "{at}"); }
            match language {
                Language::Arabic => assert!(texts.iter().any(|text| text.contains("نجحت المحاولة")), "{at}"),
                Language::Spanish => assert!(texts.iter().any(|text| text.contains("El intento")), "{at}"),
                Language::Other("ja") => assert!(texts.iter().any(|text| text.contains("回目の試行で成功しました")), "{at}"),
                _ => {}
            }
            web.harness().click("#Ids::Fail");
            settle(&mut web, &mut now);
            assert!(web.harness().exists("#Ids::Retry"), "{at}: retry after failure");
            if require_translation { assert!(!web.harness().exists("the server answered 503"), "{at}"); }
            check(&mut web, &format!("{at}-error"), problems);
            web.harness().click("#Ids::Retry");
            settle(&mut web, &mut now);
            assert!(!web.harness().exists("#Ids::Retry"), "{at}: recovered");
            assert_ne!(web.harness().texts(), texts, "{at}: new attempt number");
            check(&mut web, &format!("{at}-recovered"), problems);
        }
        if page == Page::Controls {
            web.harness().click("#Ids::OpenDelete");
            settle(&mut web, &mut now);
            // The modal deliberately covers text on the underlying page. Check
            // its actions against their own container instead of that page.
            let dialog = web.harness().bounds("#Ids::DeleteDialog");
            assert!(dialog.x >= 0.0 && dialog.y >= 0.0 && dialog.x + dialog.width <= width + 0.5
                && dialog.y + dialog.height <= HEIGHT + 0.5, "{at}: {dialog:?}");
            for action in [Role::Button.named(strings::KitMessage::Cancel), Role::Button.named(ControlsMsg::Delete)] {
                let b = web.harness().bounds(action);
                assert!(b.width > 0.0 && b.height > 0.0 && b.x >= dialog.x - 0.5 && b.y >= dialog.y - 0.5
                    && b.x + b.width <= dialog.x + dialog.width + 0.5
                    && b.y + b.height <= dialog.y + dialog.height + 0.5, "{at}: {action} {b:?} outside {dialog:?}");
            }
            check_paint(&mut web, &format!("{at}-dialog"), problems);
            web.harness().press(Key::Escape);
            settle(&mut web, &mut now);
            assert!(!web.harness().exists("#Ids::DeleteDialog"), "{at}: Escape closes dialog");
        }
    }
    let missing = strings::untranslated();
    assert!(missing.is_empty(), "{language:?} {width}: {missing:?}");
}

fn render_translations(width: f32) {
    if let Some(path) = std::env::var_os("GALLERY_SCREENSHOTS") {
        std::fs::create_dir_all(path).unwrap();
    }
    let preview = std::env::var("GALLERY_PREVIEW_LOCALE").ok().map(|tag| {
        let language = Language::for_tag(&tag);
        assert_ne!(language, Language::English, "no gallery translation for {tag:?}");
        language
    });
    let mut problems = Vec::new();
    for language in Language::ALL.iter().copied() {
        if language != Language::English && preview.is_none_or(|selected| selected == language) {
            render_all(language, width, preview.is_some(), &mut problems);
        }
    }
    assert!(problems.is_empty(), "{} problems\n{}", problems.len(), problems.join("\n"));
}

#[test]
fn render_phone() { render_translations(390.0); }
#[test]
fn render_desktop() { render_translations(1280.0); }

#[test]
fn language_switch_preserves_the_open_story_and_search_uses_local_titles() {
    let mut web = gallery("es-MX", 1280.0, 900.0);
    let mut now = 0.0;
    web.harness().click(Story::Button);
    settle(&mut web, &mut now);
    assert!(web.harness().exists("Guardar cambios"));
    web.harness().click("#Ids::Search");
    web.harness().type_text("boton");
    settle(&mut web, &mut now);
    assert!(web.harness().text_inks().iter().any(|(text, b)| text == "Botón" && b.x < 272.0));
    for (choice, label, rtl) in [(ShellMsg::Arabic, "حفظ التغييرات", true), (ShellMsg::English, "Save changes", false)] {
        web.harness().click("#Ids::Language");
        settle(&mut web, &mut now);
        web.harness().click(Role::Option.named(choice));
        settle(&mut web, &mut now);
        assert!(web.harness().exists(label), "{label}");
        assert_eq!(web.harness().bounds("#Ids::Sidebar").x > 900.0, rtl);
    }
}

#[test]
fn arabic_canvas_labels_draw_with_the_same_faces_as_regular_text() {
    use craft_ui::{prelude::*, rx};
    const MIXED: &str = "100 الاثنين 200";
    let app = Harness::rx(500.0, 300.0, |_| {
        rx::div().w_full().h_full().paint(|_, canvas, _| {
            canvas.text(10.0, 50.0, MIXED, 14.0, rgb(0x112233), TextAlign::Left);
        }).into()
    });
    let label = Harness::rx(500.0, 300.0, |_| rx::label(rx::Text::data(MIXED)).into());
    // Glyph IDs are local to a face. A nonzero ID can still paint the
    // wrong outline if the canvas drops the font change in a mixed run.
    let runs = |scene: Scene| {
        scene.ops.iter().filter_map(|op| match *op {
            PaintOp::Glyphs { font, start, end, .. } => Some((font, scene.glyphs_of(start, end).map(|g| g.id).collect::<Vec<_>>())),
            _ => None,
        }).collect::<Vec<_>>()
    };
    let canvas_runs = runs(app.paint());
    assert_eq!(canvas_runs, runs(label.paint()));
    let fonts: Vec<_> = canvas_runs.iter().map(|run| run.0).collect();
    assert_eq!(fonts.len(), 3, "Latin, Arabic and Latin runs: {fonts:?}");
    assert_ne!(fonts[0], fonts[1]);
    assert_eq!(fonts[0], fonts[2]);
}

#[test]
fn an_arabic_phone_opens_settings_from_the_right_and_can_change_languages() {
    let mut web = gallery("ar-EG", 390.0, 844.0);
    let mut now = 0.0;
    for target in ["#Ids::BarMenu", "#Ids::SettingsHeading", "#Ids::Language"] {
        web.harness().click(target);
        settle(&mut web, &mut now);
    }
    let drawer = web.harness().bounds("#Ids::Sidebar");
    assert!((drawer.x + drawer.width - 390.0).abs() < 1.0, "{drawer:?}");
    web.harness().click(Role::Option.named(ShellMsg::Spanish));
    settle(&mut web, &mut now);
    assert!(web.harness().bounds("#Ids::Sidebar").x.abs() < 1.0);
    // Selecting a language can close the drawer. Check the visible app bar.
    assert!(web.harness().exists("Panel de control"));
}

fn switch_host(web: &mut WebApp, now: &mut f64, tag: &str) {
    let _ = web.harness();
    env::set_system_language(intl::Language::parse(tag).unwrap());
    settle(web, now);
}

#[test]
fn switching_keeps_a_draft_selection_focus_and_live_composition() {
    let mut web = gallery("en-US", 1280.0, 900.0);
    let mut now = 0.0;
    web.harness().click(Page::Tasks);
    settle(&mut web, &mut now);
    web.harness().click("#Ids::NewTask").type_text("Edit here");
    assert!(web.select_text(1, 4));
    let before = web.text_input_state().unwrap();
    assert_eq!(before.selection, (1, 4));
    switch_host(&mut web, &mut now, "es-MX");
    assert!(web.harness().exists("Esbozar los pasos de bienvenida"));
    let after = web.text_input_state().expect("the same input keeps focus");
    assert_eq!((after.text, after.selection), (before.text, before.selection));

    assert!(web.select_text(4, 4));
    web.compose("a");
    let composing = web.text_input_state().unwrap();
    assert!(composing.composition.is_some());
    switch_host(&mut web, &mut now, "ar-EG");
    let after = web.text_input_state().expect("the input stays focused in RTL");
    assert_eq!(after.text, composing.text);
    assert_eq!(after.selection, composing.selection);
    assert_eq!(after.composition, composing.composition);
    assert!(web.harness().bounds("#Ids::Sidebar").x > 900.0);
    web.commit("ar");
    assert_eq!(web.text_input_state().unwrap().text, "Editar here");
}

#[test]
fn switching_keeps_the_open_dialog_and_translates_its_actions() {
    let mut web = gallery("en", 1280.0, 900.0);
    let mut now = 0.0;
    web.harness().click(Page::Controls);
    settle(&mut web, &mut now);
    web.harness().click("#Ids::OpenDelete");
    settle(&mut web, &mut now);
    let cancel = |web: &mut WebApp| web.harness().accessibility().into_iter()
        .find(|node| node.role == Role::Button && ["Cancel", "Cancelar"].contains(&node.name.as_str())).unwrap();
    let before = cancel(&mut web);
    assert_eq!(before.name, "Cancel");
    switch_host(&mut web, &mut now, "es");
    assert!(web.harness().exists("#Ids::DeleteDialog"));
    let after = cancel(&mut web);
    assert_eq!(after.name, "Cancelar");
    assert_eq!(before.id, after.id);
    web.harness().press(Key::Escape);
    settle(&mut web, &mut now);
    assert!(!web.harness().exists("#Ids::DeleteDialog"));
}

#[test]
fn japanese_picker_and_typed_message_locations_survive_a_language_change() {
    use craft_ui::name::Message;
    let mut web = gallery("ja-JP", 1280.0, 900.0);
    let mut now = 0.0;
    assert!(web.harness().exists("日本語"));
    web.harness().click(Story::Button);
    settle(&mut web, &mut now);
    for label in ["変更を保存", "Guardar cambios"] {
        assert!(web.harness().exists(label));
        let inks = web.harness().message_inks::<GalleryMessage>();
        assert!(inks.iter().any(|(msg, b)| msg.catalog_key() == Some(("StoryMsg", "SaveChanges"))
            && b.width > 0.0 && b.height > 0.0));
        if label == "変更を保存" { switch_host(&mut web, &mut now, "es-MX"); }
    }
}

#[test]
fn japanese_composition_survives_locale_changes() {
    let mut web = gallery("ja-JP", 1280.0, 900.0);
    let mut now = 0.0;
    web.harness().click(Page::Tasks);
    settle(&mut web, &mut now);
    web.harness().click("#Ids::NewTask");
    web.compose("にほんご");
    let before = web.text_input_state().unwrap();
    assert!(before.composition.is_some());
    switch_host(&mut web, &mut now, "ar-EG");
    assert_eq!(web.text_input_state().unwrap().composition, before.composition);
    web.commit("日本語");
    assert_eq!(web.text_input_state().unwrap().text, "日本語");
}

#[test]
fn the_navigation_grip_tracks_physical_motion_after_a_direction_change() {
    let mut web = gallery("en", 1280.0, 900.0);
    let mut now = 0.0;
    for (lang, rtl) in [("ar", true), ("ja", false)] {
        switch_host(&mut web, &mut now, lang);
        let h = web.harness();
        let grip = Role::Separator.named(ShellMsg::ResizeNavigation);
        let panel = h.bounds("#Ids::Sidebar");
        let edge = if rtl { panel.x } else { panel.x + panel.width };
        assert!((edge - h.bounds(grip).center().0).abs() <= 1.0);
        h.drag_by(grip, (12.0, 0.0));
        let expected = if rtl { 260.0 } else { 272.0 };
        assert_eq!(h.bounds("#Ids::Sidebar").width, expected);
        assert_eq!(h.bounds("#Ids::Content").width, 1280.0 - expected);
        h.focus(grip).press(Key::Left);
        assert_eq!(h.bounds("#Ids::Sidebar").width, expected + if rtl { 8.0 } else { -8.0 });
        h.press(Key::Right);
        // Moving focus from the highlighted grip changes its transform
        // between pointer down and up, after the previous frame was cached.
        settle(&mut web, &mut now);
        let h = web.harness();
        h.click("#Ids::Menu");
        assert_eq!(h.bounds("#Ids::Sidebar").width, 56.0);
        h.click("#Ids::Menu");
        assert_eq!(h.bounds("#Ids::Sidebar").width, expected);
    }
}
