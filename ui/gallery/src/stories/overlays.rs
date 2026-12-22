//! The overlay stories: what opens over the page.

use crate::icons::GalleryIcon;
use alloc::format;
use alloc::string::String;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::{Edge, IconName};
use craft_ui::intl::Date;
use super::{Spec, Group, Parts, Ids, Arg, M, choice, bool_arg};


/// Twelve lines of `make(n)`, to scroll.
fn lines<'c>(make: fn(u64) -> M) -> rx::Element<'c> {
    let mut c = rx::column().gap_2();
    for n in 1..=12u64 { c = c.child(rx::div().text_sm().child(rx::label(make(n)))); }
    c
}

/// What the last action did, under the canvas.
fn said<'b>(text: impl Fn(&rx::Ctx<'b>) -> M + 'b) -> rx::Element<'b> {
    rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground).child(rx::text(text))
}

pub(super) const DIALOG: Spec = Spec {
    group: Group::Overlays, title: M::DialogStory, name: "Dialog", key: "dialog modal window", icon: GalleryIcon::Dialog, about: M::DialogAbout,
    parts: dialog,
};

fn dialog<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let open = cx.input(false);
    let (sample, fallback) = (cx.input(0u8), cx.input(0u8));
    let name = cx.input(String::from("Ada"));
    let saved = cx.input(None::<String>);
    let centered = cx.input(false);
    let (restore, missing) = (cx.input(false), cx.input(false));
    let (actions, removed, opener_removed) = (cx.input(false), cx.input(false), cx.input(false));
    let (tab_keys, nested, radio) = (cx.input(false), cx.input(false), cx.input(0u8));
    let (auto_focus, focus_title, additions, added) = (cx.input(false), cx.input(false), cx.input(false), cx.input(false));
    let note = cx.input(String::from("A note"));
    let plan = cx.input(Some(1u8));
    let (channel, unselected_plan) = (cx.input(None::<u8>), cx.input(None::<u8>));
    let target = cx.node_ref();
    let opener = cx.node_ref();
    let restore_with = cx.input(false);
    let scroll_demo = cx.input(false);
    let date_range = cx.input(false);
    let (backdrop_filter, allow_backdrop) = (cx.input(false), cx.input(false));
    let notifications = Toasts::new(cx);
    let profile = rx::column().gap_3().items_start()
        .child(rx::show(move |cx| !cx[opener_removed]).then(move |_| Button::new(M::EditProfile).outline().id(Ids::Subject).node_ref(opener).on_click(move |cx| { cx[removed] = false; cx[open] = true; }).into()))
        .child(rx::show(move |cx| cx[auto_focus]).then(move |_| {
            DropdownMenu::new().trigger(Button::new(M::ProfileActions).outline())
                .menu(move |menu| menu.item(M::ChangeDisplayName, move |cx| {
                    cx[removed] = false;
                    cx[open] = true;
                }))
                .into()
        }))
        .child(dynamic(move |cx| (cx[centered], cx[restore], cx[tab_keys], cx[nested], cx[radio], cx[auto_focus], cx[focus_title], cx[additions], cx[restore_with], cx[date_range], cx[backdrop_filter]), move |cx, (centered, restore, tab_keys, nested, radio, auto_focus, focus_title, additions, restore_with, date_range, backdrop_filter)| {
            let d = Dialog::new(open).title(M::ProfileTitle)
                .content(move |cx| {
                    let mut body = rx::column().gap_2().child(TextInput::new(name).label(M::DisplayName))
                        .child(rx::show(move |cx| cx[actions]).then(move |_| {
                            rx::column()
                                .child(Button::new(M::FocusOutside).on_click(move |cx| { if let Some(el) = cx[opener] { el.focus(); } }))
                                .child(rx::show(move |cx| !cx[removed]).then(move |_| Button::new(M::RemoveFocused).on_click(move |cx| cx[removed] = true).into()))
                                .child(rx::show(move |cx| restore && !cx[missing]).then(move |_| {
                                    Button::new(M::RemoveRestorationTarget).on_click(move |cx| cx[missing] = true).into()
                                }))
                                .child(Button::new(M::RemoveOpener).on_click(move |cx| cx[opener_removed] = true)).into()
                        }));
                    if tab_keys || auto_focus {
                        let notes = TextInput::new(note).label(M::ProfileNote).select_all_on_tab();
                        body = body.child(Button::new(M::DisabledControl).disabled(|_| true))
                            .child(rx::button().tab_stop(|_| false).child(rx::label(M::ProgrammaticFocusOnly)))
                            .child(rx::button().hidden().child(rx::label(M::HiddenControl)))
                            .child(if auto_focus { notes.auto_focus() } else { notes });
                    }
                    if additions {
                        body = body.child(Button::new(M::AddDialogContent).outline().on_click(move |cx| {
                            if !cx[added] {
                                cx[added] = true;
                                notifications.push(cx, craft_ui::components::Notification::info(M::ToastPersistent).autohide(None));
                            }
                        }))
                            .child(rx::show(move |cx| cx[added]).then(|_| Button::new(M::AddedInsideDialog).into()));
                    }
                    if date_range {
                        let dates = cx.input(None::<DateRange>);
                        let april = Date::new(2026, 4, 1).expect("April 1, 2026");
                        body = body.child(DatePicker::new(dates).editable().month(april));
                    }
                    if backdrop_filter {
                        body = body.child(Button::new(M::AllowBackdropClose).outline().on_click(move |cx| cx[allow_backdrop] = true));
                    }
                    if matches!(radio, 1 | 2) {
                        let plans = RadioGroup::new(plan).id(Ids::Group).option(0, M::Free)
                            .option_with_description(1, M::TeamPlan, M::RadioTeamDescription)
                            .child(Button::new(M::RadioPlanDetails).ghost())
                            .option(2, M::Enterprise);
                        let channels = RadioGroup::new(channel).id(Ids::Inner).option(0, M::EmailChannel).option(1, M::RadioPhone)
                            .child(Button::new(M::RadioContactDetails).ghost())
                            .option(2, M::TextMessage);
                        let groups = rx::column().gap_2().child(plans).child(channels);
                        body = if radio == 1 { body.child(Form::new().child(groups)) } else { body.child(groups) };
                    } else if radio == 3 {
                        body = body.child(RadioGroup::new(unselected_plan).option(0, M::Free).option(1, M::TeamPlan).option(2, M::Enterprise));
                    }
                    if nested {
                        let child_open = cx.input(false);
                        body = body.child(Button::new(M::Preferences).outline().on_click(move |cx| cx[child_open] = true))
                            .child(Dialog::new(child_open).title(M::Preferences).centered().not_closable().keyboard(true)
                                .content_element(move |cx| {
                                    let note = cx.input(String::from("Notes"));
                                    let advanced = cx.input(false);
                                    rx::column().gap_2()
                                        .child(TextInput::new(note).label(M::ProfileNote))
                                        .child(Button::new(M::AdvancedSettings).on_click(move |cx| cx[advanced] = true))
                                        .child(Dialog::new(advanced).title(M::AdvancedSettings).centered().not_closable().keyboard(true)
                                            .content_element(|_| rx::column().gap_2()
                                                .child(Button::new(M::FirstPermission))
                                                .child(Button::new(M::SecondPermission))))
                                }));
                    }
                    body.into()
                })
                .footer_element(move |_| rx::row().gap_2().justify_end()
                    .child(Button::new(M::CancelIt).ghost().on_click(move |cx| cx[open] = false))
                    .child(Button::new(M::SaveIt).primary().on_click(move |cx| { cx[saved] = Some(cx[name].clone()); cx[open] = false; })));
            let d = if restore { d.restore_focus_to(target) } else { d };
            let d = if focus_title { d.focus_title() } else { d };
            let d = if backdrop_filter {
                d.should_close_on_outside_press(move |cx, target| target.is_some() && cx[allow_backdrop])
            } else { d };
            let d = if restore_with {
                let next = cx[target];
                d.restore_focus_with(move |_| next.map_or(craft_ui::focus::Restore::Default, craft_ui::focus::Restore::Target))
            } else { d };
            if centered { d.centered().into() } else { d.into() }
        }))
        .child(rx::show(move |cx| cx[restore] && !cx[missing]).then(move |_| Button::new(M::NextPerson).id(Ids::Beside).node_ref(target).into()))
        .child(rx::show(move |cx| cx[additions] && cx[added]).then(|_| Button::new(M::AddedOutsideDialog).into()))
        .child(rx::show(move |cx| cx[additions]).then(move |_| toaster(notifications)))
        .child(rx::show(move |cx| cx[additions] && cx[added]).then(|_| rx::portal(
            rx::div().role(Role::Status).aria_label(M::DialogTopLayerUpdate).aria_top_layer().visually_hidden()
        )))
        .child(said(move |cx| match &cx[saved] { Some(n) => M::SavedName(n.clone()), None => M::NothingChosen }));
    let ordinary = rx::column().child(profile.style_with(move |cx, s| if cx[scroll_demo] { s.hidden() } else { s }))
        .child(rx::show(move |cx| cx[scroll_demo]).then(|rx::Row { cx, .. }| dialog_stack(cx).into()));
    let canvas = rx::column()
        .child(ordinary.style_with(move |cx, style| if cx[sample] == 0 { style } else { style.hidden() }))
        .child(dynamic(move |cx| (cx[sample], cx[fallback]), |cx, (sample, fallback)| dialog_focus_example(cx, sample, fallback == 1)))
        .into();
    let code = cx.derive(move |cx| {
        match cx[sample] {
            0 => {}
            1 => return "Popover::new().dialog().labelled_by_ref(heading)\n    .trigger(Button::new(\"Get help\"))\n    .content_element(|_| column()\n        .child(div().role(Role::Heading(2)).node_ref(heading).child(label(\"Account help\")))\n        .child(help_detail()))".into(),
            2 => return "let open = cx.input(true);\nPopover::new().open(open).dialog().label(\"Mounted overlay\")\n    .trigger(Button::new(\"Overlay trigger\"))\n    .content_element(|_| div().child(close_button(open)))".into(),
            3 => return "let open = cx.input(true);\nSelect::new(selected).items([Cat]).open(open)\n    .accessibility_label(\"Overlay trigger\")".into(),
            4 => return "let open = cx.input(true);\nDialog::new(open).title(\"Mounted overlay\")\n    .content_element(|_| div().child(close_button(open)))\n    .restore_focus_with(move |context| context.default_target\n        .or_else(|| trigger.peek()).map_or(Restore::Default, Restore::Target))".into(),
            5 => return format!("DropdownMenu::new().trigger(Button::new(\"Alpha actions\"))\n    .menu(|menu| menu.item(\"Delete row\", |cx| cx[removed] = true){})", if cx[fallback] == 1 { "\n        .restore_focus_to(rows)" } else { "" }),
            _ => return format!("Dialog::new(open).title(\"Confirm deletion\")\n    .content_element(|_| div().child(Button::new(\"Delete row\").auto_focus()\n        .on_click(|cx| cx[removed] = true))){}", if cx[fallback] == 1 { "\n    .restore_focus_to(rows)" } else { "" }),
        }
        if cx[scroll_demo] {
            return "Dialog::new(lower).title(\"Lower dialog\").centered()\n    .content_element(|_| column().child(Button::new(\"Open upper dialog\")\n        .on_click(|cx| cx[upper] = true)))\nDialog::new(upper).title(\"Upper dialog\").centered()\n    .content_element(|_| column().child(Button::new(\"Close lower dialog\")\n        .on_click(|cx| cx[lower] = false)))".into();
        }
        let mut body = String::from("column().gap_2()\n        .child(TextInput::new(name).label(\"Display name\"))");
        if cx[actions] {
            body += "\n        .child(Button::new(\"Focus outside\").on_click(focus_opener))\n        .child(show(|cx| !cx[removed]).then(|_| Button::new(\"Remove focused button\").on_click(|cx| cx[removed] = true).into()))";
            if cx[restore] { body += "\n        .child(Button::new(\"Remove restoration target\").on_click(|cx| cx[missing] = true))"; }
            body += "\n        .child(Button::new(\"Remove opener\").on_click(|cx| cx[opener_removed] = true))";
        }
        if cx[tab_keys] || cx[auto_focus] {
            body += "\n        .child(Button::new(\"Disabled control\").disabled(|_| true))\n        .child(button().tab_stop(|_| false).child(label(\"Programmatic focus only\")))\n        .child(button().hidden().child(label(\"Hidden control\")))\n        .child(TextInput::new(note).label(\"Profile note\").select_all_on_tab()";
            body += if cx[auto_focus] { ".auto_focus())" } else { ")" };
        }
        if cx[additions] { body += "\n        .child(Button::new(\"Add dialog content\").outline().on_click(add_beside_and_inside))"; }
        if cx[date_range] { body += "\n        .child(DatePicker::new(dates).editable().month(april))"; }
        if cx[backdrop_filter] { body += "\n        .child(Button::new(\"Allow backdrop dismissal\").outline().on_click(|cx| cx[allow_backdrop] = true))"; }
        body += match cx[radio] {
            1 => "\n        .child(Form::new().child(column().child(plans).child(channels)))",
            2 => "\n        .child(column().child(plans).child(channels))",
            3 => "\n        .child(RadioGroup::new(plan)\n            .option(0, \"Free\").option(1, \"Team\").option(2, \"Enterprise\"))",
            _ => "",
        };
        if cx[nested] { body += "\n        .child(Button::new(\"Preferences\").outline().on_click(|cx| cx[preferences] = true))\n        .child(Dialog::new(preferences).title(\"Preferences\").centered().not_closable().keyboard(true)\n            .content_element(preferences_form))"; }
        let mut code = format!("Dialog::new(open).title(\"Profile\")\n    .content(|_| {body}\n        .into())\n    .footer_element(|_| row().gap_2().justify_end()\n        .child(Button::new(\"Cancel\").ghost().on_click(|cx| cx[open] = false))\n        .child(Button::new(\"Save\").primary().on_click(|cx| save(cx))))");
        if cx[centered] { code += "\n    .centered()"; }
        if cx[restore] { code += if cx[missing] { "\n    .restore_focus_to(next_person) // which is gone" } else { "\n    .restore_focus_to(next_person)" }; }
        if cx[focus_title] { code += "\n    .focus_title()"; }
        if cx[backdrop_filter] { code += "\n    .should_close_on_outside_press(|cx, target| target.is_some() && cx[allow_backdrop])"; }
        if cx[restore_with] { code += "\n    .restore_focus_with(move |_| next.map_or(Restore::Default, Restore::Target))"; }
        if cx[auto_focus] { code += "\nDropdownMenu::new().trigger(Button::new(\"Profile actions\").outline())\n    .menu(|menu| menu.item(\"Change display name\", |cx| cx[open] = true))"; }
        code
    });
    let own = move |cx: &rx::Ctx<'b>| cx[sample] == 0;
    let profile = move |cx: &rx::Ctx<'b>| own(cx) && !cx[scroll_demo];
    Parts { canvas, code, controls: alloc::vec![
        choice(sample, Arg::Sample, &[
            DialogCopy::Profile, DialogCopy::HeadingPopover, DialogCopy::OpenPopover, DialogCopy::OpenSelect,
            DialogCopy::OpenModal, DialogCopy::MenuDelete, DialogCopy::ModalDelete,
        ]),
        choice(fallback, Arg::RestoringScope, &[DialogCopy::DefaultReturn, DialogCopy::ReturnToRecords]).when(move |cx| cx[sample] >= 5),
        bool_arg(centered, Arg::Centered).when(profile), bool_arg(restore, Arg::ChildFocus).when(profile), bool_arg(missing, Arg::Empty).when(move |cx| profile(cx) && cx[restore]), bool_arg(actions, Arg::Actions).when(profile),
        bool_arg(tab_keys, Arg::TabKeys).when(move |cx| profile(cx) && !cx[auto_focus]), bool_arg(nested, Arg::Nested).when(profile),
        bool_arg(auto_focus, Arg::AutoFocus).when(profile), bool_arg(focus_title, Arg::FocusTitle).when(profile), bool_arg(additions, Arg::Removable).when(profile), bool_arg(restore_with, Arg::Action).when(move |cx| profile(cx) && cx[restore]),
        bool_arg(scroll_demo, Arg::Scrollbar).when(own), bool_arg(date_range, Arg::Range).when(profile), bool_arg(backdrop_filter, Arg::BackdropFilter).when(profile),
        choice(radio, Arg::Choose, &[M::ModeNone, M::DialogRadioForm, M::DialogRadioStandalone, M::DialogRadioUnselected]).when(profile),
    ] }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
