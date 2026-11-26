//! Audit rule engine: findings, severities, and the report shape.
//! The rules themselves live in `rules.rs`; every rule is a pure
//! function over the image model.

use serde::Serialize;

use crate::image::ImageModel;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

impl Severity {
    pub fn as_str(&self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub id: &'static str,
    pub severity: Severity,
    pub title: String,
    pub evidence: String,
    pub fix: String,
}

impl Finding {
    pub fn new(
        id: &'static str,
        severity: Severity,
        title: impl Into<String>,
        evidence: impl Into<String>,
        fix: impl Into<String>,
    ) -> Self {
        Finding {
            id,
            severity,
            title: title.into(),
            evidence: evidence.into(),
            fix: fix.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditReport {
    pub findings: Vec<Finding>,
    pub error_count: usize,
    pub warning_count: usize,
    pub note_count: usize,
    /// True when the image parsed far enough to run the full rule set.
    pub fully_parsed: bool,
    pub parse_error: Option<String>,
}

impl AuditReport {
    pub fn new(findings: Vec<Finding>, fully_parsed: bool, parse_error: Option<String>) -> Self {
        let mut report = AuditReport {
            findings,
            error_count: 0,
            warning_count: 0,
            note_count: 0,
            fully_parsed,
            parse_error,
        };
        report.sort_and_count();
        report
    }

    fn sort_and_count(&mut self) {
        self.findings
            .sort_by(|a, b| a.severity.cmp(&b.severity).then_with(|| a.id.cmp(b.id)));
        self.error_count = self
            .findings
            .iter()
            .filter(|f| f.severity == Severity::Error)
            .count();
        self.warning_count = self
            .findings
            .iter()
            .filter(|f| f.severity == Severity::Warning)
            .count();
        self.note_count = self
            .findings
            .iter()
            .filter(|f| f.severity == Severity::Note)
            .count();
    }

    pub fn has_errors(&self) -> bool {
        self.error_count > 0
    }
}

/// Run every rule that applies to this model and build the report.
pub fn audit(model: &ImageModel) -> AuditReport {
    let mut findings = Vec::new();
    crate::rules::run_all(model, &mut findings);
    AuditReport::new(findings, model.parsed.is_some(), model.parse_error.clone())
}
