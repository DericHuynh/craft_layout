//! A child of the wrong type: the error names it and says what would do.
use craft_ui::rx::prelude::*;

struct Invoice { total: u32 }

fn main() {
    let invoice = Invoice { total: 3 };
    let _ = Harness::rx(100.0, 100.0, move |_| column().child(invoice).into());
}
