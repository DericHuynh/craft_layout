//! Secure entry and inline editing using the same text field.
use crate::ui::rx::{caption, card, card_title, heading};
use alloc::string::String;
use craft_ui::components::IconName;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::{Binding, Button, Editable, Field, TextInput, Tree, TreeItem};
use craft_ui::strings::KitMessage;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Password,
    Reveal,
    Profile,
    Rename,
}
impl Names<kind::Id> for Ids {}

#[messages]
pub enum SecureMsg {
    #[text("Password and inline editing")]
    Title,
    #[text("Try a fictional password and change the profile name.")]
    Subtitle,
    #[text("Test password")]
    Password,
    #[text("Reveal changes only the display. Copy and cut stay disabled.")]
    Hint,
    #[text("Show password")]
    Show,
    #[text("Profile name")]
    Name,
    #[text("Select the name to edit it. Enter saves changes and Escape discards them.")]
    Instructions,
    #[text("Save")]
    Save,
    #[text("Cancel")]
    Cancel,
    #[text("Enter a name.")]
    Required,
    #[text("Name saved.")]
    Saved,
    #[text("Changes discarded.")]
    Cancelled,
    #[text("Project files")]
    Files,
    #[text("Rename the selected file")]
    Rename,
    #[text("Use a unique file name without slashes.")]
    BadName,
}

use SecureMsg as M;

/// The editor saves only to local state, after a simulated delay.
#[view]
pub fn page<'b>(cx: &mut rx::Ui<'b>) {
    let password = cx.input(String::new());
    let visible = cx.input(false);
    let name = cx.input(String::from("Sam"));
    let status = cx.input(None::<bool>);
    let password = TextInput::new(password)
        .id(Ids::Password)
        .new_password()
        .revealed(move |cx| cx[visible]);
    let toggle = Button::new(M::Show)
        .id(Ids::Reveal)
        .icon(IconName::Eye)
        .outline()
        .pressed(move |cx| cx[visible])
        .on_click(move |cx| cx[visible] = !cx[visible]);
    let editor = Editable::new(name, M::Name, M::Save, M::Cancel)
        .id(Ids::Profile)
        .display_with(|s| KitMessage::Formatted(s.into()).into())
        .validate(|draft| {
            if draft.trim().is_empty() {
                Err(M::Required.into())
            } else {
                Ok(())
            }
        })
        .save_with(|_| async {
            craft_ui::tasks::sleep(350.0).await;
            Ok(())
        })
        .on_commit(move |cx, _| cx[status] = Some(true))
        .on_cancel(move |cx| cx[status] = Some(false));
    let files = cx.input([String::from("main.rs"), String::from("lib.rs")]);
    let selected = cx.input(Some(0usize));
    let tree = Tree::new(selected, move |cx| {
        cx[files]
            .iter()
            .enumerate()
            .map(|(id, name)| TreeItem::new(id, KitMessage::Formatted(name.clone())).icon_colored(IconName::File, colors().muted_foreground))
            .collect()
    })
    .label(M::Files);
    // Key the edit session by file. Switching targets discards an unsaved draft.
    let rename = rx::dynamic(
        move |cx| cx[selected],
        move |cx, id| {
            let Some(id) = id else {
                return rx::div().into();
            };
            let other = cx[files][1 - id].clone();
            Editable::new(
                Binding::split(
                    move |cx| cx[files][id].clone(),
                    move |cx, value| cx[files][id] = value,
                ),
                M::Rename,
                M::Save,
                M::Cancel,
            )
            .id(Ids::Rename)
            .display_with(|s| KitMessage::Formatted(s.into()).into())
            .validate(move |s| {
                if s.trim().is_empty()
                    || s == other
                    || s.contains(['/', '\\'])
                    || matches!(s, "." | "..")
                {
                    Err(M::BadName.into())
                } else {
                    Ok(())
                }
            })
            .into()
        },
    );
    rx::column()
        .gap_6()
        .child(heading(M::Title, M::Subtitle))
        .child(
            rx::row().flex_wrap().items_stretch().gap_5()
                .child(card().flex_1().flex_basis(px(360.0)).min_w_0()
                    .child(Field::new(M::Password, password).description(M::Hint))
                    .child(rx::row().child(toggle)))
                .child(card().flex_1().flex_basis(px(360.0)).min_w_0()
                    .child(card_title(M::Name, rx::div()))
                    .child(caption(rx::label(M::Instructions)))
                    .child(editor)
                    .child(caption(rx::div().role(Role::Text).live().child(rx::text(move |cx| {
                        match cx[status] {
                            Some(true) => Text::from(M::Saved),
                            Some(false) => Text::from(M::Cancelled),
                            None => Text::default(),
                        }
                    }))))),
        )
        .child(
            card()
                .child(card_title(M::Files, rx::div()))
                .child(tree)
                .child(caption(rx::label(M::Rename)).font_medium().pt_3().border_t_1().border_color(Sides::ALL, colors().border))
                .child(rename),
        )
}
