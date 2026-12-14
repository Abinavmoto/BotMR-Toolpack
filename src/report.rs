//! Exact byte/token measurements and preservation-contract reports.
//!
//! Token counts describe the supplied text under a named encoding. They are
//! not model billing estimates, chat-message counts, or a claim about how an
//! MCP client ultimately presents a tool response to a model.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::model::{Policy, Violation};

/// Measurements of exactly the supplied UTF-8 representation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Metrics {
    pub bytes: usize,
    pub tokens: usize,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub schema_version: u32,
    pub tool_version: String,
    pub policy_name: String,
    /// SHA-256 of compact, recursively key-sorted JSON serialization of Policy.
    /// Array ordering is retained. This is not an RFC 8785 canonicalization claim.
    pub policy_sha256: String,
    pub encoding: String,
    pub representation: String,
    pub original: Metrics,
    /// Compact JSON with recursively sorted object keys, preserving array order.
    pub original_minified: Metrics,
    pub candidate: Metrics,
    /// Compact JSON with recursively sorted object keys, preserving array order.
    pub candidate_minified: Metrics,
    /// Percentage reduction in named-encoding tokens, not UTF-8 bytes or cost.
    /// A larger candidate has a negative reduction.
    pub reduction_percent: f64,
    /// Token reduction after both documents receive the same minification.
    /// This separates structural projection savings from supplied formatting.
    pub projection_reduction_percent: f64,
    pub checked_values: usize,
    pub unexercised: Vec<String>,
    pub removed_paths: Vec<String>,
    pub violations: Vec<Violation>,
    pub passed: bool,
}

/// Count the exact supplied text with ordinary tokenization.
///
/// Text that resembles a special-token marker remains ordinary text. Unicode
/// bytes, whitespace, and JSON formatting are counted without normalization.
pub fn measure(text: &str, encoding: &str) -> Result<Metrics, String> {
    let tokenizer = match encoding {
        "cl100k_base" => tiktoken_rs::cl100k_base_singleton(),
        "o200k_base" => tiktoken_rs::o200k_base_singleton(),
        _ => {
            return Err("unsupported encoding; choose cl100k_base or o200k_base".to_owned());
        }
    };
    Ok(Metrics {
        bytes: text.len(),
        tokens: tokenizer.encode_ordinary(text).len(),
        sha256: hash(text.as_bytes()),
    })
}

/// Verify an externally supplied candidate and evaluate its budgets.
///
/// Preservation is checked against parsed JSON values. Supplied-text metrics
/// and hashes retain all whitespace. Separate minified
/// measurements distinguish structural changes from supplied formatting. All
/// budgets use the supplied-text metrics and their token reduction. A
/// candidate must satisfy both its expected explicit projection and every
/// preservation assertion; meeting a size budget cannot excuse changed facts.
pub fn evaluate(
    original_raw: &str,
    candidate_raw: &str,
    policy: &Policy,
    encoding: &str,
) -> Result<Report, String> {
    crate::projection::validate_policy(policy)?;
    let original_value = crate::input::parse_json(original_raw)
        .map_err(|error| format!("original JSON: {error}"))?;
    let candidate_value = crate::input::parse_json(candidate_raw)
        .map_err(|error| format!("candidate JSON: {error}"))?;

    let contract = crate::projection::verify(&original_value, &candidate_value, policy)?;
    let projection = crate::projection::project(&original_value, policy)?;
    let original = measure(original_raw, encoding)?;
    let candidate = measure(candidate_raw, encoding)?;
    let original_minified_raw = serde_json::to_string(&sorted_keys(original_value))
        .map_err(|error| format!("cannot minify original JSON: {error}"))?;
    let candidate_minified_raw = serde_json::to_string(&sorted_keys(candidate_value))
        .map_err(|error| format!("cannot minify candidate JSON: {error}"))?;
    let original_minified = measure(&original_minified_raw, encoding)?;
    let candidate_minified = measure(&candidate_minified_raw, encoding)?;
    // Every valid JSON document contains ordinary tokens. Keep this explicit so
    // the report can never produce a non-finite reduction percentage.
    if original.tokens == 0 || original_minified.tokens == 0 {
        return Err("original JSON produced no tokens; reduction cannot be measured".to_owned());
    }
    let reduction_percent =
        (original.tokens as f64 - candidate.tokens as f64) * 100.0 / original.tokens as f64;
    let projection_reduction_percent =
        (original_minified.tokens as f64 - candidate_minified.tokens as f64) * 100.0
            / original_minified.tokens as f64;
    let mut violations = contract.violations;

    if let Some(limit) = policy.budget.max_tokens
        && candidate.tokens > limit
    {
        violations.push(Violation {
            code: "budget_max_tokens".to_owned(),
            path: "/budget/max_tokens".to_owned(),
            message: format!(
                "Candidate has {} {encoding} tokens; maximum is {limit}",
                candidate.tokens
            ),
        });
    }
    if let Some(limit) = policy.budget.max_bytes
        && candidate.bytes > limit
    {
        violations.push(Violation {
            code: "budget_max_bytes".to_owned(),
            path: "/budget/max_bytes".to_owned(),
            message: format!(
                "Candidate has {} UTF-8 bytes; maximum is {limit}",
                candidate.bytes
            ),
        });
    }
    if let Some(minimum) = policy.budget.min_reduction_percent
        && reduction_percent < minimum
    {
        violations.push(Violation {
            code: "budget_min_reduction_percent".to_owned(),
            path: "/budget/min_reduction_percent".to_owned(),
            message: format!(
                "Token reduction is {reduction_percent:.6}%; minimum is {minimum:.6}%"
            ),
        });
    }

    let policy_value = serde_json::to_value(policy)
        .map_err(|error| format!("cannot serialize validated policy: {error}"))?;
    let policy_bytes = serde_json::to_vec(&sorted_keys(policy_value))
        .map_err(|error| format!("cannot serialize validated policy: {error}"))?;

    Ok(Report {
        schema_version: 1,
        tool_version: env!("CARGO_PKG_VERSION").to_owned(),
        policy_name: policy.name.clone(),
        policy_sha256: hash(&policy_bytes),
        encoding: encoding.to_owned(),
        representation: "original/candidate measure exact supplied UTF-8 text, including whitespace; original_minified/candidate_minified measure compact JSON with recursively sorted object keys. Tokens use tiktoken-rs encode_ordinary. reduction_percent and budgets use supplied text; projection_reduction_percent compares the two minified documents. Message, schema, and provider framing are excluded; these are not model billing or total-cost figures.".to_owned(),
        original,
        original_minified,
        candidate,
        candidate_minified,
        reduction_percent,
        projection_reduction_percent,
        checked_values: contract.checked_values,
        unexercised: contract.unexercised,
        removed_paths: projection.removed_paths,
        passed: violations.is_empty(),
        violations,
    })
}