enum StackDialog { Lower, Upper }
impl Names<kind::Id> for StackDialog {}

fn dialog_stack<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    let (lower, upper) = (cx.input(false), cx.input(false));
    let offset = cx.input((0.0, 0.0));
    rx::column().gap_2().items_start()
        .child(Button::new(M::OpenLowerDialog).on_click(move |cx| cx[lower] = true))
        .child(rx::column().id(Ids::Scroller).h(px(110.0)).w(px(180.0)).scroll_y().scroll_offset(offset).child(lines(M::FolderN)))
        .child(rx::div().id(Ids::Count).text_sm().child(rx::text(move |cx| M::DialogScrollPosition(libm::roundf(cx[offset].1) as u64))))
        .child(Dialog::new(lower).title(M::LowerDialog).id(StackDialog::Lower).centered()
            .content_element(move |_| rx::column().child(Button::new(M::OpenUpperDialog).on_click(move |cx| cx[upper] = true))))
        .child(Dialog::new(upper).title(M::UpperDialog).id(StackDialog::Upper).centered()
            .content_element(move |_| rx::column().child(Button::new(M::CloseLowerDialog).on_click(move |cx| cx[lower] = false))))
}

#[messages]
pub enum DialogCopy {
    #[text("Edit profile dialog")] Profile,
    #[text("Help popover")] HeadingPopover,
    #[text("Popover already open")] OpenPopover,
    #[text("Select already open")] OpenSelect,
    #[text("Modal already open")] OpenModal,
    #[text("Menu row deletion")] MenuDelete,
    #[text("Modal row deletion")] ModalDelete,
    #[text("Default focus return")] DefaultReturn,
    #[text("Return to records")] ReturnToRecords,
    #[text("Get help")] GetHelp,
    #[text("Account help")] AccountHelp,
    #[text("Contact support for help accessing your account.")] HelpDetail,
    #[text("Outside the help popover")] OutsideHelp,
    #[text("Mount open overlay without focus")] MountUnfocused,
    #[text("Show open overlay")] ShowOverlay,
    #[text("Overlay trigger")] Trigger,
    #[text("Mounted overlay")] Overlay,
    #[text("Close mounted overlay")] CloseOverlay,
    #[text("Cat")] Cat,
    #[text("Alpha actions")] Alpha,
    #[text("Beta actions")] Beta,
    #[text("Records")] Records,
    #[text("Confirm deletion")] Confirm,
    #[text("Delete row")] Delete,
}

