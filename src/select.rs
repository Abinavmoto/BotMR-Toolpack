//! Choose the smaller complete tool response.
//!
//! A structured view stays in place when the result is incomplete, when the
//! ordinary text would hide a required flag, or when that text is not smaller.
//! Counts use `o200k_base` on the text that would be returned.

use serde_json::{Value, json};

const ENCODING: &str = "o200k_base";

/// A labeled GitHub list stays labeled at or below this size. Above it, an
/// omitted `brief` argument may select the brief view when that view is smaller.
pub const AUTO_BRIEF_AFTER_TOKENS: usize = 1_500;

pub fn tokens(text: &str) -> Option<usize> {
    crate::report::measure(text, ENCODING)
        .ok()
        .map(|metrics| metrics.tokens)
}

/// Return ordinary text when the local result is complete and that text is smaller.
pub fn local_text(tool: &str, value: &Value) -> String {
    let structured = value.to_string();
    if incomplete(value) {
        return structured;
    }
    let Some(ordinary) = ordinary_local(tool, value) else {
        return structured;
    };
    if ordinary.trim().is_empty() {
        return structured;
    }
    match (tokens(&ordinary), tokens(&structured)) {
        (Some(ordinary_tokens), Some(structured_tokens)) if ordinary_tokens < structured_tokens => {
            ordinary
        }
        _ => structured,
    }
}

pub fn list_exceeds_auto_threshold(value: &Value) -> bool {
    tokens(&value.to_string()).is_some_and(|count| count > AUTO_BRIEF_AFTER_TOKENS)
}

/// Keep the labeled list unless the brief view is strictly smaller.
///
/// The chosen brief view is marked so a caller can see that labels were omitted.
pub fn prefer_brief(labeled: Value, mut brief: Value) -> Value {
    if !list_exceeds_auto_threshold(&labeled) {
        return labeled;
    }
    if let Some(object) = brief.as_object_mut() {
        object.insert("view".into(), json!("brief"));
        object.insert("auto_selected".into(), json!(true));
    }
    match (tokens(&brief.to_string()), tokens(&labeled.to_string())) {
        (Some(brief_tokens), Some(labeled_tokens)) if brief_tokens < labeled_tokens => brief,
        _ => labeled,
    }
}

fn incomplete(value: &Value) -> bool {
    flag(value, "incomplete")
        || flag(value, "truncated")
        || positive(value, "omitted")
        || positive(value, "skipped_files")
}

fn flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool) == Some(true)
}

fn positive(value: &Value, key: &str) -> bool {
    value
        .get(key)
        .and_then(Value::as_u64)
        .is_some_and(|count| count > 0)
}

fn ordinary_local(tool: &str, value: &Value) -> Option<String> {
    match tool {
        "read_file" => ordinary_read(value),
        "git_diff" => nonempty_field(value, "diff"),
        "git_show" => ordinary_show(value),
        "git_log" => ordinary_rows(value, &["sha", "author", "date", "subject"]),
        "git_status" => ordinary_status(value),
        "git_blame" => ordinary_rows(value, &["line", "sha", "author", "text"]),
        "git_branches" => ordinary_branches(value),
        "search_files" => ordinary_paths(value, "path"),
        "list_files" => ordinary_listing(value),
        "list_tree" => ordinary_paths(value, "path"),
        _ => None,
    }
}

fn ordinary_read(value: &Value) -> Option<String> {
    if value.get("start_line").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    nonempty_field(value, "text")
}

