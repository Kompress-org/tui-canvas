// src/validation/mod.rs
//! Validation subsystem re-exports and helpers.
//!
//! This module collects validation-related modules (limits, masks, patterns,
//! formatting, and state) and re-exports the most commonly used types so that
//! callers can import them from `crate::validation`.
//!
//! Server-integration note:
//! - Canvas validation types are intentionally structured, not string-based.
//! - This makes them a good target for server-stored validation definitions that
//!   clients fetch and translate into local runtime config.
//! - In the shared server model:
//!   - `CharacterLimits` maps to server `limits`
//!   - position-based filters map to server `pattern`
//!   - `DisplayMask` controls presentation and can opt into persisted mask literals
//!   - formatter selection should be represented as data and resolved through a
//!     client-side formatter registry
//! - Raw storage remains the default; formatted storage never includes template placeholders.

pub mod config;
pub mod formatting;
pub mod limits;
pub mod mask;
pub mod patterns;
pub mod state;

pub use config::{ValidationConfig, ValidationConfigBuilder, ValidationResult};
pub use formatting::{CustomFormatter, DefaultPositionMapper, FormattingResult, PositionMapper};
pub use limits::{CharacterLimits, LimitCheckResult};
pub use mask::{DisplayMask, MaskStorageMode};
pub use patterns::{CharacterFilter, PatternFilters, PositionFilter, PositionRange};
pub use state::{ValidationState, ValidationSummary};
pub use validation_core::{AppliedValidation, ValidationRule, ValidationSet, ValidationSettings};

/// External validation UI state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExternalValidationState {
    NotValidated,
    Validating,
    Valid(Option<String>),
    Invalid {
        message: String,
        suggestion: Option<String>,
    },
    Warning {
        message: String,
    },
}

/// Validation error types.
#[derive(Debug, Clone, thiserror::Error)]
pub enum ValidationError {
    #[error("Character limit exceeded: {message}")]
    LimitExceeded { message: String },

    #[error("Pattern validation failed: {message}")]
    PatternFailed { message: String },

    #[error("Custom validation failed: {message}")]
    CustomFailed { message: String },
}
