//! The navigation stories.

use crate::icons::GalleryIcon;
use alloc::format;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::IconName;
use crate::round;
use alloc::{string::String, vec::Vec};
use super::{Spec, Group, Parts, ArgControl, Ids, Arg, M, choice, bool_arg, text_arg};


pub(super) const STEPPER: Spec = Spec {
    group: Group::Navigation, title: M::Stepper, name: "Stepper", key: "stepper", icon: GalleryIcon::Stepper, about: M::StepperAbout,
    parts: stepper,
};

#[messages]
pub enum WizardMessage {
    #[text("Stepper")] Stepper,
    #[text("Wizard")] Wizard,
    #[text("Domain setup form")] DomainForm,
    #[text("Project setup form")] ProjectForm,
    #[text("Project setup")] Project,
    #[text("Project with ordered steps")] ProjectOrdered,
    #[text("Project with any step order")] ProjectRandom,
    #[text("Setup")] Setup,
    #[text("Domain")] Domain,
    #[text("DNS")] Dns,
    #[text("Advanced")] Advanced,
    #[text("Review")] Review,
    #[text("Domain panel")] DomainPanel,
    #[text("DNS panel")] DnsPanel,
    #[text("Advanced panel")] AdvancedPanel,
    #[text("Review panel")] ReviewPanel,
    #[text("Infer from the current step")] Inferred,
    #[text("No completed steps")] None,
    #[text("Unlisted step completed")] Unknown,
    #[text("Domain completed")] First,
    #[text("DNS completed")] Second,
    #[text("Domain and DNS completed")] FirstTwo,
    #[text("Advanced completed")] Third,
    #[text("Domain name")] DomainName,
    #[text("DNS record")] DnsRecord,
    #[text("Sender email")] SenderEmail,
    #[text("Enter a domain name.")] DomainError,
    #[text("Enter a DNS record.")] DnsError,
    #[text("Enter a valid email address.")] EmailError,
    #[text("Finish")] Finish,
    #[text("Email domain setup complete.")] DomainDone,
    #[text("Project details")] Details,
    #[text("Members")] Members,
    #[text("Project name")] Name,
    #[text("Member email")] Email,
    #[text("Enter a name for the project.")] NameError,
    #[text("Create project")] Create,
    #[text("Created {0} for {1}.")] Created(String, String),
    #[text("Progress markers")] ProgressMarkers,
    #[text("Standalone marker")] StandaloneMarker,
    #[text("Step A")] StepA,
    #[text("Custom")] CustomLabel,
    #[text("Custom step")] CustomStep,
    #[text("External")] ExternalLabel,
    #[text("Details")] ExternalDetail,
    #[text("External step")] ExternalStep,
    #[text("Use marker text")] ContentLabel,
    #[text("Use a custom label")] NameLabel,
    #[text("Use referenced labels")] ReferenceLabel,
    #[text("Use custom and referenced labels")] CombinedLabel,
}

use WizardMessage as W;

fn stepper<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let current = cx.input(1usize);
    let (vertical, readonly, navigation, skip, disabled, empty) = (cx.input(false), cx.input(false), cx.input(false), cx.input(false), cx.input(false), cx.input(false));
    let (example, completion) = (cx.input(0u8), cx.input(0u8));
    let (step_labels, autofocus, random) = (cx.input(false), cx.input(false), cx.input(false));
    // Kept here so that a setting that rebuilds the wizard keeps the name typed.
    let domain = cx.input(String::new());
    let canvas = rx::div().w_full().max_w(px(560.0)).child(dynamic(move |cx| {
        let example = cx[example];
        if example >= 2 { return (false, false, false, false, example, false, false, false, false); }
        (cx[vertical], example == 0 && cx[readonly], cx[navigation], cx[skip], example, cx[step_labels], cx[autofocus], cx[random], cx[completion] == 0)
    }, move |cx, (vertical, readonly, navigation, skip, example, step_labels, autofocus, random, infer)| {
        if example >= 6 { return progress_marker_sample(cx, example == 6); }
        if example > 1 { return wizard_forms(cx, example, disabled.within()); }
        if example == 1 {
            let (current, completion, disabled) = (current.within(), completion.within(), disabled.within());
            return wizard_steps(cx, current, completion, disabled, domain.within(), WizardExample { vertical, navigation, skip, labels: step_labels, autofocus, random, infer });
        }
        let steps = [Step::new(M::Cart), if skip { Step::new(M::Shipping).disabled() } else { Step::new(M::Shipping) }, Step::new(M::Payment), Step::new(M::DoneStep)];
        if readonly { return ProgressList::new(move |cx| if cx[empty] { None } else { Some(cx[current]) }).steps(steps).into(); }
        let mut s = Stepper::new(current).steps(steps).disabled(move |cx| cx[disabled]);
        if navigation { s = s.navigation_buttons(); }
        if vertical { s.vertical().into() } else { s.into() }
    })).into();
    let step = Binding::split(move |cx| cx[current] as f32, move |cx, step| cx[current] = round(step) as usize);
    let code = cx.derive(move |cx| {
        let off = if cx[disabled] { "\n    .disabled(|_| true)" } else { "" };
        let layout = String::from(if cx[vertical] { "\n    .vertical()" } else { "" }) + if cx[navigation] { "\n    .navigation_buttons()" } else { "" };
        let skip = if cx[skip] { ".disabled()" } else { "" };
        match cx[example] {
            0 => {}
            1 => {
                let mut code = format!("let current = cx.input({});\nStepper::new(current).label(\"Setup\")\n    .step(Step::new(\"Domain\"))\n    .step(Step::new(\"DNS\"){skip})\n    .step(Step::new(\"Advanced\"))\n    .step(Step::new(\"Review\"))\n    .panels({}){layout}{off}", cx[current],
                    match (cx[autofocus], cx[step_labels]) {
                        (false, _) => "|_, at| panel(at)",
                        (_, false) => "move |_, at| match at {\n        0 => TextInput::new(domain).label(\"Domain name\").auto_focus().into(),\n        _ => panel(at),\n    }",
                        _ => "move |_, at| match at {\n        0 => Field::new(\"Domain name\", TextInput::new(domain).auto_focus()).into(),\n        _ => panel(at),\n    }",
                    });
                code += ["", "\n    .completed(|_| vec![])", "\n    .completed(|_| vec![99])", "\n    .completed(|_| vec![0])", "\n    .completed(|_| vec![1])", "\n    .completed(|_| vec![0, 1])", "\n    .completed(|_| vec![2])"][cx[completion] as usize];
                if cx[random] { code += "\n    .allows_selecting_incomplete_steps()"; }
                if cx[step_labels] { code += "\n    .step_labelled_by_ref(0, domain_caption) // and the others by theirs"; }
                return code;
            }
            6 => return String::from("ProgressList::new(|_| Some(0))\n    .steps([Step::new(\"Step A\")])\n    .step_content(0, ProgressListItemContent::new(\"Step A\"))\n// Named otherwise: .label(\"Custom\"), .labelled_by_refs(external, detail)"),
            7 => return String::from("ProgressListItemContent::new(\"Step A\")\n// Named otherwise: .label(\"Custom step\"), .labelled_by_ref(external)"),
            forms => {
                let (name, steps) = if forms == 2 { ("Setup", "[\"Domain\", \"DNS\", \"Advanced\"]") } else { ("Project setup", "[\"Project details\", \"Members\", \"Review\"]") };
                let build = if forms <= 3 {
                    "\n    .completed(|cx| (0..cx[current]).collect())\n    .panels(|cx, at| Form::new()\n        .child(step_field(cx, at))\n        .child(Button::new(\"Next\").submit())\n        .on_submit(move |cx| cx[current] = at + 1).into())"
                } else { "\n    .completed(|cx| filled_steps(cx))\n    .navigation_buttons()\n    .panels(|cx, at| step_field(cx, at))" };
                return format!("let current = cx.input(0);\nStepper::new(current).label({name:?})\n    .steps({steps}.map(Step::new)){off}{build}{}", if forms == 5 { "\n    .allows_selecting_incomplete_steps()" } else { "" });
            }
        }
        let steps = format!("\n    .steps([Step::new(\"Cart\"), Step::new(\"Shipping\"){skip},\n            Step::new(\"Payment\"), Step::new(\"Done\")])");
        if cx[readonly] {
            return if cx[empty] { format!("ProgressList::new(|_| None){steps}") } else { format!("let current = cx.input({});\nProgressList::new(|cx| Some(cx[current])){steps}", cx[current]) };
        }
        format!("let current = cx.input({});\nStepper::new(current){steps}{layout}{off}", cx[current])
    });
    let simple = move |cx: &rx::Ctx<'b>| cx[example] == 0;
    let wizard = move |cx: &rx::Ctx<'b>| cx[example] == 1;
    let progress = move |cx: &rx::Ctx<'b>| simple(cx) && cx[readonly];
    let steps = move |cx: &rx::Ctx<'b>| cx[example] < 2 && !progress(cx);
    Parts { canvas, code, controls: alloc::vec![
        choice(example, Arg::Variant, &[W::Stepper, W::Wizard, W::DomainForm, W::ProjectForm, W::ProjectOrdered, W::ProjectRandom, W::ProgressMarkers, W::StandaloneMarker]),
        // The forms own their step: moving it from here would skip validation.
        ArgControl::new(Arg::Step, Slider::new(step).range(0.0, 3.0).step(1.0).label(Arg::Step.label()).id(Arg::Step))
            .when(move |cx| cx[example] < 2 && !(progress(cx) && cx[empty])),
        bool_arg(vertical, Arg::Vertical).when(steps), bool_arg(readonly, Arg::ReadOnly).when(simple), bool_arg(navigation, Arg::Actions).when(steps),
        bool_arg(skip, Arg::Skip).when(steps), bool_arg(disabled, Arg::Disabled).when(move |cx| cx[example] < 6 && !progress(cx)), bool_arg(empty, Arg::Empty).when(progress),
        choice(completion, Arg::Value, &[W::Inferred, W::None, W::Unknown, W::First, W::Second, W::FirstTwo, W::Third]).when(wizard),
        bool_arg(step_labels, Arg::LabelledBy).when(wizard), bool_arg(autofocus, Arg::AutoFocus).when(wizard), bool_arg(random, Arg::AllowsEmpty).when(wizard),
    ] }
}

