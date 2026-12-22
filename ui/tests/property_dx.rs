//! Constants, fields and computed properties retain their existing control semantics.
use craft_ui::{
    a11y::{Role, State},
    prelude::*,
    rx::components::{Button, Combobox, Select, Toggle},
};

#[derive(Clone, PartialEq, Model, Default)]
struct Options {
    blocked: bool,
    pending: bool,
    language: Option<&'static str>,
}

fn word(text: &'static str) -> Text {
    Text::untranslated(text)
}

#[test]
fn data_flags_compose_with_rules_and_hidden_views_retain_state() {
    let mut app = Harness::rx(480., 520., |cx| {
        let prefs = cx.model(Options::default());
        let shown = cx.input(true);
        let clicks = cx.input(0);
        column()
            .child(Toggle::new(prefs.blocked).label(word("Block")))
            .child(Toggle::new(prefs.pending).label(word("Saving")))
            .child(Toggle::new(shown).label(word("Visible")))
            .child(
                Button::new(word("Apply"))
                    .disabled_by(prefs.blocked)
                    .disabled_by(false)
                    .disabled(move |cx| cx[prefs.pending])
                    .on_click(move |cx| cx[clicks] += 1),
            )
            .child(Button::new(word("Save")).loading_by(prefs.pending))
            .child(
                Toggle::new(false)
                    .label(word("Local state"))
                    .visible_if(shown),
            )
            .child(text(move |cx| Text::data(cx[clicks].to_string())))
            .into()
    });
    let toggle = |name| Role::Button.labeled(name);
    app.click("Apply");
    assert!(app.exists("1"));
    app.click(toggle("Block"));
    assert_eq!(app.in_state(toggle("Apply"), State::Disabled), Some(true));
    app.click(toggle("Saving")).click(toggle("Block"));
    assert_eq!(app.in_state(toggle("Apply"), State::Disabled), Some(true));
    app.click(toggle("Saving"));
    assert_eq!(app.in_state(toggle("Apply"), State::Disabled), Some(false));
    app.click(toggle("Local state")).click(toggle("Visible"));
    assert!(!app.exists(toggle("Local state")));
    app.click(toggle("Visible"));
    assert_eq!(
        app.in_state(toggle("Local state"), State::Checked),
        Some(true)
    );
}

#[test]
fn fallback_tracks_host_until_edited_and_clear_restores_tracking() {
    let mut app = Harness::rx(480., 520., |cx| {
        let prefs = cx.model(Options::default());
        let host = cx.input("de");
        column()
            .child(
                Select::new(prefs.language)
                    .items(["en", "de", "es"])
                    .label_by(|name| {
                        word(match *name {
                            "en" => "English",
                            "de" => "German",
                            _ => "Spanish",
                        })
                    })
                    .accessibility_label(word("Language"))
                    .placeholder(word("Choose a language"))
                    .fallback_with(host.read())
                    .clearable(),
            )
            .child(Button::new(word("Host ES")).on_click(move |cx| cx[host] = "es"))
            .child(Button::new(word("Host unknown")).on_click(move |cx| cx[host] = "xx"))
            .child(text(move |cx| {
                Text::data(cx[prefs.language].unwrap_or("automatic"))
            }))
            .into()
    });
    let trigger = Role::Combobox.labeled("Language");
    assert!(app.exists("German") && app.exists("automatic"));
    app.click("Host ES");
    assert!(app.exists("Spanish") && app.exists("automatic"));
    app.focus(trigger).press(Key::Left);
    assert!(app.exists("German") && app.exists("de"));
    app.click("Host unknown");
    assert!(app.exists("German"));
    app.focus(trigger).press(Key::Delete);
    assert!(app.exists("Choose a language") && app.exists("automatic"));
    app.click("Host ES");
    assert!(app.exists("Spanish"));
}

#[test]
fn choosing_the_displayed_fallback_makes_it_explicit() {
    let mount = || {
        Harness::rx(480., 520., |cx| {
            let language = cx.input(None::<&'static str>);
            let host = cx.input("de");
            column()
                .child(
                    Select::new(language)
                        .items(["en", "de", "es"])
                        .label_by(|name| {
                            word(match *name {
                                "en" => "English",
                                "de" => "German",
                                _ => "Spanish",
                            })
                        })
                        .accessibility_label(word("Language"))
                        .fallback_with(host.read()),
                )
                .child(Button::new(word("Host ES")).on_click(move |cx| cx[host] = "es"))
                .child(text(move |cx| {
                    Text::data(cx[language].unwrap_or("automatic"))
                }))
                .into()
        })
    };
    let trigger = || Role::Combobox.labeled("Language");
    let mut app = mount();
    app.click(trigger());
    app.click(Role::Option.labeled("German"));
    assert!(app.exists("de"), "the pressed fallback is stored");
    assert!(!app.exists(Role::Option.labeled("German")));
    app.click("Host ES");
    assert!(app.exists("German") && !app.exists("Spanish"));

    let mut app = mount();
    app.focus(trigger()).press(Key::Char('g'));
    assert!(app.exists("de"), "the typed fallback is stored");

    let mut app = mount();
    app.click(trigger());
    app.click(Role::Option.labeled("English"));
    assert!(app.exists("en"), "another option is stored as itself");
}

#[test]
fn disabling_an_open_multi_select_closes_its_list_and_keeps_the_choice() {
    let mut app = Harness::rx(480., 520., |cx| {
        let picked = cx.input(Vec::<&'static str>::new());
        let locked = cx.input(false);
        column()
            .child(
                Select::new(picked)
                    .items(["Go", "Rust"])
                    .label_by(|name| word(*name))
                    .accessibility_label(word("Language"))
                    .disabled_by(locked)
                    .on_change(move |cx, _| cx[locked] = true),
            )
            .child(text(move |cx| {
                Text::data(format!("Saved: {}", cx[picked].join(", ")))
            }))
            .into()
    });
    app.click(Role::Combobox.labeled("Language"));
    app.click(Role::Option.labeled("Go"));
    assert!(app.exists("Saved: Go"));
    assert!(!app.exists(Role::Option.labeled("Go")), "a disabled select keeps no open list");
}

#[test]
fn disabling_an_open_multi_combobox_closes_its_list_and_keeps_the_choice() {
    let mut app = Harness::rx(480., 520., |cx| {
        let picked = cx.input(Vec::<&'static str>::new());
        let locked = cx.input(false);
        column()
            .child(
                Combobox::new(picked)
                    .items(["Go", "Rust"])
                    .label_by(|name| word(*name))
                    .accessibility_label(word("Language"))
                    .disabled_by(locked)
                    .on_change(move |cx, _| cx[locked] = true),
            )
            .child(text(move |cx| {
                Text::data(format!("Saved: {}", cx[picked].join(", ")))
            }))
            .into()
    });
    app.focus(Role::Combobox.labeled("Language")).press(Key::Down);
    app.click(Role::Option.labeled("Go"));
    assert!(app.exists("Saved: Go"));
    assert!(!app.exists(Role::Option.labeled("Go")), "a disabled combobox keeps no open list");
}
