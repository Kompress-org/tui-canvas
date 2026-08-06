// src/diagnostics/state.rs
use std::collections::HashMap;

use super::{ValidationDiagnostic, ValidationSeverity};

#[derive(Debug, Clone)]
struct ReportedDiagnostic {
    revision: u64,
    field_value: String,
    diagnostic: ValidationDiagnostic,
}

/// State for diagnostics reported by editor operations or application code.
///
/// Derived validation and formatter diagnostics are intentionally not stored
/// here: they are recalculated from the current field value. Reported
/// diagnostics are bound to a field revision and expire on its next mutation.
#[derive(Debug, Clone, Default)]
pub(crate) struct DiagnosticState {
    field_revisions: HashMap<usize, u64>,
    reported: HashMap<usize, Vec<ReportedDiagnostic>>,
}

impl DiagnosticState {
    pub(crate) fn field_changed(&mut self, field_index: usize) {
        let revision = self.field_revisions.entry(field_index).or_default();
        *revision = revision.wrapping_add(1);
        self.reported.remove(&field_index);
    }

    pub(crate) fn report(
        &mut self,
        field_index: usize,
        field_value: &str,
        severity: ValidationSeverity,
        message: String,
    ) {
        let revision = self.field_revisions.get(&field_index).copied().unwrap_or(0);
        self.reported
            .entry(field_index)
            .or_default()
            .push(ReportedDiagnostic {
                revision,
                field_value: field_value.to_string(),
                diagnostic: ValidationDiagnostic {
                    severity,
                    message,
                },
            });
    }

    pub(crate) fn for_field(
        &self,
        field_index: usize,
        field_value: &str,
    ) -> impl Iterator<Item = &ValidationDiagnostic> {
        let revision = self.field_revisions.get(&field_index).copied().unwrap_or(0);
        self.reported
            .get(&field_index)
            .into_iter()
            .flatten()
            .filter(move |reported| {
                reported.revision == revision && reported.field_value == field_value
            })
            .map(|reported| &reported.diagnostic)
    }

    pub(crate) fn clear_field(&mut self, field_index: usize) {
        self.reported.remove(&field_index);
    }

    pub(crate) fn clear_all(&mut self) {
        self.reported.clear();
    }
}
