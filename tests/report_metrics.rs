use toolpack::model::{Budget, Policy, Projection};
use toolpack::report::{evaluate, markdown, measure};

const ORIGINAL: &str = r#"{"items":[{"id":9007199254740993,"url":"https://example.test/a","title":"🚀 தமிழ்","body":"private-payload-9d2b the long explanatory body is intentionally omitted from the explicit candidate view and must never appear in report diagnostics"}],"next":null}"#;
const CANDIDATE: &str = r#"{"items":[{"id":9007199254740993,"url":"https://example.test/a","title":"🚀 தமிழ்"}],"next":null}"#;

fn policy() -> Policy {
    Policy {
        version: 1,
        name: "search-result-view".to_owned(),
        projections: vec![Projection {
            array_pointer: "/items".to_owned(),
            keep: vec!["id".to_owned(), "url".to_owned(), "title".to_owned()],
        }],
        preserve: vec![
            "/items/*/id".to_owned(),
            "/items/*/url".to_owned(),
            "/items/*/title".to_owned(),
            "/next".to_owned(),
        ],
        budget: Budget::default(),
    }
}

#[test]
fn exact_known_token_counts_for_both_named_encodings() {
    for encoding in ["cl100k_base", "o200k_base"] {
        assert_eq!(measure("", encoding).unwrap().tokens, 0);
        let hello = measure("hello world", encoding).unwrap();
        assert_eq!(hello.bytes, 11);
        assert_eq!(hello.tokens, 2);
        assert_eq!(
            hello.sha256,
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
        assert_eq!(measure("Hello, world!", encoding).unwrap().tokens, 4);
    }
}

#[test]
fn unicode_counts_distinguish_encodings_and_utf8_bytes() {
    // Known comparison string from OpenAI's tiktoken counting cookbook.
    let cl = measure("お誕生日おめでとう", "cl100k_base").unwrap();
    let o = measure("お誕生日おめでとう", "o200k_base").unwrap();
    assert_eq!(cl.bytes, 27);
    assert_eq!(o.bytes, 27);
    assert_eq!(cl.tokens, 9);
    assert_eq!(o.tokens, 8);
    assert_eq!(cl.sha256, o.sha256);
}

#[test]
fn special_token_spellings_are_counted_as_ordinary_text() {
    for encoding in ["cl100k_base", "o200k_base"] {
        assert!(measure("<|endoftext|>", encoding).unwrap().tokens > 1);
    }
    assert!(measure("hello", "unknown_encoding").is_err());
}

#[test]
fn valid_projection_reports_reduction_and_no_private_values() {
    let report = evaluate(ORIGINAL, CANDIDATE, &policy(), "o200k_base").unwrap();
    assert!(report.passed, "{:?}", report.violations);
    assert!(report.candidate.tokens < report.original.tokens);
    assert!(report.reduction_percent > 0.0);
    assert_eq!(report.checked_values, 4);
    assert_eq!(report.removed_paths, vec!["/items/0/body"]);
    assert!(report.unexercised.is_empty());
    let serialized = serde_json::to_string(&report).unwrap();
    let readable = markdown(&report);
    for rendered in [&serialized, &readable] {
        assert!(!rendered.contains("private-payload-9d2b"));
        assert!(!rendered.contains("https://example.test/a"));
        assert!(!rendered.contains("9007199254740993"));
        assert!(!rendered.contains("🚀 தமிழ்"));
    }
    assert!(readable.contains("**Result: PASS**"));
}

#[test]
fn a_smaller_result_with_a_changed_large_integer_still_fails() {
    let broken = CANDIDATE.replace("9007199254740993", "9007199254740992");
    let report = evaluate(ORIGINAL, &broken, &policy(), "cl100k_base").unwrap();
    assert!(report.candidate.tokens < report.original.tokens);
    assert!(!report.passed);
    assert!(!report.violations.is_empty());
    assert!(
        report
            .violations
            .iter()
            .any(|v| v.path.contains("id") || v.code == "projection_mismatch")
    );
}

#[test]
fn arbitrary_precision_integer_facts_remain_distinct() {
    let integer = "1844674407370955161600000000000000000001";
    let original = ORIGINAL.replace("9007199254740993", integer);
    let candidate = CANDIDATE.replace("9007199254740993", integer);
    assert!(
        evaluate(&original, &candidate, &policy(), "o200k_base")
            .unwrap()
            .passed
    );
    let changed = candidate.replace(integer, "1844674407370955161600000000000000000002");
    assert!(
        !evaluate(&original, &changed, &policy(), "o200k_base")
            .unwrap()
            .passed
    );
}

#[test]
fn candidate_budget_boundaries_are_inclusive() {
    let measured = measure(CANDIDATE, "cl100k_base").unwrap();
    let mut p = policy();
    p.budget.max_tokens = Some(measured.tokens);
    p.budget.max_bytes = Some(measured.bytes);
    assert!(
        evaluate(ORIGINAL, CANDIDATE, &p, "cl100k_base")
            .unwrap()
            .passed
    );
    p.budget.max_tokens = Some(measured.tokens - 1);
    p.budget.max_bytes = Some(measured.bytes - 1);
    let failed = evaluate(ORIGINAL, CANDIDATE, &p, "cl100k_base").unwrap();
    assert!(!failed.passed);
    assert!(
        failed
            .violations
            .iter()
            .any(|v| v.code == "budget_max_tokens")
    );
    assert!(
        failed
            .violations
            .iter()
            .any(|v| v.code == "budget_max_bytes")
    );
}

#[test]
fn zero_budgets_are_valid_and_fail_nonempty_candidates() {
    let mut p = policy();
    p.budget.max_tokens = Some(0);
    p.budget.max_bytes = Some(0);
    let report = evaluate(ORIGINAL, CANDIDATE, &p, "o200k_base").unwrap();
    assert!(!report.passed);
    assert_eq!(report.violations.len(), 2);
}

#[test]
fn reduction_budget_uses_tokens_and_rejects_invalid_configuration() {
    let reference = evaluate(ORIGINAL, CANDIDATE, &policy(), "o200k_base").unwrap();
    let mut p = policy();
    p.budget.min_reduction_percent = Some(reference.reduction_percent);
    assert!(
        evaluate(ORIGINAL, CANDIDATE, &p, "o200k_base")
            .unwrap()
            .passed
    );
    p.budget.min_reduction_percent = Some(100.0);
    let failed = evaluate(ORIGINAL, CANDIDATE, &p, "o200k_base").unwrap();
    assert!(!failed.passed);
    assert!(
        failed
            .violations
            .iter()
            .any(|v| v.code == "budget_min_reduction_percent")
    );
    for invalid in [-1.0, 100.01, f64::NAN, f64::INFINITY] {
        p.budget.min_reduction_percent = Some(invalid);
        assert!(evaluate(ORIGINAL, CANDIDATE, &p, "o200k_base").is_err());
    }
}

#[test]
fn metrics_count_supplied_whitespace_instead_of_reserializing_json() {
    let p = Policy {
        version: 1,
        name: "same-facts".to_owned(),
        projections: Vec::new(),
        preserve: vec!["/count".to_owned()],
        budget: Budget::default(),
    };
    let original = "{\n        \"count\": 42\n}\n";
    let candidate = "{\"count\":42}";
    let report = evaluate(original, candidate, &p, "o200k_base").unwrap();
    assert!(report.passed);
    assert_eq!(report.original.bytes, original.len());
    assert_eq!(report.candidate.bytes, candidate.len());
    assert_ne!(report.original.sha256, report.candidate.sha256);
    assert!(report.original.tokens > report.candidate.tokens);
    let expanded = evaluate(candidate, original, &p, "o200k_base").unwrap();
    assert!(expanded.passed);
    assert!(expanded.reduction_percent < 0.0);
}

#[test]
fn formatting_savings_do_not_count_as_projection_savings() {
    let p = Policy {
        version: 1,
        name: "same-facts-with-formatting".to_owned(),
        projections: Vec::new(),
        preserve: vec!["/count".to_owned(), "/status".to_owned()],
        budget: Budget::default(),
    };
    let original = "{\n        \"status\": true,\n        \"count\": 42\n}\n";
    let candidate = r#"{"count":42,"status":true}"#;
    let report = evaluate(original, candidate, &p, "o200k_base").unwrap();
    assert!(report.passed);
    assert!(report.reduction_percent > 0.0);
    assert_eq!(report.projection_reduction_percent, 0.0);
    assert_eq!(report.original_minified, report.candidate_minified);
    let readable = markdown(&report);
    assert!(readable.contains("Supplied-text token reduction:"));
    assert!(readable.contains("Projection token reduction after minification: 0.00%"));
}

#[test]
fn policy_fingerprint_is_stable_across_input_key_order() {
    let first: Policy = serde_json::from_str(
        r#"{"version":1,"name":"identity","preserve":["/count"],"budget":{"max_tokens":100,"max_bytes":1000}}"#,
    ).unwrap();
    let second: Policy = serde_json::from_str(
        r#"{"budget":{"max_bytes":1000,"max_tokens":100},"preserve":["/count"],"name":"identity","version":1}"#,
    ).unwrap();
    let text = r#"{"count":42}"#;
    let a = evaluate(text, text, &first, "o200k_base").unwrap();
    let b = evaluate(text, text, &second, "o200k_base").unwrap();
    assert_eq!(a.policy_sha256, b.policy_sha256);
    let mut changed = second;
    changed.budget.max_tokens = Some(101);
    let c = evaluate(text, text, &changed, "o200k_base").unwrap();
    assert_ne!(a.policy_sha256, c.policy_sha256);
}

#[test]
fn unexercised_assertions_cannot_claim_a_pass() {
    let mut p = policy();
    p.preserve = vec!["/items/*/id".to_owned()];
    let text = r#"{"items":[],"next":null}"#;
    let report = evaluate(text, text, &p, "o200k_base").unwrap();
    assert!(!report.passed);
    assert_eq!(report.checked_values, 0);
    assert!(!report.unexercised.is_empty());
}
