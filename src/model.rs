use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub projections: Vec<Projection>,
    #[serde(default)]
    pub preserve: Vec<String>,
    #[serde(default)]
    pub budget: Budget,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Projection {
    pub array_pointer: String,
    pub keep: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    pub max_tokens: Option<usize>,
    pub max_bytes: Option<usize>,
    pub min_reduction_percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Violation {
    pub code: String,
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct ProjectionResult {
    pub value: Value,
    /// RFC 6901 paths of removed top-level fields, not the contents.
    pub removed_paths: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContractOutcome {
    pub violations: Vec<Violation>,
    pub checked_values: usize,
    pub unexercised: Vec<String>,
}
