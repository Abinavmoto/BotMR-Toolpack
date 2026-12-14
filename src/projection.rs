//! Explicit JSON projections and preservation contracts.
//!
//! Projection pointers are ordinary RFC 6901 JSON Pointers. Preservation
//! patterns add one extension: a complete `*` segment expands array indices,
//! never object keys. This module makes no assertion about task-level quality.

use crate::model::{ContractOutcome, Policy, ProjectionResult, Violation};
use serde_json::Value;
use std::collections::BTreeSet;

fn pointer_tokens(pointer: &str) -> Result<Vec<String>, String> {
    if pointer.is_empty() {
        return Ok(Vec::new());
    }
    if !pointer.starts_with('/') {
        return Err(format!(
            "JSON Pointer must be empty or start with /: {pointer:?}"
        ));
    }
    pointer[1..]
        .split('/')
        .map(|segment| {
            let mut decoded = String::new();
            let mut chars = segment.chars();
            while let Some(ch) = chars.next() {
                if ch != '~' {
                    decoded.push(ch);
                    continue;
                }
                match chars.next() {
                    Some('0') => decoded.push('~'),
                    Some('1') => decoded.push('/'),
                    _ => return Err(format!("invalid RFC 6901 escape in pointer {pointer:?}")),
                }
            }
            Ok(decoded)
        })
        .collect()
}

fn escape_segment(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

fn append_path(parent: &str, segment: &str) -> String {
    format!("{parent}/{}", escape_segment(segment))
}

fn canonical_pointer(tokens: &[String]) -> String {
    tokens
        .iter()
        .fold(String::new(), |path, token| append_path(&path, token))
}

fn array_index(token: &str) -> Option<usize> {
    if token.is_empty()
        || (token.len() > 1 && token.starts_with('0'))
        || !token.bytes().all(|ch| ch.is_ascii_digit())
    {
        return None;
    }
    token.parse().ok()
}

fn child<'a>(value: &'a Value, token: &str) -> Option<&'a Value> {
    match value {
        Value::Object(object) => object.get(token),
        Value::Array(array) => array.get(array_index(token)?),
        _ => None,
    }
}

fn resolve_mut<'a>(mut value: &'a mut Value, tokens: &[String]) -> Option<&'a mut Value> {
    for token in tokens {
        value = match value {
            Value::Object(object) => object.get_mut(token)?,
            Value::Array(array) => array.get_mut(array_index(token)?)?,
            _ => return None,
        };
    }
    Some(value)
}

/// Check policy syntax independently of a particular fixture.
pub fn validate_policy(policy: &Policy) -> Result<(), String> {
    if policy.version != 1 {
        return Err("unsupported policy version; v0.1 accepts version 1".into());
    }
    if policy.name.trim().is_empty() {
        return Err("policy name must not be empty".into());
    }
    if let Some(percent) = policy.budget.min_reduction_percent
        && (!percent.is_finite() || !(0.0..=100.0).contains(&percent))
    {
        return Err("min_reduction_percent must be finite and between 0 and 100".into());
    }
    let mut targets: Vec<Vec<String>> = Vec::new();
    for projection in &policy.projections {
        let target = pointer_tokens(&projection.array_pointer)?;
        if targets
            .iter()
            .any(|other| target.starts_with(other) || other.starts_with(&target))
        {
            return Err(format!(
                "projection targets must not overlap: {:?}",
                projection.array_pointer
            ));
        }
        targets.push(target);
        let mut keys = BTreeSet::new();
        for key in &projection.keep {
            if !keys.insert(key) {
                return Err(format!(
                    "projection {:?} has duplicate keep fields",
                    projection.array_pointer
                ));
            }
        }
    }
    let mut patterns = BTreeSet::new();
    for pattern in &policy.preserve {
        let tokens = pointer_tokens(pattern)?;
        if !patterns.insert(tokens) {
            return Err(format!("duplicate preserve pattern: {pattern:?}"));
        }
    }
    Ok(())
}

/// Keep the named direct fields of every object in each selected array.
/// No array row is dropped, reordered, or deduplicated. Everything outside the
/// explicitly selected row fields is cloned unchanged. Missing optional keep
/// fields are allowed; a preserve pattern makes a field required in fixtures.
pub fn project(original: &Value, policy: &Policy) -> Result<ProjectionResult, String> {
    validate_policy(policy)?;
    let mut value = original.clone();
    let mut removed_paths = Vec::new();
    for projection in &policy.projections {
        let tokens = pointer_tokens(&projection.array_pointer)?;
        let path = canonical_pointer(&tokens);
        let target = resolve_mut(&mut value, &tokens)
            .ok_or_else(|| format!("projection target is missing: {path:?}"))?;
        let array = target
            .as_array_mut()
            .ok_or_else(|| format!("projection target must be an array: {path:?}"))?;
        let keep: BTreeSet<&str> = projection.keep.iter().map(String::as_str).collect();
        for (index, row) in array.iter_mut().enumerate() {
            let row_path = append_path(&path, &index.to_string());
            let object = row
                .as_object_mut()
                .ok_or_else(|| format!("projection array item must be an object: {row_path:?}"))?;
            object.retain(|key, _| {
                if keep.contains(key.as_str()) {
                    true
                } else {
                    removed_paths.push(append_path(&row_path, key));
                    false
                }
            });
        }
    }
    removed_paths.sort();
    Ok(ProjectionResult {
        value,
        removed_paths,
    })
}

