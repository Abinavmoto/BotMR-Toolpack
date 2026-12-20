use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use toolpack::github::{GithubService, MAX_LIST_BYTES, MAX_LIST_TOKENS, MAX_PAGE};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct FixtureFile(PathBuf);

impl FixtureFile {
    fn new(issues: Vec<Value>) -> Self {
        let serial = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "toolpack-github-fixture-{}-{serial}.json",
            std::process::id()
        ));
        fs::write(
            &path,
            serde_json::to_vec(&json!({"repository":"demo/toolpack","issues":issues})).unwrap(),
        )
        .unwrap();
        Self(path)
    }

    fn service(&self) -> GithubService {
        GithubService::fixture("demo/toolpack", &self.0).unwrap()
    }
}

impl Drop for FixtureFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn issue(number: u64) -> Value {
    json!({
        "id": 1000+number,
        "number": number,
        "title": format!("Issue {number}"),
        "state": "open",
        "html_url": format!("https://github.com/demo/toolpack/issues/{number}"),
        "labels": [{"id":41,"name":"bug","description":"A reproducible defect","color":"ff0000"}],
        "assignees": [{"id":77,"login":"synthetic-maintainer"}],
        "comments":3,
        "created_at":"2026-12-01T00:00:00Z",
        "updated_at":"2026-12-14T09:00:00Z",
        "body":format!("PRIVATE_DETAIL_SENTINEL for issue {number}"),
        "user":{"id":88,"login":"synthetic-reporter"},
        "extra_unselected":{"description":"PRIVATE_EXTRA_SENTINEL"}
    })
}

#[tokio::test]
async fn list_keeps_all_rows_order_and_declared_values_including_pull_requests() {
    let mut pr = issue(2);
    pr["pull_request"] = json!({"url":"https://api.github.com/repos/demo/toolpack/pulls/2"});
    pr["html_url"] = json!("https://github.com/demo/toolpack/pull/2");
    let original = vec![issue(1), pr, issue(3)];
    let fixture = FixtureFile::new(original.clone());
    let service = fixture.service();
    assert_eq!(service.repository(), "demo/toolpack");
    assert!(service.is_fixture());
    let result = service.list_issues(1, 100, "all").await.unwrap();
    let rows = result["items"].as_array().unwrap();
    assert_eq!(rows.len(), original.len());
    for (row, source) in rows.iter().zip(&original) {
        for key in [
            "id",
            "number",
            "title",
            "state",
            "html_url",
            "comments",
            "created_at",
            "updated_at",
        ] {
            assert_eq!(row[key], source[key], "changed {key}");
        }
        assert_eq!(row["labels"], json!([{"name": "bug"}]));
        assert_eq!(row["assignees"], json!([{"login": "synthetic-maintainer"}]));
        assert!(row.get("body").is_none());
        assert!(row.get("extra_unselected").is_none());
        assert!(row.get("user").is_none());
        assert!(
            !serde_json::to_string(row)
                .unwrap()
                .contains("A reproducible defect")
        );
    }
    assert_eq!(rows[0]["kind"], "issue");
    assert_eq!(rows[1]["kind"], "pull_request");
    assert_eq!(
        rows[1]["pull_request"],
        json!({"url": original[1]["pull_request"]["url"]})
    );
    assert_eq!(result["has_more"], false);
    assert_eq!(result["next_page"], Value::Null);
    assert!(result["checked_values"].as_u64().unwrap() > 0);
    let text = serde_json::to_string(&result).unwrap();
    assert!(!text.contains("PRIVATE_DETAIL_SENTINEL"));
    assert!(!text.contains("PRIVATE_EXTRA_SENTINEL"));
}

#[tokio::test]
async fn default_list_compacts_string_labels_and_keeps_full_records_on_detail() {
    let mut row = issue(1);
    row["labels"] = json!(["bug", {"name": "triaged", "color": "00ff00", "node_id": "LABEL_NODE"}]);
    row["assignees"] =
        json!([{"id": 9, "login": "owner", "avatar_url": "https://example.invalid/a.png"}]);
    let fixture = FixtureFile::new(vec![row.clone()]);
    let service = fixture.service();
    let list = service.list_issues(1, 30, "all").await.unwrap();
    assert_eq!(
        list["items"][0]["labels"],
        json!([{"name": "bug"}, {"name": "triaged"}])
    );
    assert_eq!(list["items"][0]["assignees"], json!([{"login": "owner"}]));
    let text = serde_json::to_string(&list).unwrap();
    assert!(!text.contains("LABEL_NODE"));
    assert!(!text.contains("avatar_url"));
    assert_eq!(service.get_issue(1).await.unwrap()["issue"], row);
}