fn progress_marker_sample<'b>(cx: &mut rx::Ui<'b>, in_list: bool) -> rx::View<'b> {
    let selection = cx.input(0u8);
    let (external, detail) = (cx.node_ref(), cx.node_ref());
    let caption = if in_list { W::ExternalLabel } else { W::ExternalStep };
    let control = TabBar::new(selection).pill().wrap()
        .tab(0, W::ContentLabel).tab(1, W::NameLabel).tab(2, W::ReferenceLabel).tab(3, W::CombinedLabel);
    let sample = dynamic(move |cx| cx[selection], move |_, selection| {
        let mut marker = ProgressListItemContent::new(W::StepA);
        if matches!(selection, 1 | 3) { marker = marker.label(if in_list { W::CustomLabel } else { W::CustomStep }); }
        if selection >= 2 {
            marker = if in_list { marker.labelled_by_refs(external.within(), detail.within()) } else { marker.labelled_by_ref(external.within()) };
        }
        if in_list {
            ProgressList::new(|_| Some(0)).steps([Step::new(W::StepA)]).step_content(0, marker).into()
        } else { marker.into() }
    });
    let mut root = rx::column().gap_3().child(control)
        .child(rx::div().role(Role::Text).aria_label(caption.clone()).node_ref(external).child(rx::label(caption)));
    if in_list {
        root = root.child(rx::div().role(Role::Text).aria_label(W::ExternalDetail).node_ref(detail).child(rx::label(W::ExternalDetail)));
    }
    root.child(sample).into()
}

struct WizardExample {
    vertical: bool,
    navigation: bool,
    skip: bool,
    labels: bool,
    autofocus: bool,
    random: bool,
    infer: bool,
}

fn wizard_steps<'b>(cx: &mut rx::Ui<'b>, current: rx::Input<'b, usize>, completion: rx::Input<'b, u8>, disabled: rx::Input<'b, bool>, domain: rx::Input<'b, String>, example: WizardExample) -> rx::View<'b> {
    let WizardExample { vertical, navigation, skip, labels, autofocus, random, infer } = example;
    let mut wizard = Stepper::new(current).label(W::Setup).disabled(move |cx| cx[disabled])
        .panels(move |_, at| match at {
            0 if autofocus && labels => Field::new(W::DomainName, TextInput::new(domain.within()).auto_focus()).into(),
            0 if autofocus => TextInput::new(domain.within()).label(W::DomainName).auto_focus().into(),
            _ => rx::label([W::DomainPanel, W::DnsPanel, W::AdvancedPanel, W::ReviewPanel][at].clone()).into(),
        });
    if !infer {
        wizard = wizard.completed(move |cx| match cx[completion] {
            2 => alloc::vec![99],
            3 => alloc::vec![0],
            4 => alloc::vec![1],
            5 => alloc::vec![0, 1],
            6 => alloc::vec![2],
            _ => alloc::vec![],
        });
    }
    if vertical { wizard = wizard.vertical(); }
    if navigation { wizard = wizard.navigation_buttons(); }
    if random { wizard = wizard.allows_selecting_incomplete_steps(); }
    let mut captions = rx::column();
    for (at, title) in [W::Domain, W::Dns, W::Advanced, W::Review].into_iter().enumerate() {
        let step = Step::new(title.clone());
        wizard = wizard.step(if at == 1 && skip { step.disabled() } else { step });
        if labels {
            let label = cx.node_ref();
            captions = captions.child(rx::div().role(Role::Text).aria_label(title.clone()).node_ref(label).child(rx::label(title)));
            wizard = wizard.step_labelled_by_ref(at, label);
        }
    }
    let root = rx::column().gap_3().child(wizard);
    if labels { root.child(captions).into() } else { root.into() }
}

fn email_address(value: &str) -> bool {
    let Some((name, host)) = value.split_once('@') else { return false };
    let Some((host, suffix)) = host.rsplit_once('.') else { return false };
    !name.is_empty() && !host.is_empty() && !suffix.is_empty() && !value.chars().any(|ch| ch.is_whitespace()) && !host.contains('@') && !suffix.contains('@')
}

fn wizard_forms<'b>(cx: &mut rx::Ui<'b>, example: u8, disabled: rx::Input<'b, bool>) -> rx::View<'b> {
    let current = cx.input(0usize);
    let (first, second, third) = (cx.input(String::new()), cx.input(String::new()), cx.input(String::new()));
    let finished = cx.input(false);
    let domain = example == 2;
    let validated = example <= 3;
    let random = example == 5;
    let names = if domain { [W::Domain, W::Dns, W::Advanced] } else { [W::Details, W::Members, W::Review] };
    let mut wizard = Stepper::new(current).steps(names.clone().map(Step::new)).label(if domain { W::Setup } else { W::Project }).disabled(move |cx| cx[disabled]);
    if validated {
        // Form submission, rather than step activation, is what advances
        // these examples. Completed steps stay revisitable.
        wizard = wizard.completed(move |cx| if cx[finished] { (0..3).collect() } else { (0..cx[current]).collect() });
    } else {
        wizard = wizard.completed(move |cx| {
            let first_ok = !cx[first].trim().is_empty();
            let mut completed = Vec::new();
            if first_ok { completed.push(0); }
            if email_address(&cx[second]) && (first_ok || random) { completed.push(1); }
            completed
        }).navigation_buttons();
        if random { wizard = wizard.allows_selecting_incomplete_steps(); }
    }
    let wizard = wizard.panels(move |_, at| {
        let (current, first, second, third, finished) = (current.within(), first.within(), second.within(), third.within(), finished.within());
        let (field_name, value, error, email) = match (domain, at) {
            (true, 0) => (W::DomainName, first, W::DomainError, false),
            (true, 1) => (W::DnsRecord, second, W::DnsError, false),
            (true, _) => (W::SenderEmail, third, W::EmailError, true),
            (false, 0) => (W::Name, first, W::NameError, false),
            (false, _) => (W::Email, second, W::EmailError, true),
        };
        let disabled = disabled.within();
        let mut content = rx::column().gap_3();
        if domain || at < 2 {
            let field = Field::new(field_name, TextInput::new(value).disabled(move |cx| cx[disabled]).on_change(move |cx, _| cx[finished] = false)).required();
            let field = if validated {
                field.error(move |cx| {
                    let valid = if email { email_address(&cx[value]) } else { !cx[value].trim().is_empty() };
                    (!valid).then(|| error.clone())
                })
            } else { field };
            content = content.child(field);
        } else {
            content = content.child(rx::label(W::ReviewPanel));
        }
        let final_step = at == 2;
        if validated {
            let nav = rx::row().gap_2()
                .child(Button::new(craft_ui::strings::KitMessage::Previous).disabled(move |cx| at == 0 || cx[disabled]).on_click(move |cx| cx[current] = at.saturating_sub(1)))
                .child(Button::new(if !final_step { KitMessage::Next.into() } else if domain { Text::from(W::Finish) } else { W::Create.into() }).disabled(move |cx| cx[disabled]).submit());
            let form = Form::new().child(content).child(nav).on_submit(move |cx| {
                if cx[disabled] { return; }
                if final_step { cx[finished] = true; } else { cx[current] = at + 1; }
            });
            rx::div().role(Role::Form).aria_label(names[at].clone()).child(form).into()
        } else {
            if final_step {
                content = content.child(Button::new(W::Create).disabled(move |cx| cx[disabled] || cx[first].trim().is_empty() || !email_address(&cx[second]))
                    .on_click(move |cx| cx[finished] = true));
            }
            content.into()
        }
    });
    rx::column().gap_3().child(wizard).child(rx::show(move |cx| cx[finished]).then_element(move |_| {
        rx::div().id(Ids::Value).role(Role::Status).live().child(rx::text(move |cx| {
            if domain { W::DomainDone } else { W::Created(cx[first].clone(), cx[second].clone()) }
        }))
    })).into()
}

pub(super) const BREADCRUMB: Spec = Spec {
    group: Group::Navigation, title: M::Breadcrumb, name: "Breadcrumb", key: "breadcrumb path trail", icon: GalleryIcon::Breadcrumb, about: M::BreadcrumbAbout,
    parts: breadcrumb,
};

