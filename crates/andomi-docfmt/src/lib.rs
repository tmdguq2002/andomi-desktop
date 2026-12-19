//! Pure formatting core for the 공문서 도우미 (docs/docs-helper.md).
//!
//! Nothing here talks to Windows, COM, Tauri or the network. The COM side
//! implements [`driver::HwpDriver`]; everything else (rules, the andomi-md
//! parser, [`layout::DocOp`] planning, bullets, cover, markdown apply/revert,
//! AI template rendering and dock geometry) is tested on Linux.
//!
//! Module map:
//! - [`rules`]: formatting rules JSON (embedded default, validation, user override merge)
//! - [`md`]: andomi-md v1 parser with line-numbered issues
//! - [`layout`]: `Block` + rules -> `Vec<DocOp>`; cover ops; plain-text ops
//! - [`driver`]: `HwpDriver` trait and its value types, action allow-lists
//! - [`exec`]: plan executor and the feature flows (bullet, cover, md apply, revert)
//! - [`revert`]: canonical reverse conversion, fingerprints, in-memory history
//! - [`template`]: AI templates, `{{필드}}` rendering, preview store, response cleanup
//! - [`dock`]: `dock::place` pure geometry
//! - `mock` (`cfg(test)` or feature `mock`): in-memory `MockHwp`

pub mod dock;
pub mod driver;
pub mod error;
pub mod exec;
pub mod layout;
pub mod md;
#[cfg(any(test, feature = "mock"))]
pub mod mock;
pub mod restyle;
pub mod revert;
pub mod rules;
pub mod template;
pub mod units;

pub use driver::{
    HwpDriver, HwpError, HwpState, HwpStatus, ListPos, LogoAsset, ParaRef, Range, ReadBlock,
    Selection, SizeHu, Value,
};
pub use error::DocError;
pub use layout::{Align, CharFmt, ColAlign, DocOp, Merge, ParaFmt, Role, Run};
pub use md::{parse, Block, BulletId, CheckResult, Issue, IssueCode, Parsed, Severity, Stats};
pub use rules::{load_rules, LoadedRules, Rules, RulesError, RulesSource};

#[cfg(test)]
mod tests;
