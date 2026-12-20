//! The kit's components on the new API (`craft_ui::rx::components`). Each
//! was checked against the old one, side by side, until the old kit was
//! deleted; what the old one measured is kept in `rx_components.frozen`
//! (`frozen`), so the new one still has to match it.
//! Eight sizes were re-frozen on 2026-12-02 when stacks began summing their
//! children in exact layout units (`docs/history/FRAMEWORK.md` §7): each moved by less than
//! 1/64 px (the largest by 0.0117).

use craft_ui::a11y::Role;
use craft_ui::prelude::Key;
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::Button};
use craft_ui::rx::Model;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Root, New, Count, Lock, Locked }
impl Names<kind::Id> for Ids {}

/// What the old kit measured for `key`; `FREEZE=1` records `got` instead.
fn frozen(key: &str, got: impl core::fmt::Debug) {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rx_components.frozen");
    let got = format!("{got:?}");
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<(String, String)> = text.lines().filter_map(|l| l.split_once(" = ")).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    if std::env::var("FREEZE").is_ok_and(|v| v == "1") {
        lines.retain(|(k, _)| k != key);
        lines.push((key.to_string(), got));
        lines.sort();
        let out: String = lines.iter().map(|(k, v)| format!("{k} = {v}\n")).collect();
        std::fs::write(path, out).expect("write the frozen values");
        return;
    }
    let want = lines.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap_or_else(|| panic!("no frozen value for {key}: run with FREEZE=1"));
    assert_eq!(got, want, "{key}: the old kit's value");
}

#[view]
fn panel(cx: &mut Ui) {
    let count = cx.input(0);
    let locked = cx.input(false);
    div()
        .child(Button::new(Text::untranslated("Save")).primary().id(Ids::New).disabled(move |cx| cx[locked]).on_click(move |cx| cx[count] += 1))
        .child(div().id(Ids::Count).child(text(move |cx| Text::data(format!("{}", cx[count])))))
        .child(Button::new(Text::untranslated("Lock")).id(Ids::Lock).on_click(move |cx| cx[locked] = true))
        .child(div().id(Ids::Locked).child(text(move |cx| Text::data(format!("{}", cx[locked])))))
}