#[tokio::test]
async fn detail_returns_the_full_original_record_only_after_an_explicit_request() {
    let mut original = issue(1);
    original["body"] = json!("DETAIL_ONLY_SENTINEL: exact body, including its explanation.");
    let fixture = FixtureFile::new(vec![original.clone()]);
    let service = fixture.service();
    let list = service.list_issues(1, 30, "all").await.unwrap();
    assert!(
        !serde_json::to_string(&list)
            .unwrap()
            .contains("DETAIL_ONLY_SENTINEL")
    );
    let details = service.get_issue(1).await.unwrap();
    assert_eq!(details["issue"], original);
    assert_eq!(
        list["items"][0]["labels"],
        json!([{"name": "bug"}]),
        "list labels should keep names after the full record is fetched"
    );
    assert_eq!(details["comments_included"], false);
    assert_eq!(details["kind"], "issue");
    assert_eq!(service.get_issue(999).await.unwrap_err().code, "not_found");
}

#[tokio::test]
async fn fixture_pagination_and_state_filter_are_explicit_and_complete() {
    let mut closed = issue(2);
    closed["state"] = json!("closed");
    let fixture = FixtureFile::new(vec![issue(1), closed, issue(3)]);
    let service = fixture.service();
    let first = service.list_issues(1, 1, "open").await.unwrap();
    assert_eq!(first["items"][0]["number"], 1);
    assert_eq!(first["has_more"], true);
    assert_eq!(first["next_page"], 2);
    let second = service.list_issues(2, 1, "open").await.unwrap();
    assert_eq!(second["items"][0]["number"], 3);
    assert_eq!(second["has_more"], false);
    assert_eq!(second["next_page"], Value::Null);
    assert_eq!(second["pagination_source"], "fixture");
    let closed = service.list_issues(1, 30, "closed").await.unwrap();
    assert_eq!(closed["items"].as_array().unwrap().len(), 1);
    assert_eq!(closed["items"][0]["number"], 2);
}

#[tokio::test]
async fn empty_pages_pass_an_explicit_empty_result_contract() {
    let fixture = FixtureFile::new(vec![issue(1)]);
    let service = fixture.service();
    for result in [
        service.list_issues(1, 30, "closed").await.unwrap(),
        service.list_issues(2, 30, "all").await.unwrap(),
    ] {
        assert_eq!(result["items"], json!([]));
        assert_eq!(result["has_more"], false);
        assert_eq!(result["next_page"], Value::Null);
        assert_eq!(result["checked_values"], 10);
    }
}

#[tokio::test]
async fn request_bounds_are_checked_before_fetching_anything() {
    let fixture = FixtureFile::new(vec![]);
    let service = fixture.service();
    for (page, per_page, state) in [
        (0, 30, "open"),
        (MAX_PAGE + 1, 30, "open"),
        (1, 0, "open"),
        (1, 101, "open"),
        (1, 30, "unknown"),
    ] {
        assert_eq!(
            service
                .list_issues(page, per_page, state)
                .await
                .unwrap_err()
                .code,
            "invalid_arguments"
        );
    }
    assert_eq!(
        service.get_issue(0).await.unwrap_err().code,
        "invalid_arguments"
    );
}

