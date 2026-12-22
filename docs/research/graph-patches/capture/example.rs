fn quote(price: u64, fee: u64) -> impl Fn() -> u64 {
    move || price * 2 + fee
}

fn main() {
    let compute = quote(10, 3);
    println!(
        "size={} align={} answer={}",
        std::mem::size_of_val(&compute),
        std::mem::align_of_val(&compute),
        compute()
    );
}
