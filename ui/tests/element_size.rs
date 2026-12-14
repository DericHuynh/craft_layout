//! An element's builder value stays small: the fields most elements never
//! set live in boxed parts (`Semantics`, `Overlay`, `Scrolling`,
//! `Drawing`, the providers it is put under), made only by the builders
//! that set them: each costs the element one pointer.

#[test]
fn an_element_carries_only_its_common_fields() {
    let size = core::mem::size_of::<craft_ui::rx::Element<'static>>();
    println!("Element: {size} bytes");
    assert!(size <= 768, "Element grew to {size} bytes: put rarely set fields in a part");
}
