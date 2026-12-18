use craft_ui::prelude::view;

struct Unique;

#[view]
struct State(Unique);

fn require_clone<T: Clone>(_: T) {}

fn main() {
    require_clone(State(Unique));
}