/// The separators, by the order of the separator control.
const SEPARATORS: [(BreadcrumbSeparator, &str); 4] = [(BreadcrumbSeparator::Chevron, "Chevron"), (BreadcrumbSeparator::Slash, "Slash"), (BreadcrumbSeparator::Arrow, "Arrow"), (BreadcrumbSeparator::Dot, "Dot")];

fn breadcrumb<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let separator = cx.input(0u8);
    let went = cx.input(None::<M>);
    let (disabled, custom) = (cx.input(false), cx.input(false));
    let canvas = rx::div().gap_3()
        .child(dynamic(move |cx| (cx[separator], cx[disabled], cx[custom]), move |_, (separator, disabled, custom)| {
            let mut b = Breadcrumb::new().separator(SEPARATORS[separator as usize].0);
            for page in [M::Home, M::Library] {
                b = if disabled && page == M::Library { b.disabled_step(page) }
                    else { b.step(page.clone(), move |cx| cx[went] = Some(page.clone())) };
            }
            let b = if custom { b.label(M::Library) } else { b };
            b.current(M::Data).into()
        }))
        .child(rx::div().text_sm().id(Ids::Subject).child(rx::text(move |cx| match &cx[went] {
            Some(page) => M::BackTo(craft_ui::strings::text(page)),
            None => M::Data,
        })))
        .into();
    let code = cx.derive(move |cx| format!(
        "Breadcrumb::new(){}{}\n    .step(\"Home\", go_home)\n    {}\n    .current(\"Data\")",
        match cx[separator] { 0 => String::new(), v => format!(".separator(BreadcrumbSeparator::{})", SEPARATORS[v as usize].1) },
        if cx[custom] { ".label(\"Library\")" } else { "" },
        if cx[disabled] { ".disabled_step(\"Library\")" } else { ".step(\"Library\", go_library)" },
    ));
    Parts { canvas, code, controls: alloc::vec![choice(separator, Arg::Separator, &[M::Chevron, M::Slash, M::Arrow, M::DotSep]), bool_arg(disabled, Arg::Disabled), bool_arg(custom, Arg::Label)] }
}

pub(super) const SIDEBAR: Spec = Spec {
    group: Group::Navigation, title: M::SidebarStory, name: "Sidebar", key: "sidebar navigation drawer rail", icon: GalleryIcon::Sidebar, about: M::SidebarAbout,
    parts: sidebar,
};

fn sidebar<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let right = cx.input(false);
    // The trigger, disabled by a rule: dimmed, out of the tab order, and
    // a press flips nothing.
    let locked = cx.input(false);
    // A drawer starts closed over a phone's width.
    let width = craft_ui::viewport().x;
    let collapsed = cx.input(width > 0.0 && width < 640.0);
    use crate::ControlsMsg as Mail;
    let page = cx.input(Text::from(M::InboxPage));
    let preferred = cx.input(256.0f32);
    let canvas = rx::div().w_full().max_w(px(640.0)).child(dynamic(move |cx| cx[right], move |_, right| {
        let item = move |label: Text, icon: IconName| {
            SidebarItem::new(label.clone()).value(label).icon(icon)
        };
        let mut nav = Sidebar::new().selection(page).label(M::Mailboxes).rail(collapsed).resizable(preferred)
            // Over a phone's width, a drawer that a press beside closes.
            .overlay_below(640.0)
            .style_item(|s| s.transition(Motion::Fast))
            .group(SidebarGroup::new(M::Mailboxes)
                .child(item(M::InboxPage.into(), IconName::Inbox)
                    .trailing(Tag::new(Mail::Unread(12)).rounded_full().with_size(craft_ui::components::Size::Small)))
                .child(item(M::SentPage.into(), IconName::Send))
                .child(item(M::DraftsPage.into(), IconName::File))
                .child(SidebarItem::new(Mail::Folders).icon(IconName::Folder).children([
                    item(Mail::Travel.into(), IconName::File),
                    item(Mail::Receipts.into(), IconName::File),
                ])));
        if right { nav = nav.right(); }
        let edge = if right { SidebarEdge::Right } else { SidebarEdge::Left };
        let content = rx::column().flex_1().min_w_0().p_4().gap_2()
            .child(SidebarTrigger::new(collapsed).edge(edge).disabled(move |cx| cx[locked]))
            .child(rx::div().id(Ids::Subject).text_lg().font_semibold().child(rx::text(move |cx| cx[page].clone())))
            .child(rx::div().text_xs().text_color(colors().muted_foreground)
                .style_with(move |cx, s| if cx[collapsed] { s.hidden() } else { s })
                .child(rx::text(move |cx| Mail::PanelWidth(cx[preferred] as u32))));
        let frame = rx::row().h(px(332.0)).w_full().rounded_md().border_1().border_color(Sides::ALL, colors().border).overflow_hidden();
        (if right { frame.child(content).child(nav) } else { frame.child(nav).child(content) }).into()
    })).into();
    let code = cx.derive(move |cx| format!(
        "Sidebar::new(){}\n    .selection(page).label(\"Mailboxes\")\n    .rail(collapsed)\n    .resizable(width)\n    .overlay_below(640.0)\n    .style_item(|s| s.transition(Motion::Fast))\n    .group(SidebarGroup::new(\"Mailboxes\")\n        .child(SidebarItem::new(\"Inbox\").value(\"Inbox\").icon(IconName::Inbox).trailing(unread(12)))\n        .child(SidebarItem::new(\"Sent\").value(\"Sent\").icon(IconName::Send))\n        .child(SidebarItem::new(\"Drafts\").value(\"Drafts\").icon(IconName::File))\n        .child(SidebarItem::new(\"Folders\").icon(IconName::Folder).children([travel, receipts])))\n// Beside it:\nSidebarTrigger::new(collapsed){}{}",
        if cx[right] { ".right()" } else { "" },
        if cx[right] { ".edge(SidebarEdge::Right)" } else { ".edge(SidebarEdge::Left)" },
        if cx[locked] { "\n    .disabled(move |cx| cx[locked])" } else { "" },
    ));
    Parts { canvas, code, controls: alloc::vec![bool_arg(right, Arg::Edge), bool_arg(locked, Arg::Disabled)] }
}

pub(super) const PAGINATION: Spec = Spec {
    group: Group::Navigation, title: M::PaginationStory, name: "Pagination", key: "pagination pages pager", icon: GalleryIcon::Pagination, about: M::PaginationAbout,
    parts: pagination,
};

fn pagination<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let page = cx.input(1usize);
    let (pages, compact) = (cx.input(0u8), cx.input(false));
    let canvas = rx::column().gap_3().w_full()
        .child(dynamic(move |cx| (cx[pages], cx[compact]), move |_, (pages, compact)| {
            let p = Pagination::new(page, [10, 50][pages as usize]);
            if compact { p.compact().into() } else { p.into() }
        }))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| M::OnPage(cx[page]))))
        .into();
    let code = cx.derive(move |cx| format!("Pagination::new(page, {}){}", [10, 50][cx[pages] as usize], if cx[compact] { ".compact()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![choice(pages, Arg::Pages, &[M::Ten, M::Fifty]), bool_arg(compact, Arg::Compact)] }
}

pub(super) const LINK: Spec = Spec {
    group: Group::Navigation, title: M::LinkStory, name: "Link", key: "link anchor href", icon: GalleryIcon::Link, about: M::LinkAbout,
    parts: link,
};

fn link<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (opened, disabled, current) = (cx.input(false), cx.input(false), cx.input(false));
    let canvas = rx::column().gap_3().items_start()
        .child(Link::new(M::ReadDocs).on_click(move |cx| cx[opened] = true).disabled(move |cx| cx[disabled]).current(move |cx| cx[current]))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| if cx[opened] { M::Opened } else { M::NotOpened })))
        .into();
    let code = cx.derive(move |cx| format!("Link::new(\"Read the docs\").on_click(|cx| open_docs(cx)){}{}\n// or to a page: .href(url)", if cx[disabled] { "\n    .disabled(|_| true)" } else { "" }, if cx[current] { "\n    .current(|_| true)" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(disabled, Arg::Disabled), bool_arg(current, Arg::Current)] }
}

pub(super) const MENU_BAR: Spec = Spec {
    group: Group::Navigation, title: M::MenuBarStory, name: "Menu bar", key: "menu bar menubar file edit", icon: GalleryIcon::MenuBar, about: M::MenuBarAbout,
    parts: menu_bar,
};

fn menu_bar<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let chosen = cx.input(None::<M>);
    let item = move |label: M| { let pick = label.clone(); MenuItem::new(label).on_click(move |cx| cx[chosen] = Some(pick.clone())) };
    let canvas = rx::column().gap_3().items_start()
        .child(MenuBar::new().id(Ids::Subject)
            .menu(M::FileStr, move |m| m.entry(item(M::NewStr)).entry(item(M::OpenStr)))
            .menu(M::EditStr, move |m| m.entry(item(M::UndoTool)).entry(item(M::RedoStr))))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| match &cx[chosen] { Some(m) => M::Chosen(craft_ui::strings::text(m)), None => M::NothingChosen })))
        .into();
    let code = cx.derive(|_| String::from("MenuBar::new()\n    .menu(\"File\", |m| m.entry(MenuItem::new(\"New\")).entry(MenuItem::new(\"Open\")))\n    .menu(\"Edit\", |m| m.entry(MenuItem::new(\"Undo\")).entry(MenuItem::new(\"Redo\")))"));
    Parts { canvas, code, controls: alloc::vec![] }
}

