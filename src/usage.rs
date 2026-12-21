//! Local usage records for Toolpack MCP responses.
//!
//! Recording is off unless `TOOLPACK_USAGE` names a file. Records keep the tool
//! name, success flag, and response size. They do not keep arguments, paths,
//! file contents, issue bodies, or credentials.

use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::report;

pub const USAGE_ENV: &str = "TOOLPACK_USAGE";
pub const BUDGET_ENV: &str = "TOOLPACK_MAX_TOKENS";
const ENCODING: &str = "o200k_base";

#[derive(Serialize)]
struct UsageRecord<'a> {
    schema_version: u32,
    recorded_at_unix_ms: u128,
    server: &'a str,
    tool: &'a str,
    ok: bool,
    response_bytes: usize,
    response_tokens: Option<usize>,
    encoding: &'static str,
    duration_ms: u64,
}

/// Apply the optional response budget, then record the text that will be returned.
///
/// A response over the budget is replaced with an error. The original payload is
/// not returned and is not written to the usage file.
pub fn deliver(
    server: &str,
    tool: &str,
    ok: bool,
    text: String,
    duration_ms: u64,
) -> (bool, String) {
    let measured = report::measure(&text, ENCODING).ok();
    let tokens = measured.as_ref().map(|metrics| metrics.tokens);
    if ok {
        match budget_limit() {
            Ok(Some(limit)) if tokens.is_some_and(|count| count > limit) => {
                let rejected = serde_json::json!({
                    "code": "response_budget",
                    "message": "The tool response is larger than TOOLPACK_MAX_TOKENS. Request a smaller view, a narrower path, or a shorter diff.",
                    "response_tokens": tokens,
                    "max_tokens": limit,
                    "encoding": ENCODING
                })
                .to_string();
                record(server, tool, false, &rejected, duration_ms);
                return (false, rejected);
            }
            Ok(_) => {}
            Err(message) => {
                let rejected = serde_json::json!({
                    "code": "invalid_budget",
                    "message": message
                })
                .to_string();
                record(server, tool, false, &rejected, duration_ms);
                return (false, rejected);
            }
        }
    }
    record(server, tool, ok, &text, duration_ms);
    (ok, text)
}

fn budget_limit() -> Result<Option<usize>, String> {
    let Ok(raw) = std::env::var(BUDGET_ENV) else {
        return Ok(None);
    };
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let limit = raw.parse::<usize>().map_err(|_| {
        "TOOLPACK_MAX_TOKENS must be a positive integer count of o200k_base tokens.".to_owned()
    })?;
    if limit == 0 {
        return Err(
            "TOOLPACK_MAX_TOKENS must be a positive integer count of o200k_base tokens.".into(),
        );
    }
    Ok(Some(limit))
}

fn record(server: &str, tool: &str, ok: bool, text: &str, duration_ms: u64) {
    let Ok(path) = std::env::var(USAGE_ENV) else {
        return;
    };
    if path.trim().is_empty() {
        return;
    }
    let metrics = report::measure(text, ENCODING).ok();
    let record = UsageRecord {
        schema_version: 1,
        recorded_at_unix_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0),
        server,
        tool,
        ok,
        response_bytes: text.len(),
        response_tokens: metrics.map(|item| item.tokens),
        encoding: ENCODING,
        duration_ms,
    };
    let Ok(mut line) = serde_json::to_string(&record) else {
        return;
    };
    line.push('\n');
    let path = PathBuf::from(path);
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        if builder.create(parent).is_err() && !parent.is_dir() {
            return;
        }
    }
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    if let Ok(mut file) = options.open(&path) {
        let _ = file.write_all(line.as_bytes());
    }
}

#[derive(Debug, Default, Serialize)]
pub struct ToolTotals {
    pub calls: u64,
    pub errors: u64,
    pub response_bytes: u64,
    pub response_tokens: u64,
}

#[derive(Debug, Default, Serialize)]
pub struct UsageSummary {
    pub schema_version: u32,
    pub path: String,
    pub encoding: &'static str,
    pub representation: &'static str,
    pub calls: u64,
    pub errors: u64,
    pub response_bytes: u64,
    pub response_tokens: u64,
    pub unreadable_lines: u64,
    pub tools: std::collections::BTreeMap<String, ToolTotals>,
}

pub fn usage_path(root: &Path) -> PathBuf {
    root.join(".toolpack").join("usage.jsonl")
}

pub fn summarize(path: &Path) -> Result<UsageSummary, String> {
    let mut summary = UsageSummary {
        schema_version: 1,
        path: path.display().to_string(),
        encoding: ENCODING,
        representation: "MCP tool response text only; not provider billing",
        ..UsageSummary::default()
    };
    if !path.exists() {
        return Ok(summary);
    }
    let raw = fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    for line in raw.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            summary.unreadable_lines += 1;
            continue;
        };
        let Some(tool) = value.get("tool").and_then(|item| item.as_str()) else {
            summary.unreadable_lines += 1;
            continue;
        };
        let ok = value
            .get("ok")
            .and_then(|item| item.as_bool())
            .unwrap_or(false);
        let bytes = value
            .get("response_bytes")
            .and_then(|item| item.as_u64())
            .unwrap_or(0);
        let tokens = value
            .get("response_tokens")
            .and_then(|item| item.as_u64())
            .unwrap_or(0);
        summary.calls += 1;
        summary.response_bytes += bytes;
        summary.response_tokens += tokens;
        if !ok {
            summary.errors += 1;
        }
        let entry = summary.tools.entry(tool.to_owned()).or_default();
        entry.calls += 1;
        entry.response_bytes += bytes;
        entry.response_tokens += tokens;
        if !ok {
            entry.errors += 1;
        }
    }
    Ok(summary)
}
