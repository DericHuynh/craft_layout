//! A workspace that remembers its layout and previews the project's artwork.

use crate::ui::rx::{caption, card, card_title, heading};
use craft_ui::components::{IconName, Size};
use craft_ui::prelude::*;
use craft_ui::rx;
use rx::components::{Button, Checkbox, Dock, DockAxis, DockLayout, ImagePreview, PreviewImage};

#[name(Id)]
enum Ids {
    Dock,
    Save,
    Restore,
    Reset,
    Open,
    Loading,
    Failure,
    Preview,
}

/// Workspace instructions and the names read by assistive technology.
#[messages]
pub enum WorkspaceMsg {
    #[text("Studio")]
    Title,
    #[text("Arrange project panels, save the layout and inspect the artwork.")]
    Subtitle,
    #[text("Project panels")]
    Panels,
    #[text(
        "Drag the divider to resize. Drag the tab grip to another panel or press it to move the tab. Split opens a new panel."
    )]
    Hint,
    #[text("Split below")]
    Split,
    #[text("Move tab to next panel")]
    Move,
    #[text("Brief")]
    Brief,
    #[text("Design a pair of landscape prints.")]
    BriefText,
    #[text("Notes")]
    Notes,
    #[text("Use warm and cool colors.")]
    NotesText,
    #[text("Files")]
    Files,
    #[text("Two landscape illustrations")]
    FilesText,
    #[text("Save")]
    Save,
    #[text("Restore")]
    Restore,
    #[text("Reset")]
    Reset,
    #[text("Layout saved")]
    Saved,
    #[text("Layout restored")]
    Restored,
    #[text("Layout reset")]
    ResetDone,
    #[text("Image preview")]
    Preview,
    #[text("Show loading state")]
    Loading,
    #[text("Show failed request")]
    Failure,
    #[text("Open gallery")]
    Open,
    #[text("Sunrise above coral hills")]
    Dawn,
    #[text("Moon over blue hills")]
    Dusk,
    #[text("Zoom in")]
    ZoomIn,
    #[text("Zoom out")]
    ZoomOut,
    #[text("Image unavailable")]
    Missing,
    #[text(
        "Use the arrows to switch pictures and + or − to zoom. Shift with an arrow pans the image."
    )]
    Keys,
}

use WorkspaceMsg as M;

fn initial() -> DockLayout {
    let mut layout = DockLayout::new(1);
    layout.open(2, 1);
    layout.open(3, 2);
    layout.split(3, DockAxis::Vertical);
    layout.select(1);
    layout
}

