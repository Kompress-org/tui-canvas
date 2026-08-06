// src/diagnostics/mod.rs
//! User-facing diagnostic APIs.
//!
//! Enable the `validation-diagnostics` feature to collect validation warnings
//! and errors for individual editor fields.

mod validation;
mod state;

pub use validation::{ValidationDiagnostic, ValidationSeverity};
pub(crate) use state::DiagnosticState;
