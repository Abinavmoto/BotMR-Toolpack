//! Repository-scoped issue search. The query cannot select another repository.

use super::{
    GithubError, GithubService, IssueListQuery, Pagination, Source, checked_list, fetch_json,
    invalid_response,
};
use serde_json::{Value, json};

pub const MAX_SEARCH_QUERY_BYTES: usize = 256;

impl GithubService {
    pub async fn search_issues(
        &self,
        query: &str,
        page: u32,
        per_page: u32,
        brief: bool,
    ) -> Result<Value, GithubError> {
        validate_search_query(query)?;
        let list = IssueListQuery {
            page,
            per_page,
            state: "all".into(),
            brief,
            ..IssueListQuery::default()
        };
        list.validate()?;
        let (rows, total_count, incomplete, pagination) = match &self.source {
            Source::Fixture { issues, .. } => {
                let needle = query.to_ascii_lowercase();
                let matched: Vec<_> = issues
                    .iter()
                    .filter(|issue| fixture_matches(issue, &needle))
                    .cloned()
                    .collect();
                let start = ((page - 1) * per_page) as usize;
                let rows: Vec<_> = matched
                    .iter()
                    .skip(start)
                    .take(per_page as usize)
                    .cloned()
                    .collect();
                let has_more = start + rows.len() < matched.len();
                (
                    rows,
                    matched.len() as u64,
                    false,
                    Pagination {
                        next_page: has_more.then_some(page + 1),
                        source: "fixture",
                    },
                )
            }
            Source::Live(client) => {
                let scoped = format!("repo:{} {query}", self.repository.full_name);
                let request = client.get("https://api.github.com/search/issues").query(&[
                    ("q", scoped),
                    ("page", page.to_string()),
                    ("per_page", per_page.to_string()),
                ]);
                let (body, _headers) = fetch_json(request).await?;
                let total_count = body["total_count"].as_u64().ok_or_else(invalid_response)?;
                let incomplete = body["incomplete_results"]
                    .as_bool()
                    .ok_or_else(invalid_response)?;
                let rows = body["items"]
                    .as_array()
                    .ok_or_else(invalid_response)?
                    .clone();
                if rows.len() > per_page as usize {
                    return Err(invalid_response());
                }
                let fetched = ((page - 1) as u64) * (per_page as u64) + rows.len() as u64;
                let has_more = fetched < total_count && rows.len() == per_page as usize;
                (
                    rows,
                    total_count,
                    incomplete,
                    Pagination {
                        next_page: has_more.then_some(page + 1),
                        source: "search_total",
                    },
                )
            }
        };
        let mut result = checked_list(
            &self.repository,
            rows,
            page,
            per_page,
            "all",
            pagination,
            brief,
        )?;
        let object = result.as_object_mut().ok_or_else(invalid_response)?;
        object.insert("query".into(), json!(query));
        object.insert("total_count".into(), json!(total_count));
        object.insert("incomplete_results".into(), json!(incomplete));
        Ok(result)
    }
}

fn validate_search_query(query: &str) -> Result<(), GithubError> {
    let trimmed = query.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_SEARCH_QUERY_BYTES
        || trimmed.bytes().any(|byte| byte.is_ascii_control())
    {
        return Err(GithubError::new(
            "invalid_arguments",
            "query must be 1 to 256 bytes of GitHub search text.",
        ));
    }
    let lowered = trimmed.to_ascii_lowercase();
    for banned in ["repo:", "org:", "user:", "owner:"] {
        if lowered.contains(banned) {
            return Err(GithubError::new(
                "invalid_arguments",
                "query cannot change the configured repository.",
            ));
        }
    }
    Ok(())
}

fn fixture_matches(issue: &Value, needle: &str) -> bool {
    let title = issue["title"].as_str().unwrap_or("").to_ascii_lowercase();
    let body = issue["body"].as_str().unwrap_or("").to_ascii_lowercase();
    title.contains(needle) || body.contains(needle)
}
