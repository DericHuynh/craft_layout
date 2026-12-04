// Not craft: no note may be added to these errors.
fn main() {
    let mut cx = vec![1u32, 2];
    let a = &mut cx[0];
    let b = &mut cx[1];
    *a += *b;
    let r = &cx;
    let f = |cx: &Vec<u32>| { cx[0] += 1; };
    let _ = (r, f);
}
