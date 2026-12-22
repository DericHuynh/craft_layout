//! What a UI host builds on, not the application: craft_ui's outputs,
//! rows and ordered lists.
//!
//! **Not stable.** Anything here, and the [`Cx`](crate::Cx) methods below,
//! may change in any release. The rest of the crate is what
//! [a version number promises](crate#stability) about. The methods are
//! hidden from `Cx`'s page.
//!
//! - **Bindings**: outputs that write to something outside the graph once a
//!   flush, after the effects have settled. `bindings`, `bindings_around`
//!   (a family), `bind`, `bind_boxed` (one), `share`, `bind_shared`,
//!   `unshare` (many over one compute), `fence`, `fresh_fenced` (values the
//!   host reads in its round hook).
//! - **Rows**: many outputs of one shape kept a row each. `row_table`,
//!   `site`, `add_row`, `put_member`, `rekey_row`, `end_row`.
//! - **Rounds**: `on_round`, `round_number`, `round_pending`,
//!   `defer_past_round_limit`, `take_deferred`.
//! - **Scopes by one lifetime**: `flat`, `flat_ref`, `enter_outer`.
//! - **Requests driven from outside**: `request_phase`, `replace_request`.
//! - **Looking in**: `running_sources`, and `__census`, `__audit` and
//!   `__oracle` for tests.

pub use crate::bindings::{Binding, Bindings, Fenced, SharedCompute};
pub use crate::measured::Measured;
pub use crate::pset::PersistentSet;
pub use crate::ranked::Ranked;
pub use crate::rows::{RowTable, Site};
pub use crate::splice::{Order, Splice, SpliceLog, apply_splices};
pub use crate::tasks::RequestPhase;

pub mod runs {
    #![doc = "Runs of siblings that share a shift."]
    pub use crate::runs::*;
}