fn ordinary_show(value: &Value) -> Option<String> {
    let diff = value.get("diff").and_then(Value::as_str)?;
    let sha = value.get("sha").and_then(Value::as_str)?;
    let author = value.get("author").and_then(Value::as_str)?;
    let date = value.get("date").and_then(Value::as_str)?;
    let subject = value.get("subject").and_then(Value::as_str)?;
    let mut text = format!("{sha}\t{author}\t{date}\t{subject}\n");
    text.push_str(diff);
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

fn ordinary_status(value: &Value) -> Option<String> {
    let branch = value.get("branch").and_then(Value::as_str).unwrap_or("");
    let upstream = value.get("upstream").and_then(Value::as_str).unwrap_or("");
    let mut lines = Vec::new();
    if !branch.is_empty() {
        if upstream.is_empty() {
            lines.push(format!("## {branch}"));
        } else {
            lines.push(format!("## {branch}...{upstream}"));
        }
    }
    let items = value.get("items").and_then(Value::as_array)?;
    for item in items {
        let code = item.get("code").and_then(Value::as_str)?;
        let path = item.get("path").and_then(Value::as_str)?;
        lines.push(format!("{code} {path}"));
    }
    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

fn ordinary_branches(value: &Value) -> Option<String> {
    let items = value.get("items").and_then(Value::as_array)?;
    if items.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    for item in items {
        let name = item.get("name").and_then(Value::as_str)?;
        let sha = item.get("sha").and_then(Value::as_str)?;
        let marker = if item.get("current").and_then(Value::as_bool) == Some(true) {
            "*"
        } else {
            " "
        };
        lines.push(format!("{marker} {name}\t{sha}"));
    }
    Some(lines.join("\n"))
}

fn ordinary_listing(value: &Value) -> Option<String> {
    let items = value.get("items").and_then(Value::as_array)?;
    if items.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    for item in items {
        let kind = item.get("kind").and_then(Value::as_str)?;
        let name = item.get("name").and_then(Value::as_str)?;
        lines.push(format!("{kind}\t{name}"));
    }
    Some(lines.join("\n"))
}

fn ordinary_paths(value: &Value, key: &str) -> Option<String> {
    let items = value.get("items").and_then(Value::as_array)?;
    if items.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    for item in items {
        lines.push(item.get(key).and_then(Value::as_str)?.to_owned());
    }
    Some(lines.join("\n"))
}

fn ordinary_rows(value: &Value, fields: &[&str]) -> Option<String> {
    let items = value.get("items").and_then(Value::as_array)?;
    if items.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    for item in items {
        let mut cells = Vec::new();
        for field in fields {
            cells.push(cell(item.get(*field)?)?);
        }
        lines.push(cells.join("\t"));
    }
    Some(lines.join("\n"))
}

fn cell(value: &Value) -> Option<String> {
    if let Some(text) = value.as_str() {
        Some(text.to_owned())
    } else {
        value.as_u64().map(|number| number.to_string())
    }
}

fn nonempty_field(value: &Value, key: &str) -> Option<String> {
    let text = value.get(key).and_then(Value::as_str)?;
    if text.is_empty() {
        None
    } else {
        Some(text.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_file_text_wins_when_it_is_smaller_than_the_wrapper() {
        let value = json!({
            "root": "workspace",
            "path": "README.md",
            "start_line": 1,
            "returned_lines": 2,
            "total_lines": 2,
            "truncated": false,
            "incomplete": false,
            "text": "ordinary file text that is long enough to beat the JSON wrapper\n",
        });
        let selected = local_text("read_file", &value);
        assert_eq!(selected, value["text"].as_str().unwrap());
    }

    #[test]
    fn truncated_and_partial_reads_keep_the_structured_flags() {
        let truncated = json!({
            "root": "workspace",
            "path": "README.md",
            "start_line": 1,
            "returned_lines": 1,
            "total_lines": 40,
            "truncated": true,
            "incomplete": true,
            "text": "only the first line\n",
        });
        assert_eq!(local_text("read_file", &truncated), truncated.to_string());

        let partial = json!({
            "root": "workspace",
            "path": "README.md",
            "start_line": 8,
            "returned_lines": 2,
            "total_lines": 9,
            "truncated": false,
            "incomplete": false,
            "text": "later lines\n",
        });
        assert_eq!(local_text("read_file", &partial), partial.to_string());
    }

    #[test]
    fn empty_diff_keeps_the_structured_result() {
        let value = json!({
            "root": "workspace",
            "path": null,
            "staged": false,
            "truncated": false,
            "incomplete": false,
            "diff": "",
        });
        assert_eq!(local_text("git_diff", &value), value.to_string());
    }

    #[test]
    fn a_large_labeled_list_can_select_the_smaller_brief_view() {
        let labeled = json!({
            "repository": "demo/toolpack",
            "items": (0..40).map(|index| json!({
                "number": index,
                "title": format!("Issue {index} {}", "label ".repeat(12)),
                "labels": [{"name": "needs-triage"}],
                "assignees": [{"login": "maintainer"}],
            })).collect::<Vec<_>>(),
        });
        let brief = json!({
            "repository": "demo/toolpack",
            "items": (0..40).map(|index| json!({
                "number": index,
                "title": format!("Issue {index} {}", "label ".repeat(12)),
            })).collect::<Vec<_>>(),
        });
        assert!(list_exceeds_auto_threshold(&labeled));
        let selected = prefer_brief(labeled, brief);
        assert_eq!(selected["view"], "brief");
        assert_eq!(selected["auto_selected"], true);
        assert!(selected["items"][0].get("labels").is_none());
    }

    #[test]
    fn a_small_labeled_list_stays_labeled() {
        let labeled = json!({"items": [{"number": 1, "labels": [{"name": "bug"}]}]});
        let brief = json!({"items": [{"number": 1}]});
        let selected = prefer_brief(labeled.clone(), brief);
        assert_eq!(selected, labeled);
    }
}
