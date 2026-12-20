//! Projects: the list, and a dialog that creates one, with validation.

use crate::messages::Msg;
use crate::model::{Project, Status, Store, next_key};
use crate::Ids;
use craft_ui::components::Notification;
use craft_ui::rx::components::{Button, Dialog, Field, Toasts};
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;

impl<'b> Store<'b> {
    #[view]
    pub(super) fn projects_page<'p: 'b>(self, cx: &mut Ui<'b>, toasts: &'p Toasts<'p>) {
        let creating = cx.input(false);
        let name = cx.input(String::new());
        let key = cx.input(String::new());
        // What's wrong with the form, if anything: derived from the fields.
        let problem = cx.derive(move |cx| {
            let (name, key) = (cx[name].trim().to_string(), cx[key].trim().to_string());
            if name.is_empty() { return Some(Msg::MissingProjectName); }
            if key.len() != 3 || !key.chars().all(|c| c.is_ascii_uppercase()) { return Some(Msg::InvalidKey); }
            if cx.iter(self.projects).any(|(_, p)| p.key == key) { return Some(Msg::DuplicateKey); }
            None
        });
        column()
            .gap_4()
            .child(row().items_center()
                .child(label(Msg::Projects).text_xl().font_bold().flex_1())
                .child(Button::new(Msg::NewProject).primary().id(Ids::NewProject).on_click(move |cx| cx[creating] = true)))
            .child(for_each_in(self.projects).row_element(move |EntryRow { cx, item, .. }| {
                let project = *item.key();
                let open = cx.derive(move |cx| cx.iter(self.issues).filter(|(_, i)| i.project == project && i.status != Status::Done).count());
                row().id(Ids::ProjectRow(project)).gap_4().p_4().rounded_lg().border_1().border_color(Sides::ALL, ColorToken::Border)
                    .child(text(move |cx| Text::data(cx[item].key.clone())).font_bold().w(px(48.0)))
                    .child(column()
                        .child(text(move |cx| Text::data(cx[item].name.clone())).font_semibold())
                        .child(text(move |cx| Text::data(cx[item].description.clone())).text_sm().text_color(ColorToken::MutedForeground)).flex_1())
                    .child(text(move |cx| Msg::OpenCount(cx[open])).text_sm())
            }))
            .child(Dialog::new(creating)
                .title(Msg::NewProject)
                .content_element(move |_| {
                    column().gap_3()
                        .child(Field::new(Msg::Name, TextInput::new(name)).id(Ids::ProjectName))
                        .child(Field::new(Msg::Key, TextInput::new(key).placeholder(Msg::KeyExample)).description(Msg::KeyHint).id(Ids::ProjectKey))
                        .child(text(move |cx| cx[problem].clone().map(Text::from).unwrap_or_default()).id(Ids::ProjectError).text_sm().text_color(ColorToken::Danger))
                })
                .footer_element(move |_| {
                    row().gap_2().justify_end()
                        .child(Button::new(Msg::Cancel).ghost().on_click(move |cx| cx[creating] = false))
                        .child(Button::new(Msg::Create).primary().id(Ids::CreateProject).disabled(move |cx| cx[problem].is_some()).on_click(move |cx| {
                            let id = next_key(cx, self.projects);
                            let project = Project { name: cx[name].trim().into(), key: cx[key].trim().into(), description: String::new() };
                            let message = Msg::CreatedProject(project.name.clone());
                            cx.insert(self.projects, id, project);
                            cx[name].clear();
                            cx[key].clear();
                            cx[creating] = false;
                            toasts.push(cx, Notification::new(message));
                        }))
                }))
    }
}