fn dialog_focus_example<'b>(cx: &mut rx::Ui<'b>, sample: u8, fallback: bool) -> rx::View<'b> {
    match sample {
        1 => {
            let heading = cx.node_ref();
            rx::row().gap_2().items_start()
                .child(Popover::new().dialog().labelled_by_ref(heading).trigger(Button::new(DialogCopy::GetHelp))
                    .content_element(move |_| rx::column().gap_2().w(px(220.0))
                        .child(rx::div().role(Role::Heading(2)).node_ref(heading.within()).font_semibold().child(rx::label(DialogCopy::AccountHelp)))
                        .child(rx::label(DialogCopy::HelpDetail))))
                .child(Button::new(DialogCopy::OutsideHelp)).into()
        }
        2..=4 => initially_open_overlay(cx, sample),
        5..=6 => removable_overlay_row(cx, sample == 5, fallback),
        _ => ().into(),
    }
}

fn initially_open_overlay<'b>(cx: &mut rx::Ui<'b>, sample: u8) -> rx::View<'b> {
    let mounted = cx.input(false);
    rx::column().gap_2().items_start()
        .child(rx::div().id(Ids::Control).p_2().border_1().on(rx::Click, move |cx, _| cx[mounted] = true)
            .child(rx::label(DialogCopy::MountUnfocused)))
        .child(Button::new(DialogCopy::ShowOverlay).on_click(move |cx| cx[mounted] = true))
        .child(rx::show(move |cx| cx[mounted]).then(move |rx::Row { cx, .. }| {
            let open = cx.input(true);
            match sample {
                2 => Popover::new().open(open).dialog().label(DialogCopy::Overlay).trigger(Button::new(DialogCopy::Trigger))
                    .content_element(move |_| rx::div().child(Button::new(DialogCopy::CloseOverlay).on_click(move |cx| cx[open] = false))).into(),
                3 => {
                    let selected = cx.input(None::<DialogCopy>);
                    Select::new(selected).items([DialogCopy::Cat]).open(open).accessibility_label(DialogCopy::Trigger).into()
                }
                _ => {
                    use craft_ui::focus::Restore;
                    let anchor = cx.node_ref();
                    let fallback = rx::HostCell::new(None);
                    let trigger = fallback.clone();
                    cx.effect(move |cx| cx[anchor], move |_, el| fallback.set(el));
                    rx::column().items_start().child(Button::new(DialogCopy::Trigger).node_ref(anchor).on_click(move |cx| cx[open] = true))
                        .child(Dialog::new(open).title(DialogCopy::Overlay).content_element(move |_| {
                            rx::div().child(Button::new(DialogCopy::CloseOverlay).auto_focus().on_click(move |cx| cx[open] = false))
                        }).restore_focus_with(move |context| {
                            context.default_target.or_else(|| trigger.peek()).map_or(Restore::Default, Restore::Target)
                        })).into()
                }
            }
        })).into()
}

fn removable_overlay_row<'b>(cx: &mut rx::Ui<'b>, menu: bool, fallback: bool) -> rx::View<'b> {
    let rows = cx.node_ref();
    let removed = cx.input(false);
    rx::column().gap_2().items_start().role(Role::Group).aria_label(DialogCopy::Records).focusable().tab_stop(|_| false).node_ref(rows)
        .child(rx::show(move |cx| !cx[removed]).then(move |rx::Row { cx, .. }| {
            let open = cx.input(false);
            if menu {
                DropdownMenu::new().trigger(Button::new(DialogCopy::Alpha)).menu(move |menu| {
                    let menu = menu.item(DialogCopy::Delete, move |cx| cx[removed] = true);
                    if fallback { menu.restore_focus_to(rows.within()) } else { menu }
                }).into()
            } else {
                let dialog = Dialog::new(open).title(DialogCopy::Confirm)
                    .content_element(move |_| rx::div().child(Button::new(DialogCopy::Delete).auto_focus().on_click(move |cx| cx[removed] = true)));
                let dialog = if fallback { dialog.restore_focus_to(rows.within()) } else { dialog };
                rx::column().items_start()
                    .child(Button::new(DialogCopy::Alpha).on_click(move |cx| cx[open] = true))
                    .child(dialog).into()
            }
        }))
        .child(Button::new(DialogCopy::Beta)).into()
}

