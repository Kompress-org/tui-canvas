use std::collections::HashMap;

use super::{ValidationDiagnostic, ValidationSeverity};

#[derive(Debug, Clone)]
struct ReportedDiagnostic {
    revision: u64,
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
        severity: ValidationSeverity,
        message: String,
    ) {
        let revision = self.field_revisions.get(&field_index).copied().unwrap_or(0);
        self.reported
            .entry(field_index)
            .or_default()
            .push(ReportedDiagnostic {
                revision,
                diagnostic: ValidationDiagnostic {
                    severity,
                    message,
                },
            });
    }

    pub(crate) fn for_field(&self, field_index: usize) -> impl Iterator<Item = &ValidationDiagnostic> {
        let revision = self.field_revisions.get(&field_index).copied().unwrap_or(0);
        self.reported
            .get(&field_index)
            .into_iter()
            .flatten()
            .filter(move |reported| reported.revision == revision)
            .map(|reported| &reported.diagnostic)
    }

    pub(crate) fn clear_field(&mut self, field_index: usize) {
        self.reported.remove(&field_index);
    }

    pub(crate) fn clear_all(&mut self) {
        self.reported.clear();
    }
}
