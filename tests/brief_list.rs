use serde_json::json;
use toolpack::github::GithubService;

fn service() -> GithubService {
    GithubService::fixture_bytes(
        "demo/toolpack",
        include_bytes!("../examples/github-demo.json"),
    )
    .unwrap()
}

#[tokio::test]
async fn brief_is_opt_in_and_checks_each_row_and_page_field() {
    let service = service();
    let default = service.list_issues(1, 5, "all").await.unwrap();
    let explicit = service
        .list_issues_with_view(1, 5, "all", false)
        .await
        .unwrap();
    assert_eq!(default, explicit);
    assert!(default["items"][0].get("labels").is_some());
    let brief = service
        .list_issues_with_view(1, 5, "all", true)
        .await
        .unwrap();
    assert_eq!(brief["checked_values"], 9 + 5 * 5);
    assert_eq!(brief["items"][3]["kind"], "pull_request");
    assert_eq!(brief["next_page"], 2);
    let mut expected = default;
    expected["checked_values"] = json!(34);
    for item in expected["items"].as_array_mut().unwrap() {
        item.as_object_mut().unwrap().retain(|field, _| {
            matches!(
                field.as_str(),
                "number" | "title" | "state" | "html_url" | "kind"
            )
        });
    }
    assert_eq!(brief, expected);
}

#[tokio::test]
async fn brief_keeps_filters_and_end_of_list_metadata() {
    let service = service();
    let mut numbers = vec![];
    for p in 1..=3 {
        let response = service
            .list_issues_with_view(p, 3, "open", true)
            .await
            .unwrap();
        for row in response["items"].as_array().unwrap() {
            assert_eq!(row["state"], "open");
            numbers.push(row["number"].as_u64().unwrap());
        }
        assert_eq!(response["has_more"], p < 3);
    }
    assert_eq!(numbers, [1, 2, 4, 5, 6, 8, 9, 12]);
    let empty = service
        .list_issues_with_view(4, 3, "open", true)
        .await
        .unwrap();
    assert_eq!(empty["items"], json!([]));
    assert_eq!(empty["checked_values"], 10);
    assert!(empty["next_page"].is_null());
    assert_eq!(empty["page_limit_reached"], false);
}
