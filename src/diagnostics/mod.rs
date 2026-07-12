//! User-facing diagnostic APIs.
//!
//! Enable the `validation-diagnostics` feature to collect validation warnings
//! and errors for individual editor fields.

mod validation;

pub use validation::{ValidationDiagnostic, ValidationSeverity};
