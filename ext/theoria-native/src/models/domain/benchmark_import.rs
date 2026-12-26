use serde::Deserialize;

/// Portable root document stored as `benchmark.json` in a Theoria template folder.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct BenchmarkImportTemplate {
    /// Portable format version understood by this application.
    pub(crate) schema_version: u32,
    /// Pinned external dataset reference, or the built-in native runner.
    #[serde(default)]
    pub(crate) runner: crate::models::domain::benchmark_task::BenchmarkRunner,
    /// Proposed catalog title, defaulted for field-level preview validation.
    #[serde(default)]
    pub(crate) name: String,
    /// Proposed purpose, defaulted for field-level preview validation.
    #[serde(default)]
    pub(crate) description: String,
    /// Optional attribution retained by the imported draft.
    pub(crate) source: Option<String>,
    /// Independent Cases in display order.
    #[serde(default)]
    pub(crate) cases: Vec<BenchmarkImportCase>,
}

/// Portable Case whose file sources are relative to the selected template root.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct BenchmarkImportCase {
    /// Case title, unique after publication.
    #[serde(default)]
    pub(crate) name: String,
    /// Complete request sent to every selected Agent.
    #[serde(default)]
    pub(crate) prompt: String,
    /// Execution deadline in minutes.
    #[serde(default)]
    pub(crate) timeout_minutes: u32,
    /// Public files copied into this Case workspace.
    #[serde(default)]
    pub(crate) input_files: Vec<BenchmarkImportFile>,
    /// Private grading criteria evaluated after execution.
    #[serde(default)]
    pub(crate) checks: Vec<BenchmarkImportCheck>,
}

/// Separates the execution path from the portable source path copied at import time.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct BenchmarkImportFile {
    /// Portable destination path used by the Case or verifier.
    #[serde(default)]
    pub(crate) path: String,
    /// Portable path relative to the selected template root.
    #[serde(default)]
    pub(crate) source: String,
}

/// Supported V1 checks without application-assigned asset identifiers.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum BenchmarkImportCheck {
    Answer {
        /// Expected final answer after edge-whitespace trimming.
        #[serde(default)]
        expected: String,
    },
    FileExists {
        /// Required output path relative to the Case workspace.
        #[serde(default)]
        path: String,
    },
    FileText {
        /// Output text file relative to the Case workspace.
        #[serde(default)]
        path: String,
        /// Exact expected UTF-8 content.
        #[serde(default)]
        expected: String,
    },
    FileJson {
        /// Output JSON file relative to the Case workspace.
        #[serde(default)]
        path: String,
        /// Serialized JSON compared structurally.
        #[serde(default)]
        expected: String,
    },
    Python {
        /// Private validator copied separately from public Case inputs.
        script: BenchmarkImportFile,
    },
}

impl BenchmarkImportCheck {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Answer { .. } => "answer",
            Self::FileExists { .. } => "file_exists",
            Self::FileText { .. } => "file_text",
            Self::FileJson { .. } => "file_json",
            Self::Python { .. } => "python",
        }
    }
}
