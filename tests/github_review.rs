//! Offline checks for the additional read-only GitHub tools.

use serde_json::json;
use std::path::Path;
use toolpack::github::{GithubService, IssueListQuery};

fn demo() -> GithubService {
    GithubService::fixture(
        "demo/toolpack",
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/github-demo.json"),
    )
    .unwrap()
}

#[tokio::test]
async fn issue_filters_search_and_brief_detail_stay_inside_the_fixture() {
    let service = demo();
    let issues = service
        .list_issues_query(&IssueListQuery {
            per_page: 50,
            state: "all".into(),
            kind: "issue".into(),
            brief: true,
            ..IssueListQuery::default()
        })
        .await
        .unwrap();
    assert!(
        issues["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["kind"] == "issue")
    );
    assert_eq!(issues["kind_filtered"], true);

    let page = service
        .list_issues_query(&IssueListQuery {
            page: 2,
            per_page: 3,
            state: "all".into(),
            kind: "issue".into(),
            brief: true,
            ..IssueListQuery::default()
        })
        .await
        .unwrap();
    assert_eq!(page["source_rows"], 3);
    assert_eq!(page["items"].as_array().unwrap().len(), 2);
    assert_eq!(page["items"][0]["number"], 5);
    assert_eq!(page["next_page"], 3);
    assert_eq!(
        service
            .search_issues("Unicode", 11, 100, true)
            .await
            .unwrap_err()
            .code,
        "invalid_arguments"
    );

    let labeled = service
        .list_issues_query(&IssueListQuery {
            per_page: 50,
            state: "all".into(),
            labels: Some("bug".into()),
            ..IssueListQuery::default()
        })
        .await
        .unwrap();
    assert!(!labeled["items"].as_array().unwrap().is_empty());

    let found = service.search_issues("Unicode", 1, 20, true).await.unwrap();
    assert_eq!(found["items"][0]["number"], 1);
    assert!(found["items"][0].get("body").is_none());

    let brief = service.get_issue_view(1, true).await.unwrap();
    assert_eq!(brief["view"], "brief");
    assert!(
        brief["issue"]["body"]
            .as_str()
            .unwrap()
            .contains("café_தமிழ்.txt")
    );
    assert!(brief["issue"].get("reactions").is_none());
    let full = service.get_issue(1).await.unwrap();
    assert!(full.get("view").is_none());
    assert!(full["issue"].get("reactions").is_some());
}

#[tokio::test]
async fn pull_request_files_diff_reviews_and_checks_are_bounded() {
    let service = demo();
    let pulls = service
        .list_pull_requests(1, 20, "open", true)
        .await
        .unwrap();
    assert_eq!(pulls["items"][0]["number"], 4);
    assert!(pulls["items"][0].get("body").is_none());

    let detail = service.get_pull_request(4, false).await.unwrap();
    assert!(
        detail["pull_request"]["body"]
            .as_str()
            .unwrap()
            .contains("PULL_DETAIL_SENTINEL")
    );

    let files = service.list_pull_files(4, 1, 20, false).await.unwrap();
    assert_eq!(files["items"].as_array().unwrap().len(), 2);
    assert!(files["items"][0].get("patch").is_none());

    let diff = service
        .get_pull_diff(4, Some("src/details.rs"))
        .await
        .unwrap();
    assert!(
        diff["diff"]
            .as_str()
            .unwrap()
            .contains("PULL_PATCH_SENTINEL")
    );
    assert_eq!(diff["incomplete"], false);

    let reviews = service.get_review_comments(4, 1).await.unwrap();
    assert_eq!(reviews["returned_count"], 1);
    assert_eq!(reviews["has_more"], true);
    assert!(
        reviews["comments"][0]["body"]
            .as_str()
            .unwrap()
            .contains("REVIEW_ONLY_SENTINEL")
    );

    let checks = service.get_check_runs(4).await.unwrap();
    assert_eq!(checks["items"][1]["conclusion"], "failure");

    let missing = service.get_pull_request(1, true).await.unwrap_err();
    assert_eq!(missing.code, "not_found");
    let bad_path = service
        .get_pull_diff(4, Some("../secret"))
        .await
        .unwrap_err();
    assert_eq!(bad_path.code, "invalid_arguments");
}

#[tokio::test]
async fn commits_list_subject_and_open_files_on_request() {
    let service = demo();
    let list = service.list_commits(1, 20, true).await.unwrap();
    assert_eq!(list["items"][0]["subject"], "Add an issue details command");
    let sha = list["items"][0]["sha"].as_str().unwrap();
    let detail = service.get_commit(sha, false).await.unwrap();
    assert_eq!(detail["files"][0]["filename"], "src/details.rs");
    assert!(detail["files"][0].get("patch").is_none());
    let patched = service.get_commit(sha, true).await.unwrap();
    assert!(
        patched["files"][0]["patch"]
            .as_str()
            .unwrap()
            .contains("PULL_PATCH_SENTINEL")
    );
    assert_eq!(
        service
            .get_commit("not-a-sha", false)
            .await
            .unwrap_err()
            .code,
        "invalid_arguments"
    );
    let _ = json!({});
}