#[test]
fn fixtures_reject_missing_malformed_or_cross_repository_records() {
    for (field, value) in [
        ("id", json!("PRIVATE_BAD_VALUE")),
        ("number", json!(0)),
        ("title", Value::Null),
        ("state", json!("PRIVATE_UNKNOWN_STATE")),
        ("labels", json!([null])),
        ("assignees", json!([{"login":"named-but-no-id"}])),
        ("comments", json!(-1)),
        ("created_at", json!("not-a-timestamp")),
        (
            "html_url",
            json!("https://github.com/another/repository/issues/1"),
        ),
        ("pull_request", Value::Null),
        ("body", json!({"unexpected":"PRIVATE_BAD_VALUE"})),
        ("kind", json!("issue")),
    ] {
        let mut row = issue(1);
        row[field] = value;
        let fixture = FixtureFile::new(vec![row]);
        let error = GithubService::fixture("demo/toolpack", &fixture.0).unwrap_err();
        assert_eq!(
            error.code, "invalid_response",
            "accepted or unexpected error for {field}"
        );
        assert!(!error.to_string().contains("PRIVATE_"));
    }
    let mut missing = issue(1);
    missing.as_object_mut().unwrap().remove("labels");
    let fixture = FixtureFile::new(vec![missing]);
    assert!(GithubService::fixture("demo/toolpack", &fixture.0).is_err());
    let fixture = FixtureFile::new(vec![issue(1)]);
    assert_eq!(
        GithubService::fixture("other/repository", &fixture.0)
            .unwrap_err()
            .code,
        "fixture_repository_mismatch"
    );
    let fixture = FixtureFile::new(vec![issue(1), issue(1)]);
    assert_eq!(
        GithubService::fixture("demo/toolpack", &fixture.0)
            .unwrap_err()
            .code,
        "invalid_fixture"
    );
}

#[tokio::test]
async fn oversized_lists_fail_without_truncation_or_leaking_the_original() {
    for title in [
        "x".repeat(MAX_LIST_BYTES + 1),
        "word ".repeat(MAX_LIST_TOKENS + 1),
    ] {
        let mut row = issue(1);
        row["title"] = json!(title);
        let fixture = FixtureFile::new(vec![row]);
        let error = fixture
            .service()
            .list_issues(1, 30, "all")
            .await
            .unwrap_err();
        assert_eq!(error.code, "list_output_too_large");
        assert!(!error.to_string().contains("PRIVATE_DETAIL_SENTINEL"));
    }
}

#[tokio::test]
async fn oversized_detail_fails_but_the_corresponding_small_list_can_pass() {
    let mut row = issue(1);
    row["body"] = json!("SECRET_BODY ".repeat(100_000));
    let fixture = FixtureFile::new(vec![row]);
    let service = fixture.service();
    assert!(service.list_issues(1, 30, "all").await.is_ok());
    let error = service.get_issue(1).await.unwrap_err();
    assert_eq!(error.code, "detail_output_too_large");
    assert!(!error.to_string().contains("SECRET_BODY"));
}

#[tokio::test]
async fn live_service_debug_and_bad_token_errors_do_not_reveal_tokens() {
    let service =
        GithubService::live("demo/toolpack", Some("SENTINEL_PRIVATE_TOKEN".into())).unwrap();
    assert!(!service.is_fixture());
    assert!(!format!("{service:?}").contains("SENTINEL_PRIVATE_TOKEN"));
    let error = GithubService::live(
        "demo/toolpack",
        Some("SENTINEL_PRIVATE_TOKEN\ninvalid".into()),
    )
    .unwrap_err();
    assert_eq!(error.code, "invalid_token");
    assert!(!error.to_string().contains("SENTINEL_PRIVATE_TOKEN"));
}

#[tokio::test]
async fn the_page_limit_does_not_falsely_claim_the_repository_is_exhausted() {
    let fixture = FixtureFile::new((1..=101).map(issue).collect());
    let result = fixture.service().list_issues(100, 1, "all").await.unwrap();
    assert_eq!(result["items"][0]["number"], 100);
    assert_eq!(result["next_page"], 101);
    assert_eq!(result["has_more"], true);
    assert_eq!(result["page_limit"], 100);
    assert_eq!(result["page_limit_reached"], true);
}