pub(super) const ALERT_DIALOG: Spec = Spec {
    group: Group::Overlays, title: M::AlertDialogStory, name: "Alert dialog", key: "alert dialog confirm destructive", icon: GalleryIcon::AlertDialog, about: M::AlertDialogAbout,
    parts: alert_dialog,
};

fn alert_dialog<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let open = cx.input(false);
    let answer = cx.input(None::<bool>);
    let danger = cx.input(true);
    let detail = cx.input(0u8);
    let description = cx.node_ref();
    let canvas = rx::column().gap_3().items_start()
        .child(Button::new(M::DeleteProject).danger().id(Ids::Subject).on_click(move |cx| cx[open] = true))
        .child(dynamic(move |cx| (cx[danger], cx[detail]), move |_, (danger, detail)| {
            let mut a = AlertDialog::new(open).title(M::DeleteProjectQ).ok_text(M::DeleteIt).cancel_text(M::CancelIt)
                .on_ok(move |cx| cx[answer] = Some(true))
                .on_cancel(move |cx| cx[answer] = Some(false));
            if detail > 0 { a = a.description(M::AlertStandardText); }
            if detail == 2 {
                a = a.described_by(description).content_element(move |_| {
                    rx::div().role(Role::Text).node_ref(description).child(rx::label(M::AlertAlternateText))
                });
            }
            if danger { a.danger().into() } else { a.into() }
        }))
        .child(said(move |cx| match cx[answer] { Some(true) => M::Deleted, Some(false) => M::NotDeleted, None => M::NothingChosen }))
        .into();
    let code = cx.derive(move |cx| format!("AlertDialog::new(open).title(\"Delete this project?\")\n    .ok_text(\"Delete\"){}\n    .cancel_text(\"Cancel\")\n    .on_ok(|cx| delete(cx))\n    .on_cancel(|cx| cx[answer] = Some(false)){}", if cx[danger] { ".danger()" } else { "" }, match cx[detail] {
        1 => "\n    .description(\"The project will move to the trash.\")",
        2 => "\n    .description(\"The project will move to the trash.\")\n    .described_by(description)\n    .content_element(|_| div().role(Role::Text).node_ref(description)\n        .child(label(\"The project and its shared links will be removed.\")))",
        _ => "",
    }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(danger, Arg::Danger), choice(detail, Arg::Description, &[M::AlertNoDetail, M::AlertStandardDetail, M::AlertAlternateDetail])] }
}

pub(super) const POPOVER: Spec = Spec {
    group: Group::Overlays, title: M::PopoverStory, name: "Popover", key: "popover popup panel", icon: GalleryIcon::Popover, about: M::PopoverAbout,
    parts: popover,
};

/// Where the focus goes back to, by the order of the story's choice.
fn restored(kind: u8, details: craft_ui::focus::RestoreContext, before: Option<craft_ui::view::ElementRef>) -> craft_ui::focus::Restore {
    use craft_ui::focus::Restore;
    match kind {
        1 => before.map_or(Restore::Default, Restore::Target),
        2 => details.default_target.map_or(Restore::Default, Restore::Target),
        3 => Restore::Default,
        4 => Restore::Skip,
        _ => details.default_target.or(before).map_or(Restore::Default, Restore::Target),
    }
}

