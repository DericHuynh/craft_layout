//! A log monitor on `craft_planes`: request logs in, per-service rates and
//! latencies over a sliding window, and alerts delivered with retries.
//!
//! [`Monitor`] is the graph. [`event`] reads the log lines, [`notify`]
//! delivers alerts, [`follow`] reads files as they grow.

pub mod event;
pub mod follow;
mod monitor;
pub mod notify;
pub mod stats;

pub use event::Event;
pub use monitor::{Health, Limits, Monitor, Notice, Row};
