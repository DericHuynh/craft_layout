//! Form controls, navigation and display components, each wired to state.

use crate::ui::{caption, card, card_title, heading};
use alloc::format;
use alloc::string::String;
use craft_ui::components::*;
use craft_ui::prelude::*;

const NOTIFY: [&str; 3] = ["Mentions", "Direct messages", "Weekly digest"];

pub fn page<'a>(cx: Cx<'a>) -> View<'a> {
    v_flex()
        .gap_6()
        .child(heading("Controls", "Checkable controls, ranges, tabs, disclosure, navigation and display — the GPUI-Kit set, keyboard first."))
        .child(h_flex().gap_4().items_start().child(choices(cx)).child(ranges(cx)))
        .child(h_flex().gap_4().items_start().child(tabs(cx)).child(disclosure()))
        .child(h_flex().gap_4().items_start().child(navigation(cx)).child(display()))
        .child(cx.with_scoped::<Toasts, _>(|notifications| overlays(cx, notifications).into_view()).unwrap_or_else(View::empty))
        .into_view()
}

/// Checkboxes with a "select all" over them, a switch and radios.
fn choices<'a>(cx: Cx<'a>) -> Div<'a> {
    let picked = cx.signal([true, false, true]);
    let all = move || picked.with(|p| p.iter().all(|&on| on));
    let some = move || picked.with(|p| p.iter().any(|&on| on)) && !all();
    let airplane = cx.signal(false);
    let size = cx.signal(Some(1usize));
    card()
        .flex_1()
        .child(card_title("Choices", caption(move || format!("{} of 3 on", picked.with(|p| p.iter().filter(|&&on| on).count())))))
        .child(Checkbox::new("notify-all").label("All notifications").checked(all).indeterminate(some).on_click(move |on| picked.set([on; 3])))
        .child(v_flex().pl_6().gap_2().children(NOTIFY.into_iter().enumerate().map(move |(i, label)| {
            Checkbox::new(label).label(label).checked(move || picked.with(|p| p[i])).on_click(move |on| picked.update(|p| p[i] = on))
        })))
        .child(Separator::horizontal())
        .child(Switch::new("airplane").label("Airplane mode").checked(airplane).on_click(move |on| airplane.set(on)))
        .child(Switch::new("locked").label("Managed by your organization").checked(true).disabled(true))
        .child(Separator::horizontal())
        .child(RadioGroup::horizontal("size").child("Small").child("Medium").child("Large").selected_index(size).on_change(move |i| size.set(Some(i))))
}

/// A slider driving a progress bar.
fn ranges<'a>(cx: Cx<'a>) -> Div<'a> {
    let volume = cx.signal(40.0f32);
    let upload = cx.signal(64.0f32);
    card()
        .flex_1()
        .child(card_title("Ranges", caption(move || format!("{:.0}%", volume.get()))))
        .child(Slider::new("volume", volume).step(5.0))
        .child(Progress::new().value(volume).accessibility_label("Volume"))
        .child(Separator::horizontal())
        .child(h_flex().justify_between().child(caption("Upload")).child(caption(move || format!("{:.0} of 100 MB", upload.get()))))
        .child(Progress::new().value(upload).accessibility_label("Upload"))
        .child(Slider::new("upload", upload).step(1.0))
        .child(Alert::success("Settings are saved as you change them.").title("Saved"))
}

/// The tab bar variants, each switching a panel.
fn tabs<'a>(cx: Cx<'a>) -> Div<'a> {
    let tab = cx.signal(0usize);
    let segment = cx.signal(1usize);
    let panels = ["Your name, email and avatar.", "Change your password and two-factor settings.", "Plans, invoices and payment methods.", "Invite people and manage roles."];
    card()
        .flex_1()
        .child(card_title("Tabs", Kbd::new("←→")))
        .child(
            TabBar::new("settings-tabs")
                .selected_index(tab)
                .on_click(move |i| tab.set(i))
                .child(Tab::new().label("Account"))
                .child(Tab::new().label("Security"))
                .child(Tab::new().label("Billing"))
                .child(Tab::new().label("Team").disabled(true)),
        )
        .child(div().text_sm().text_color(colors().muted_foreground).min_h(px(40.0)).child(text(move || panels[tab.get()])))
        .child(
            h_flex()
                .gap_3()
                .child(TabBar::new("view-tabs").segmented().selected_index(segment).on_click(move |i| segment.set(i)).child(Tab::new().icon(IconName::Menu).accessibility_label("List")).child(Tab::new().label("Board")).child(Tab::new().label("Timeline")))
                .child(TabBar::new("pill-tabs").pill().selected_index(segment).on_click(move |i| segment.set(i)).child(Tab::new().label("Day")).child(Tab::new().label("Week")).child(Tab::new().label("Month"))),
        )
}

/// An accordion and a collapsible.
fn disclosure<'a>() -> View<'a> {
    scoped(|cx| {
        let more = cx.signal(false);
        card()
            .flex_1()
            .child(card_title("Disclosure", caption("one open at a time")))
            .child(
                Accordion::new("faq")
                    .item(|item| item.title("Is it accessible?").open(true).content(|_| "Yes. Headers are buttons that report whether they are expanded, and Tab, Enter and Space work.".into_view()))
                    .item(|item| item.title("Is it styled?").content(|_| "With the theme's tokens, so the dark theme restyles it.".into_view()))
                    .item(|item| item.title("Is it animated?").disabled(true)),
            )
            .child(
                Collapsible::new()
                    .open(more)
                    .trigger(Button::new("more").ghost().label(move || if more.get() { "Show less" } else { "Show more" }).on_click(move |_| more.update(|m| *m = !*m)))
                    .content(|_| caption("Collapsed content is unmounted, so its state is dropped with it.").into_view()),
            )
            .into_view()
    })
}

