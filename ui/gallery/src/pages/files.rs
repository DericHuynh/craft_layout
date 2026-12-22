//! Picking and dropping files share one selection policy. The sample app
//! acknowledges chunks locally so it never transmits a visitor's data.
use crate::ui::rx::{caption, card, card_title, heading};
use alloc::{string::String, vec};
use core::cell::Cell;
use craft_ui::{
    a11y::Role,
    components::IconName,
    prelude::*,
    rx::{
        self,
        components::{
            Button, FileError, FileHandle, FileOptions, FileTrigger, Progress, Upload, UploadState,
        },
    },
};

#[messages]
pub enum FilesMsg {
    #[text("File upload")]
    Title,
    #[text("Try the upload controls locally. Your files stay on this device.")]
    Intro,
    #[text("Choose files")]
    Choose,
    #[text("Drop text files or images here")]
    Drop,
    #[text("Select one or more TXT, PNG or JPEG files.")]
    Hint,
    #[text("Transfer progress")]
    Progress,
    #[text("No files selected")]
    Empty,
    #[text("Sending {0}")]
    Sending(String),
    #[text("Transfer complete")]
    Complete,
    #[text("Transfer cancelled")]
    Cancelled,
    #[text("Selection cancelled")]
    Dismissed,
    #[text("This host cannot open files. Try the sample.")]
    Unavailable,
    #[text("Choose only TXT, PNG or JPEG files.")]
    Rejected,
    #[text("Transfer failed. Retry to resume.")]
    Error,
    #[text("Cancel")]
    Cancel,
    #[text("Retry")]
    Retry,
    #[text("Test a failed transfer")]
    Test,
    #[text("The sample pauses halfway. Retry to finish it, or cancel.")]
    Explanation,
}
use FilesMsg as M;

#[view]
pub fn page<'b>(cx: &mut rx::Ui<'b>) {
    let selection_error = cx.input(None::<FileError>);
    let fail_once = &*cx.alloc(Cell::new(false));
    let upload = Upload::new(cx, move |chunk| async move {
        craft_ui::tasks::sleep(450.0).await;
        if chunk.offset >= chunk.file.size() / 2 && fail_once.replace(false) {
            return Err(FileError::Transfer);
        }
        Ok(())
    });
    let running = move |cx: &rx::Ctx<'b>| upload.state(cx) == UploadState::Running;
    let trigger = FileTrigger::new(M::Choose, move |cx, result| match result {
        Ok(files) => {
            fail_once.set(false);
            cx[selection_error] = None;
            upload.start(cx, files);
        }
        Err(error) => cx[selection_error] = Some(error),
    })
    .primary()
    .icon(IconName::Upload)
    .options(
        FileOptions::new()
            .multiple(true)
            .accept([".txt", ".png", ".jpg", ".jpeg"]),
    )
    .drop_zone(M::Drop)
    .disabled(running);
    let status = rx::div()
        .role(Role::Status)
        .live()
        .text_sm()
        .text_color(colors().muted_foreground)
        .child(rx::text(move |cx| match cx[selection_error] {
            Some(FileError::Cancelled) => M::Dismissed,
            Some(FileError::Unavailable) => M::Unavailable,
            Some(_) => M::Rejected,
            None => match upload.state(cx) {
                UploadState::Idle => M::Empty,
                UploadState::Running => {
                    M::Sending(String::from(upload.current(cx).unwrap().name()))
                }
                UploadState::Complete => M::Complete,
                UploadState::Cancelled => M::Cancelled,
                UploadState::Failed(_) => M::Error,
            },
        }));
    let controls = rx::row()
        .gap_2()
        .flex_wrap()
        .child(
            Button::new(M::Cancel)
                .outline()
                .disabled(move |cx| {
                    !matches!(
                        upload.state(cx),
                        UploadState::Running | UploadState::Failed(_)
                    )
                })
                .on_click(move |cx| {
                    cx[selection_error] = None;
                    upload.cancel(cx);
                }),
        )
        .child(
            Button::new(M::Retry)
                .icon(IconName::Refresh)
                .primary()
                .disabled(move |cx| !matches!(upload.state(cx), UploadState::Failed(_)))
                .on_click(move |cx| {
                    cx[selection_error] = None;
                    upload.retry(cx);
                }),
        );
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Intro))
        .child(
            card()
                .child(trigger)
                .child(caption(rx::label(M::Hint)))
                .child(card_title(M::Progress, controls).flex_wrap().pt_4().border_t_1().border_color(Sides::ALL, colors().border))
                .child(Progress::new(move |cx| upload.percent(cx)).label(M::Progress))
                .child(status),
        )
        .child(
            card()
                .child(rx::row().child(Button::new(M::Test).outline().disabled(running).on_click(move |cx| {
                    fail_once.set(true);
                    cx[selection_error] = None;
                    upload.start(
                        cx,
                        vec![FileHandle::from_bytes(
                            "sample.txt",
                            "text/plain",
                            vec![b'x'; 1024 * 1024],
                        )],
                    );
                })))
                .child(caption(rx::label(M::Explanation))),
        )
}
