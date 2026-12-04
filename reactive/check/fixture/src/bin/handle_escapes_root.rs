fn main() {
    let mut kept = None;
    craft_reactive::root(|cx| { kept = Some(cx.input(1u32)); });
    let _ = kept;
}