fn popover<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let unread = cx.input(false);
    let example = cx.input(0u8);
    let (named, dismiss) = (cx.input(false), cx.input(0u8));
    let (scope, scope_open, scope_focus, between) = (cx.input(false), cx.input(false), cx.input(0u8), cx.input(false));
    let (explicit, siblings) = (cx.input(false), cx.input(false));
    let before = cx.node_ref();
    let (scope_opener, opener_removed, restore_with, parent_scope) = (cx.node_ref(), cx.input(false), cx.input(0u8), cx.input(false));
    let popover_destination = cx.node_ref();
    let (protect_beside, beside) = (cx.input(false), cx.node_ref());
    let isolate = cx.input(false);
    let restore_report = rx::HostCell::new(None);
    let report = restore_report.clone();
    // Lines under the trigger and beside it, to scroll.
    let filters = rx::column().gap_3().items_start()
        .child(rx::row().gap_4().items_start()
            // The trigger in a scroll area of its own: scrolling it closes the popover.
            .child(rx::column().id(Ids::Scroller).h(px(140.0)).w(px(180.0)).scroll_y().gap_2().p_1()
                .child(dynamic(move |cx| (cx[named], cx[dismiss], cx[restore_with], cx[protect_beside], cx[isolate]), move |cx, (named, dismiss, restore_with, protect_beside, isolate)| {
                    let mut p = Popover::new().dialog().trigger(Button::new(M::Filters).outline().icon(IconName::Filter).id(Ids::Subject))
                        .content_element(move |_| rx::column().p_3().gap_2()
                            .child(rx::div().id(Ids::Heading).text_sm().font_semibold().child(rx::label(M::FilterBy)))
                            .child(Checkbox::new(unread).label(M::OnlyUnread))
                            // Its own scrolling list: scrolling it keeps it open.
                            .child(rx::column().id(Ids::Inner).h(px(60.0)).scroll_y().gap_1().child(lines(M::LabelN))));
                    if named { p = p.label(M::FilterOptions); }
                    if isolate { p = p.isolate_accessibility(); }
                    if protect_beside {
                        p = p.should_close_on_outside_press(move |cx, target| {
                            !cx[beside].zip(target).is_some_and(|(outside, pressed)| outside.contains(pressed))
                        });
                    }
                    if restore_with != 0 {
                        let destination = cx[popover_destination];
                        p = p.restore_focus_with(move |details| restored(restore_with, details, destination));
                    }
                    p = match dismiss { 1 => p.dismiss_label(M::CloseFilters), 2 => p.dismiss_labelled_by(Ids::Heading), _ => p };
                    p.into()
                }))
                .child(lines(M::FolderN)))
            // A scroll area beside it: scrolling it keeps the popover open.
            .child(rx::column().id(Ids::Beside).node_ref(beside).h(px(140.0)).w(px(160.0)).scroll_y().p_1().child(lines(M::ActivityN))))
        .child(Button::new(M::ScopeBefore).outline().node_ref(popover_destination))
        .child(said(move |cx| if cx[unread] { M::On } else { M::Off }));
    let scope_demo = dynamic(move |cx| (cx[scope_focus], cx[between], cx[explicit], cx[restore_with], cx[parent_scope]), move |_, (focus, between, explicit, restore_with, parent_scope)| {
        let report = report.clone();
        let panel = rx::show(move |cx| cx[scope_open]).then(move |rx::Row { cx, .. }| {
            let mut root = rx::column().items_start().gap_2().p_2();
            root = if matches!(focus, 0 | 4) { root.focus_scope() } else { root.restoring_focus_scope() };
            if explicit { root = root.restore_focus_to(before); }
            if restore_with != 0 {
                use craft_ui::focus::{Modality, RestoreContext};
                let (before, opener) = (cx[before], cx[scope_opener]);
                let report = report.clone();
                root = root.restore_focus_with(move |details: RestoreContext| {
                    let modality = match details.modality { Modality::Keyboard => "keyboard", Modality::Pointer => "pointer", Modality::Virtual => "virtual" };
                    let target = match details.default_target {
                        None => "no target",
                        Some(target) if Some(target) == opener => "opener",
                        Some(target) if Some(target) == before => "first control",
                        Some(_) => "another control",
                    };
                    let calls = report.peek().map_or(0, |(n, _, _)| n) + 1;
                    report.set(Some((calls, modality, target)));
                    restored(restore_with, details, before)
                });
            }
            for (index, label) in [M::ScopeFirst, M::ScopeMiddle, M::ScopeLast].into_iter().enumerate() {
                let mut button = Button::new(label).outline();
                if matches!((focus, index), (1, 0) | (2 | 4, 2)) { button = button.auto_focus(); }
                if restore_with != 0 && index == 0 { button = button.on_click(move |cx| cx[scope_open] = false); }
                if restore_with != 0 && index == 1 { button = button.on_click(move |cx| cx[opener_removed] = true); }
                root = root.child(button);
            }
            root.into()
        });
        let mut root = rx::column().gap_2().items_start().on(rx::KeyDown, move |cx, event| {
            if cx[scope_open] && event.is(craft_ui::events::Key::Escape) {
                cx[scope_open] = false;
                event.stop_propagation();
            }
        }).child(Button::new(M::ScopeBefore).outline().node_ref(before))
            .child(rx::show(move |cx| !cx[opener_removed]).then(move |_| {
                Button::new(M::ScopeTrigger).node_ref(scope_opener).on_click(move |cx| { cx[scope_open] = !cx[scope_open]; }).into()
            }));
        let after = Button::new(M::ScopeAfter).outline().on_click(move |cx| cx[scope_open] = false);
        root = if between { root.child(panel).child(after) } else { root.child(after).child(panel) };
        if parent_scope { root = root.restoring_focus_scope(); }
        root.into()
    });
    let ordinary = rx::column().child(filters.style_with(move |cx, s| if cx[scope] { s.hidden() } else { s }))
        .child(rx::div().style_with(move |cx, s| if cx[scope] && !cx[siblings] { s } else { s.hidden() }).child(scope_demo)
            .child(rx::div().id(Ids::Count).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| match restore_report.get(cx) {
                Some((calls, modality, target)) => M::ScopeRestoreReport(calls, modality.into(), target.into()),
                None => M::NothingChosen,
            }))))
        .child(rx::show(move |cx| cx[scope] && cx[siblings]).then(move |rx::Row { cx, .. }| {
            let second = cx.node_ref();
            rx::column().gap_3().on(rx::KeyDown, move |cx, event| {
                if event.is(craft_ui::events::Key::Escape) {
                    cx[siblings] = false;
                    event.stop_propagation();
                }
            })
                .child(rx::column().gap_2().containing_focus_scope().on(rx::KeyDown, move |cx, event| {
                    if event.is(craft_ui::events::Key::Home) && let Some(target) = cx[second] {
                        target.focus();
                        event.stop_propagation();
                    }
                }).child(Button::new(M::ScopeFirst)).child(Button::new(M::ScopeMiddle))
                    .child(rx::button().hidden().child(rx::label(M::HiddenControl)))
                    .child(Button::new(M::ScopeLast)))
                .child(rx::column().gap_2().containing_focus_scope()
                    .child(Button::new(M::SecondScopeFirst).node_ref(second)).child(Button::new(M::SecondScopeSecond))
                    .child(Button::new(M::SecondScopeLast))).into()
        }));
    let canvas = rx::column()
        .child(ordinary.style_with(move |cx, style| if cx[example] == 0 { style } else { style.hidden() }))
        .child(dynamic(move |cx| cx[example], move |cx, mode| {
            rx::div().on(rx::KeyDown, move |cx, event| {
                if event.is(craft_ui::events::Key::Escape) {
                    cx[example] = 0;
                    event.stop_propagation();
                }
            }).child(focus_example(cx, mode)).into()
        }))
        .into();
    let code = cx.derive(move |cx| {
        match cx[example] {
            0 => {}
            kind @ 1..=3 => return format!("column().containing_focus_scope()\n    .child(parent{})\n    .child(portal({}\n        .child(child_one).child(child_two)))", if kind == 1 { "" } else { ".auto_focus()" }, if kind == 2 { "column()" } else { "column().containing_focus_scope()" }),
            kind @ 4..=5 => return format!("column().containing_focus_scope()\n    .child(parent.auto_focus())\n    .child({}\n        .child(child_one).child(child_two).child(child_three))", if kind == 4 { "column()" } else { "column().restoring_focus_scope()" }),
            6 => return "column().child(before)\n    .child(show(|cx| cx[mounted]).then(|_|\n        div().restoring_focus_scope().child(Button::new(\"Inside the scope\")).into()))\n    .child(after)".into(),
            kind @ 7..=9 => return format!("column().child(popover_trigger)\n    .child(show(|cx| cx[panel_open]).then(|_|\n        div(){}.child(panel_action).into()))\n    .child(show(|cx| cx[popover_open]).then(|_|\n        portal(column().restoring_focus_scope().child(popover_action))))", match kind { 7 => "", 8 => ".restoring_focus_scope()", _ => ".restoring_focus_scope()\n            .restore_focus_with(|_| Restore::Skip)" }),
            _ => return "// The menu closes and the dialog, a sibling, opens in one press.\nshow(|cx| cx[menu]).then(|_| portal(column().modal().role(Role::Menu)\n    .child(Button::new(\"Open replacement dialog\")\n        .on_click(|cx| { cx[menu] = false; cx[dialog] = true; }))))\nshow(|cx| cx[dialog]).then(|_| portal(column().modal().role(Role::Dialog)\n    .child(Button::new(\"Close replacement dialog\")\n        .on_click(|cx| cx[dialog] = false))))".into(),
        }
        if cx[scope] && cx[siblings] {
            return "column().containing_focus_scope()\n    .child(first).child(middle).child(hidden).child(last)\ncolumn().containing_focus_scope()\n    .child(second_first).child(second_middle).child(second_last)".into();
        }
        let with = ["", "\n    .restore_focus_with(move |_| before.map_or(Restore::Default, Restore::Target))",
            "\n    .restore_focus_with(|details| details.default_target.map_or(Restore::Default, Restore::Target))",
            "\n    .restore_focus_with(|_| Restore::Default)", "\n    .restore_focus_with(|_| Restore::Skip)",
            "\n    .restore_focus_with(move |details| details.default_target.or(before)\n        .map_or(Restore::Default, Restore::Target))"][cx[restore_with] as usize];
        if cx[scope] {
            let focus = cx[scope_focus];
            let kind = if matches!(focus, 0 | 4) { "focus_scope" } else { "restoring_focus_scope" };
            let own = if cx[explicit] { "\n    .restore_focus_to(before)" } else { "" };
            let scope = format!("column().{kind}(){own}{with}\n    .child(first{})\n    .child(middle)\n    .child(last{})", if focus == 1 { ".auto_focus()" } else { "" }, if matches!(focus, 2 | 4) { ".auto_focus()" } else { "" });
            let inner = scope.replace('\n', "\n    ");
            let outer = if cx[parent_scope] { ".restoring_focus_scope()" } else { "" };
            return if cx[between] { format!("column(){outer}\n    .child(before).child(trigger)\n    .child({inner})\n    .child(after)") } else { format!("column(){outer}\n    .child(before).child(trigger).child(after)\n    .child({inner})") };
        }
        format!("Popover::new().dialog(){}{}{}{}{}\n    .trigger(Button::new(\"Filters\").outline().icon(IconName::Filter))\n    .content_element(|_| column()\n        .child(div().id(Ids::Heading).child(label(\"Filter by\")))\n        .child(Checkbox::new(unread).label(\"Only unread\"))\n        .child(column().scroll_y().child(labels())))",
            if cx[named] { "\n    .label(\"Filter options\")" } else { "" },
            if cx[isolate] { "\n    .isolate_accessibility()" } else { "" },
            if cx[protect_beside] { "\n    .should_close_on_outside_press(|cx, target|\n        !cx[beside].zip(target).is_some_and(|(list, pressed)| list.contains(pressed)))" } else { "" },
            with,
            match cx[dismiss] { 1 => "\n    .dismiss_label(\"Close filters\")", 2 => "\n    .dismiss_labelled_by(Ids::Heading)", _ => "" })
    });
    let own = move |cx: &rx::Ctx<'b>| cx[example] == 0;
    let filter = move |cx: &rx::Ctx<'b>| own(cx) && !cx[scope];
    let one_scope = move |cx: &rx::Ctx<'b>| own(cx) && cx[scope] && !cx[siblings];
    Parts { canvas, code, controls: alloc::vec![
        choice(example, Arg::Sample, &[
            FocusCopy::Filters, FocusCopy::LaterPortal, FocusCopy::NonContainingPortal, FocusCopy::ContainingPortal,
            FocusCopy::InlineScope, FocusCopy::RestoringInline, FocusCopy::NoOpener,
            FocusCopy::IndependentPanel, FocusCopy::RestoringPanel, FocusCopy::CallbackPanel, FocusCopy::Replacement,
        ]),
        bool_arg(named, Arg::Label).when(filter), choice(dismiss, Arg::DismissName, &[M::KitDismiss, M::CloseFilters, M::DismissByHeading]).when(filter),
        bool_arg(protect_beside, Arg::OutsideFilter).when(filter), bool_arg(isolate, Arg::IsolateAccessibility).when(filter),
        bool_arg(scope, Arg::RestoringScope).when(own), choice(scope_focus, Arg::AutoFocus, &[M::ScopeDefaultFocus, M::ScopeFocusFirst, M::ScopeFocusLast, M::ScopeFocusOutside, M::ScopeEnterWithFocusedChild]).when(one_scope),
        bool_arg(between, Arg::ScopeBetween).when(one_scope), bool_arg(explicit, Arg::ChildFocus).when(one_scope),
        bool_arg(parent_scope, Arg::Contain).when(one_scope), bool_arg(siblings, Arg::Multiple).when(move |cx| own(cx) && cx[scope]), choice(restore_with, Arg::Action, &[
            M::ScopeRestoreNormal, M::ScopeRestoreFirst, M::ScopeRestoreDefault, M::ScopeRestoreAutomatic,
            M::ScopeRestoreSkip, M::ScopeRestoreFallback,
        ]).when(move |cx| own(cx) && !(cx[scope] && cx[siblings])),
    ] }
}

