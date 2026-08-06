// src/diagnostics/validation.rs
use crate::DataProvider;
use crate::editor::EditorCore;
use crate::validation::{ExternalValidationState, ValidationResult};

/// The severity of a validation diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationSeverity {
    Warning,
    Error,
}

/// A validation message associated with an editor field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationDiagnostic {
    pub severity: ValidationSeverity,
    pub message: String,
}

impl ValidationDiagnostic {
    fn from_result(result: ValidationResult) -> Option<Self> {
        match result {
            ValidationResult::Valid => None,
            ValidationResult::Warning { message } => Some(Self {
                severity: ValidationSeverity::Warning,
                message,
            }),
            ValidationResult::Error { message } => Some(Self {
                severity: ValidationSeverity::Error,
                message,
            }),
        }
    }
}

impl<D: DataProvider> EditorCore<D> {
    /// Returns validation warnings and errors for `field_index`.
    ///
    /// This includes configured validation rules, formatter warnings, and
    /// externally supplied validation state. Field-semantic diagnostics remain
    /// available without configured validation rules.
    pub fn validation_diagnostics(&self, field_index: usize) -> Vec<ValidationDiagnostic> {
        if field_index >= self.data_provider.field_count() {
            return Vec::new();
        }

        let has_semantic_diagnostics = self.field_semantic(field_index).is_some();
        if !self.ui_state.validation.is_enabled() && !has_semantic_diagnostics {
            return Vec::new();
        }

        let is_blurred = self.ui_state.validation.is_field_blurred(field_index);
        if !is_blurred {
            return Vec::new();
        }

        let text = self.data_provider.field_value(field_index);
        let mut diagnostics = self
            .ui_state
            .validation
            .get_field_config(field_index)
            .map(|config| {
                config
                    .validate_diagnostics(text)
                    .into_iter()
                    .filter_map(ValidationDiagnostic::from_result)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        if let Some(config) = self.ui_state.validation.get_field_config(field_index) {
            if let Some((_formatted, _mapper, Some(message))) = config.run_custom_formatter(text) {
                diagnostics.push(ValidationDiagnostic {
                    severity: ValidationSeverity::Warning,
                    message,
                });
            }
        }

        diagnostics.extend(
            self.ui_state
                .diagnostics
                .for_field(field_index, text)
                .cloned(),
        );

        match self
            .ui_state
            .validation
            .get_external_validation_for_value(field_index, text)
        {
            ExternalValidationState::Invalid { message, .. } => {
                diagnostics.push(ValidationDiagnostic {
                    severity: ValidationSeverity::Error,
                    message,
                });
            }
            ExternalValidationState::Warning { message } => {
                diagnostics.push(ValidationDiagnostic {
                    severity: ValidationSeverity::Warning,
                    message,
                });
            }
            ExternalValidationState::NotValidated
            | ExternalValidationState::Validating
            | ExternalValidationState::Valid(_) => {}
        }

        diagnostics.extend(
            self.semantic_validation_diagnostics(field_index)
                .into_iter()
                .map(|diagnostic| ValidationDiagnostic {
                    severity: match diagnostic.severity {
                        crate::FieldSemanticDiagnosticSeverity::Warning => {
                            ValidationSeverity::Warning
                        }
                        crate::FieldSemanticDiagnosticSeverity::Error => ValidationSeverity::Error,
                    },
                    message: diagnostic.message,
                }),
        );

        diagnostics
    }

    /// Report a diagnostic for the field's current revision. It is
    /// automatically discarded when the editor next changes that field.
    pub fn report_diagnostic(
        &mut self,
        field_index: usize,
        severity: ValidationSeverity,
        message: impl Into<String>,
    ) {
        if field_index < self.data_provider.field_count() {
            self.ui_state
                .diagnostics
                .report(
                    field_index,
                    self.data_provider.field_value(field_index),
                    severity,
                    message.into(),
                );
        }
    }

    pub fn clear_reported_diagnostics(&mut self, field_index: usize) {
        self.ui_state.diagnostics.clear_field(field_index);
    }

    pub fn clear_all_reported_diagnostics(&mut self) {
        self.ui_state.diagnostics.clear_all();
    }
}
