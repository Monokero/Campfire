//! Optional model preferences and aggregated usage, without prompts or credentials.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Startup {
    #[default]
    Off,
    Deepseek,
    Ollama,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub startup: Startup,
    pub save_error: bool,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Count {
    pub success: u64,
    /// Subset of success for which tokens are not reported or inconsistent.
    pub unknown: u64,
    pub failed: u64,
    /// Subset of failed with incomplete or unusable responses.
    pub incomplete: u64,
    /// All results lacking reliable usage, including failures.
    pub missing: u64,
    pub input: u64,
    pub output: u64,
    pub total: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Day {
    pub date: String,
    #[serde(flatten)]
    pub count: Count,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Usage {
    pub total: Count,
    pub days: Vec<Day>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub deepseek: Usage,
    pub ollama: Usage,
    pub save_error: bool,
}