pub(super) const TREE: Spec = Spec {
    group: Group::Navigation, title: M::TreeStory, name: "Tree", key: "tree file explorer folders outline", icon: GalleryIcon::Tree, about: M::TreeAbout,
    parts: tree,
};

/// The tree story's folders, which do not drag.
const FOLDERS: [&str; 3] = ["src", "ui", "remote"];

fn tree<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::rx::collection::{Behavior, Escape, Picked};
    use alloc::string::ToString;
    let (many, rtl, long, keep, wrap) = (cx.input(false), cx.input(false), cx.input(false), cx.input(false), cx.input(false));
    let (moves, lazy) = (cx.input(false), cx.input(false));
    let demo = cx.input(0u8);
    let drag_selection = cx.input(false);
    // Controls in each row: none, or a field and a button the keys reach.
    let controls = cx.input(0u8);
    // The whole tree disabled; names and descriptions; checkboxes; rows
    // that are links (a navigation tree).
    let (off, described, boxes, links) = (cx.input(false), cx.input(false), cx.input(false), cx.input(false));
    let on_release = cx.input(false);
    let replace = cx.input(false);
    // The few files as they are: not the long list, nor the ones that change.
    let small = move |cx: &rx::Ctx<'b>| !cx[long] && !cx[moves] && !cx[lazy];
    let args = move |cx: &rx::Ctx<'b>| ((cx[many], cx[long], cx[keep], cx[wrap], !cx[long] && cx[moves], !cx[long] && cx[lazy], cx[controls]), (cx[described], cx[boxes], small(cx) && cx[links], cx[on_release], cx[demo], cx[replace], cx[drag_selection]));
    let canvas = rx::column().gap_3().w_full().style_with(move |cx, s| s.max_w(px(if !cx[drag_selection] && cx[demo] == 0 && cx[controls] > 0 { 460.0 } else { 300.0 })))
        .child(dynamic(args, move |cx, ((many, long, keep, wrap, moves, lazy, controls), (described, boxes, links, on_release, demo, replace, drag_selection))| {
            if drag_selection { return tree_drag_selection_demo(cx); }
            if matches!(demo, 6 | 7) { return tree_loading_demo(cx, demo == 7); }
            if demo == 14 { return tree_route_demo(cx); }
            if demo == 15 { return tree_sections_demo(cx); }
            if demo == 16 { return tree_section_drops_demo(cx); }
            if demo >= 20 { return tree_transfers_demo(cx, demo == 20, many); }
            if demo >= 17 { return tree_drag_handles_demo(cx, demo); }
            if demo >= 8 { return tree_link_demo(cx, demo); }
            if demo > 0 { return tree_state_demo(cx, demo, off); }
            let selected = cx.input(None::<String>);
            // In a navigation tree, the file shown: view.rs to start.
            let opened = cx.input(links.then(|| String::from("view.rs")));
            let picked = cx.input(Picked::<String>::none());
            // Each file's folder ("" at the top), which a move changes, in
            // the order they show; the lazy folder's files once they came.
            let parents = cx.input(alloc::vec![
                ("main.rs", "src"), ("view.rs", "ui"), ("theme.rs", "ui"), ("README.md", ""), ("LICENSE", ""),
            ]);
            let fetched = cx.input(false);
            let fetching = cx.input(false);
            let item = |name: &str| TreeItem::new(name.to_string(), Text::data(name.to_string()));
            let mut tree = Tree::new(selected, move |cx| if long {
                // Forty folders of fifty files: the rows in view are built.
                (1..=40).map(|f| TreeItem::new(format!("Folder {f}"), M::FolderN(f))
                    .children((1..=50).map(|i| TreeItem::new(format!("File {f}.{i}"), M::FileN(f, i))))).collect()
            } else if moves || lazy {
                let files = |folder: &str| cx[parents].iter().filter(|(_, p)| *p == folder).map(|(f, _)| item(f)).collect::<alloc::vec::Vec<_>>();
                let mut top = alloc::vec![item("src").children(files("src")).child(item("ui").children(files("ui")))];
                if lazy {
                    let remote = item("remote").lazy();
                    top.push(if cx[fetched] { remote.children(["notes.md", "todo.md"].map(item)) } else { remote });
                }
                top.extend(files(""));
                top
            } else {
                // Linked in a navigation tree (ui is a folder alone);
                // named and described when asked.
                let file = |name: &str| if links { item(name).link() } else { item(name) };
                let (mut src, mut readme) = (file("src"), file("README.md"));
                if described { src = src.name(M::SourceCode).detail(M::FolderOfTwo); readme = readme.detail(M::ReadMeFirst); }
                alloc::vec![
                    src.child(file("main.rs")).child(item("ui").child(file("view.rs")).child(file("theme.rs"))),
                    item("target").disabled(true),
                    readme,
                ]
            }).label(M::Files).on_confirm(move |cx, k: &String| cx[opened] = Some(k.clone())).rtl_when(move |cx| cx[rtl]).disabled_when(move |cx| cx[off]).id(Ids::Subject);
            if many { tree = tree.selection(picked); }
            if keep { tree = tree.escape(Escape::Keep); }
            if wrap { tree = tree.wrap(); }
            if long { tree = tree.virtualized(28.0); }
            if boxes { tree = tree.checkboxes(); }
            if replace { tree = tree.behavior(Behavior::Replace); }
            if on_release { tree = tree.select_on_press_up(); }
            if links { tree = tree.navigation(move |cx| cx[opened].clone()); }
            if controls > 0 {
                // Arrows go along two buttons; Tab, along a field and a button.
                let field = matches!(controls, 2..=4);
                tree = tree.row_controls(move |cx, k: &String| {
                    let (note, done) = (cx.input(String::new()), cx.input(false));
                    rx::row().gap_1().items_center()
                        .child(if field { TextInput::new(note).label(M::NotesFor(k.clone())).w(px(80.0)).into_view() } else { Button::new(M::EditFor(k.clone())).ghost().compact().on_click(move |cx| cx[done] = true).into_view() })
                        .child(Button::new(M::DetailsFor(k.clone())).ghost().compact().on_click(move |cx| cx[done] = true))
                        .child(rx::show(move |cx| cx[done]).then_element(|_| rx::div().text_xs().child(rx::label(M::DetailsShown))))
                        .into()
                });
                if field { tree = tree.tab_keys(); }
                if matches!(controls, 3 | 5) { tree = tree.focus_children(); }
                if controls == 4 { tree = tree.focus_children().arrows_from_controls(); }
            }
            if moves {
                // Into a folder, or beside an item in its folder.
                tree = tree.drag_and_drop(rx::drag::DragAndDrop::new()
                    .draggable(|_, k: &String| !FOLDERS.contains(&k.as_str()))
                    .on_move(move |cx, e| {
                        use craft_ui::rx::collection::DropPosition;
                        let Some(at) = e.target.key().cloned() else { return };
                        let list = cx[parents].clone();
                        let into: &'static str = match (e.target.position(), FOLDERS.iter().find(|f| **f == at.as_str())) {
                            (Some(DropPosition::On), Some(f)) => f,
                            (_, Some(f)) => if *f == "ui" { "src" } else { "" },
                            _ => list.iter().find(|(f, _)| *f == at.as_str()).map_or("", |(_, p)| *p),
                        };
                        let (moved, mut rest): (alloc::vec::Vec<_>, alloc::vec::Vec<_>) = list.into_iter().partition(|(f, _)| e.keys.iter().any(|k| k.as_str() == *f));
                        let place = rest.iter().position(|(f, _)| *f == at.as_str())
                            .map(|i| if e.target.position() == Some(DropPosition::After) { i + 1 } else { i }).unwrap_or(rest.len());
                        for (n, (f, _)) in moved.into_iter().enumerate() { rest.insert(place + n, (f, into)); }
                        cx[parents] = rest;
                    }));
            }
            if lazy {
                tree = tree.loading(move |cx, k| k == "remote" && cx[fetching]).on_expand(move |cx, k| if k == "remote" && !cx[fetched] && !cx[fetching] {
                    cx[fetching] = true;
                    cx.task(async { craft_ui::tasks::sleep(500.0).await }, move |cx, _| { cx[fetched] = true; cx[fetching] = false; });
                });
            }
            rx::column().gap_2().w_full()
                .child(rx::div().w_full().h(px(if long { 240.0 } else { 200.0 })).child(tree))
                .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| match &cx[opened] { Some(k) => M::OpenedFile(k.clone()), None => M::NothingOpened })))
                .child(rx::div().id(Ids::Count).text_sm().child(rx::text(move |cx| match &cx[picked] {
                    Picked::All => M::TreeSelectedAll,
                    Picked::Keys(k) => M::TreeSelected(k.len()),
                })))
                .into()
        }))
        .into();
    let code = cx.derive(move |cx| {
        if cx[drag_selection] {
            return String::from("let drag = DragAndDrop::new()\n    .disabled_when(|cx| cx[drag_disabled])\n    .drag_items(|_, keys| keys.iter()\n        .map(|key| DragItem::text(\"text/plain\", *key)).collect());\nTree::new(focused, |_| files()).label(\"Files\")\n    .selection(selected).checkboxes()\n    .drag_handles(|key| Msg::Drag(*key).into())\n    .drag_and_drop(drag)");
        }
        let off = if cx[off] { "\n    .disabled()" } else { "" };
        let handles = "\n    .mode(Mode::None)\n    .drag_handles(|key| Msg::Drag(*key).into())";
        match cx[demo] {
            1 | 3 => return format!("Tree::new(focused, |cx| cx[files].clone()).label(\"Files\")\n    .checkboxes()\n    .empty(\"No files\"){off}{}", if cx[demo] == 3 { "\nButton::new(\"Before files\").outline()\n    .on_click(|cx| cx.task(sleep(2000.0), |cx, _| cx[files] = loaded()))" } else { "" }),
            2 => return format!("Tree::new(focused, |_| Vec::new()).label(\"Files\")\n    .checkboxes()\n    .empty_view(|_| column().child(docs_link).child(examples_link).into()){off}"),
            4 => return format!("Tree::new(focused, |cx| folders(cx)).label(\"Files\")\n    .row_controls(|_, _| View::empty())\n    .on_expand(|cx, folder| add_children(cx, folder)){off}\n// A folder not loaded yet: TreeItem::new(\"Library\", \"Library\").lazy()"),
            5 => return format!("Tree::new(focused, |_| files()).label(\"Files\")\n    .checkboxes()\n    .selection(selected)\n    .disabled_behavior(DisabledBehavior::Selection){off}\n// The second: TreeItem::new(\"License\", \"License\").disabled(true)"),
            kind @ 6..=7 => return format!("Tree::new(focused, |_| {}).label(\"Files\")\n    .loading_rows(|cx, parent| match parent {{\n        _ if !cx[loading] => None,\n        None => Some(\"Loading more files\".into()),\n        Some(&\"Examples\") => Some(\"Loading more examples\".into()),\n        _ => None,\n    }})\n    .empty(\"No files\")", if kind == 7 { "vec![]" } else { "files()" }),
            kind @ 8..=12 => return format!("{}Tree::new(focused, |_| files()).label(\"Files\")\n    .row_href(|file| destination(file)){}",
                match kind { 8 => "", 9 | 11 => "let selected = cx.input(None::<&str>);\n", _ => "let selected = cx.input(Vec::<&str>::new());\n" },
                match kind { 8 => "\n    .mode(Mode::None)", 9 | 10 => "\n    .selection(selected).checkboxes()", _ => "\n    .selection(selected).behavior(Behavior::Replace)" }),
            13 => return String::from("Tree::new(focused, |_| folders()).label(\"Files\")\n    .mode(Mode::None)\n    .row_controls(|_, _| View::empty())\n    .on_action(|cx, key| cx[opened] = Some(*key))"),
            14 => return String::from("Tree::new(focused, |_| pages()).label(\"Files\") // each a TreeItem::link()\n    .navigation(|cx| cx[page])\n    .on_confirm(|cx, key| cx[page] = Some(*key))\n    .row_controls_with_navigation(|_, state|\n        show(move |cx| state.is_current_ancestor(cx)).then(contains_the_page).into())"),
            15 => return String::from("Tree::sectioned(focused, |_| vec![\n    TreeSection::named(\"Media\", photos()),\n    TreeSection::titled(\"Work files\", projects()),\n]).label(\"Files\").mode(Mode::None)"),
            16 => return String::from("Tree::sectioned(focused, |_| vec![\n    TreeSection::named(\"Media\", photos()),\n    TreeSection::titled(\"Work files\", projects()),\n]).label(\"Files\").mode(Mode::None)\n    .on_reorder(|cx, drop| reorder(cx, drop))\n    .on_move(|cx, drop| move_item(cx, drop))"),
            17 => return format!("Tree::new(focused, |cx| in_order(&cx[order])).label(\"Files\"){handles}\n    .drag_and_drop(DragAndDrop::new()\n        .on_reorder(|cx, drop| cx[order] = drop.apply(&cx[order]))\n        .render_drop_indicator(|_, _| label(\"Tree insertion marker\").into()))"),
            kind @ 18..=19 => return format!("Tree::new(focused, |cx| in_order(&cx[order])).label(\"Files\"){handles}\n    .drag_and_drop(DragAndDrop::new()\n        .on_reorder(|cx, drop| cx[order] = drop.apply(&cx[order]))\n        .pointer_from_handle()){}", if kind == 19 { "\n// The second: TreeItem::new(\"Dog\", \"Dog\").disabled(true)" } else { "" }),
            kind @ 20.. => {
                let picks = if cx[many] { ".selection(selected)" } else { ".mode(Mode::None)" };
                let drops = if kind == 20 { ".on_root_drop(|cx, _| cx[drops] += 1)" } else { "\n        .on_root_drop(receive_files)\n        .on_insert(insert_files)\n        .on_item_drop(receive_into_folder)" };
                return format!("Tree::new(source_focus, |_| files()).label(\"Source files\"){handles}\n    .drag_and_drop(DragAndDrop::new().draggable(|_, _| true)\n        .allowed_operations(Operations::COPY))\nTree::new(focused, |cx| cx[files].clone()).label(\"Destination files\")\n    .empty(\"No files\").checkboxes(){picks}\n    .drag_and_drop(DragAndDrop::new(){drops})");
            }
            _ => {}
        }
        let link = if small(cx) && cx[links] { ".link()" } else { "" };
        let (named, detailed) = if small(cx) && cx[described] { (".name(\"Source code\").detail(\"2 items\")", ".detail(\"Read me first\")") } else { ("", "") };
        let mut code = if cx[long] {
            String::from("Tree::new(selected, |_| (1..=40).map(|f| folder(f)\n    .children((1..=50).map(|i| file(f, i)))).collect())")
        } else if !small(cx) {
            format!("Tree::new(selected, |cx| vec![\n    TreeItem::new(\"src\", \"src\").children(files_in(cx, \"src\"))\n        .child(TreeItem::new(\"ui\", \"ui\").children(files_in(cx, \"ui\"))),{}\n    readme, license,\n])", if cx[lazy] { "\n    TreeItem::new(\"remote\", \"remote\").lazy(), // its files once they came" } else { "" })
        } else {
            format!("Tree::new(selected, |_| vec![\n    TreeItem::new(\"src\", \"src\"){link}{named}\n        .child(TreeItem::new(\"main.rs\", \"main.rs\"){link})\n        .child(TreeItem::new(\"ui\", \"ui\")\n            .child(TreeItem::new(\"view.rs\", \"view.rs\"){link})\n            .child(TreeItem::new(\"theme.rs\", \"theme.rs\"){link})),\n    TreeItem::new(\"target\", \"target\").disabled(true),\n    TreeItem::new(\"README.md\", \"README.md\"){link}{detailed},\n])")
        };
        code += "\n.label(\"Files\")\n.on_confirm(|cx, file| cx[opened] = Some(file.clone()))";
        if cx[many] { code += "\n.selection(picked)"; }
        if cx[rtl] { code += "\n.rtl(true)"; }
        if cx[keep] { code += "\n.escape(Escape::Keep)"; }
        if cx[wrap] { code += "\n.wrap()"; }
        if cx[long] { code += "\n.virtualized(28.0)"; }
        if !off.is_empty() { code += "\n.disabled()"; }
        if cx[boxes] { code += "\n.checkboxes()"; }
        if cx[replace] { code += "\n.behavior(Behavior::Replace)"; }
        if cx[on_release] { code += "\n.select_on_press_up()"; }
        if !link.is_empty() { code += "\n.navigation(|cx| cx[opened].clone())"; }
        if cx[controls] > 0 {
            code += "\n.row_controls(|cx, file| edit_and_details(cx, file))";
            code += ["", "", "\n.tab_keys()", "\n.tab_keys().focus_children()", "\n.tab_keys().focus_children().arrows_from_controls()", "\n.focus_children()"][cx[controls] as usize];
        }
        if !cx[long] && cx[moves] { code += "\n.drag_and_drop(DragAndDrop::new()\n    .draggable(|_, key| !is_folder(key))\n    .on_move(|cx, e| move_files(cx, &e.keys, &e.target)))"; }
        if !cx[long] && cx[lazy] { code += "\n.loading(|cx, key| *key == \"remote\" && cx[fetching])\n.on_expand(|cx, key| fetch_children(cx, key))"; }
        code
    });
    let plain = move |cx: &rx::Ctx<'b>| !cx[drag_selection] && cx[demo] == 0;
    let picks = move |cx: &rx::Ctx<'b>| plain(cx) && cx[many];
    Parts { canvas, code, controls: alloc::vec![
        bool_arg(drag_selection, Arg::TreeDragSelection),
        choice(demo, Arg::Sample, &[M::TreeDefault, M::TreeEmpty, M::TreeEmptyLinks, M::TreeDeferred, M::TreeExpandLoads, M::TreeSelectionDisabled, M::TreeLoadingMore, M::TreeLoadingEmpty, M::TreeLinksOnly, M::TreeToggleOneLink, M::TreeToggleManyLinks, M::TreeReplaceOneLink, M::TreeReplaceManyLinks, M::TreeFolderActions, M::TreeCurrentRoutePath, M::TreeNamedSections, M::TreeSectionDrops, M::TreeDragIndicators, M::TreeHandleOnly, M::TreeDropNextToDisabled, M::TreeRootDrops, M::TreeTransfers])
            .when(move |cx| !cx[drag_selection]),
        bool_arg(moves, Arg::MoveInto).when(move |cx| plain(cx) && !cx[long]),
        bool_arg(lazy, Arg::Lazy).when(move |cx| plain(cx) && !cx[long]),
        bool_arg(many, Arg::PickMany).when(move |cx| plain(cx) || !cx[drag_selection] && cx[demo] >= 20),
        // Which way Left and Right go: while the focus rests on rows.
        bool_arg(rtl, Arg::Rtl).when(move |cx| plain(cx) && !matches!(cx[controls], 3 | 4)),
        bool_arg(keep, Arg::EscapeKeeps).when(picks),
        bool_arg(wrap, Arg::FocusWrap).when(move |cx| plain(cx) && cx[controls] != 3),
        bool_arg(long, Arg::Long).when(plain),
        bool_arg(off, Arg::Disabled).when(move |cx| !cx[drag_selection] && cx[demo] <= 5),
        bool_arg(described, Arg::Description).when(move |cx| plain(cx) && small(cx)),
        bool_arg(boxes, Arg::Checkboxes).when(plain),
        bool_arg(replace, Arg::Replace).when(picks),
        bool_arg(links, Arg::Links).when(move |cx| plain(cx) && small(cx)),
        bool_arg(on_release, Arg::OnRelease).when(plain),
        choice(controls, Arg::RowControls, &[M::ControlsNone, M::ControlsArrows, M::ControlsTab, M::ControlsTabChild, M::ControlsTabArrows, M::ControlsChild]).when(plain),
    ] }
}

