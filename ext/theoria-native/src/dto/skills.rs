use nsh_core::prelude::*;
use std::collections::BTreeMap;

/// A managed skill and the workspace registrations that reference it.
#[derive(Clone, JsObject)]
pub(crate) struct LibrarySkill {
    /// Stable key for edits and mount operations.
    pub(crate) id: String,
    /// Name from the manifest.
    pub(crate) name: String,
    /// Directory name used in project snapshots.
    pub(crate) folder: String,
    /// Searchable summary.
    pub(crate) description: String,
    /// Stable origin code.
    pub(crate) source: String,
    /// Workspace IDs where the skill is mounted.
    pub(crate) mounts: Vec<String>,
}

/// Text files are editable. Retained binary files stay in managed storage.
#[derive(Clone, JsObject)]
#[prop(exact)]
pub(crate) struct SkillDocument {
    /// UTF-8 content by relative path.
    pub(crate) files: BTreeMap<String, String>,
    /// Includes empty folders.
    pub(crate) directories: Vec<String>,
    /// Original path for each retained file.
    pub(crate) retained_files: BTreeMap<String, String>,
}
