//! Smart response selection keeps small labeled lists and can choose a smaller brief list.

use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use toolpack::github::{GithubService, IssueListQuery};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct FixtureFile(PathBuf);

impl FixtureFile {
    fn new(issues: Vec<serde_json::Value>) -> Self {
        let serial = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "toolpack-select-fixture-{}-{serial}.json",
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

fn issue(number: u64, label: &str) -> serde_json::Value {
    json!({
        "id": 1000 + number,
        "number": number,
        "title": format!("Issue {number} with a descriptive title"),
        "state": "open",
        "html_url": format!("https://github.com/demo/toolpack/issues/{number}"),
        "labels": [{"id": 41, "name": label, "description": "A reproducible defect", "color": "ff0000"}],
        "assignees": [{"id": 77, "login": "synthetic-maintainer"}],
        "comments": 3,
        "created_at": "2026-12-01T00:00:00Z",
        "updated_at": "2026-12-14T09:00:00Z",
        "body": format!("PRIVATE_DETAIL_SENTINEL for issue {number}"),
        "user": {"id": 88, "login": "synthetic-reporter"},
    })
}

#[tokio::test]
async fn omitted_brief_keeps_labels_on_a_small_page_and_can_select_brief_when_large() {
    let small = FixtureFile::new((1..=3).map(|number| issue(number, "bug")).collect());
    let labeled = small
        .service()
        .list_issues_query(&IssueListQuery {
            per_page: 20,
            state: "all".into(),
            auto_brief: true,
            ..IssueListQuery::default()
        })
        .await
        .unwrap();
    assert!(labeled["items"][0].get("labels").is_some());
    assert!(labeled.get("auto_selected").is_none());

    let long_label = "needs-triage-".to_string() + &"context-".repeat(8);
    let large = FixtureFile::new((1..=24).map(|number| issue(number, &long_label)).collect());
    let service = large.service();
    let selected = service
        .list_issues_query(&IssueListQuery {
            per_page: 24,
            state: "all".into(),
            auto_brief: true,
            ..IssueListQuery::default()
        })
        .await
        .unwrap();
    let explicit = service
        .list_issues_query(&IssueListQuery {
            per_page: 24,
            state: "all".into(),
            brief: false,
            auto_brief: false,
            ..IssueListQuery::default()
        })
        .await
        .unwrap();
    assert!(explicit["items"][0].get("labels").is_some());
    assert!(
        explicit.to_string().len() > selected.to_string().len()
            || selected.get("auto_selected").is_none(),
        "explicit brief=false must keep the labeled rows"
    );
    if selected["auto_selected"] == true {
        assert_eq!(selected["view"], "brief");
        assert!(selected["items"][0].get("labels").is_none());
        assert!(selected["items"][0].get("title").is_some());
        assert!(!selected.to_string().contains("PRIVATE_DETAIL_SENTINEL"));
        let selected_tokens = toolpack::select::tokens(&selected.to_string()).unwrap();
        let labeled_tokens = toolpack::select::tokens(&explicit.to_string()).unwrap();
        assert!(selected_tokens < labeled_tokens);
        assert!(labeled_tokens > toolpack::select::AUTO_BRIEF_AFTER_TOKENS);
    } else {
        panic!(
            "large labeled fixture stayed labeled at {} tokens",
            toolpack::select::tokens(&explicit.to_string()).unwrap()
        );
    }
}
