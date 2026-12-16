//! Shared contract types between the core, the worker and the frontend.
//!
//! This crate is the single source of the `andomi.job/1` and `andomi.worker/1` contracts
//! (architecture.md §5). The TypeScript types and the JSON Schema are generated from it, see
//! `README.md`. Receivers ignore unknown fields, so no type uses `deny_unknown_fields`.

#[cfg(feature = "codegen")]
pub mod codegen;
pub mod naming;
pub mod page_range;
mod types;

pub use types::command::*;
pub use types::common::*;
pub use types::event::*;
pub use types::helper::*;
pub use types::settings::*;
pub use types::worker::*;

/// Frontend <-> core API identifier (architecture.md §5.1).
pub const JOB_API: &str = "andomi.job/1";

/// Core <-> worker NDJSON protocol identifier (architecture.md §5.5).
pub const WORKER_PROTOCOL: &str = "andomi.worker/1";