fn tree_drag_selection_demo<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    let disabled = cx.input(false);
    let focused = cx.input(None::<&'static str>);
    let selected = cx.input(alloc::vec::Vec::<&'static str>::new());
    let starts = cx.input(0usize);
    let payload = cx.input(String::new());
    let item_requests = alloc::rc::Rc::new(core::cell::RefCell::new((0usize, String::new())));
    let record = item_requests.clone();
    let drag = rx::drag::DragAndDrop::new().disabled_when(move |cx| cx[disabled])
        .drag_items(move |_, keys: &[&str]| {
            let mut record = record.borrow_mut();
            record.0 += 1;
            record.1 = keys.join(", ");
            keys.iter().map(|key| rx::drag::DragItem::text("text/plain", *key)).collect()
        })
        .on_drag_start(move |cx, _| {
            let record = item_requests.borrow();
            cx[starts] = record.0;
            cx[payload] = record.1.clone();
        });
    let tree = Tree::new(focused, |_| {
        let row = |name| TreeItem::new(name, Text::data(name));
        alloc::vec![
            row("Projects").expanded(true).child(row("Project 1")),
            row("Reports").expanded(true).children([
                row("Report 1").expanded(true).child(row("Report appendix")),
                row("Report 2"),
            ]),
            row("Downloads"),
        ]
    }).label(M::Files).id(Ids::Subject).selection(selected).checkboxes()
        .drag_handles(|key| M::TreeDragItem((*key).into()).into()).drag_and_drop(drag);
    rx::column().gap_2().w_full().items_start()
        .child(Checkbox::new(disabled).label(M::TreeDragDisabled))
        .child(Button::new(M::TreeSelectDragBranches).outline().on_click(move |cx| {
            cx[selected] = alloc::vec!["Projects", "Project 1", "Reports", "Report appendix", "Report 2"];
        }))
        .child(Button::new(M::TreeBefore).outline())
        .child(rx::div().w_full().child(tree))
        .child(rx::div().id(Ids::Count).child(rx::text(move |cx| M::TreeDragItemRequests(cx[starts]))))
        .child(rx::div().id(Ids::Value).child(rx::text(move |cx| M::TreeDragPayload(cx[payload].clone()))))
        .into()
}

fn tree_drag_handles_demo<'b>(cx: &mut rx::Ui<'b>, demo: u8) -> rx::View<'b> {
    let focused = cx.input(None::<&'static str>);
    let starts = cx.input(0usize);
    let ends = cx.input(0usize);
    let order = cx.input(if demo == 17 { alloc::vec!["Projects", "Reports"] } else { alloc::vec!["Cat", "Dog", "Kangaroo"] });
    let mut drag = rx::drag::DragAndDrop::new().on_drag_start(move |cx, _| cx[starts] += 1)
        .on_drag_end(move |cx, _| cx[ends] += 1)
        .on_reorder(move |cx, drop| cx[order] = drop.apply(&cx[order]));
    if demo != 17 { drag = drag.pointer_from_handle(); }
    if demo == 17 { drag = drag.render_drop_indicator(|_, _| rx::label(M::TreeInsertionMarker).into()); }
    let tree = Tree::new(focused, move |cx| cx[order].iter().map(|name| {
        TreeItem::new(*name, Text::data(*name)).disabled(demo == 19 && *name == "Dog")
    }).collect()).label(M::Files).id(Ids::Subject).mode(rx::collection::Mode::None)
        .drag_handles(|key| M::TreeDragItem((*key).into()).into()).drag_and_drop(drag);
    rx::column().gap_2().w_full().items_start()
        .child(Button::new(M::TreeBefore).outline()).child(tree)
        .child(rx::div().id(Ids::Value).child(rx::text(move |cx| M::TreeDropOrder(cx[order].join(", ")))))
        .child(rx::div().id(Ids::Count).child(rx::text(move |cx| M::TreeDragStarts(cx[starts]))))
        .child(rx::div().id(Ids::Group).child(rx::text(move |cx| M::TreeDragEnds(cx[ends]))))
        .into()
}