#[tokio::test]
#[ignore = "Read-only public GitHub smoke; requires network and consumes up to five API requests"]
async fn live_public_list_and_detail_smoke() {
    // CI may explicitly supply its short-lived job credential to avoid the
    // shared runner's anonymous quota. Ordinary local runs remain anonymous;
    // this test never discovers or reads an unrelated user credential.
    let token = std::env::var("TOOLPACK_CI_GITHUB_TOKEN").ok();
    let authenticated = token.is_some();
    let service = GithubService::live("rust-lang/rust", token).unwrap();
    let list = service.list_issues(1, 1, "all").await.unwrap();
    let rows = list["items"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].get("body").is_none());
    let number = rows[0]["number"].as_u64().unwrap();
    let detail = service.get_issue(number).await.unwrap();
    assert_eq!(detail["issue"]["number"], number);
    assert_eq!(detail["comments_included"], false);
    assert!(detail["issue"].get("body").is_some());
    // The newest issue may have no comments. Use a long-standing public
    // conversation to exercise pagination without depending on a specific ID.
    let recent = service.get_recent_comments(1, 3).await.unwrap();
    assert_eq!(recent["number"], 1);
    assert_eq!(recent["has_more"], true);
    assert_eq!(recent["incomplete"], true);
    let comments = recent["comments"].as_array().unwrap();
    assert_eq!(comments.len(), 3);
    assert!(
        comments
            .windows(2)
            .all(|pair| pair[0]["id"].as_u64().unwrap() > pair[1]["id"].as_u64().unwrap())
    );
    println!(
        "Public GitHub smoke passed: repository=rust-lang/rust, one list row, one detail record, issue_number={number}, three recent comments on #1, authenticated={authenticated}."
    );
}

fn with_comments(comments: Vec<Value>) -> GithubService {
    let mut row = issue(1);
    row["comments"] = json!(comments.len());
    let fixture =
        json!({"repository": "demo/toolpack", "issues": [row], "comments":{"1": comments}});
    GithubService::fixture_bytes("demo/toolpack", fixture.to_string().as_bytes()).unwrap()
}

fn comment(id: u64, body: &str) -> Value {
    json!({"id":id, "body":body, "user":{"login":"fixture-user","email":"UNSELECTED_PRIVATE"},
        "html_url":format!("https://github.com/demo/toolpack/issues/1#issuecomment-{id}"),
        "created_at":"2026-12-01T00:00:00Z", "updated_at":"2026-12-01T01:00:00Z"})
}

#[tokio::test]
async fn comments_bound_recent_window_and_clip_only_at_utf8_boundaries() {
    let mut newest = comment(3, &format!("{}தமிழ்", "x".repeat(1999)));
    newest["user"] = Value::Null;
    let service = with_comments(vec![comment(1, "oldest"), comment(2, "second"), newest]);
    let result = service.get_recent_comments(1, 2).await.unwrap();
    assert_eq!(result["comments"][0]["id"], 3);
    assert_eq!(result["comments"][0]["body"].as_str().unwrap().len(), 1999);
    assert_eq!(result["comments"][0]["body_truncated"], true);
    assert_eq!(result["comments"][0]["author"], Value::Null);
    assert_eq!(result["comments"][1]["body"], "second");
    assert_eq!(result["comments"][1]["author"], "fixture-user");
    assert_eq!(result["returned_count"], 2);
    assert_eq!(result["total_comments"], 3);
    assert_eq!(result["has_more"], true);
    assert_eq!(result["truncated"], true);
    assert_eq!(result["incomplete"], true);
    assert!(!result.to_string().contains("UNSELECTED_PRIVATE"));
    let all = service.get_recent_comments(1, 10).await.unwrap();
    assert_eq!(all["has_more"], false);
    assert_eq!(all["incomplete"], true);
}

#[tokio::test]
async fn comments_reject_cross_issue_links_unsorted_rows_missing_sets_and_oversize() {
    let mut wrong = comment(1, "PRIVATE_BODY");
    wrong["html_url"] = json!("https://github.com/demo/toolpack/issues/2#issuecomment-1");
    for rows in [
        vec![wrong],
        vec![comment(2, ""), comment(1, "")],
        vec![comment(1, ""), comment(1, "")],
    ] {
        let err = with_comments(rows)
            .get_recent_comments(1, 3)
            .await
            .unwrap_err();
        assert_eq!(err.code, "invalid_response");
        assert!(!err.to_string().contains("PRIVATE_BODY"));
    }
    let old = FixtureFile::new(vec![issue(1)]);
    let err = old.service().get_recent_comments(1, 3).await.unwrap_err();
    assert_eq!(err.code, "fixture_comments_unavailable");
    // Four escaped-control bodies exceed the token budget but fit in 64 KiB.
    // Ten exceed the byte limit before tokenization.
    for count in [4, 10] {
        let rows = (1..=count)
            .map(|id| comment(id, &"\u{0001}".repeat(2000)))
            .collect();
        let err = with_comments(rows)
            .get_recent_comments(1, 10)
            .await
            .unwrap_err();
        assert_eq!(err.code, "comments_output_too_large");
    }
}