#[messages]
pub enum FocusCopy {
    #[text("Filter popover")] Filters,
    #[text("Delayed portal")] LaterPortal,
    #[text("Non-containing portal")] NonContainingPortal,
    #[text("Containing portal")] ContainingPortal,
    #[text("Inline scope")] InlineScope,
    #[text("Restoring inline scope")] RestoringInline,
    #[text("Scope without opener")] NoOpener,
    #[text("Independent panel")] IndependentPanel,
    #[text("Restoring panel")] RestoringPanel,
    #[text("Panel with callback")] CallbackPanel,
    #[text("Replacement dialog")] Replacement,
    #[text("Outside the scope")] Outside,
    #[text("Parent control")] Parent,
    #[text("Child one")] ChildFirst,
    #[text("Child two")] ChildSecond,
    #[text("Child three")] ChildThird,
    #[text("Before the scope")] Before,
    #[text("Inside the scope")] Inside,
    #[text("After the scope")] After,
    #[text("Mount scope")] Mount,
    #[text("Open sample popover")] OpenPopover,
    #[text("After popover")] AfterPopover,
    #[text("Panel")] Panel,
    #[text("Panel action")] PanelAction,
    #[text("Popover action")] PopoverAction,
    #[text("Save")] Save,
    #[text("Delete Alpha")] DeleteAlpha,
    #[text("Delete Beta")] DeleteBeta,
    #[text("Rows")] Rows,
    #[text("Confirm deletion")] ConfirmDeletion,
    #[text("Extra control")] Extra,
    #[text("Open sample menu")] OpenMenu,
    #[text("Open replacement dialog")] OpenDialog,
    #[text("Close replacement dialog")] CloseDialog,
}

fn focus_example<'b>(cx: &mut rx::Ui<'b>, mode: u8) -> rx::View<'b> {
    match mode {
        1..=5 => nested_focus_example(cx, mode),
        6 => {
            let mounted = cx.input(false);
            rx::column().gap_2().items_start()
                .child(rx::div().id(Ids::Control).p_2().border_1().on(rx::Click, move |cx, _| cx[mounted] = true).child(rx::label(FocusCopy::Mount)))
                .child(Button::new(FocusCopy::Before))
                .child(rx::show(move |cx| cx[mounted]).then(|_| {
                    rx::div().restoring_focus_scope().child(Button::new(FocusCopy::Inside)).into()
                }))
                .child(Button::new(FocusCopy::After)).into()
        }
        7..=9 => independent_panel_focus(cx, mode),
        10 => replacement_dialog_focus(cx),
        _ => ().into(),
    }
}

fn nested_focus_example<'b>(cx: &mut rx::Ui<'b>, mode: u8) -> rx::View<'b> {
    use craft_ui::events::Key;
    let mounted = cx.input(mode != 1);
    let mut parent = Button::new(FocusCopy::Parent);
    if mode != 1 { parent = parent.auto_focus(); }
    let portal = rx::portal(rx::show(move |cx| cx[mounted]).then(move |_| {
        let panel = rx::column().place(rx::At::overlay(|at| at.right(px(12.0)).top(px(56.0)))).p_2().gap_2()
            .bg(colors().background).border_1()
            .child(Button::new(FocusCopy::ChildFirst)).child(Button::new(FocusCopy::ChildSecond));
        if matches!(mode, 1 | 3) { panel.containing_focus_scope().into() } else { panel.into() }
    }));
    let inline = rx::column().gap_2().items_start()
        .child(Button::new(FocusCopy::ChildFirst)).child(Button::new(FocusCopy::ChildSecond)).child(Button::new(FocusCopy::ChildThird));
    let children: rx::View<'b> = match mode {
        4 => inline.into(),
        5 => inline.restoring_focus_scope().into(),
        _ => portal,
    };
    rx::column().items_start().gap_2().child(Button::new(FocusCopy::Outside))
        .child(rx::column().items_start().gap_2().containing_focus_scope()
            .on(rx::KeyDown, move |cx, event| {
                if event.is(Key::Home) {
                    cx[mounted] = true;
                    event.stop_propagation();
                }
            }).child(parent).child(rx::div().child(rx::div().child(children)))
        ).into()
}