fn violation(outcome: &mut ContractOutcome, code: &str, path: &str, message: &str) {
    outcome.violations.push(Violation {
        code: code.into(),
        path: path.into(),
        message: message.into(),
    });
}

/// Find one concrete difference without copying either input's values into a
/// diagnostic. Object key order is irrelevant; array position is meaningful.
fn first_difference(expected: &Value, actual: &Value, path: &str) -> Option<String> {
    if expected == actual {
        return None;
    }
    match (expected, actual) {
        (Value::Object(left), Value::Object(right)) => {
            let keys: BTreeSet<_> = left.keys().chain(right.keys()).collect();
            for key in keys {
                let next = append_path(path, key);
                match (left.get(key), right.get(key)) {
                    (Some(left_value), Some(right_value)) => {
                        if let Some(found) = first_difference(left_value, right_value, &next) {
                            return Some(found);
                        }
                    }
                    _ => return Some(next),
                }
            }
        }
        (Value::Array(left), Value::Array(right)) if left.len() == right.len() => {
            for (index, (left_value, right_value)) in left.iter().zip(right).enumerate() {
                let next = append_path(path, &index.to_string());
                if let Some(found) = first_difference(left_value, right_value, &next) {
                    return Some(found);
                }
            }
        }
        _ => return Some(path.into()),
    }
    Some(path.into())
}

fn check_pattern(
    original: &Value,
    candidate: Option<&Value>,
    tokens: &[String],
    path: &str,
    outcome: &mut ContractOutcome,
) -> usize {
    let Some((token, remaining)) = tokens.split_first() else {
        outcome.checked_values += 1;
        match candidate {
            None => violation(
                outcome,
                "preserve_missing_candidate",
                path,
                "A required original value is absent from the candidate.",
            ),
            Some(value) if value != original => violation(
                outcome,
                "preserve_changed",
                path,
                "A required value differs from the original fixture.",
            ),
            _ => {}
        }
        return 1;
    };
    if token == "*" {
        let Some(array) = original.as_array() else {
            violation(
                outcome,
                "preserve_wildcard_non_array",
                path,
                "A preserve wildcard can expand array indices only.",
            );
            return 0;
        };
        return array
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let next_path = append_path(path, &index.to_string());
                let next_candidate = candidate
                    .and_then(Value::as_array)
                    .and_then(|rows| rows.get(index));
                check_pattern(row, next_candidate, remaining, &next_path, outcome)
            })
            .sum();
    }
    let next_path = append_path(path, token);
    let Some(next_original) = child(original, token) else {
        violation(
            outcome,
            "preserve_missing_original",
            &next_path,
            "The original fixture is missing a required path; this contract cannot be demonstrated.",
        );
        return 0;
    };
    check_pattern(
        next_original,
        candidate.and_then(|value| child(value, token)),
        remaining,
        &next_path,
        outcome,
    )
}

/// Check an independently supplied candidate against the exact declared view
/// and every preservation pattern. A zero-match pattern is unexercised and
/// fails conservatively, including a wildcard over an empty fixture array.
/// Reports contain paths and generic explanations, never original values.
pub fn verify(
    original: &Value,
    candidate: &Value,
    policy: &Policy,
) -> Result<ContractOutcome, String> {
    let expected = project(original, policy)?;
    let mut outcome = ContractOutcome::default();
    if let Some(path) = first_difference(&expected.value, candidate, "") {
        violation(
            &mut outcome,
            "projection_mismatch",
            &path,
            "The candidate differs from the declared projection; undeclared additions, changes or removals are not allowed.",
        );
    }
    for pattern in &policy.preserve {
        let tokens = pointer_tokens(pattern)?;
        let count = check_pattern(original, Some(candidate), &tokens, "", &mut outcome);
        if count == 0 {
            outcome.unexercised.push(pattern.clone());
            violation(
                &mut outcome,
                "preserve_unexercised",
                pattern,
                "The original fixture yields no values for this preserve pattern; add a fixture that exercises it.",
            );
        }
    }
    Ok(outcome)
}