fn tree_section_drops_demo<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    use rx::collection::{DropPosition, DropTarget, Mode};
    let focused = cx.input(None::<&'static str>);
    let status = cx.input(None::<M>);
    let tree = Tree::sectioned(focused, |_| alloc::vec![
        TreeSection::named(M::TreeMedia, [TreeItem::new("Photos", M::TreePhotos)]),
        TreeSection::titled(M::TreeWorkFiles, [
            TreeItem::new("Projects", M::TreeProjects).expanded(true).child(TreeItem::new("Planning", M::TreePlanning)),
            TreeItem::new("Reports", M::TreeReports),
        ]),
    ]).label(M::Files).id(Ids::Subject).mode(Mode::None)
        .on_reorder(move |cx, drop| if let [key] = drop.keys.as_slice() && let DropTarget::Item(at, DropPosition::After) = drop.target {
            cx[status] = Some(M::TreeReorderedAfter((*key).into(), at.into()));
        })
        .on_move(move |cx, drop| if let [key] = drop.keys.as_slice() && let DropTarget::Item(at, DropPosition::On) = drop.target {
            cx[status] = Some(M::TreeMovedOnto((*key).into(), at.into()));
        });
    rx::column().gap_2().w_full().child(tree)
        .child(rx::div().id(Ids::Value).child(rx::text(move |cx| cx[status].clone().unwrap_or(M::TreeNoDrop))))
        .into()
}

fn tree_transfer_items() -> [TreeItem<u32>; 2] {
    let item = |key, name| TreeItem::new(key, name);
    [
        item(0, M::TreeProjects).children([
            item(1, M::TreeProjectOne),
            item(2, M::TreeProjectTwo).children([
                item(6, M::TreePlanning), item(7, M::TreeMilestones), item(8, M::TreeDesigns),
            ]),
            item(3, M::TreeProjectBrief), item(4, M::TreeProjectTimeline), item(5, M::TreeProjectNotes),
        ]),
        item(9, M::TreeReports),
    ]
}

fn tree_transfer_find(items: &[TreeItem<u32>], key: u32) -> Option<&TreeItem<u32>> {
    for item in items {
        if item.key == key { return Some(item); }
        if let Some(found) = tree_transfer_find(&item.children, key) { return Some(found); }
    }
    None
}

fn tree_transfer_copy(item: &TreeItem<u32>, offset: u32) -> TreeItem<u32> {
    TreeItem::new(offset + item.key, item.label.clone())
        .children(item.children.iter().map(|child| tree_transfer_copy(child, offset)))
}

fn tree_transfer_insert(
    items: &mut Vec<TreeItem<u32>>,
    target: &rx::collection::DropTarget<u32>,
    copied: &mut Vec<TreeItem<u32>>,
) {
    use rx::collection::{DropPosition, DropTarget};
    let DropTarget::Item(key, position) = target else {
        items.splice(..0, copied.drain(..));
        return;
    };
    if let Some(index) = items.iter().position(|item| item.key == *key) {
        match position {
            DropPosition::On => { items[index].children.splice(..0, copied.drain(..)); }
            DropPosition::Before => { items.splice(index..index, copied.drain(..)); }
            DropPosition::After => { items.splice(index + 1..index + 1, copied.drain(..)); }
        }
    } else {
        for item in items {
            tree_transfer_insert(&mut item.children, target, copied);
            if copied.is_empty() { break; }
        }
    }
}

