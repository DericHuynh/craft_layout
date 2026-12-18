use craft_ui::prelude::ViewState;

#[derive(Clone)]
struct Owned(String);

#[derive(ViewState)]
struct State { owned: Owned }

fn require_copy<T: Copy>(_: T) {}

fn main() {
    require_copy(State { owned: Owned(String::new()) });
}