#[test]
fn a_button_looks_like_the_old_one_clicks_and_disables() {
    let mut app = Harness::rx(400.0, 300.0, |_| column().id(Ids::Root).items_start().child(rx::view(panel)).into());
    let n = app.bounds(Ids::New);
    frozen("button size", (n.width, n.height));
    app.click(Ids::New).click(Ids::New);
    assert_eq!(app.text(Ids::Count), "2");
    // Found by role and name, as assistive technology and tests find it.
    assert!(app.accessibility().iter().any(|n| n.role == Role::Button && n.name == "Save"), "named Save");
    app.click(Ids::Lock);
    app.click(Ids::New);
    assert_eq!(app.text(Ids::Count), "2", "a disabled button does not click");
    assert!(app.accessibility().iter().any(|n| n.role == Role::Button && n.name == "Save" && n.disabled), "announced disabled");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Small { New, NewLabel, NewKbd, NewTag, NewSep }
impl Names<kind::Id> for Small {}

/// Label, Kbd, Tag and a labeled Separator: each the same size as the old
/// one, side by side in the same column.
#[test]
fn small_components_match_the_old_ones() {
    use craft_ui::rx::components::{Kbd, Label, Separator, Tag};
    let app = Harness::rx(500.0, 400.0, |_| column().w(px(300.0)).items_start().child(column().id(Small::New).w_full().items_start().child(rx::view(|_| {
        div().w_full().items_start()
            .child(div().id(Small::NewLabel).child(Label::new(Text::untranslated("Name")).secondary(Text::untranslated("(optional)"))))
            .child(div().id(Small::NewKbd).child(Kbd::new(Text::untranslated("Ctrl K"))))
            .child(div().id(Small::NewTag).child(Tag::new(Text::untranslated("New")).primary()))
            .child(div().id(Small::NewSep).w_full().child(Separator::horizontal().label(Text::untranslated("or"))))
            
    }))).into());
    for new in [Small::NewLabel, Small::NewKbd, Small::NewTag, Small::NewSep] {
        let n = app.bounds(new);
        frozen(&format!("small {new:?} size"), (n.width, n.height));
        frozen(&format!("small {new:?} text"), app.text(new));
    }
}

#[derive(Clone, PartialEq, Debug, Default, Model)]
pub struct Prefs { pub email: bool, pub sms: bool }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Boxes { Root, Email, Sms, Lock, State }
impl Names<kind::Id> for Boxes {}

#[test]
fn a_checkbox_toggles_its_field_is_announced_and_matches_the_old_one() {
    use craft_ui::rx::components::Checkbox;
    let mut app = Harness::rx(400.0, 300.0, |_| column().id(Boxes::Root).items_start().child(rx::view(|cx| {
        let prefs = cx.model(Prefs::default());
        let locked = cx.input(false);
        div().items_start()
            .child(Checkbox::new(prefs.email).label(Text::untranslated("Email me")).id(Boxes::Email))
            .child(Checkbox::new(prefs.sms).label(Text::untranslated("Text me")).id(Boxes::Sms).disabled(move |cx| cx[locked]))
            .child(Button::new(Text::untranslated("Lock")).id(Boxes::Lock).on_click(move |cx| cx[locked] = true))
            .child(div().id(Boxes::State).child(text(move |cx| Text::data(format!("{:?}", cx[prefs])))))
            
    })).into());
    let n = app.bounds(Boxes::Email);
    frozen("checkbox size", (n.width, n.height));
    app.click(Boxes::Email);
    assert_eq!(app.text(Boxes::State), "Prefs { email: true, sms: false }");
    assert!(app.accessibility().iter().any(|n| n.role == Role::Checkbox && n.name == "Email me" && n.checked == Some(true)), "announced checked");
    app.click(Boxes::Lock);
    app.click(Boxes::Sms);
    assert_eq!(app.text(Boxes::State), "Prefs { email: true, sms: false }", "a disabled checkbox does not toggle");
    app.click(Boxes::Email);
    assert_eq!(app.text(Boxes::State), "Prefs { email: false, sms: false }");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Choice { Root, NewSwitch, Group, State }
impl Names<kind::Id> for Choice {}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Plan { Free, Pro, Team }

#[test]
fn a_switch_and_a_radio_group_choose_and_are_announced() {
    use craft_ui::rx::components::{RadioGroup, Switch};
    let mut app = Harness::rx(400.0, 400.0, |_| column().id(Choice::Root).items_start().child(rx::view(|cx| {
        let wifi = cx.input(false);
        let plan = cx.input(None::<Plan>);
        div().items_start()
            .child(Switch::new(wifi).label(Text::untranslated("Wi-Fi")).id(Choice::NewSwitch))
            .child(RadioGroup::new(plan).id(Choice::Group).option(Plan::Free, Text::untranslated("Free")).option(Plan::Pro, Text::untranslated("Pro")).option(Plan::Team, Text::untranslated("Team")))
            .child(div().id(Choice::State).child(text(move |cx| Text::data(format!("{} {:?}", cx[wifi], cx[plan])))))
            
    })).into());
    let n = app.bounds(Choice::NewSwitch);
    frozen("switch size", (n.width, n.height));
    app.click(Choice::NewSwitch);
    assert!(app.accessibility().iter().any(|n| n.role == Role::Switch && n.checked == Some(true)), "announced on");
    app.click("Pro");
    assert_eq!(app.text(Choice::State), "true Some(Pro)");
    app.press(Key::Down);
    assert_eq!(app.text(Choice::State), "true Some(Team)", "Down chooses the next");
    let radios: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::Radio).collect();
    assert!(radios.iter().any(|n| n.name == "Team" && n.focused), "focus moved with the choice");
    assert_eq!(radios.iter().filter(|n| !n.skip_tab).count(), 1, "the group is one Tab stop");
    app.press(Key::Down);
    assert_eq!(app.text(Choice::State), "true Some(Free)", "and wraps");
    assert!(app.accessibility().iter().any(|n| n.role == Role::Radio && n.name == "Free" && n.checked == Some(true)));
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Badges { Root, New, Add, Many, Clear }
impl Names<kind::Id> for Badges {}

#[test]
fn a_badge_follows_its_count_and_matches_the_old_one() {
    use craft_ui::rx::components::Badge;
    let mut app = Harness::rx(400.0, 300.0, |_| column().id(Badges::Root).items_start().p(px(20.0)).child(rx::view(|cx| {
        let n = cx.input(3usize);
        div().items_start()
            .child(div().id(Badges::New).child(Badge::new().count(move |cx| cx[n]).child(div().w(px(32.0)).h(px(32.0)))))
            .child(Button::new(Text::untranslated("+")).id(Badges::Add).on_click(move |cx| cx[n] += 1))
            .child(Button::new(Text::untranslated("many")).id(Badges::Many).on_click(move |cx| cx[n] = 500))
            .child(Button::new(Text::untranslated("clear")).id(Badges::Clear).on_click(move |cx| cx[n] = 0))
            
    })).into());
    let n = app.bounds(Badges::New);
    frozen("badge size", (n.width, n.height));
    frozen("badge text", app.text(Badges::New));
    app.click(Badges::Add);
    assert_eq!(app.text(Badges::New), "4");
    app.click(Badges::Many);
    assert_eq!(app.text(Badges::New), "99+");
    app.click(Badges::Clear);
    assert_eq!(app.text(Badges::New), "", "zero shows nothing");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Pop { Root, Trigger, Panel, Bump, Count, Outside }
impl Names<kind::Id> for Pop {}

#[test]
fn a_popover_opens_anchored_and_closes_on_escape_outside_and_trigger() {
    use craft_ui::rx::components::Popover;
    let mut app = Harness::rx(500.0, 400.0, |_| craft_ui::rx::column().id(Pop::Root).size_full().p(px(20.0)).child(craft_ui::rx::view(|_| {
        div().items_start()
            .child(Popover::new()
                .trigger(Button::new(Text::untranslated("Open")).id(Pop::Trigger))
                .content(|cx| {
                    // Built in the panel's scope while it is open.
                    let n = cx.input(0);
                    div().id(Pop::Panel)
                        .child(div().id(Pop::Count).child(text(move |cx| Text::data(format!("{}", cx[n])))))
                        .child(Button::new(Text::untranslated("+")).id(Pop::Bump).on_click(move |cx| cx[n] += 1))
                        .into()
                }))
            .child(div().h(px(200.0)))
            .child(div().id(Pop::Outside).w(px(100.0)).h(px(100.0)))
            
    })).into());
    assert!(!app.exists(Pop::Panel));
    app.click(Pop::Trigger);
    assert!(app.exists(Pop::Panel), "opened");
    let (trigger, panel) = (app.bounds(Pop::Trigger), app.bounds(Pop::Panel));
    assert!(panel.y >= trigger.bottom() && panel.y <= trigger.bottom() + 24.0 && (panel.x - trigger.x).abs() < 24.0, "anchored below the trigger: {trigger:?} {panel:?}");
    app.click(Pop::Bump);
    assert_eq!(app.text(Pop::Count), "1", "its content works");
    app.press(Key::Escape);
    assert!(!app.exists(Pop::Panel), "Escape closed it");
    app.click(Pop::Trigger);
    assert_eq!(app.text(Pop::Count), "0", "fresh state on each opening");
    app.click(Pop::Outside);
    assert!(!app.exists(Pop::Panel), "an outside press closed it");
    app.click(Pop::Trigger);
    app.click(Pop::Trigger);
    assert!(!app.exists(Pop::Panel), "the trigger closes it again, and does not reopen it");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Dlg { Root, Open, Panel, Bump, Count }
impl Names<kind::Id> for Dlg {}

#[test]
fn a_dialog_opens_centered_traps_focus_and_closes_three_ways() {
    use craft_ui::rx::components::Dialog;
    let mut app = Harness::rx(800.0, 600.0, |_| craft_ui::rx::column().id(Dlg::Root).size_full().child(craft_ui::rx::view(|cx| {
        let open = cx.input(false);
        div()
            .child(Button::new(Text::untranslated("Edit")).id(Dlg::Open).on_click(move |cx| cx[open] = true))
            .child(Dialog::new(open).id(Dlg::Panel).title(Text::untranslated("Edit profile")).description(Text::untranslated("Change your name."))
                .content(|cx| {
                    let n = cx.input(0);
                    div().child(div().id(Dlg::Count).child(text(move |cx| Text::data(format!("{}", cx[n])))))
                        .child(Button::new(Text::untranslated("+")).id(Dlg::Bump).on_click(move |cx| cx[n] += 1)).into()
                }))
            
    })).into());
    app.click(Dlg::Open);
    // At rest once its entrance has played.
    app.advance(craft_ui::motion::Motion::Dialog.ms() + 1.0);
    let panel = app.bounds(Dlg::Panel);
    assert_eq!(panel.width, 480.0, "the old dialog's width");
    assert!((panel.x + panel.width / 2.0 - 400.0).abs() < 1.0 && panel.y == 96.0, "centered across, near the top: {panel:?}");
    // The close button sits on the title's line, in the corner.
    let close = app.bounds(Role::Button.labeled("Close"));
    let title = app.bounds("Edit profile");
    assert!(((close.y + close.height / 2.0) - (title.y + title.height / 2.0)).abs() < 1.0, "on the title's line: {close:?} {title:?}");
    assert!(panel.x + panel.width - (close.x + close.width) < 20.0, "in the corner: {close:?} {panel:?}");
    let nodes = app.accessibility();
    assert!(nodes.iter().any(|n| n.role == Role::Dialog && n.name == "Edit profile"), "a named dialog");
    assert!(nodes.iter().any(|n| n.focused && n.role == Role::Button && (n.name == "+" || n.name == "Close")), "focus moved inside");
    app.click(Dlg::Bump);
    assert_eq!(app.text(Dlg::Count), "1");
    app.press(Key::Escape);
    app.advance(craft_ui::motion::Motion::Dialog.ms() + 1.0);
    assert!(!app.exists(Dlg::Panel), "Escape closed it");
    app.click(Dlg::Open);
    assert_eq!(app.text(Dlg::Count), "0", "fresh on each opening");
    app.click(Role::Button.labeled("Close"));
    app.advance(craft_ui::motion::Motion::Dialog.ms() + 1.0);
    assert!(!app.exists(Dlg::Panel), "the close button closed it");
    app.click(Dlg::Open);
    app.advance(craft_ui::motion::Motion::Dialog.ms() + 1.0);
    app.click((20.0, 580.0));
    app.advance(craft_ui::motion::Motion::Dialog.ms() + 1.0);
    assert!(!app.exists(Dlg::Panel), "the backdrop closed it");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum More { New, NewAlert, NewEmpty, NewGroup, NewAvatar, NewBar, Half }
impl Names<kind::Id> for More {}

/// Alert, Empty, GroupBox, Avatar and Progress: each the same size and
/// text as the old one; the bar follows its cell and is announced as a
/// range; a link is announced with its address.
#[test]
fn display_components_match_the_old_ones() {
    use craft_ui::rx::components::{Alert, Avatar, Empty, GroupBox, Link, Progress};
    let mut app = Harness::rx(600.0, 800.0, |_| column().w(px(400.0)).child(column().id(More::New).w_full().child(rx::view(|cx| {
        let pct = cx.input(25.0f32);
        div().w_full()
            .child(div().id(More::NewAlert).w_full().child(Alert::new(craft_ui::components::AlertVariant::Warning, Text::untranslated("Disk almost full")).title(Text::untranslated("Storage"))))
            .child(div().id(More::NewEmpty).w_full().child(Empty::new().title(Text::untranslated("No messages")).description(Text::untranslated("You are all caught up."))))
            .child(div().id(More::NewGroup).w_full().child(GroupBox::new().title(Text::untranslated("Account")).child(rx::label(Text::untranslated("Signed in")))))
            .child(rx::row().child(div().id(More::NewAvatar).child(Avatar::new().name(Text::untranslated("Ada Lovelace")))))
            .child(div().id(More::NewBar).w_full().child(Progress::new(move |cx| Some(cx[pct])).label(Text::untranslated("Upload"))))
            .child(Button::new(Text::untranslated("half")).id(More::Half).on_click(move |cx| cx[pct] = 50.0))
            .child(Link::new(Text::untranslated("Docs")).href(craft_ui::url::Url::from_static("https://example.com/docs")))
            
    }))).into());
    for new in [More::NewAlert, More::NewEmpty, More::NewGroup, More::NewAvatar, More::NewBar] {
        let n = app.bounds(new);
        frozen(&format!("display {new:?} size"), (n.width, n.height));
        frozen(&format!("display {new:?} text"), app.text(new));
    }
    let range = |app: &Harness| app.accessibility().into_iter().find(|n| n.role == Role::ProgressBar && n.name == "Upload").map(|n| n.value);
    assert_eq!(range(&app), Some(Some([25.0, 0.0, 100.0])));
    app.click(More::Half);
    assert_eq!(range(&app), Some(Some([50.0, 0.0, 100.0])), "the bar follows its cell");
    assert!(app.accessibility().iter().any(|n| n.role == Role::Link && n.name == "Docs"), "a named link");
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Section { General, Billing, Team, Danger }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum TabIds { Root, State }
impl Names<kind::Id> for TabIds {}

#[test]
fn a_tab_bar_chooses_by_click_and_arrows_skipping_disabled_tabs() {
    use craft_ui::rx::components::TabBar;
    let mut app = Harness::rx(600.0, 200.0, |_| craft_ui::rx::column().id(TabIds::Root).child(craft_ui::rx::view(|cx| {
        let section = cx.input(Section::General);
        div()
            .child(TabBar::new(section).tab(Section::General, Text::untranslated("General")).tab(Section::Billing, Text::untranslated("Billing")).disabled_tab(Section::Team, Text::untranslated("Team")).tab(Section::Danger, Text::untranslated("Danger")))
            .child(div().id(TabIds::State).child(text(move |cx| Text::data(format!("{:?}", cx[section])))))
            
    })).into());
    app.click("Billing");
    assert_eq!(app.text(TabIds::State), "Billing");
    app.press(Key::Right);
    assert_eq!(app.text(TabIds::State), "Danger", "Right skips the disabled tab");
    let tabs: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::Tab).collect();
    assert!(tabs.iter().any(|n| n.name == "Danger" && n.focused && n.selected == Some(true)), "focus and selection moved");
    assert_eq!(tabs.iter().filter(|n| n.focusable && !n.skip_tab).count(), 1, "one Tab stop");
    app.press(Key::Right);
    assert_eq!(app.text(TabIds::State), "General", "and wraps");
    app.press(Key::End);
    assert_eq!(app.text(TabIds::State), "Danger");
    app.click("Team");
    assert_eq!(app.text(TabIds::State), "Danger", "a disabled tab is not chosen");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Nav { Root, NewCrumbs, Page, Toggle, Details }
impl Names<kind::Id> for Nav {}

#[test]
fn a_breadcrumb_matches_the_old_one_and_a_collapsible_toggles() {
    use craft_ui::rx::components::{Breadcrumb, Collapsible};
    let mut app = Harness::rx(600.0, 300.0, |_| column().id(Nav::Root).items_start().child(rx::view(|cx| {
        let page = cx.input("Profile");
        let open = cx.input(false);
        div().items_start()
            .child(div().id(Nav::NewCrumbs).child(Breadcrumb::new()
                .step(Text::untranslated("Home"), move |cx| cx[page] = "Home")
                .step(Text::untranslated("Settings"), move |cx| cx[page] = "Settings")
                .current(Text::untranslated("Profile"))))
            .child(div().id(Nav::Page).child(text(move |cx| Text::data(String::from(cx[page])))))
            .child(Collapsible::new(open)
                .trigger(Button::new(Text::untranslated("More")).id(Nav::Toggle).on_click(move |cx| cx[open] = !cx[open]))
                .content(|_| div().id(Nav::Details).child(rx::label(Text::untranslated("Advanced settings"))).into()))
            
    })).into());
    let n = app.bounds(Nav::NewCrumbs);
    frozen("breadcrumb size", (n.width, n.height));
    frozen("breadcrumb text", app.text(Nav::NewCrumbs));
    let area = app.bounds(Nav::NewCrumbs);
    let link = app.accessibility().into_iter().find(|n| n.role == Role::Link && n.name == "Settings" && n.bounds.y >= area.y && n.bounds.bottom() <= area.bottom()).expect("the new link").bounds;
    app.click(link.center());
    assert_eq!(app.text(Nav::Page), "Settings", "a step goes back");
    assert!(app.accessibility().iter().any(|n| n.role == Role::Navigation && n.name == "Breadcrumb"));
    assert!(!app.exists(Nav::Details));
    app.click(Nav::Toggle);
    assert!(app.exists(Nav::Details), "opened");
    app.click(Nav::Toggle);
    assert!(!app.exists(Nav::Details), "closed");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Tips { Root, Target, Away, Volume, State }
impl Names<kind::Id> for Tips {}

#[test]
fn a_tooltip_waits_then_shows_above_and_a_slider_moves() {
    use craft_ui::rx::components::{Slider, with_tooltip};
    let mut app = Harness::rx(500.0, 300.0, |_| craft_ui::rx::column().id(Tips::Root).p(px(60.0)).items_start().child(craft_ui::rx::view(|cx| {
        let volume = cx.input(50.0f32);
        div().items_start().gap_4()
            .child(with_tooltip(div().id(Tips::Target).w(px(80.0)).h(px(24.0)), Text::untranslated("Save changes")))
            .child(div().id(Tips::Away).w(px(80.0)).h(px(24.0)))
            .child(div().id(Tips::Volume).w(px(200.0)).child(Slider::new(volume).range(0.0, 100.0).step(10.0)))
            .child(div().id(Tips::State).child(text(move |cx| Text::data(format!("{}", cx[volume])))))
            
    })).into());
    app.hover(Tips::Target);
    assert!(!app.exists("Save changes"), "not at once");
    app.advance(2000.0);
    assert!(app.exists("Save changes"), "after the delay");
    let (tip, target) = (app.bounds("Save changes"), app.bounds(Tips::Target));
    assert!(tip.bottom() <= target.y, "above its element: {tip:?} {target:?}");
    app.hover(Tips::Away);
    assert!(!app.accessibility().iter().any(|node| node.role == Role::Tooltip));
    app.advance(craft_ui::motion::Motion::Fast.ms());
    assert!(!app.exists("Save changes"), "gone after the exit fade");

    app.click(Role::Slider.labeled(""));
    app.press(Key::Right);
    let v: f32 = app.text(Tips::State).parse().unwrap();
    app.press(Key::Home);
    assert_eq!(app.text(Tips::State), "0", "Home");
    app.press(Key::End);
    assert_eq!(app.text(Tips::State), "100", "End");
    assert!(v % 10.0 == 0.0, "in steps: {v}");
    let s = app.accessibility().into_iter().find(|n| n.role == Role::Slider).unwrap();
    assert_eq!(s.value, Some([100.0, 0.0, 100.0]), "announced as a range");
    let track = app.bounds(Tips::Volume);
    app.click((track.x + track.width / 2.0, track.y + track.height / 2.0));
    assert_eq!(app.text(Tips::State), "50", "a click at the middle");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Menus { Root, Trigger, Log }
impl Names<kind::Id> for Menus {}

#[test]
fn a_dropdown_menu_moves_focus_skips_disabled_items_runs_and_closes() {
    use craft_ui::rx::components::DropdownMenu;
    let mut app = Harness::rx(500.0, 400.0, |_| craft_ui::rx::column().id(Menus::Root).p(px(20.0)).items_start().child(craft_ui::rx::view(|cx| {
        let log = cx.input(String::new());
        let wrap = cx.input(true);
        div().items_start()
            .child(DropdownMenu::new().trigger(Button::new(Text::untranslated("Edit")).id(Menus::Trigger)).menu(|m| m
                .label(Text::untranslated("Clipboard"))
                .item(Text::untranslated("Cut"), move |cx| cx[log].push_str("cut "))
                .disabled_item(Text::untranslated("Copy"))
                .item(Text::untranslated("Paste"), move |cx| cx[log].push_str("paste "))
                .separator()
                .check_item(Text::untranslated("Word wrap"), move |cx| cx[wrap], move |cx| cx[wrap] = !cx[wrap])))
            .child(div().id(Menus::Log).child(text(move |cx| Text::data(format!("{}| wrap {}", cx[log], cx[wrap])))))
            
    })).into());
    app.click(Menus::Trigger);
    assert!(app.accessibility().iter().any(|n| n.role == Role::Menu), "opened as a menu");
    let focused = |app: &Harness| app.accessibility().into_iter().find(|n| n.focused).map(|n| n.name);
    assert_eq!(focused(&app).as_deref(), Some("Cut"), "opening focuses the first item");
    app.press(Key::Down);
    assert_eq!(focused(&app).as_deref(), Some("Paste"), "Down skips the disabled item");
    assert!(app.accessibility().iter().any(|n| n.role == Role::MenuItemCheckbox && n.name == "Word wrap" && n.checked == Some(true)), "a checked item (React Aria's menuitemcheckbox)");
    app.click("Paste");
    assert_eq!(app.text(Menus::Log), "paste | wrap true", "ran its action");
    assert!(!app.accessibility().iter().any(|n| n.role == Role::Menu), "and closed");
    app.click(Menus::Trigger);
    app.click("Word wrap");
    assert_eq!(app.text(Menus::Log), "paste | wrap false");
    app.click(Menus::Trigger);
    app.press(Key::Escape);
    assert!(!app.accessibility().iter().any(|n| n.role == Role::Menu), "Escape closed it");
    app.click(Menus::Trigger);
    app.press(Key::Tab);
    assert!(!app.accessibility().iter().any(|n| n.role == Role::Menu), "Tab closed it");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Picks { Root, Trigger, State }
impl Names<kind::Id> for Picks {}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Fruit { Apple, Banana, Cherry, Durian }
impl craft_ui::rx::ItemText for Fruit {
    fn item_text(&self) -> Text { Text::data(format!("{self:?}")) }
}

#[test]
fn a_select_opens_moves_over_enabled_options_and_chooses() {
    use craft_ui::rx::components::Select;
    let mut app = Harness::rx(500.0, 400.0, |_| craft_ui::rx::column().id(Picks::Root).p(px(20.0)).items_start().child(craft_ui::rx::view(|cx| {
        let fruit = cx.input(None::<Fruit>);
        div().items_start()
            .child(Select::new(fruit).id(Picks::Trigger).placeholder(Text::untranslated("Fruit")).items([Fruit::Apple, Fruit::Banana, Fruit::Cherry, Fruit::Durian]).disabled_items(|f| *f == Fruit::Banana))
            .child(div().id(Picks::State).child(text(move |cx| Text::data(format!("{:?}", cx[fruit])))))
            
    })).into());
    assert_eq!(app.text(Picks::Trigger), "Fruit", "the placeholder");
    app.click(Picks::Trigger);
    let a = app.accessibility();
    assert!(a.iter().any(|n| n.role == Role::Listbox), "a listbox");
    assert!(a.iter().any(|n| n.role == Role::Combobox && n.expanded == Some(true)), "expanded");
    let focused = |app: &Harness| app.accessibility().into_iter().find(|n| n.focused).map(|n| n.name);
    assert_eq!(focused(&app).as_deref(), Some("Apple"));
    app.press(Key::Down);
    assert_eq!(focused(&app).as_deref(), Some("Cherry"), "skips the disabled option");
    app.press(Key::Enter);
    assert_eq!(app.text(Picks::State), "Some(Cherry)");
    assert!(!app.accessibility().iter().any(|n| n.role == Role::Listbox), "closed on choose");
    assert_eq!(app.text(Picks::Trigger), "Cherry");
    app.click(Picks::Trigger);
    assert!(app.accessibility().iter().any(|n| n.role == Role::Option && n.name == "Cherry" && n.selected == Some(true)), "the choice is marked");
    app.press(Key::Escape);
    assert!(!app.accessibility().iter().any(|n| n.role == Role::Listbox), "Escape closes");
    app.click(Picks::Trigger);
    app.click(Picks::Trigger);
    assert!(!app.accessibility().iter().any(|n| n.role == Role::Listbox), "the trigger toggles it closed");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ctx2 { Root, Area, Log }
impl Names<kind::Id> for Ctx2 {}

#[test]
fn a_context_menu_opens_at_the_pointer_and_runs_its_item() {
    use craft_ui::rx::components::ContextMenu;
    let mut app = Harness::rx(500.0, 400.0, |_| craft_ui::rx::column().id(Ctx2::Root).child(craft_ui::rx::view(|cx| {
        let log = cx.input(String::new());
        div()
            .child(ContextMenu::new().id(Ctx2::Area).w(px(300.0)).h(px(200.0))
                .child(rx::label(Text::untranslated("Canvas")))
                .menu(|m| m.item(Text::untranslated("Duplicate"), move |cx| cx[log].push_str("dup")).item(Text::untranslated("Delete"), move |cx| cx[log].push_str("del"))))
            .child(div().id(Ctx2::Log).child(text(move |cx| Text::data(cx[log].clone()))))
            
    })).into());
    assert!(!app.accessibility().iter().any(|n| n.role == Role::Menu));
    app.right_click(Ctx2::Area);
    let area = app.bounds(Ctx2::Area);
    let menu = app.accessibility().into_iter().find(|n| n.role == Role::Menu).expect("opened").bounds;
    let (cx, cy) = (area.x + area.width / 2.0, area.y + area.height / 2.0);
    assert!((menu.x - cx).abs() < 2.0 && (menu.y - cy).abs() < 2.0, "at the pointer: {menu:?}, pressed at ({cx}, {cy})");
    app.click("Delete");
    assert_eq!(app.text(Ctx2::Log), "del");
    assert!(!app.accessibility().iter().any(|n| n.role == Role::Menu), "closed");
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Faq { Shipping, Returns, Warranty }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Acc { Root, New }
impl Names<kind::Id> for Acc {}

#[test]
fn an_accordion_opens_one_section_at_a_time_and_matches_the_old_one() {
    use craft_ui::rx::components::Accordion;
    let mut app = Harness::rx(500.0, 600.0, |_| column().id(Acc::Root).w(px(400.0)).child(rx::view(|cx| {
        let open = cx.input(Vec::<Faq>::new());
        div().id(Acc::New).w_full().child(Accordion::new(open)
            .section(Faq::Shipping, Text::untranslated("Shipping"), |_| rx::label(Text::untranslated("Ships in two days")).into())
            .section(Faq::Returns, Text::untranslated("Returns"), |_| rx::label(Text::untranslated("Thirty days")).into())
            .disabled_section(Faq::Warranty, Text::untranslated("Warranty")))
    })).into());
    let same = |app: &Harness, why: &str| {
        let n = app.bounds(Acc::New);
        frozen(&format!("accordion size, {why}"), (n.width, n.height));
    };
    same(&app, "closed");
    let new_area = app.bounds(Acc::New);
    let header = |app: &Harness, name: &str| app.accessibility().into_iter().find(|n| n.role == Role::Button && n.name == name && n.bounds.y >= new_area.y).expect(name);
    app.click(header(&app, "Shipping").bounds.center());
    assert!(app.exists("Ships in two days"));
    assert_eq!(header(&app, "Shipping").expanded, Some(true));
    app.click(header(&app, "Returns").bounds.center());
    assert!(!app.exists("Ships in two days"), "one at a time");
    assert!(app.exists("Thirty days"));
    app.click(header(&app, "Warranty").bounds.center());
    assert!(app.exists("Thirty days"), "a disabled section does nothing");
    same(&app, "one open");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Pages { Root, State }
impl Names<kind::Id> for Pages {}

#[test]
fn pagination_moves_between_pages_and_folds_long_runs() {
    use craft_ui::rx::components::Pagination;
    let mut app = Harness::rx(700.0, 200.0, |_| craft_ui::rx::column().id(Pages::Root).items_start().child(craft_ui::rx::view(|cx| {
        let page = cx.input(1usize);
        div().items_start()
            .child(Pagination::new(page, 20))
            .child(div().id(Pages::State).child(text(move |cx| Text::data(format!("{}", cx[page])))))
            
    })).into());
    let buttons = |app: &Harness| app.accessibility().into_iter().filter(|n| n.role == Role::Button).map(|n| n.name).collect::<Vec<_>>();
    let b = buttons(&app);
    // The fold is an ellipsis named by the page it jumps to.
    assert!(b.contains(&"Page 4".into()) && b.contains(&"20".into()), "a long run folds: {b:?}");
    assert!(app.accessibility().iter().any(|n| n.role == Role::Button && n.name == "Previous" && n.disabled), "no previous page from 1");
    app.click("Next");
    assert_eq!(app.text(Pages::State), "2");
    app.click("20");
    assert_eq!(app.text(Pages::State), "20");
    assert!(app.accessibility().iter().any(|n| n.role == Role::Button && n.name == "Next" && n.disabled), "no next page from the last");
    assert!(app.accessibility().iter().any(|n| n.role == Role::Button && n.name == "20" && n.selected == Some(true)), "the current page is marked");
    let fold = buttons(&app).into_iter().find(|name| name.starts_with("Page ")).expect("an ellipsis");
    app.click(Role::Button.labeled(&fold));
    let p: usize = app.text(Pages::State).parse().unwrap();
    assert!(p > 1 && p < 20, "the ellipsis jumps to a hidden page: {p}");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Desc { Root, New }
impl Names<kind::Id> for Desc {}

#[test]
fn a_description_list_matches_the_old_one() {
    use craft_ui::rx::components::DescriptionList;
    let app = Harness::rx(700.0, 600.0, |_| column().id(Desc::Root).w(px(600.0)).child(rx::view(|_| {
        div().id(Desc::New).w_full().child(DescriptionList::new().columns(2)
            .item(Text::untranslated("Name"), rx::label(Text::untranslated("Ada Lovelace")), 1).item(Text::untranslated("Role"), rx::label(Text::untranslated("Analyst")), 1)
            .separator()
            .item(Text::untranslated("Notes"), rx::label(Text::untranslated("Wrote the first program")), 2))
    })).into());
    let n = app.bounds(Desc::New);
    frozen("description list size", (n.width, n.height));
    frozen("description list text", app.text(Desc::New));
    let values: Vec<_> = app.accessibility().into_iter().filter(|n| n.name == "Wrote the first program").map(|n| n.bounds).collect();
    assert_eq!(values.len(), 1);
    frozen("description list value x", values[0].x);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Toast { Root, Save, Fail, Count }
impl Names<kind::Id> for Toast {}

#[test]
fn toasts_show_in_the_corner_hide_after_their_time_and_close() {
    use craft_ui::components::Notification;
    use craft_ui::rx::components::{Toasts, toaster};
    let mut app = Harness::rx(800.0, 600.0, |_| craft_ui::rx::column().id(Toast::Root).child(craft_ui::rx::view(|cx| {
        let toasts = Toasts::new(cx);
        div()
            .child(Button::new(Text::untranslated("Save")).id(Toast::Save).on_click(move |cx| { toasts.push(cx, Notification::success(Text::untranslated("Saved")).title(Text::untranslated("Draft"))); }))
            .child(Button::new(Text::untranslated("Fail")).id(Toast::Fail).on_click(move |cx| { toasts.push(cx, Notification::error(Text::untranslated("Upload failed")).autohide(None)); }))
            .child(div().id(Toast::Count).child(text(move |cx| Text::data(format!("{}", toasts.len(cx))))))
            .child(toaster(toasts))
            
    })).into());
    app.click(Toast::Save);
    assert!(app.exists("Saved"));
    let b = app.bounds("Saved");
    assert!(b.x > 400.0 && b.y > 400.0, "in the bottom-right corner: {b:?}");
    assert!(app.accessibility().iter().any(|n| n.role == Role::AlertDialog), "announced");
    app.click(Toast::Fail);
    assert_eq!(app.text(Toast::Count), "2");
    app.advance(6000.0);
    assert!(!app.exists("Saved"), "hid after its time");
    assert!(app.exists("Upload failed"), "one without a time stays");
    app.click("Close");
    // Once its exit has played.
    app.advance(craft_ui::motion::Motion::ToastExit.ms() + 1.0);
    assert_eq!(app.text(Toast::Count), "0", "closed");
    // Closed early: its timer goes with it and closes nothing later.
    app.click(Toast::Save);
    app.click("Close");
    app.click(Toast::Fail);
    app.advance(6000.0);
    assert_eq!(app.text(Toast::Count), "1");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Spin { Root }
impl Names<kind::Id> for Spin {}

/// The new spinner paints exactly what the old one does at the same
/// moment, and turns as the clock moves.
#[test]
fn a_spinner_paints_like_the_old_one_and_turns() {
    use craft_ui::rx::components::spinner;
    // Each spinner's paths in its own coordinates, by where it sits.
    let paths = |app: &Harness, x: f32| -> Vec<String> {
        app.paint().ops.iter().filter_map(|op| match op {
            craft_ui::render::PaintOp::Path { bounds, commands, stroke, .. } if bounds.x == x => Some(format!("{commands:?} {stroke:?}")),
            _ => None,
        }).collect()
    };
    let mut app = Harness::rx(200.0, 200.0, |_| craft_ui::rx::column().id(Spin::Root).p(px(20.0)).items_start().child(craft_ui::rx::view(|_| div().pl(px(40.0)).child(spinner()))).into());
    app.advance(250.0);
    let new_ops = paths(&app, 60.0);
    assert_eq!(new_ops.len(), 2, "a track and an arc: {new_ops:?}");
    frozen("spinner paths at 250 ms", &new_ops);
    app.advance(100.0);
    assert_ne!(paths(&app, 60.0), new_ops, "turned");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Grp { Root, NewGroup, NewToggle, State, NewIcon }
impl Names<kind::Id> for Grp {}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Filter { All, Open, Done }

#[test]
fn a_button_group_chooses_a_toggle_toggles_and_both_match_the_old_ones() {
    use craft_ui::components::IconName;
    use craft_ui::rx::components::{ButtonGroup, Toggle};
    let mut app = Harness::rx(600.0, 300.0, |_| column().id(Grp::Root).items_start().child(rx::view(|cx| {
        let filter = cx.input(Filter::All);
        let dark = cx.input(false);
        div().items_start()
            .child(rx::row().id(Grp::NewGroup).child(ButtonGroup::new().outline().selected(filter)
                .option(Filter::All, Button::new(Text::untranslated("All"))).option(Filter::Open, Button::new(Text::untranslated("Open"))).option(Filter::Done, Button::new(Text::untranslated("Done")))))
            .child(rx::row().id(Grp::NewToggle).child(Toggle::new(dark).icon(IconName::Moon)))
            .child(rx::row().id(Grp::NewIcon).child(Button::new(Text::untranslated("Add")).icon(IconName::Plus)))
            .child(div().id(Grp::State).child(text(move |cx| Text::data(format!("{:?} {}", cx[filter], cx[dark])))))
            
    })).into());
    for n in [Grp::NewGroup, Grp::NewToggle, Grp::NewIcon] {
        let nb = app.bounds(n);
        frozen(&format!("group {n:?} size"), (nb.width, nb.height));
    }
    let area = app.bounds(Grp::NewGroup);
    // Choosing one, a radio group of radios (React Aria's ToggleButtonGroup).
    let open = app.accessibility().into_iter().find(|n| n.role == Role::Radio && n.name == "Open" && n.bounds.y >= area.y && n.bounds.y < area.bottom()).unwrap().bounds;
    app.click(open.center());
    assert_eq!(app.text(Grp::State), "Open false");
    assert!(app.accessibility().iter().any(|n| n.name == "Open" && n.bounds.y >= area.y && n.checked == Some(true)), "the chosen one checked");
    app.click(Grp::NewToggle);
    assert_eq!(app.text(Grp::State), "Open true");
    app.click(Grp::NewToggle);
    assert_eq!(app.text(Grp::State), "Open false");
}

#[test]
fn a_button_group_chooses_many_in_the_options_order_and_stacks_when_vertical() {
    use craft_ui::rx::components::ButtonGroup;
    let mut app = Harness::rx(600.0, 300.0, |_| column().id(Grp::Root).items_start().child(rx::view(|cx| {
        let chosen = cx.input(Vec::<Filter>::new());
        div().items_start()
            .child(rx::row().id(Grp::NewGroup).child(ButtonGroup::new().outline().vertical().selected_all(chosen)
                .option(Filter::All, Button::new(Text::untranslated("All"))).option(Filter::Open, Button::new(Text::untranslated("Open"))).option(Filter::Done, Button::new(Text::untranslated("Done")))))
            .child(div().id(Grp::State).child(text(move |cx| Text::data(format!("{:?}", cx[chosen])))))
    })).into());
    let button = |app: &Harness, name: &str| app.accessibility().into_iter().find(|n| n.role == Role::Button && n.name == name).unwrap();
    let (all, open, done) = (button(&app, "All").bounds, button(&app, "Open").bounds, button(&app, "Done").bounds);
    assert!(all.y < open.y && open.y < done.y && all.x == open.x, "stacked: {all:?} {open:?} {done:?}");
    assert!(all.width == open.width && open.width == done.width, "as wide as the widest");
    assert_eq!(open.y, all.bottom() - 1.0, "borders overlap");
    app.click(done.center());
    app.click(all.center());
    assert_eq!(app.text(Grp::State), "[All, Done]", "in the options' order");
    assert!(button(&app, "All").checked == Some(true) && button(&app, "Open").checked != Some(true), "pressed");
    app.click(all.center());
    assert_eq!(app.text(Grp::State), "[Done]", "pressed again, taken away");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Over { Root, Open, Person, Away, Body }
impl Names<kind::Id> for Over {}

#[test]
fn a_sheet_slides_from_its_edge_and_a_hover_card_waits() {
    use craft_ui::components::Edge;
    use craft_ui::rx::components::{HoverCard, Sheet};
    let mut app = Harness::rx(800.0, 600.0, |_| craft_ui::rx::column().id(Over::Root).p(px(40.0)).items_start().child(craft_ui::rx::view(|cx| {
        let open = cx.input(false);
        div().items_start().gap_4()
            .child(Button::new(Text::untranslated("Filters")).id(Over::Open).on_click(move |cx| cx[open] = true))
            .child(HoverCard::new(div().id(Over::Person).child(rx::label(Text::untranslated("Grace"))), |_| rx::label(Text::untranslated("Compiler pioneer")).into()))
            .child(div().id(Over::Away).w(px(40.0)).h(px(20.0)))
            .child(Sheet::new(open).edge(Edge::Right).size(px(300.0)).title(Text::untranslated("Filters")).content(|_| div().id(Over::Body).child(rx::label(Text::untranslated("Status"))).into()))
            
    })).into());
    app.click(Over::Open);
    app.advance(craft_ui::motion::Motion::Dialog.ms() + 1.0);
    let sheet = app.accessibility().into_iter().find(|n| n.role == Role::Dialog && n.name == "Filters").expect("a sheet").bounds;
    assert_eq!((sheet.x + sheet.width, sheet.width, sheet.y, sheet.height), (800.0, 300.0, 0.0, 600.0), "on the right edge, full height: {sheet:?}");
    assert!(app.exists(Over::Body));
    app.press(Key::Escape);
    app.advance(craft_ui::motion::Motion::Dialog.ms() + 1.0);
    assert!(!app.exists(Over::Body), "Escape closes it");

    app.hover(Over::Person);
    assert!(!app.exists("Compiler pioneer"));
    app.advance(2000.0);
    let (card, person) = (app.bounds("Compiler pioneer"), app.bounds(Over::Person));
    assert!(card.y >= person.bottom(), "below its trigger");
    // Away from the name and the card (which the pointer may move onto).
    app.hover(Over::Open);
    assert!(!app.exists("Compiler pioneer"));
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum TabIds2 { Root, NewBar }
impl Names<kind::Id> for TabIds2 {}

/// Message and icon tabs, as the gallery's settings page uses them: found
/// by key, named, and the same size as the old bar.
#[test]
fn message_and_icon_tabs_match_the_old_ones() {
    use craft_ui::components::IconName;
    use craft_ui::rx::components::TabBar;
    use craft_ui::strings::KitMessage;
    let app = Harness::rx(600.0, 300.0, |_| column().id(TabIds2::Root).items_start().child(rx::view(|cx| {
        let tab = cx.input(0u32);
        rx::row().id(TabIds2::NewBar).child(TabBar::new(tab).segmented().tab(0, KitMessage::Previous).icon_tab(1, IconName::Menu, Text::untranslated("List")))
    })).into());
    let n = app.bounds(TabIds2::NewBar);
    frozen("message and icon tabs size", (n.width, n.height));
    let area = n;
    let tabs: Vec<_> = app.accessibility().into_iter().filter(|t| t.role == Role::Tab && t.bounds.y >= area.y && t.bounds.y < area.bottom()).collect();
    assert_eq!(tabs.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Previous", "List"]);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum EditAction { Rename }
impl craft_ui::keymap::Action for EditAction {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Act { Root, Page, Trigger, Log, Field }
impl Names<kind::Id> for Act {}

/// A menu item naming an action shows its shortcut and runs it; the
/// shortcut runs it too, on the element handling it.
#[test]
fn an_action_runs_from_its_menu_item_and_its_shortcut() {
    use craft_ui::rx::components::DropdownMenu;
    craft_ui::keymap::rebind(EditAction::Rename, [craft_ui::shortcut!("f2")]);
    let mut app = Harness::rx(500.0, 400.0, |_| craft_ui::rx::column().id(Act::Root).p(px(20.0)).items_start().child(craft_ui::rx::view(|cx| {
        let renames = cx.input(0u32);
        div().id(Act::Page).items_start()
            .on(EditAction::Rename, move |cx, _| cx[renames] += 1)
            .child(DropdownMenu::new().trigger(Button::new(Text::untranslated("More")).id(Act::Trigger)).menu(|m| m.action_item(Text::untranslated("Rename"), EditAction::Rename)))
            .child(div().id(Act::Field).focusable().w(px(40.0)).h(px(20.0)))
            .child(div().id(Act::Log).child(text(move |cx| Text::data(format!("{}", cx[renames])))))
            
    })).into());
    app.click(Act::Trigger);
    let item = app.accessibility().into_iter().find(|n| n.role == Role::MenuItem).expect("an item");
    assert_eq!(item.name, "Rename", "named by its label, not its shortcut");
    assert!(app.exists("F2"), "shows its shortcut");
    app.click("Rename");
    assert_eq!(app.text(Act::Log), "1", "ran from the menu");
    app.click(Act::Field);
    app.press(Key::F(2));
    assert_eq!(app.text(Act::Log), "2", "ran from its shortcut");
}

mod drag_then_click {
    //! A press under a drag handler that moves is a drag: its release
    //! clicks nothing; a press that barely moves still clicks.
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    fn board() -> (Harness, Rc<Cell<(u32, u32, u32)>>) {
        // (drag moves, clicks on the shape, clicks on the board)
        let seen = Rc::new(Cell::new((0, 0, 0)));
        let s = seen.clone();
        let app = Harness::rx(300.0, 300.0, move |_| {
            let (a, b, c) = (s.clone(), s.clone(), s.clone());
            rx::div().size_full().on(Click, move |_, _| { let v = c.get(); c.set((v.0, v.1, v.2 + 1)) })
                .child(rx::div().size(Axes::BOTH, px(60.0)).child(Text::untranslated("Shape"))
                    .on(Drag, move |_, d| if d.phase == craft_ui::events::DragPhase::Move { let v = a.get(); a.set((v.0 + 1, v.1, v.2)) })
                    .on(Click, move |_, _| { let v = b.get(); b.set((v.0, v.1 + 1, v.2)) }))
                .into()
        });
        (app, seen)
    }

    #[test]
    fn a_drag_is_not_also_a_click() {
        let (mut app, seen) = board();
        app.drag_by("Shape", (40.0, 30.0));
        let (moves, shape, board) = seen.get();
        assert!(moves > 0, "it dragged");
        assert_eq!((shape, board), (0, 0), "and clicked neither the shape nor the board under it");
    }

    #[test]
    fn a_press_that_barely_moves_still_clicks() {
        let (mut app, seen) = board();
        app.drag_by("Shape", (2.0, 1.0));
        assert_eq!((seen.get().1, seen.get().2), (1, 1), "within the slop: a click, bubbling to the board");
        app.click("Shape");
        assert_eq!(seen.get().1, 2);
    }
}

/// `Harness::value` reads what a field holds; `Harness::text` reads what it
/// shows, which is its placeholder while it is empty.
#[test]
fn a_fields_value_is_what_it_holds_not_its_placeholder() {
    use craft_ui::rx::components::TextInput;
    let mut app = Harness::rx(300.0, 100.0, |cx| {
        let draft = cx.input(String::new());
        TextInput::new(draft).label(Text::untranslated("Name")).placeholder(Text::untranslated("Your name")).into()
    });
    let field = Role::TextInput.labeled("Name");
    assert_eq!((app.value(field), app.text(field).as_str()), (String::new(), "Your name"));
    app.click(field).type_text("Ada");
    assert_eq!(app.value(field), "Ada");
    assert_eq!(app.accessibility().into_iter().find(|n| n.role == Role::TextInput).and_then(|n| n.value_text).as_deref(), Some("Ada"), "screen readers read it too");
}

/// The listbox's options in the accessibility tree: their names and
/// whether each is selected.
fn listbox_options(app: &Harness) -> Vec<(String, Option<bool>)> {
    app.accessibility().into_iter().filter(|n| n.role == Role::Option).map(|n| (n.name, n.selected)).collect()
}

/// The focused node's active item: itself, or its active descendant.
fn listbox_active(app: &Harness) -> (Role, String) {
    let all = app.accessibility();
    let focused = all.iter().find(|n| n.focused).expect("something has focus");
    let active = focused.active_descendant.and_then(|id| all.iter().find(|n| n.id == id)).unwrap_or(focused);
    (focused.role, active.name.clone())
}

#[test]
fn a_listbox_with_virtual_focus_keeps_focus_in_its_search_field() {
    use craft_ui::rx::components::Listbox;
    let mut app = Harness::rx(400.0, 400.0, |cx| {
        let query = cx.input(String::new());
        let picked = cx.input(None::<&'static str>);
        Listbox::new().items(["Apple", "Banana", "Blueberry", "Cherry"]).selection(picked).search(query).label(Text::untranslated("Fruit")).into()
    });
    app.click(Role::TextInput.named(craft_ui::strings::KitMessage::Search));
    app.press(Key::Down);
    assert_eq!(listbox_active(&app), (Role::TextInput, String::from("Apple")), "the field keeps focus; the first option is active");
    app.press(Key::Down).press(Key::Down);
    assert_eq!(listbox_active(&app), (Role::TextInput, String::from("Blueberry")));
    app.type_text("ch");
    app.press(Key::Down);
    assert_eq!(listbox_active(&app), (Role::TextInput, String::from("Cherry")), "the search keeps Cherry alone");
    app.press(Key::Enter);
    assert_eq!(listbox_options(&app), [(String::from("Cherry"), Some(true))]);
}

#[test]
fn a_listbox_roves_focus_onto_an_option_not_yet_mounted() {
    use craft_ui::rx::components::Listbox;
    let mut app = Harness::rx(400.0, 300.0, |cx| {
        let picked = cx.input(None::<u32>);
        Listbox::new().items(1..=1000u32).selection(picked).virtualized(24.0).label(Text::untranslated("Numbers")).h(px(200.0)).into()
    });
    assert!(listbox_options(&app).len() < 100, "only the options in view are mounted");
    app.click(Role::Option.labeled("1"));
    app.press(Key::End);
    assert_eq!(listbox_active(&app), (Role::Option, String::from("1000")), "End mounts the last and it takes focus");
    let last = app.accessibility().into_iter().find(|n| n.name == "1000").expect("mounted");
    assert_eq!((last.pos_in_set, last.size_of_set), (Some(1000), Some(1000)), "and says its place in the whole set");
    app.press(Key::Home);
    assert_eq!(listbox_active(&app), (Role::Option, String::from("1")));
}

#[test]
fn a_listbox_says_it_is_horizontal() {
    use craft_ui::a11y::Orientation;
    use craft_ui::rx::components::Listbox;
    let app = Harness::rx(400.0, 300.0, |cx| {
        let picked = cx.input(None::<u8>);
        Listbox::new().items([1u8, 2, 3]).selection(picked).orientation(Orientation::Horizontal).label(Text::untranslated("Sizes")).into()
    });
    let list = app.accessibility().into_iter().find(|n| n.role == Role::Listbox).expect("a listbox");
    assert_eq!(list.orientation, Some(Orientation::Horizontal));
}

#[test]
fn a_listbox_lands_on_disabled_options_when_only_their_selection_is_off() {
    use craft_ui::rx::collection::DisabledBehavior;
    use craft_ui::rx::components::Listbox;
    let mut app = Harness::rx(400.0, 300.0, |cx| {
        let picked = cx.input(Vec::<u8>::new());
        Listbox::new().items([1u8, 2, 3]).selection(picked).disabled(|_, k| *k == 2).disabled_behavior(DisabledBehavior::Selection).label(Text::untranslated("Sizes")).into()
    });
    app.click(Role::Option.labeled("1"));
    app.press(Key::Down);
    assert_eq!(listbox_active(&app), (Role::Option, String::from("2")), "focus lands on the disabled option");
    app.press(Key::Space);
    assert_eq!(listbox_options(&app)[1], (String::from("2"), Some(false)), "but Space does not select it");
}

#[test]
fn a_listbox_reads_a_selection_back_in_its_order() {
    use craft_ui::rx::components::Listbox;
    let picked: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>> = Default::default();
    let seen = picked.clone();
    let mut app = Harness::rx(400.0, 300.0, move |cx| {
        let chosen = cx.input(Vec::<&'static str>::new());
        let seen = seen.clone();
        cx.effect(move |cx| cx[chosen].clone(), move |_, now| *seen.borrow_mut() = now);
        Listbox::new().items(["Cat", "Dog", "Kangaroo"]).selection(chosen).label(Text::untranslated("Animals")).into()
    });
    app.click(Role::Option.labeled("Kangaroo")).click(Role::Option.labeled("Cat"));
    assert_eq!(*picked.borrow(), ["Cat", "Kangaroo"], "in the list's order, not the clicks'");
}

/// A grid list is a grid of rows, each holding one cell with the row's
/// controls; the arrows move between rows and go round a row's controls.
#[test]
fn a_grid_list_is_a_grid_of_rows_whose_controls_the_arrows_reach() {
    use craft_ui::rx::components::{Button, GridList};
    let mut app = Harness::rx(400.0, 300.0, |cx| {
        let picked = cx.input(Vec::<u8>::new());
        GridList::labeled(|_, i: &u8| Text::untranslated(["Cat", "Dog"][*i as usize]))
            .items(vec![0u8, 1])
            .selection(picked)
            .row(|row| Button::new(Text::untranslated(["Pet cat", "Pet dog"][row.key as usize])).into())
            .label(Text::untranslated("Animals"))
            .into()
    });
    let all = app.accessibility();
    assert!(all.iter().any(|n| n.role == Role::Grid && n.name == "Animals"), "a named grid");
    assert_eq!(all.iter().filter(|n| n.role == Role::Row).count(), 2, "of two rows");
    assert_eq!(all.iter().filter(|n| n.role == Role::GridCell).count(), 2, "each one cell");
    app.click(Role::Row.labeled("Cat"));
    let focused = |app: &Harness| app.accessibility().into_iter().find(|n| n.focused).map(|n| n.name).unwrap_or_default();
    assert_eq!(focused(&app), "Cat");
    app.press(Key::Right);
    assert_eq!(focused(&app), "Pet cat", "Right goes into the row's control");
    app.press(Key::Down);
    assert_eq!(focused(&app), "Dog", "Down from it goes to the next row");
}

#[test]
fn a_search_field_is_a_searchbox_that_escape_empties() {
    use craft_ui::rx::components::TextInput;
    let mut app = Harness::rx(400.0, 200.0, |cx| {
        let query = cx.input(String::from("tea"));
        rx::column()
            .child(TextInput::new(query).search().label(Text::untranslated("Find")))
            .child(rx::text(move |cx| Text::data(format!("query: {}", cx[query]))))
            .into()
    });
    let field = app.accessibility().into_iter().find(|n| n.role == Role::Searchbox).expect("read as a search box");
    assert_eq!(field.name, "Find");
    app.click(Role::Searchbox.labeled("Find"));
    app.press(Key::Escape);
    assert!(app.exists("query: "), "Escape empties it: {:?}", app.texts());
    assert!(app.is_focused(Role::Searchbox.labeled("Find")), "and focus stays");
}

#[test]
fn a_token_field_deletes_a_token_whole() {
    use craft_ui::rx::components::{Segment, TokenField};
    let mut app = Harness::rx(400.0, 200.0, |cx| {
        let value = cx.input(vec![Segment::text("Hi "), Segment::token("@ada"), Segment::text("!")]);
        rx::column()
            .child(TokenField::new(value))
            .child(rx::text(move |cx| Text::data(cx[value].iter().map(|s| match s { Segment::Text(t) => t.clone(), Segment::Token(t) => format!("[{t}]") }).collect::<String>())))
            .into()
    });
    assert!(app.exists("Hi [@ada]!"));
    app.press(Key::Tab);
    app.press(Key::End).press(Key::Left);
    app.press(Key::Backspace);
    assert!(app.exists("Hi !"), "Backspace after a token takes all of it: {:?}", app.texts());
}

#[test]
fn a_tag_group_is_a_grid_whose_tags_go_on_delete() {
    use craft_ui::rx::components::TagGroup;
    let mut app = Harness::rx(400.0, 200.0, |cx| {
        let tags = cx.input(vec!["Cat", "Dog", "Kangaroo"]);
        rx::column()
            .child(rx::View::from(TagGroup::new(move |cx| cx[tags].clone()).label(Text::untranslated("Animals")).on_remove(move |cx, gone: Vec<&'static str>| { let left: Vec<&'static str> = cx[tags].iter().copied().filter(|t| !gone.contains(t)).collect(); cx[tags] = left; })))
            .into()
    });
    let grid = app.accessibility().into_iter().find(|n| n.role == Role::Grid).expect("a grid");
    assert_eq!(grid.name, "Animals");
    app.press(Key::Tab);
    assert!(app.is_focused(Role::Row.labeled("Cat")), "the first tag is the tab stop");
    app.press(Key::Right);
    assert!(app.is_focused(Role::Row.labeled("Dog")));
    app.press(Key::Delete);
    assert!(!app.exists("Dog"), "Delete removes the focused tag");
    assert!(app.is_focused(Role::Row.labeled("Kangaroo")), "focus goes to the next");
}