fn tree_transfers_demo<'b>(cx: &mut rx::Ui<'b>, root_only: bool, many: bool) -> rx::View<'b> {
    use rx::collection::{DropTarget, Mode, Operations, Picked};
    use rx::drag::DragAndDrop;
    let source_focus = cx.input(None::<u32>);
    let destination_focus = cx.input(None::<u32>);
    let destination_items = cx.input(if root_only { alloc::vec![TreeItem::new(99, M::TreeTransferArchive)] } else { Vec::new() });
    let selected = cx.input(Picked::<u32>::none());
    let drops = cx.input(0usize);
    let copies = cx.input(0u32);
    let source_items: &'b [TreeItem<u32>] = cx.alloc_owned(tree_transfer_items());
    let source = Tree::new(source_focus, move |_| source_items.to_vec())
        .label(M::TreeTransferSource).mode(Mode::None)
        .drag_handles(move |key| M::TreeDragItem(tree_transfer_find(source_items, *key)
            .map(|item| item.label.words()).unwrap_or_default()).into())
        .drag_and_drop(DragAndDrop::new().draggable(|_, _| true).allowed_operations(Operations::COPY));
    let receive = move |cx: &mut rx::Ui<'b>, keys: &[u32], target: DropTarget<u32>| {
        cx[copies] += 1;
        let offset = cx[copies] * 100;
        let mut copied = keys.iter().filter_map(|key| tree_transfer_find(source_items, *key))
            .map(|item| tree_transfer_copy(item, offset))
            .collect::<Vec<_>>();
        cx.task(craft_ui::tasks::sleep(20.0), move |cx, _| tree_transfer_insert(&mut cx[destination_items], &target, &mut copied));
    };
    let mut drops_config = DragAndDrop::new().on_root_drop(move |cx, drop| {
        cx[drops] += 1;
        if !root_only { receive(cx, &drop.items.keys, DropTarget::Root); }
    });
    if !root_only {
        drops_config = drops_config
            .on_insert(move |cx, drop| receive(cx, &drop.items.keys, drop.target.clone()))
            .on_item_drop(move |cx, drop| receive(cx, &drop.items.keys, DropTarget::on(drop.key)));
    }
    let mut destination = Tree::new(destination_focus, move |cx| cx[destination_items].clone())
        .label(M::TreeTransferDestination).empty(M::TreeNoFiles).checkboxes().drag_and_drop(drops_config);
    destination = if many { destination.selection(selected) } else { destination.mode(Mode::None) };
    rx::column().gap_2().w_full().child(Button::new(M::TreeBefore).outline())
        .child(source).child(destination)
        .child(rx::div().id(Ids::Value).child(rx::text(move |cx| M::TreeRootDropCount(cx[drops]))))
        .into()
}

fn tree_sections_demo<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    let focused = cx.input(None::<u8>);
    Tree::sectioned(focused, |_| alloc::vec![
        TreeSection::named(M::TreeMedia, [TreeItem::new(0, M::TreePhotos)]),
        TreeSection::titled(M::TreeWorkFiles, [TreeItem::new(1, M::TreeProjects).expanded(true)
            .children([
                TreeItem::new(2, M::TreePlanning).expanded(true).child(TreeItem::new(3, M::TreeMilestones)),
                TreeItem::new(4, M::TreeDesigns),
                TreeItem::new(5, M::TreeReports),
            ])]),
    ]).label(M::Files).id(Ids::Subject).mode(rx::collection::Mode::None).into()
}

fn tree_route_demo<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    let focused = cx.input(None::<&'static str>);
    let page = cx.input(Some("view.rs"));
    Tree::new(focused, |_| {
        let item = |name| TreeItem::new(name, Text::data(name)).link();
        alloc::vec![item("src").child(item("ui").child(item("view.rs"))), item("README.md")]
    }).label(M::Files).id(Ids::Subject).navigation(move |cx| cx[page])
        .on_confirm(move |cx, page_key| cx[page] = Some(*page_key))
        .row_controls_with_navigation(|_, state| {
            let name = *state.key();
            rx::show(move |cx| state.is_current_ancestor(cx)).then(move |_| {
                rx::div().text_xs().child(rx::label(M::TreeRouteAncestor(name.into()))).into()
            }).into()
        }).into()
}

