fn main() {
    let mut kept = None;
    craft_planes::fresh(|cx| { kept = Some(cx.input(1u32)); });
    let _ = kept;
}
