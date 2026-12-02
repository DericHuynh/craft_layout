//! Images an element shows (`Element::image`): pixels the app decoded
//! with any crate (`add`), frames that change (`update`: a video, a
//! camera), or a surface the host draws itself (`external`: a video
//! element, a GPU texture a player renders into). Renderers read the
//! pixels by id; an update repaints the elements that show the image, and
//! nothing else.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

/// An image, by id. Copy it freely; it stays valid until [`remove`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImageId(pub u32);

struct Entry {
    width: u32,
    height: u32,
    /// Straight RGBA, row by row; `None` for an external surface.
    pixels: Option<Rc<[u8]>>,
    /// Bumped by each update: a renderer uploads again when it changes.
    version: u32,
}

crate::local::ui_local! {
    static IMAGES: RefCell<Vec<Option<Entry>>> = RefCell::new(Vec::new());
}

fn insert(entry: Entry) -> ImageId {
    IMAGES.with(|images| {
        let mut images = images.borrow_mut();
        match images.iter().position(Option::is_none) {
            Some(i) => { images[i] = Some(entry); ImageId(i as u32) }
            None => { images.push(Some(entry)); ImageId(images.len() as u32 - 1) }
        }
    })
}

/// An image of `width` × `height` straight-alpha RGBA pixels (as the
/// `png` and `image` crates decode them). Panics if `rgba` is not
/// `width * height * 4` bytes.
pub fn add(width: u32, height: u32, rgba: Vec<u8>) -> ImageId {
    assert_eq!(rgba.len(), width as usize * height as usize * 4, "an image of {width}x{height} takes {} bytes of RGBA", width as usize * height as usize * 4);
    insert(Entry { width, height, pixels: Some(Rc::from(rgba)), version: 1 })
}

/// A surface of `width` × `height` that the host draws (a video element,
/// a GPU texture another renderer fills): craft_ui places it, clips it and
/// paints what is above it; its pixels never pass through the app.
pub fn external(width: u32, height: u32) -> ImageId {
    insert(Entry { width, height, pixels: None, version: 1 })
}

/// New pixels for `image` (the next video frame). The elements that show
/// it repaint at the next frame; nothing else does. For an external
/// surface, `rgba` may be empty: it only says a new frame is there.
pub fn update(image: ImageId, rgba: Vec<u8>) {
    let changed = IMAGES.with(|images| {
        let mut images = images.borrow_mut();
        let Some(Some(entry)) = images.get_mut(image.0 as usize) else { return false };
        if entry.pixels.is_some() {
            assert_eq!(rgba.len(), entry.width as usize * entry.height as usize * 4, "an update keeps the image's size");
            entry.pixels = Some(Rc::from(rgba));
        }
        entry.version = entry.version.wrapping_add(1);
        true
    });
    if changed { crate::graph::image_changed(image); }
}

/// Forget `image`; elements still showing it draw nothing there.
pub fn remove(image: ImageId) {
    IMAGES.with(|images| if let Some(slot) = images.borrow_mut().get_mut(image.0 as usize) { *slot = None; });
}

/// Its size in pixels.
pub fn size(image: ImageId) -> Option<(u32, u32)> {
    IMAGES.with(|images| images.borrow().get(image.0 as usize).and_then(Option::as_ref).map(|e| (e.width, e.height)))
}

/// Its pixels (`None` for an external surface or a removed image), for
/// renderers.
pub fn pixels(image: ImageId) -> Option<Rc<[u8]>> {
    IMAGES.with(|images| images.borrow().get(image.0 as usize).and_then(Option::as_ref).and_then(|e| e.pixels.clone()))
}

/// Its version: it changes with each update, so a renderer that keeps a
/// texture knows when to upload again.
pub fn version(image: ImageId) -> u32 {
    IMAGES.with(|images| images.borrow().get(image.0 as usize).and_then(Option::as_ref).map_or(0, |e| e.version))
}

/// Whether the host draws it ([`external`]).
pub fn is_external(image: ImageId) -> bool {
    IMAGES.with(|images| images.borrow().get(image.0 as usize).and_then(Option::as_ref).is_some_and(|e| e.pixels.is_none()))
}