fn tree_link_demo<'b>(cx: &mut rx::Ui<'b>, demo: u8) -> rx::View<'b> {
    use craft_ui::rx::collection::{Behavior, Mode};
    use craft_ui::url::Url;
    let focused = cx.input(None::<&'static str>);
    let acted = cx.input(None::<&'static str>);
    let mut tree = Tree::new(focused, move |_| {
        let manual = TreeItem::new("Manual", M::Manual);
        let documents = TreeItem::new("Documents", M::Documents).child(manual);
        alloc::vec![documents.expanded(demo == 13), TreeItem::new("License", M::License)]
    }).label(M::Files).id(Ids::Subject);
    tree = if demo == 13 {
        tree.mode(Mode::None).row_controls(|_, _| rx::View::empty()).on_action(move |cx, key| cx[acted] = Some(*key))
    } else {
        tree = tree.row_href(|key| match *key {
            "Documents" => Some(Url::from_static("https://example.com/documents")),
            "License" => Some(Url::from_static("https://example.com/license")),
            _ => None,
        });
        match demo {
            8 => tree.mode(Mode::None),
            9 => tree.selection(cx.input(None::<&'static str>)).checkboxes(),
            10 => tree.selection(cx.input(alloc::vec::Vec::<&'static str>::new())).checkboxes(),
            11 => tree.selection(cx.input(None::<&'static str>)).behavior(Behavior::Replace),
            _ => tree.selection(cx.input(alloc::vec::Vec::<&'static str>::new())).behavior(Behavior::Replace),
        }
    };
    rx::column().gap_2().items_start().w_full()
        .child(Button::new(M::TreeBefore).outline())
        .child(tree)
        .child(rx::div().id(Ids::Value).child(rx::text(move |cx| match cx[acted] {
            Some(key) => M::OpenedFile(key.into()),
            None => M::NothingOpened,
        })))
        .into()
}

fn tree_loading_demo<'b>(cx: &mut rx::Ui<'b>, empty: bool) -> rx::View<'b> {
    let focused = cx.input((!empty).then_some("Library"));
    let loading = cx.input(true);
    let tree = Tree::new(focused, move |_| {
        let item = |name: &'static str| TreeItem::new(name, Text::data(name));
        if empty { return alloc::vec![]; }
        alloc::vec![
            item("Library").child(item("Examples").child(item("Snippet"))).child(item("Guide")),
            item("License"),
            item("Notices"),
        ]
    }).label(M::Files).id(Ids::Subject).empty(M::TreeNoFiles)
      .loading_rows(move |cx, parent| {
          if !cx[loading] { return None; }
          match parent {
              None => Some(M::TreeRootLoading.into()),
              Some(&"Examples") => Some(M::TreeBranchLoading.into()),
              _ => None,
          }
      });
    rx::column().gap_2().items_start().w_full()
        .child(Button::new(M::TreeBefore).outline())
        .child(rx::div().w_full().child(tree))
        .child(Button::new(M::TreeFinishLoading).outline().on_click(move |cx| cx[loading] = false))
        .into()
}

fn tree_state_demo<'b>(cx: &mut rx::Ui<'b>, demo: u8, disabled: rx::Input<'b, bool>) -> rx::View<'b> {
    use craft_ui::rx::collection::DisabledBehavior;
    let focused = cx.input(None::<&'static str>);
    let files = cx.input(false);
    let library = cx.input(false);
    let examples = cx.input(false);
    let mut tree = Tree::new(focused, move |cx| {
        let item = |name: &'static str| TreeItem::new(name, Text::data(name));
        if demo == 4 {
            let root = item("Library").lazy();
            if !cx[library] { return alloc::vec![root, item("License")]; }
            let folder = item("Examples").lazy();
            let folder = if cx[examples] { folder.child(item("Snippet")) } else { folder };
            return alloc::vec![root.child(item("Manual")).child(folder), item("License")];
        }
        if demo == 5 { return alloc::vec![item("Manual"), item("License").disabled(true)]; }
        if cx[files] { alloc::vec![item("Manual"), item("License")] } else { alloc::vec![] }
    }).label(M::Files).id(Ids::Subject).disabled_when(move |cx| cx[disabled]);
    tree = if demo == 4 { tree.row_controls(|_, _| rx::View::empty()) } else { tree.checkboxes() };
    if demo == 2 {
        use craft_ui::url::Url;
        tree = tree.empty_view(|_| rx::column().gap_1()
            .child(Link::new(M::ReadDocs).href(Url::from_static("https://example.com/docs")))
            .child(Link::new(M::MenuExamples).href(Url::from_static("https://example.com/examples"))).into());
    } else if demo == 4 {
        tree = tree.on_expand(move |cx, &folder| match folder {
            "Library" => cx[library] = true,
            "Examples" => cx[examples] = true,
            _ => {}
        });
    } else if demo == 5 {
        let selected = cx.input(alloc::vec::Vec::<&'static str>::new());
        tree = tree.selection(selected).disabled_behavior(DisabledBehavior::Selection);
    } else { tree = tree.empty(M::TreeNoFiles); }
    let before = Button::new(M::TreeBefore).outline().on_click(move |cx| {
        if demo == 3 { cx.task(async { craft_ui::tasks::sleep(2000.0).await }, move |cx, _| cx[files] = true); }
    });
    rx::column().gap_2().items_start().w_full()
        .child(before).child(rx::div().w_full().child(tree))
        .child(Button::new(M::TreeAfter).outline()).into()
}

pub(super) const SETTINGS: Spec = Spec {
    group: Group::Navigation, title: M::SettingsStory, name: "Settings", key: "settings preferences pages search", icon: GalleryIcon::Settings, about: M::SettingsAbout,
    parts: settings,
};

fn settings<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let page = cx.input(0usize);
    let (notify, sounds, dark, compact) = (cx.input(true), cx.input(false), cx.input(false), cx.input(false));
    let canvas = rx::column().gap_3().w_full()
        .child(rx::div().w_full().h(px(320.0)).child(Settings::new().selected(page).label(M::Preferences).id(Ids::Subject)
            .page(SettingsPage::new(M::General).icon(IconName::Settings).group(SettingsGroup::new()
                .item(SettingsItem::new(M::Notifications, Switch::new(notify).accessibility_label(M::Notifications)).description(M::NotificationsAbout))
                .item(SettingsItem::new(M::Sounds, Switch::new(sounds).accessibility_label(M::Sounds)))))
            .page(SettingsPage::new(M::Appearance).icon(IconName::Palette).groups([
                SettingsGroup::new().title(M::Theme).item(SettingsItem::new(M::DarkMode, Switch::new(dark).accessibility_label(M::DarkMode).id(Ids::Control)).keywords([M::Night])),
                SettingsGroup::new().title(M::Density).item(SettingsItem::new(M::TightSpacing, Switch::new(compact).accessibility_label(M::TightSpacing))),
            ]))))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| M::OnPage(cx[page] + 1))))
        .into();
    let code = cx.derive(|_| String::from("Settings::new().selected(page).label(\"Preferences\")\n    .page(SettingsPage::new(\"General\").icon(IconName::Settings).group(SettingsGroup::new()\n        .item(SettingsItem::new(\"Notifications\", Switch::new(notify).accessibility_label(\"Notifications\"))\n            .description(\"Show a banner when a message arrives.\"))\n        .item(SettingsItem::new(\"Sounds\", Switch::new(sounds).accessibility_label(\"Sounds\")))))\n    .page(SettingsPage::new(\"Appearance\").icon(IconName::Palette).groups([\n        SettingsGroup::new().title(\"Theme\")\n            .item(SettingsItem::new(\"Dark mode\", Switch::new(dark).accessibility_label(\"Dark mode\")).keywords([\"night\"])),\n        SettingsGroup::new().title(\"Density\")\n            .item(SettingsItem::new(\"Tight spacing\", Switch::new(compact).accessibility_label(\"Tight spacing\"))),\n    ]))"));
    Parts { canvas, code, controls: alloc::vec![] }
}


pub(super) const LANDMARKS: Spec = Spec {
    group: Group::Navigation, title: M::LandmarksStory, name: "Landmarks", key: "landmark region main navigation f6 skip", icon: GalleryIcon::Landmarks, about: M::LandmarksAbout,
    parts: landmarks,
};

fn landmarks<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::a11y::Role;
    let (name, name_text) = cx.translated_draft(M::Site);
    let main = cx.input(true);
    let aside = cx.input(false);
    let search = cx.input(false);
    let second = cx.input(0u8);
    let only = cx.input(false);
    let scope = cx.node_ref();
    let (first, plan, subscribe, open) = (cx.input(String::new()), cx.input(Some(0u8)), cx.input(false), cx.input(false));
    fn links<'c>() -> rx::Element<'c> {
        rx::row().gap_2().flex_wrap()
            .child(Button::new(M::Home).ghost())
            .child(Button::new(M::AboutPage).ghost())
            .child(Button::new(M::ContactPage).ghost())
    }
    fn landmark<'c>(element: rx::Element<'c>, role: Role) -> rx::Element<'c> {
        let ring = colors().ring;
        element.role(role).when(State::FocusVisible, move |style| style.outline(2.0, ring))
    }
    // The app's own commands first, before the landmarks in reading order.
    let canvas = rx::column().gap_3().items_start().w_full().node_ref(scope)
        .child(rx::row().w_full().gap_2().flex_wrap()
            .child(Button::new(M::OpenDialog).outline().on_click(move |cx| cx[open] = true))
            .child(Button::new(M::NextLandmark).outline().keeps_focus().on_click(move |cx| {
                if let Some(scope) = cx[scope] { craft_ui::focus::landmark_within(scope, true); }
            }))
            .child(Button::new(M::PreviousLandmark).outline().keeps_focus().on_click(move |cx| {
                if let Some(scope) = cx[scope] { craft_ui::focus::landmark_within(scope, false); }
            }))
            .child(Button::new(M::MainLandmark).outline().on_click(move |cx| {
                if let Some(scope) = cx[scope] { craft_ui::focus::main_landmark_within(scope); }
            })))
        .child(dynamic(move |cx| (cx[main], cx[aside], cx[search], cx[second], cx[only]), move |_, (main, aside, search, second, only)| {
            let nav = landmark(rx::div(), Role::Navigation).aria_label_with(move |cx| cx[name_text].clone()).child(links());
            let nav = if search { landmark(rx::div(), Role::Search).aria_label(M::FindLandmark).p_1().child(nav) } else { nav };
            let mut content = landmark(rx::column().gap_2(), if main { Role::Main } else { Role::Region }).aria_label(M::ContentLandmark)
                .child(TextInput::new(first).label(M::FirstName))
                .child(RadioGroup::new(plan).option(0, M::Free).option(1, M::TeamPlan).option(2, M::Enterprise))
                .child(if only { rx::div() } else { landmark(rx::div(), Role::Region).aria_label(M::DetailsLandmark) }.child(Checkbox::new(subscribe).label(M::Subscribe)));
            if aside { content = content.child(landmark(rx::div(), Role::Complementary).aria_label(M::RelatedLandmark).child(Button::new(M::ReadMore).ghost())); }
            // Drawn only while it has focus: the first Tab stop of a page.
            let skip = Button::new(M::SkipToContent).outline().visually_hidden_until_focus().on_click(move |cx| {
                if let Some(scope) = cx[scope] { craft_ui::focus::main_landmark_within(scope); }
            });
            let mut page = rx::column().gap_3().child(skip);
            if !only { page = page.child(nav); }
            page = page.child(content);
            if second > 0 {
                let footer = landmark(rx::div(), Role::Navigation).child(Button::new(M::TermsPage).ghost());
                page = page.child(match second { 1 => footer.aria_label(M::FooterLandmark), 2 => footer, _ => footer.aria_label_with(move |cx| cx[name_text].clone()) });
            }
            page.into()
        }))
        .child(Dialog::new(open).title(M::DialogOptions)
            .content_element(move |_| rx::div().role(Role::Region).aria_label(M::DialogChoices).child(Button::new(M::DoneStep).on_click(move |cx| cx[open] = false))))
        .into();
    let code = cx.derive(move |cx| {
        let nav = format!("div().role(Role::Navigation).aria_label({:?})\n    .child(links)", cx[name]);
        let nav = if cx[only] { String::from("// only the main landmark") } else if cx[search] { format!("div().role(Role::Search).aria_label(\"Find\")\n    .child({})", nav.replace('\n', "\n    ")) } else { nav };
        let main = if cx[main] { "Role::Main" } else { "Role::Region" };
        let details = if cx[only] { "div()" } else { "div().role(Role::Region).aria_label(\"Details\")" };
        let aside = if cx[aside] { "\n    .child(div().role(Role::Complementary).aria_label(\"Related\")\n        .child(Button::new(\"Read more\").ghost()))" } else { "" };
        let footer = match cx[second] { 0 => String::new(), 1 => String::from("\ndiv().role(Role::Navigation).aria_label(\"Footer\")\n    .child(terms)"), 2 => String::from("\ndiv().role(Role::Navigation)\n    .child(terms)"), _ => format!("\ndiv().role(Role::Navigation).aria_label({:?})\n    .child(terms)", cx[name]) };
        format!("let scope = cx.node_ref(); // the element they are in\nButton::new(\"Skip to content\").outline().visually_hidden_until_focus()\n    .on_click(|cx| if let Some(scope) = cx[scope] {{ focus::main_landmark_within(scope); }})\n{nav}\ndiv().role({main}).aria_label(\"Content\")\n    .child(TextInput::new(first).label(\"First name\"))\n    .child(RadioGroup::new(plan)\n        .option(0, \"Free\").option(1, \"Team\").option(2, \"Enterprise\"))\n    .child({details}\n        .child(Checkbox::new(subscribe).label(\"Subscribe\"))){aside}{footer}\n// F6 and Shift+F6 move between them, Alt+F6 to the main one\n// (craft_ui::focus::landmark_within, focus::main_landmark_within)")
    });
    Parts { canvas, code, controls: alloc::vec![
        bool_arg(main, Arg::Main),
        text_arg(name, Arg::Label).when(move |cx| !cx[only] || cx[second] == 3),
        bool_arg(aside, Arg::Aside),
        bool_arg(search, Arg::Search).when(move |cx| !cx[only]),
        bool_arg(only, Arg::OnlyMain),
        choice(second, Arg::SecondNav, &[M::NoneOf, M::NamedOne, M::UnnamedOne, M::SameName]),
    ] }
}