fn independent_panel_focus<'b>(cx: &mut rx::Ui<'b>, mode: u8) -> rx::View<'b> {
    use craft_ui::a11y::Role;
    use craft_ui::focus::Restore;
    let (panel_open, popover_open, deleting, removed) = (cx.input(false), cx.input(false), cx.input(false), cx.input(false));
    let rows = cx.node_ref();
    rx::column().items_start().gap_2()
        .child(Button::new(FocusCopy::OpenPopover).on_click(move |cx| cx[popover_open] = !cx[popover_open]))
        .child(Button::new(FocusCopy::AfterPopover))
        .child(Button::new(FocusCopy::Panel).on_click(move |cx| cx[panel_open] = !cx[panel_open]))
        .child(rx::show(move |cx| cx[panel_open]).then(move |_| {
            let panel = rx::div().child(Button::new(FocusCopy::PanelAction));
            match mode {
                8 => panel.restoring_focus_scope().into(),
                9 => panel.restoring_focus_scope().restore_focus_with(|_| Restore::Skip).into(),
                _ => panel.into(),
            }
        }))
        .child(Button::new(FocusCopy::Save))
        .child(rx::column().items_start().gap_2().role(Role::List).aria_label(FocusCopy::Rows).focusable().tab_stop(|_| false).node_ref(rows)
            .child(rx::show(move |cx| !cx[removed]).then(move |_| {
                rx::div().role(Role::ListItem)
                    .child(Button::new(FocusCopy::DeleteAlpha).on_click(move |cx| cx[deleting] = true)).into()
            }))
            .child(rx::div().role(Role::ListItem).child(Button::new(FocusCopy::DeleteBeta))))
        .child(rx::show(move |cx| cx[popover_open]).then(move |_| {
            rx::portal(rx::column().place(rx::At::overlay(|at| at.right(px(12.0)).top(px(56.0)))).p_2()
                .border_1().bg(colors().background).restoring_focus_scope()
                .child(Button::new(FocusCopy::PopoverAction)))
        }))
        .child(rx::show(move |cx| cx[deleting]).then(move |rx::Row { cx, .. }| {
            let rows = cx[rows];
            rx::column().modal().role(Role::Dialog).restore_focus_with(move |info| {
                info.default_target.or(rows).map_or(Restore::Skip, Restore::Target)
            }).child(Button::new(FocusCopy::ConfirmDeletion).on_click(move |cx| {
                cx[removed] = true;
                cx[deleting] = false;
            })).into()
        })).into()
}

fn replacement_dialog_focus<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    let (menu, dialog) = (cx.input(false), cx.input(false));
    rx::column().items_start().gap_2()
        .child(Button::new(FocusCopy::Extra).auto_focus())
        .child(rx::column().items_start().gap_2()
            .child(Button::new(FocusCopy::OpenMenu).on_click(move |cx| cx[menu] = true))
            .child(rx::show(move |cx| cx[menu]).then(move |_| {
                rx::portal(rx::column().modal().role(craft_ui::a11y::Role::Menu)
                    .child(Button::new(FocusCopy::OpenDialog).on_click(move |cx| {
                        cx[menu] = false;
                        cx[dialog] = true;
                    })))
            }))
        ).child(rx::div().child(rx::show(move |cx| cx[dialog]).then(move |_| {
            rx::portal(rx::column().modal().role(craft_ui::a11y::Role::Dialog)
                .child(Button::new(FocusCopy::CloseDialog).on_click(move |cx| cx[dialog] = false)))
        }))).into()
}

pub(super) const TOOLTIP: Spec = Spec {
    group: Group::Overlays, title: M::TooltipStory, name: "Tooltip", key: "tooltip hint", icon: GalleryIcon::Tooltip, about: M::TooltipAbout,
    parts: tooltip,
};

fn tooltip<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (delay, close, pending) = (cx.input(0u8), cx.input(0u8), cx.input(false));
    let args = move |cx: &rx::Ctx<'b>| (cx[delay], cx[close]);
    // In a scroll area: scrolling it hides the tooltip.
    let canvas = rx::column().id(Ids::Scroller).h(px(160.0)).w_full().max_w(px(420.0)).scroll_y().child(dynamic(args, move |_, (delay, close)| {
        let mut tip = Tooltip::new(M::CopiesAddress);
        if let Some(ms) = [None, Some(0.0), Some(1000.0)][delay as usize] { tip = tip.delay(ms); }
        tip = tip.close_delay([0.0, 450.0, 1500.0][close as usize]);
        rx::row().gap_3().p_4().pt(px(40.0))
            .child(Button::new(M::CopyLink).outline().icon(IconName::Copy).tooltip_with(tip).loading_by(pending).id(Ids::Subject))
            .child(Button::new(M::SharePage).outline().tooltip(M::SendsPage))
            .into()
    })).child(rx::div().h(px(320.0))).into();
    let code = cx.derive(move |cx| format!("Button::new(\"Copy link\")\n    .tooltip_with(Tooltip::new(\"Copies the page's address\"){}{})\n    .loading(|_| {})\n// any element: with_tooltip(div().child(..), \"Hint\")",
        ["", ".delay(0.0)", ".delay(1000.0)"][cx[delay] as usize], ["", ".close_delay(450.0)", ".close_delay(1500.0)"][cx[close] as usize], cx[pending]));
    Parts { canvas, code, controls: alloc::vec![
        choice(delay, Arg::TipDelay, &[M::ThemeDelay, M::NoDelay, M::WaitsASecond]),
        choice(close, Arg::CloseDelay, &[M::ClosesAtOnce, M::ClosesSoon, M::ClosesLate]),
        bool_arg(pending, Arg::Loading),
    ] }
}

pub(super) const HOVER_CARD: Spec = Spec {
    group: Group::Overlays, title: M::HoverCardStory, name: "Hover card", key: "hover card preview profile", icon: GalleryIcon::HoverCard, about: M::HoverCardAbout,
    parts: hover_card,
};

fn hover_card<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (disabled, named_by) = (cx.input(false), cx.input(0u8));
    let canvas = rx::row().p_4().gap_3().items_center()
        .child(Button::new(M::PreviousPerson).ghost())
        .child(dynamic(move |cx| cx[named_by], move |_, named_by| {
            // A link-like name, reached by Tab.
            let name = rx::div().id(Ids::Subject).role(Role::Link).focusable().text_sm().font_medium().underline().child(rx::label(M::AdaLovelace));
            let card = HoverCard::new(name, |_| rx::column().p_3().gap_1().max_w(px(240.0))
                .child(rx::div().font_medium().id(Ids::Heading).child(rx::label(M::AdaHeading)))
                .child(rx::div().text_sm().child(rx::label(M::AdaCard)))
                .child(Button::new(M::FollowPerson).outline())
                .into())
                .disabled(move |cx| cx[disabled]);
            match named_by { 1 => card.label(M::ProfilePreview), 2 => card.labelled_by(Ids::Heading), _ => card }.into()
        }))
        .child(Button::new(M::NextPerson).ghost())
        .into();
    let code = cx.derive(move |cx| format!("HoverCard::new(div().role(Role::Link).focusable().child(label(\"Ada Lovelace\")), |_| column()\n    .child(div().id(Ids::Heading).child(label(\"Countess of Lovelace\")))\n    .child(label(\"Wrote the first program, in 1843.\"))\n    .child(Button::new(\"Follow\").outline()).into()){}\n    .disabled(|_| {})",
        ["", "\n    .label(\"Profile preview\")", "\n    .labelled_by(Ids::Heading)"][cx[named_by] as usize], cx[disabled]));
    Parts { canvas, code, controls: alloc::vec![bool_arg(disabled, Arg::Disabled), choice(named_by, Arg::NamedBy, &[M::ByTrigger, M::ByLabel, M::ByHeading])] }
}

pub(super) const SHEET: Spec = Spec {
    group: Group::Overlays, title: M::SheetStory, name: "Sheet", key: "sheet drawer panel slide", icon: GalleryIcon::Sheet, about: M::SheetAbout,
    parts: sheet,
};

#[craft_ui::messages]
pub enum SheetExample {
    #[text("Top")] Top,
    #[text("With trigger")] WithTrigger,
    #[text("Controlled without trigger")] Controlled,
    #[text("Uncontrolled without trigger")] Uncontrolled,
    #[text("Controlled with trigger")] ControlledTrigger,
    #[text("Apply requested close")] Apply,
    #[text("Sheet close requests: {0}")] Requests(u64),
    #[text("Trigger changes: {0}")] TriggerChanges(u64),
}

