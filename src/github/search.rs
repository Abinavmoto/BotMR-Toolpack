//! Repository-scoped issue search. The query cannot select another repository.

use super::{
    GithubError, GithubService, IssueListQuery, Pagination, Source, checked_list, fetch_json,
    invalid_response,
};
use serde_json::{Value, json};

pub const MAX_SEARCH_QUERY_BYTES: usize = 256;
pub const MAX_SEARCH_RESULTS: u64 = 1_000;

impl GithubService {
    pub async fn search_issues(
        &self,
        query: &str,
        page: u32,
        per_page: u32,
        brief: bool,
    ) -> Result<Value, GithubError> {
        self.search_issues_view(query, page, per_page, Some(brief))
            .await
    }

    pub async fn search_issues_view(
        &self,
        query: &str,
        page: u32,
        per_page: u32,
        brief: Option<bool>,
    ) -> Result<Value, GithubError> {
        validate_search_query(query)?;
        let list = IssueListQuery {
            page,
            per_page,
            state: "all".into(),
            brief: brief.unwrap_or(false),
            ..IssueListQuery::default()
        };
        list.validate()?;
        let start = u64::from(page.saturating_sub(1)) * u64::from(per_page);
        if start >= MAX_SEARCH_RESULTS {
            return Err(GithubError::new(
                "invalid_arguments",
                "GitHub search returns at most 1,000 results. Narrow the query.",
            ));
        }
        let (rows, total_count, incomplete, pagination) = match &self.source {
            Source::Fixture { issues, .. } => {
                let needle = query.to_ascii_lowercase();
                let matched: Vec<_> = issues
                    .iter()
                    .filter(|issue| fixture_matches(issue, &needle))
                    .cloned()
                    .collect();
                let accessible = matched.len().min(MAX_SEARCH_RESULTS as usize);
                let start = start as usize;
                let rows: Vec<_> = matched
                    .iter()
                    .take(accessible)
                    .skip(start)
                    .take(per_page as usize)
                    .cloned()
                    .collect();
                let fetched = start + rows.len();
                let has_more = fetched < accessible && rows.len() == per_page as usize;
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
                let fetched = start + rows.len() as u64;
                let accessible = total_count.min(MAX_SEARCH_RESULTS);
                let has_more = fetched < accessible && rows.len() == per_page as usize;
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
        let search_limit_reached = total_count > MAX_SEARCH_RESULTS;
        let finish = |brief_view: bool, rows: Vec<Value>, pagination: Pagination| {
            let mut result = checked_list(
                &self.repository,
                rows,
                page,
                per_page,
                "all",
                pagination,
                brief_view,
            )?;
            let object = result.as_object_mut().ok_or_else(invalid_response)?;
            object.insert("query".into(), json!(query));
            object.insert("total_count".into(), json!(total_count));
            object.insert("incomplete_results".into(), json!(incomplete));
            object.insert("search_limit_reached".into(), json!(search_limit_reached));
            Ok(result)
        };
        match brief {
            Some(brief_view) => finish(brief_view, rows, pagination),
            None => {
                let labeled = finish(false, rows.clone(), pagination.clone())?;
                if !crate::select::list_exceeds_auto_threshold(&labeled) {
                    return Ok(labeled);
                }
                let brief = finish(true, rows, pagination)?;
                Ok(crate::select::prefer_brief(labeled, brief))
            }
        }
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
