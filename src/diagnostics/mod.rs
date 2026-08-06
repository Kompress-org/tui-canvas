// src/diagnostics/mod.rs
//! User-facing diagnostic APIs.
//!
//! Enable the `validation-diagnostics` feature to collect validation warnings
//! and errors for individual editor fields.

mod state;
mod validation;

pub(crate) use state::DiagnosticState;
pub use validation::{ValidationDiagnostic, ValidationSeverity};