/// A readable report containing measurements, paths, and diagnostics, never
/// original/candidate JSON values.
pub fn markdown(report: &Report) -> String {
    let mut output = format!(
        "# BotMR Toolpack report\n\n\
         **Result: {}**\n\n\
         Policy: {}  \n\
         Encoding: {}  \n\
         Tool version: {}\n\n\
         | Document representation | UTF-8 bytes | Tokens |\n\
         | --- | ---: | ---: |\n\
         | Original supplied | {} | {} |\n\
         | Original minified | {} | {} |\n\
         | Candidate supplied | {} | {} |\n\
         | Candidate minified | {} | {} |\n\n\
         **Supplied-text token reduction: {:.2}%**\n\n\
         **Projection token reduction after minification: {:.2}%**\n\n\
         {}\n\n\
         Preservation values checked: {}  \n\
         Unexercised assertions: {}  \n\
         Fields removed by the policy: {}\n\n",
        if report.passed { "PASS" } else { "FAIL" },
        code_span(&report.policy_name),
        code_span(&report.encoding),
        code_span(&report.tool_version),
        report.original.bytes,
        report.original.tokens,
        report.original_minified.bytes,
        report.original_minified.tokens,
        report.candidate.bytes,
        report.candidate.tokens,
        report.candidate_minified.bytes,
        report.candidate_minified.tokens,
        report.reduction_percent,
        report.projection_reduction_percent,
        escape_text(&report.representation),
        report.checked_values,
        report.unexercised.len(),
        report.removed_paths.len(),
    );

    if !report.violations.is_empty() {
        output.push_str("## Violations\n\n");
        for violation in &report.violations {
            output.push_str(&format!(
                "- {} at {}: {}\n",
                code_span(&violation.code),
                code_span(&violation.path),
                escape_text(&violation.message),
            ));
        }
        output.push('\n');
    }
    if !report.unexercised.is_empty() {
        output.push_str("## Unexercised assertions\n\n");
        for path in &report.unexercised {
            output.push_str(&format!("- {}\n", code_span(path)));
        }
        output.push('\n');
    }
    if !report.removed_paths.is_empty() {
        output.push_str("## Removed field paths\n\n");
        for path in &report.removed_paths {
            output.push_str(&format!("- {}\n", code_span(path)));
        }
        output.push('\n');
    }
    output.push_str(&format!(
        "## SHA-256 fingerprints\n\n\
         - Original supplied bytes: {}\n\
         - Candidate supplied bytes: {}\n\
         - Policy, compact JSON with sorted object keys: {}\n\n\
         Passing confirms the declared projection, preservation checks, and budgets for these supplied documents. Downstream agent task quality and provider charges are not measured.\n",
        code_span(&report.original.sha256),
        code_span(&report.candidate.sha256),
        code_span(&report.policy_sha256),
    ));
    output
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn sorted_keys(value: Value) -> Value {
    match value {
        Value::Object(object) => {
            let mut entries: Vec<_> = object.into_iter().collect();
            entries.sort_by(|left, right| left.0.cmp(&right.0));
            Value::Object(
                entries
                    .into_iter()
                    .map(|(key, value)| (key, sorted_keys(value)))
                    .collect(),
            )
        }
        Value::Array(values) => Value::Array(values.into_iter().map(sorted_keys).collect()),
        value => value,
    }
}

fn code_span(text: &str) -> String {
    let text = text
        .replace('\r', "\\r")
        .replace('\n', "\\n")
        .replace('\t', "\\t");
    let mut longest = 0;
    let mut current = 0;
    for character in text.chars() {
        if character == '`' {
            current += 1;
            longest = longest.max(current);
        } else {
            current = 0;
        }
    }
    let delimiter = "`".repeat(longest + 1);
    format!("{delimiter} {text} {delimiter}")
}

fn escape_text(text: &str) -> String {
    let mut escaped = String::new();
    for character in text.chars() {
        match character {
            '\r' | '\n' | '\t' => escaped.push(' '),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '&' => escaped.push_str("&amp;"),
            '\\' | '`' | '*' | '_' | '[' | ']' | '#' | '|' => {
                escaped.push('\\');
                escaped.push(character);
            }
            character => escaped.push(character),
        }
    }
    escaped
}
