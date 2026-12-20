//! An image gallery inside a standard modal, with loading and failure
//! announced by the same live region as changes of image and magnification.
use super::{Binding, Button, Dialog, Disable, IntoBinding, ScrollArea};
use crate::a11y::Role;
use crate::alloc_prelude::*;
use crate::components::IconName;
use crate::events::Key;
use crate::image::ImageId;
use crate::rx::{self, Ctx, Input, Text, View, div};
use crate::strings::KitMessage;
use crate::style::{StyleRefinement, px};

/// The current state of an app-loaded picture. The app retains ownership of
/// its image handles and removes them when the gallery is disposed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PreviewImage {
    /// Waiting for the app to decode or download the image.
    Loading,
    /// A decoded image or an external surface.
    Ready(ImageId),
    /// Loading failed. Display the gallery's fallback message.
    Failed,
}

/// Modal preview of one or more images. Escape closes the dialog and returns
/// focus. The arrows and Home/End navigate, +/− change the zoom and 0 resets it.
/// Shift with an arrow pans a magnified image.
pub struct ImagePreview<'b> {
    open: Binding<'b, bool>,
    title: Text,
    zoom_in: Text,
    zoom_out: Text,
    failure: Text,
    images: Vec<(Text, super::Rule<'b, PreviewImage>)>,
    index: Option<Input<'b, usize>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b> ImagePreview<'b> {
    /// Name the dialog and zoom controls and supply a localized fallback.
    pub fn new(
        open: impl IntoBinding<'b, bool>,
        title: impl Into<Text>,
        zoom_in: impl Into<Text>,
        zoom_out: impl Into<Text>,
        failure: impl Into<Text>,
    ) -> Self {
        Self {
            open: open.into_binding(),
            title: title.into(),
            zoom_in: zoom_in.into(),
            zoom_out: zoom_out.into(),
            failure: failure.into(),
            images: Vec::new(),
            index: None,
            id: None,
            style: StyleRefinement::default(),
        }
    }

    /// Share the current index with the app, for opening from a thumbnail.
    pub fn index(mut self, index: Input<'b, usize>) -> Self {
        self.index = Some(index);
        self
    }

    /// A decoded picture, with alternative text.
    pub fn image(self, alt: impl Into<Text>, image: ImageId) -> Self {
        self.image_with(alt, move |_| PreviewImage::Ready(image))
    }

    /// A picture whose loading state follows the app. Only the currently
    /// visible image source is tracked while the dialog is open.
    pub fn image_with(
        mut self,
        alt: impl Into<Text>,
        source: impl Fn(&Ctx<'b>) -> PreviewImage + 'b,
    ) -> Self {
        self.images.push((alt.into(), Box::new(source)));
        self
    }
}

impl Styled for ImagePreview<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

controls! { { ['b] ImagePreview<'b> => id: id } }

impl<'b> From<ImagePreview<'b>> for View<'b> {
    fn from(preview: ImagePreview<'b>) -> View<'b> {
        rx::view(move |cx| {
            let ImagePreview {
                open,
                title,
                zoom_in,
                zoom_out,
                failure,
                images,
                index,
                id,
                style,
            } = preview;
            let images = &**cx.alloc(images);
            let last = images.len().saturating_sub(1);
            let index = index.unwrap_or_else(|| cx.input(0));
            let failure = &*cx.alloc(failure);
            // Put Close beside the other controls. A corner button after
            // the caption in tab order jumps back above Next on phones.
            let open = cx.place(open);
            let mut dialog = Dialog::new(open)
                .close_button(false)
                .title(title.clone())
                .centered()
                .style(style);
            dialog.id = id;
            dialog.content_element(move |cx| {
                let zoom = cx.input(100u32);
                let offset = cx.input((0f32, 0f32));
                let at = cx.derive(move |cx| cx[index].min(last));
                let image = cx.derive(move |cx| {
                    let Some((_, source)) = images.get(cx[at]) else {
                        return PreviewImage::Failed;
                    };
                    let state = source(rx::outer(cx));
                    match state {
                        PreviewImage::Ready(id)
                            if !crate::image::size(id).is_some_and(|(w, h)| w > 0 && h > 0) =>
                        {
                            PreviewImage::Failed
                        }
                        state => state,
                    }
                });
                cx.effect(
                    move |cx| (cx[at], cx[image]),
                    move |cx, _| {
                        cx[zoom] = 100;
                        cx[offset] = (0.0, 0.0);
                    },
                );
                let frame = cx.bounds_cell();
                let stage = rx::dynamic(
                    move |cx| (cx[at], cx[image]),
                    move |_, (at, image)| {
                        let PreviewImage::Ready(id) = image else {
                            let content = match image {
                                PreviewImage::Loading => div()
                                    .role(Role::ProgressBar)
                                    .aria_label(KitMessage::Loading)
                                    .child(super::spinner()),
                                _ => rx::label(failure.clone()),
                            };
                            return div()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .child(content)
                                .into();
                        };
                        let (w, h) = crate::image::size(id).unwrap_or((1, 1));
                        let picture = div()
                            .image(id)
                            .aria_label(images[at].0.clone())
                            .flex_shrink_0()
                            .style_with(move |cx, s| {
                                let b = cx[frame];
                                let scale = (b.width / w as f32).min(b.height / h as f32)
                                    * cx[zoom] as f32
                                    / 100.0;
                                s.w(px(scale * w as f32)).h(px(scale * h as f32))
                            });
                        div()
                            .min_w_full()
                            .min_h_full()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(picture)
                            .into()
                    },
                );
                let ready = cx.derive(move |cx| matches!(cx[image], PreviewImage::Ready(_)));
                let previous = Button::icon_only(IconName::ChevronLeft, KitMessage::Previous)
                    .disabled(move |cx| cx[at] == 0)
                    .on_click(move |cx| cx[index] = cx[at].saturating_sub(1));
                let next = Button::icon_only(IconName::ChevronRight, KitMessage::Next)
                    .disabled(move |cx| cx[at] == last)
                    .on_click(move |cx| cx[index] = (cx[at] + 1).min(last));
                let smaller = Button::blank()
                    .icon(IconName::Minus)
                    .tooltip(zoom_out.clone())
                    .disabled(move |cx| !cx[ready] || cx[zoom] == 50)
                    .on_click(move |cx| cx[zoom] -= 25);
                let bigger = Button::blank()
                    .icon(IconName::Plus)
                    .tooltip(zoom_in.clone())
                    .disabled(move |cx| !cx[ready] || cx[zoom] == 400)
                    .on_click(move |cx| cx[zoom] += 25);
                let reset = Button::blank()
                    .label_with(move |cx| zoom_label(cx[zoom]))
                    .tooltip(KitMessage::Restore)
                    .disabled(move |cx| cx[zoom] == 100)
                    .on_click(move |cx| cx[zoom] = 100);
                let mut controls = rx::row()
                    .gap_2()
                    .items_center()
                    .justify_center()
                    .flex_wrap();
                if last != 0 {
                    controls = controls.child(previous);
                }
                controls = controls.child(smaller).child(reset).child(bigger);
                if last != 0 {
                    controls = controls.child(next);
                }
                controls = controls.child(
                    Button::icon_only(IconName::Close, KitMessage::Close)
                        .part(crate::name::Part::Close)
                        .on_click(move |cx| cx[open] = false),
                );
                let status = rx::row()
                    .live()
                    .gap_2()
                    .items_center()
                    .justify_center()
                    .flex_wrap()
                    .child(rx::text(move |cx| {
                        images
                            .get(cx[at])
                            .map(|(alt, _)| alt.clone())
                            .unwrap_or_default()
                    }))
                    .child(
                        rx::text(move |cx| match cx[image] {
                            PreviewImage::Loading => KitMessage::Loading.into(),
                            PreviewImage::Ready(_) => zoom_label(cx[zoom]),
                            PreviewImage::Failed => failure.clone(),
                        })
                        .visually_hidden(),
                    );
                div()
                    .role(Role::ScrollRegion)
                    .aria_label(title.clone())
                    .focusable()
                    .auto_focus()
                    .gap_3()
                    .on(rx::KeyDown, move |cx, event| {
                        let mods = event.modifiers;
                        if mods.control || mods.platform || mods.alt {
                            return;
                        }
                        let rtl = super::rtl_here();
                        match event.key {
                            Key::Left if mods.shift => cx[offset].0 -= 40.0,
                            Key::Right if mods.shift => cx[offset].0 += 40.0,
                            Key::Up if mods.shift => cx[offset].1 -= 40.0,
                            Key::Down if mods.shift => cx[offset].1 += 40.0,
                            Key::Left | Key::Right => {
                                cx[index] = if (event.key == Key::Right) != rtl {
                                    (cx[at] + 1).min(last)
                                } else {
                                    cx[at].saturating_sub(1)
                                }
                            }
                            Key::Home => cx[index] = 0,
                            Key::End => cx[index] = last,
                            Key::Char('+' | '=') if cx[ready] => {
                                cx[zoom] = (cx[zoom] + 25).min(400)
                            }
                            Key::Char('-') if cx[ready] => cx[zoom] = (cx[zoom] - 25).max(50),
                            Key::Char('0') => cx[zoom] = 100,
                            _ => return,
                        }
                        event.stop_propagation();
                    })
                    .child(
                        div()
                            .w_full()
                            .style_with(|cx, style| {
                                rx::env::track(cx, rx::env::Env::Window);
                                let available = crate::graph::window_size();
                                // Leave room for the heading, caption and buttons.
                                // Narrow dialogs can wrap their controls onto two rows.
                                let chrome = if available.x < 360.0 { 242.0 } else { 196.0 };
                                style.h(px((available.y * 0.9 - chrome).clamp(48.0, 216.0)))
                            })
                            .bounds(frame)
                            .bg(crate::theme::colors().muted)
                            .aria_busy(move |cx| cx[image] == PreviewImage::Loading)
                            .child(ScrollArea::new(stage).both().offset(offset)),
                    )
                    .child(status)
                    .child(controls)
            })
        })
    }
}

fn zoom_label(percent: u32) -> Text {
    Text::data(alloc::format!("{}%", crate::intl::number(percent)))
}
