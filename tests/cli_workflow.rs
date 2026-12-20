use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "botmr-toolpack-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_toolpack"))
}
fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join(name)
}

#[test]
fn optimization_saves_original_exactly_and_refuses_to_overwrite() {
    let t = Temp::new();
    let output = t.0.join("run");
    let result = cli()
        .arg("optimize")
        .arg(example("issues.raw.json"))
        .arg("--policy")
        .arg(example("issues.policy.json"))
        .arg("--out")
        .arg(&output)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{} {}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        fs::read(output.join("original.json")).unwrap(),
        fs::read(example("issues.raw.json")).unwrap()
    );
    let report: Value =
        serde_json::from_slice(&fs::read(output.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["passed"], true);
    let original: Value =
        serde_json::from_slice(&fs::read(output.join("original.json")).unwrap()).unwrap();
    let compact: Value =
        serde_json::from_slice(&fs::read(output.join("optimized.json")).unwrap()).unwrap();
    assert_eq!(
        original["items"].as_array().unwrap().len(),
        compact["items"].as_array().unwrap().len()
    );
    assert_eq!(original["next_cursor"], compact["next_cursor"]);
    let second = cli()
        .arg("optimize")
        .arg(example("issues.raw.json"))
        .arg("--policy")
        .arg(example("issues.policy.json"))
        .arg("--out")
        .arg(&output)
        .output()
        .unwrap();
    assert_eq!(second.status.code(), Some(2));
    assert_eq!(
        fs::read(output.join("original.json")).unwrap(),
        fs::read(example("issues.raw.json")).unwrap()
    );
}

#[test]
fn smaller_broken_candidate_fails_despite_reduction() {
    let result = cli()
        .arg("verify")
        .arg(example("issues.raw.json"))
        .arg(example("issues.broken-url.json"))
        .arg("--policy")
        .arg(example("issues.policy.json"))
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(3));
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["passed"], false);
    assert!(
        report["candidate"]["tokens"].as_u64().unwrap()
            < report["original"]["tokens"].as_u64().unwrap()
    );
    assert!(!report["violations"].as_array().unwrap().is_empty());
}

#[test]
fn example_suite_accepts_expected_contract_failures() {
    let result = cli()
        .arg("test")
        .arg(example("suite.json"))
        .arg("--json")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["passed"], true);
    assert_eq!(report["cases"].as_array().unwrap().len(), 6);
}

#[test]
fn malformed_input_never_counts_as_expected_contract_failure() {
    let t = Temp::new();
    fs::write(t.0.join("bad.json"), "not json").unwrap();
    let suite = serde_json::json!({"version":1,"cases":[{"name":"bad","original":t.0.join("bad.json"),"candidate":example("issues.compact.json"),"policy":example("issues.policy.json"),"expect":"fail"}]});
    fs::write(t.0.join("suite.json"), serde_json::to_vec(&suite).unwrap()).unwrap();
    let result = cli()
        .arg("test")
        .arg(t.0.join("suite.json"))
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(3));
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["cases"][0]["passed"], false);
    assert!(report["cases"][0]["error"].is_string());
}

#[test]
fn stdin_preserves_unicode_and_special_token_text_is_ordinary() {
    let text = "தமிழ் 🦀 <|endoftext|>";
    let mut child = cli()
        .args(["measure", "-", "--encoding", "cl100k_base", "--json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["metrics"]["bytes"], text.len());
    assert!(report["metrics"]["tokens"].as_u64().unwrap() > 0);
}

#[test]
fn demo_runs_from_an_empty_directory_and_leaves_no_files() {
    let t = Temp::new();
    let result = cli()
        .arg("demo")
        .current_dir(&t.0)
        .env("GITHUB_TOKEN", "invalid credential")
        .output()
        .unwrap();
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    assert_eq!(fs::read_dir(&t.0).unwrap().count(), 0);
    let text = String::from_utf8(result.stdout).unwrap();
    assert!(text.contains("12/12 rows in order"));
    assert!(text.contains("72.64% fewer"));
    assert!(text.contains("63.61% fewer"));
    assert!(text.contains("Billing and task quality are unmeasured"));
}

#[test]
fn demo_payloads_match_the_recorded_stdio_measurements() {
    let evidence: Value = serde_json::from_str(include_str!(
        "../docs/evidence/mcp-fixture-measurements.json"
    ))
    .unwrap();
    let result = cli().args(["demo", "--json"]).output().unwrap();
    assert!(result.status.success());
    let demo: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(demo["encoding"], "o200k_base");
    for key in [
        "raw_github_array_minified",
        "list_issues_text",
        "get_issue_1_text",
    ] {
        for metric in ["sha256", "tokens", "bytes"] {
            assert_eq!(
                demo["payloads"][key][metric],
                evidence["payloads"][key][metric]
            );
        }
    }
    assert_eq!(demo["list_plus_one_detail_tokens"], 1600);
    assert_eq!(demo["list_reduction_percent"], 72.64);
    assert_eq!(demo["list_plus_one_detail_reduction_percent"], 63.61);
    assert_eq!(demo["checks"]["checked_values"], 141);
    assert_eq!(demo["checks"]["list_contains_body_fields"], false);
    assert_eq!(demo["checks"]["detail_record_matches_source"], true);
}
