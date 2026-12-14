use serde::Deserialize;
use shahin::diagnostic::{DiagnosticCategory, ErrorCode};

#[derive(Debug, Clone, Deserialize)]
pub struct ExpectedTestCase {
    #[serde(default)]
    pub status: ExpectedStatus,
    #[serde(default)]
    pub diagnostics: Vec<ExpectedDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpectedStatus {
    Ok,
    Error,
}

impl Default for ExpectedStatus {
    fn default() -> Self {
        Self::Ok
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExpectedDiagnostic {
    pub code: ExpectedErrorCode,
    #[serde(default)]
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct ExpectedErrorCode {
    pub category: DiagnosticCategory,
    pub inner: u16,
}

impl<'de> Deserialize<'de> for ExpectedErrorCode {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        let s = s.trim_start_matches('E');
        let full: u32 = s.parse().map_err(serde::de::Error::custom)?;
        let category_digit = full / 10000;
        let inner = (full % 10000) as u16;
        let category = match category_digit {
            1 => DiagnosticCategory::Parser,
            2 => DiagnosticCategory::Semantic,
            3 => DiagnosticCategory::Ownership,
            _ => {
                return Err(serde::de::Error::custom(format!(
                    "unknown error code prefix: E{}",
                    full
                )))
            }
        };
        Ok(Self { category, inner })
    }
}
