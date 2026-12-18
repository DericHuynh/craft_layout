use craft_ui::prelude::ViewState;

struct Unique;

#[derive(ViewState)]
struct State(Unique);

fn require_clone<T: Clone>(_: T) {}

fn main() {
    require_clone(State(Unique));
}
