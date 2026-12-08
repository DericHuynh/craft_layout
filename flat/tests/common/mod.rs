//! What the tests share: `craft_flat`'s declarations as `LayoutTree`'s
//! parameters, and the content `LayoutTree` measures.
#![allow(dead_code)]

use craft_flat::Len;
use craft_layout::{Lu, Xy};

pub fn lu(v: Len) -> Lu { Lu::from_units(v) }

#[allow(unused_imports)]
pub use craft_flat::layout_params::{arrange_of, params};

/// What `LayoutTree` measures: fixed content, or words that wrap.
pub enum Content {
    Fixed([Len; 2]),
    Words { words: Vec<Len>, space: Len, line: Len },
}

/// Words broken greedily at `wrap`, directly: the widest line and the
/// height.
pub fn measure(content: &Content, wrap: Option<Lu>) -> Xy<Lu> {
    match content {
        Content::Fixed(size) => Xy::new(lu(size[0]), lu(size[1])),
        Content::Words { words, space, line } => {
            let wrap = wrap.map_or(Len::MAX, |w| w.units());
            let (mut lines, mut widest, mut width) = (0, 0, None::<Len>);
            for &word in words {
                width = Some(match width {
                    Some(w) if w + space + word <= wrap => w + space + word,
                    Some(w) => { widest = widest.max(w); lines += 1; word }
                    None => word,
                });
            }
            if let Some(w) = width { widest = widest.max(w); lines += 1; }
            Xy::new(lu(widest), lu(line * lines))
        }
    }
}
