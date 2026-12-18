use craft_ui::prelude::view;

#[derive(Clone)]
struct Owned(String);

#[view]
struct State { owned: Owned }

fn require_copy<T: Copy>(_: T) {}

fn main() {
    require_copy(State { owned: Owned(String::new()) });
}