/// A breadcrumb over a paginated list.
fn navigation<'a>(cx: Cx<'a>) -> Div<'a> {
    let page = cx.signal(4usize);
    let folder = cx.signal("Reports");
    card()
        .flex_1()
        .child(card_title("Navigation", caption(move || format!("page {} of 24", page.get()))))
        .child(
            Breadcrumb::new()
                .child(BreadcrumbItem::new("Home").icon(IconName::House).on_click(move || folder.set("Home")))
                .child(BreadcrumbItem::new("Documents").on_click(move || folder.set("Documents")))
                .child(BreadcrumbItem::new(move || folder.get())),
        )
        .child(Pagination::new("pages").current_page(page).total_pages(24).on_click(move |to| page.set(to)))
        .child(Pagination::new("pages-compact").compact().current_page(page).total_pages(24).on_click(move |to| page.set(to)))
}

/// A description list, a group box and an empty state.
fn display<'a>() -> Div<'a> {
    card()
        .flex_1()
        .child(card_title("Display", caption("")))
        .child(
            DescriptionList::new()
                .columns(2)
                .item("Name", "Ada Lovelace", 1)
                .item("Role", Badge::new().child("Admin"), 1)
                .item("Email", "ada@example.com", 2),
        )
        .child(GroupBox::new().title("Inbox").fill().child(Empty::new().icon(IconName::Inbox).title("No messages").description("New messages show up here.").child(Button::new("compose").label("Compose").outline().compact())))
}

const PRIORITIES: [&str; 4] = ["Low", "Normal", "High", "Urgent"];

/// Modal dialogs, a sheet, menus, a select and notifications.
fn overlays<'a>(cx: Cx<'a>, notifications: &'a Notifications<'_>) -> Div<'a> {
    let edit = cx.signal(false);
    let confirm = cx.signal(false);
    let filters = cx.signal(false);
    let priority = cx.signal(Some("Normal"));
    let name = cx.signal(String::from("Ada Lovelace"));
    let pinned = cx.signal(true);
    let notify = move |n: Notification| notifications.push(n);
    card()
        .child(card_title("Dialogs, menus and notifications", caption("focus moves in, and back when they close")))
        .child(
            h_flex()
                .gap_3()
                .flex_wrap()
                .items_center()
                .child(Button::new("open-edit").label("Edit profile").outline().on_click(move |_| edit.set(true)))
                .child(Button::new("open-delete").label("Delete project").danger().on_click(move |_| confirm.set(true)))
                .child(Button::new("open-filters").label("Filters").icon(IconName::Filter).outline().on_click(move |_| filters.set(true)))
                .child(
                    DropdownMenu::new("more").trigger(Button::new("more-trigger").label("More").dropdown_caret(true).outline()).menu(move |menu| {
                        menu.label("Project")
                            .item(MenuItem::new("Rename").icon(IconName::Pencil).shortcut("F2").on_click(move || notify(Notification::info("Rename chosen"))))
                            .item(MenuItem::new("Duplicate").icon(IconName::Copy).on_click(move || notify(Notification::info("Duplicated"))))
                            .item(MenuItem::new("Archive").disabled(true))
                            .separator()
                            .menu_with_check("Pinned", pinned, move || pinned.update(|p| *p = !*p))
                    }),
                )
                .child(Select::new("priority", priority).items(PRIORITIES.to_vec()).placeholder("Priority").w(px(160.0)))
                .child(Button::new("notify").label("Notify").ghost().on_click(move |_| notify(Notification::success("Your changes were saved.").title("Saved")))),
        )
        .child(
            ContextMenu::new("canvas-menu")
                .menu(move |menu| menu.menu("Paste", move || notify(Notification::info("Pasted"))).menu("Select all", move || notify(Notification::info("Selected all"))))
                .child(div().h(px(72.0)).rounded_lg().border_1().border_dashed().border_color(colors().border).flex().items_center().justify_center().child(caption("Right-click here"))),
        )
        .child(
            Dialog::new("edit-dialog", edit)
                .title("Edit profile")
                .description("Make changes to your profile. Save when you are done.")
                .content(move |_| v_flex().gap_2().child(Label::new("Name")).child(TextInput::new("edit-name", name)).into_view())
                .footer(move |_| {
                    h_flex()
                        .gap_2()
                        .child(Button::new("edit-cancel").label("Cancel").outline().on_click(move |_| edit.set(false)))
                        .child(Button::new("edit-save").label("Save").primary().on_click(move |_| {
                            edit.set(false);
                            notify(Notification::success(format!("Saved {}", name.get())).title("Profile updated"));
                        }))
                        .into_view()
                }),
        )
        .child(
            AlertDialog::new("delete-dialog", confirm)
                .title("Delete this project?")
                .description("Its tasks and history go with it. This can't be undone.")
                .ok_text("Delete")
                .danger()
                .on_ok(move || {
                    notify(Notification::error("Project deleted").title("Deleted"));
                    true
                }),
        )
        .child(
            Sheet::new("filters-sheet", filters)
                .title("Filters")
                .description("Narrow the task list.")
                .content(|_| v_flex().gap_3().child(Checkbox::new("only-open").label("Only open tasks").checked(true)).child(Checkbox::new("mine").label("Assigned to me")).into_view())
                .footer(move |_| Button::new("apply-filters").label("Apply").primary().on_click(move |_| filters.set(false)).into_view()),
        )
}
