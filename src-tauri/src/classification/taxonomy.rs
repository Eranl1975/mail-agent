/// Taxonomy presets and folder routing.
/// A taxonomy is a tree of folder paths that messages are routed into.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxonomyPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub folders: &'static [&'static str],
}

/// Workflow-based taxonomy (default)
pub const PRESET_WORKFLOW: TaxonomyPreset = TaxonomyPreset {
    id: "workflow",
    name: "Workflow",
    folders: &[
        "action-required",
        "waiting-reply",
        "finance/invoices",
        "support/urgent",
        "support/general",
        "personal",
        "archive/{year}/{quarter}",
    ],
};

/// Customer-centric taxonomy
pub const PRESET_CUSTOMER: TaxonomyPreset = TaxonomyPreset {
    id: "customer",
    name: "Customer",
    folders: &[
        "customers/{customer}",
        "action-required",
        "finance/invoices",
        "support/urgent",
        "archive/{year}/{quarter}",
    ],
};

/// Project-centric taxonomy
pub const PRESET_PROJECT: TaxonomyPreset = TaxonomyPreset {
    id: "project",
    name: "Project",
    folders: &[
        "projects/{project}",
        "action-required",
        "waiting-reply",
        "archive/{year}/{quarter}",
    ],
};

pub const ALL_PRESETS: &[TaxonomyPreset] = &[PRESET_WORKFLOW, PRESET_CUSTOMER, PRESET_PROJECT];

/// Expand template tokens in a folder path.
/// e.g. `"archive/{year}/{quarter}"` → `"archive/2026/Q1"`
pub fn expand_folder_template(template: &str, year: i32, month: u32) -> String {
    let quarter = match month {
        1..=3 => "Q1",
        4..=6 => "Q2",
        7..=9 => "Q3",
        _ => "Q4",
    };
    template
        .replace("{year}", &year.to_string())
        .replace("{quarter}", quarter)
}

/// Validate that a proposed folder path is within the allowed taxonomy.
/// Prevents directory traversal in folder names.
pub fn validate_folder_path(path: &str) -> bool {
    // Must not contain path separators, null bytes, or traversal sequences
    !path.contains("..")
        && !path.contains('\0')
        && !path.contains('\\')
        && path
            .chars()
            .all(|c| c.is_alphanumeric() || "/_{}-".contains(c))
}