/// The workspace gallery page.
#[view]
pub fn page<'b>(cx: &mut rx::Ui<'b>) {
    let layout = cx.input(initial());
    let saved = cx.input(initial().save());
    let status = cx.input(None::<u8>);
    let workspace = Dock::new(layout, M::Panels, M::Split, M::Move)
        .id(Ids::Dock)
        .vertical()
        .style_grip(|s| s.bg(colors().background).transition(Motion::Fast))
        .h(px(432.0))
        .panel(1, M::Brief, |_| rx::label(M::BriefText).into())
        .panel(2, M::Notes, |_| rx::label(M::NotesText).into())
        .panel(3, M::Files, |_| rx::label(M::FilesText).into());
    let actions = rx::row()
        .items_center()
        .gap_2()
        .flex_wrap()
        .child(
            Button::new(M::Save)
                .id(Ids::Save)
                .with_size(Size::Small)
                .primary()
                .on_click(move |cx| {
                    cx[saved] = cx[layout].save();
                    cx[status] = Some(0);
                }),
        )
        .child(
            Button::new(M::Restore)
                .id(Ids::Restore)
                .icon(IconName::Undo)
                .with_size(Size::Small)
                .outline()
                .on_click(move |cx| {
                    if let Some(state) = DockLayout::restore(&cx[saved]) {
                        cx[layout] = state;
                        cx[status] = Some(1);
                    }
                }),
        )
        .child(
            Button::new(M::Reset)
                .id(Ids::Reset)
                .with_size(Size::Small)
                .ghost()
                .on_click(move |cx| {
                    cx[layout] = initial();
                    cx[status] = Some(2);
                }),
        );
    let panels = card()
        .child(card_title(M::Panels, rx::View::empty()))
        .child(caption(rx::label(M::Hint)))
        .child(actions.child(caption(
            rx::text(move |cx| match cx[status] {
                Some(0) => M::Saved.into(),
                Some(1) => M::Restored.into(),
                Some(_) => M::ResetDone.into(),
                None => Text::default(),
            })
            .live(),
        )))
        .child(rx::div().bg(colors().muted).rounded_lg().child(workspace));

    let pair = [landscape(false), landscape(true)];
    cx.on_cleanup(move |_| {
        for id in pair {
            craft_ui::image::remove(id);
        }
    });
    let open = cx.input(false);
    let index = cx.input(0usize);
    let loading = cx.input(false);
    let failed = cx.input(false);
    let mut pictures = rx::row().gap_3().flex_wrap();
    for (i, alt) in [M::Dawn, M::Dusk].into_iter().enumerate() {
        pictures = pictures.child(
            rx::button()
                .aria_label(alt)
                .image(pair[i])
                // Keep the 16:9 thumbnails independent of the 480×270 source.
                .w(px(176.0))
                .h(px(99.0))
                .below(crate::app::NARROW, |s| s.w(px(112.0)).h(px(63.0)))
                .rounded_lg()
                .hover(|s| s.opacity(0.88))
                .focused(|s| {
                    s.border_2().border_color(Sides::ALL, colors().ring)
                })
                .on(Click, move |cx, _| {
                    cx[index] = i;
                    cx[open] = true;
                }),
        );
    }
    let preview = card()
        .child(card_title(M::Preview, rx::View::empty()))
        .child(caption(rx::label(M::Keys)))
        .child(pictures)
        .child(Checkbox::new(loading).id(Ids::Loading).label(M::Loading))
        .child(
            Checkbox::new(failed)
                .id(Ids::Failure)
                .label(M::Failure)
                .disabled(move |cx| cx[loading]),
        )
        .child(Button::new(M::Open).primary().leading(IconName::Image).id(Ids::Open).on_click(move |cx| {
            cx[index] = 0;
            cx[open] = true;
        }))
        .child(
            ImagePreview::new(open, M::Preview, M::ZoomIn, M::ZoomOut, M::Missing)
                .id(Ids::Preview)
                .index(index)
                .image_with(M::Dawn, move |cx| {
                    if cx[loading] {
                        PreviewImage::Loading
                    } else if cx[failed] {
                        PreviewImage::Failed
                    } else {
                        PreviewImage::Ready(pair[0])
                    }
                })
                .image(M::Dusk, pair[1]),
        );
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Subtitle))
        .child(
            rx::grid()
                .grid_cols(GridTemplate::auto_fill(Lu::px(420)))
                .grid_lanes()
                .gap_4()
                .child(panels)
                .child(preview),
        )
}

/// Two self-contained gallery assets, decoded and retained by the page.
fn landscape(night: bool) -> craft_ui::image::ImageId {
    let mut rgba = alloc::vec::Vec::with_capacity(480 * 270 * 4);
    for y in 0..270i32 {
        for x in 0..480i32 {
            let u = if night { 480 - x } else { x };
            let rgb = if y > 165 + (u - 110).abs() / 3 {
                if night { [17, 34, 71] } else { [118, 48, 78] }
            } else if y > 118 + (u - 380).abs() / 4 {
                if night { [41, 86, 134] } else { [208, 86, 94] }
            } else if (u - 277).pow(2) + (y - 115).pow(2) < 44 * 44 {
                [255, 246, 195]
            } else if night {
                [32, (40 + y / 3) as u8, (104 + y / 2) as u8]
            } else {
                [255, (131 + y / 3) as u8, 113]
            };
            rgba.extend_from_slice(&rgb);
            rgba.push(255);
        }
    }
    craft_ui::image::add(480, 270, rgba)
}