fn sheet<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let edge = cx.input(1u8);
    let mode = cx.input(0u8);
    let dismissible = cx.input(true);
    let restore_with = cx.input(false);
    let canvas = dynamic(move |cx| (cx[edge], cx[mode], cx[restore_with]), move |cx, (edge, mode, restore_with)| {
        let open = cx.input(mode != 0);
        let requested = cx.input(0u64);
        let trigger_changes = cx.input(0u64);
        let destination = cx.node_ref();
        let binding = match mode {
            0 => open.into_binding().on_change(move |cx, &opening| if !opening { cx[requested] += 1; }),
            2 => Binding::own(true).on_change(move |cx, &opening| if !opening { cx[requested] += 1; }),
            _ => Binding::split(move |cx| cx[open], move |cx, opening| if !opening { cx[requested] += 1; }),
        };
        let controlled = matches!(mode, 1 | 3);
        let mut canvas = rx::column().gap_3().items_start();
        if matches!(mode, 0 | 3) {
            canvas = canvas.child(Button::new(M::ShowCart).outline().id(Ids::Subject).on_click(move |cx| {
                cx[trigger_changes] += 1;
                cx[open] = true;
            }));
        }
        let edge = [Edge::Left, Edge::Right, Edge::Bottom, Edge::Top][edge as usize];
        let mut sheet = Sheet::new(binding).edge(edge).size(px(280.0)).title(M::YourCart)
            .on_close_request(move |cx, reason| cx[dismissible] || reason != craft_ui::components::CloseReason::Backdrop)
            .content_element(move |_| {
                let body = rx::div().text_sm().child(rx::label(M::TwoItems));
                if controlled { body.child(Button::new(SheetExample::Apply).on_click(move |cx| cx[open] = false)) } else { body }
            });
        if restore_with {
            let other = alloc::rc::Rc::new(core::cell::Cell::new(None));
            let observed = other.clone();
            cx.effect(move |cx| cx[destination], move |_, target| observed.set(target));
            sheet = sheet.restore_focus_with(move |_| other.get().map_or(craft_ui::focus::Restore::Default, craft_ui::focus::Restore::Target));
        }
        canvas.child(Button::new(M::ScopeBefore).outline().node_ref(destination))
            .child(rx::div().id(Ids::Value).child(rx::text(move |cx| SheetExample::Requests(cx[requested]))))
            .child(rx::div().id(Ids::Count).child(rx::text(move |cx| SheetExample::TriggerChanges(cx[trigger_changes]))))
            .child(sheet).into()
    });
    let code = cx.derive(move |cx| {
        let backdrop = if cx[dismissible] { "" } else { "\n    .on_close_request(|_, reason| reason != CloseReason::Backdrop)" };
        let binding = match cx[mode] {
            0 => "open.into_binding().on_change(count_closing)",
            2 => "Binding::own(true).on_change(count_closing)",
            _ => "Binding::split(|cx| cx[open], count_closing)",
        };
        let trigger = if matches!(cx[mode], 0 | 3) { "\nButton::new(\"Show cart\").outline().on_click(|cx| cx[open] = true)" } else { "" };
        let apply = if matches!(cx[mode], 1 | 3) { "\n        .child(Button::new(\"Apply requested close\").on_click(|cx| cx[open] = false))" } else { "" };
        let restore = if cx[restore_with] { "\n    .restore_focus_with(move |_| before.map_or(Restore::Default, Restore::Target))" } else { "" };
        format!("Sheet::new({binding}).edge(Edge::{}).size(px(280.0))\n    .title(\"Your cart\"){backdrop}{restore}\n    .content_element(|_| div().text_sm().child(label(\"Two items, ready to order.\")){apply}){trigger}", ["Left", "Right", "Bottom", "Top"][cx[edge] as usize])
    });
    Parts { canvas, code, controls: alloc::vec![
        choice(edge, Arg::SheetEdge, &[Text::from(M::LeftEdge), Text::from(M::RightEdge), Text::from(M::BottomEdge), Text::from(SheetExample::Top)]),
        choice(mode, Arg::Source, &[SheetExample::WithTrigger, SheetExample::Controlled, SheetExample::Uncontrolled, SheetExample::ControlledTrigger]),
        bool_arg(dismissible, Arg::Dismissible), bool_arg(restore_with, Arg::Action),
    ] }
}

pub(super) const CONTEXT_MENU: Spec = Spec {
    group: Group::Overlays, title: M::ContextMenuStory, name: "Context menu", key: "context menu right click", icon: GalleryIcon::ContextMenu, about: M::ContextMenuAbout,
    parts: context_menu,
};

fn context_menu<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let chosen = cx.input(None::<M>);
    let mac = super::mac_keys(cx);
    let item = move |label: M, icon: IconName| { let pick = label.clone(); MenuItem::new(label).icon(icon).on_click(move |cx| cx[chosen] = Some(pick.clone())) };
    let canvas = rx::column().gap_3().items_start()
        .child(ContextMenu::new().id(Ids::Subject)
            // A card that takes focus, so its menu opens from the keyboard too.
            .child(rx::div().role(craft_ui::a11y::Role::Button).aria_haspopup(craft_ui::a11y::Popup::Menu).aria_label(M::RightClickHere).w(px(240.0)).focusable().p_6().rounded_lg().border_1().border_dashed().text_sm().child(rx::label(M::RightClickHere)))
            .menu(move |menu| menu.entry(item(M::RenameIt, IconName::Pencil)).entry(item(M::DuplicateIt, IconName::Copy)).separator().entry(item(M::DeleteIt, IconName::Trash).destructive())))
        .child(said(move |cx| match &cx[chosen] { Some(m) => M::Chosen(craft_ui::strings::text(m)), None => M::NothingChosen }))
        .into();
    let code = cx.derive(|_| String::from("ContextMenu::new()\n    .child(card)\n    .menu(|menu| menu\n        .entry(MenuItem::new(\"Rename\").icon(IconName::Pencil))\n        .entry(MenuItem::new(\"Duplicate\").icon(IconName::Copy))\n        .separator()\n        .entry(MenuItem::new(\"Delete\").icon(IconName::Trash).destructive()))"));
    Parts { canvas, code, controls: alloc::vec![bool_arg(mac, Arg::Mac)] }
}

pub(super) const COMMAND: Spec = Spec {
    group: Group::Overlays, title: M::CommandStory, name: "Command palette", key: "command palette search actions", icon: GalleryIcon::CommandPalette, about: M::CommandAbout,
    parts: command,
};

fn command<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let open = cx.input(false);
    let ran = cx.input(None::<M>);
    let run = move |label: M, icon: IconName| { let what = label.clone(); Command::new(label, move |cx| cx[ran] = Some(what.clone())).icon(icon) };
    let canvas = rx::column().gap_3().items_start()
        .child(Button::new(M::SearchCommands).outline().icon(IconName::Search).id(Ids::Subject).on_click(move |cx| cx[open] = true))
        .child(CommandPalette::new(open).placeholder(M::SearchCommands)
            .commands([run(M::NewFile, IconName::File), run(M::OpenRecent, IconName::FolderOpen), run(M::ToggleTheme, IconName::Moon)]))
        .child(said(move |cx| match &cx[ran] { Some(m) => M::Ran(craft_ui::strings::text(m)), None => M::RanNothing }))
        .into();
    let code = cx.derive(|_| String::from("CommandPalette::new(open).placeholder(\"Search commands\").commands([\n    Command::new(\"New file\", |cx| new_file(cx)).icon(IconName::File),\n    Command::new(\"Open recent\", |cx| recent(cx)).icon(IconName::FolderOpen),\n    Command::new(\"Toggle theme\", |cx| theme(cx)).icon(IconName::Moon),\n])"));
    Parts { canvas, code, controls: alloc::vec![] }
}

