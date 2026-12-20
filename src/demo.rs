//! Reproduce the fixture payload comparison using the same service as the MCP tools.
//! The transport itself is exercised separately by scripts/measure_mcp_fixture.py.

use serde_json::{Value, json};
use toolpack::{github::GithubService, input, report::measure};

const FIXTURE: &str = include_str!("../examples/github-demo.json");
const ENCODING: &str = "o200k_base";
const MARKER: &str = "DETAIL_ONLY_SENTINEL";

pub(super) async fn run(as_json: bool) -> Result<(), String> {
    let service = GithubService::fixture_bytes("demo/toolpack", FIXTURE.as_bytes())
        .map_err(|error| error.to_string())?;
    let fixture = input::parse_json(FIXTURE)?;
    let issues = fixture["issues"].as_array().ok_or("missing demo issues")?;
    let first = issues
        .iter()
        .find(|row| row["number"] == 1)
        .ok_or("missing demo issue #1")?;
    let list = service
        .list_issues(1, 100, "all")
        .await
        .map_err(|error| error.to_string())?;
    let detail = service
        .get_issue(1)
        .await
        .map_err(|error| error.to_string())?;

    // Match the MCP server's single text block. The raw baseline is a minified array.
    let list_text = list.to_string();
    let detail_text = detail.to_string();
    let rows = list["items"].as_array().ok_or("missing demo list")?;
    let checked = list["checked_values"]
        .as_u64()
        .filter(|&count| count > 0)
        .ok_or("no values checked in demo list")?;
    if list["has_more"] != false
        || list.get("next_page") != Some(&Value::Null)
        || rows.len() != issues.len()
        || rows
            .iter()
            .zip(issues)
            .any(|(row, source)| row["number"] != source["number"] || row.get("body").is_some())
        || list_text.contains(MARKER)
    {
        return Err("demo failed to preserve all rows in order with bodies omitted".into());
    }
    if detail["issue"] != *first
        || detail["comments_included"] != false
        || !detail_text.contains(MARKER)
    {
        return Err("demo failed to recover the full record for issue #1".into());
    }

    let raw = measure(&fixture["issues"].to_string(), ENCODING)?;
    let compact = measure(&list_text, ENCODING)?;
    let extra = measure(&detail_text, ENCODING)?;
    let total = compact.tokens + extra.tokens;
    let reduction = |tokens: usize| {
        ((raw.tokens as f64 - tokens as f64) * 10_000.0 / raw.tokens as f64).round() / 100.0
    };
    let list_percent = reduction(compact.tokens);
    let both_percent = reduction(total);
    let scope =
        "Counts cover JSON text only (o200k_base). Billing and task quality are unmeasured.";
    if as_json {
        let result = json!({
            "schema_version": 1,
            "mode": "offline_synthetic_fixture",
            "encoding": ENCODING,
            "scope": scope,
            "payloads": {
                "raw_github_array_minified": raw,
                "list_issues_text": compact,
                "get_issue_1_text": extra,
            },
            "list_plus_one_detail_tokens": total,
            "list_reduction_percent": list_percent,
            "list_plus_one_detail_reduction_percent": both_percent,
            "checks": {
                "source_rows": issues.len(),
                "returned_list_rows": rows.len(),
                "checked_values": checked,
                "record_order_preserved": true,
                "list_contains_body_fields": false,
                "detail_record_matches_source": true,
                "comments_fetched": false,
            },
        });
        println!("{}", super::json(&result)?);
    } else {
        println!(
            "BotMR Toolpack | Offline demo | {} synthetic GitHub records\n",
            issues.len()
        );
        println!("Raw minified array    {:>5} tokens", raw.tokens);
        println!(
            "list_issues           {:>5} tokens   {list_percent:.2}% fewer",
            compact.tokens
        );
        println!("get_issue #1          {:>5} tokens", extra.tokens);
        println!("List + one detail     {total:>5} tokens   {both_percent:.2}% fewer\n");
        println!(
            "{}/{} rows in order. {checked} values checked. Issue #1 recovered exactly.",
            rows.len(),
            issues.len()
        );
        println!("{scope}");
    }
    Ok(())
}
