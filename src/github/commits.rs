//! Compact commit history for the configured repository.

use super::{
    GithubError, GithubService, MAX_PAGE, MAX_PER_PAGE, Pagination, Source, fetch_json,
    invalid_response, parse_collection_pagination,
};
use serde_json::{Value, json};

pub const MAX_COMMIT_FILES: usize = 100;

impl GithubService {
    pub async fn list_commits(
        &self,
        page: u32,
        per_page: u32,
        brief: bool,
    ) -> Result<Value, GithubError> {
        self.list_commits_view(page, per_page, Some(brief)).await
    }

    pub async fn list_commits_view(
        &self,
        page: u32,
        per_page: u32,
        brief: Option<bool>,
    ) -> Result<Value, GithubError> {
        if !(1..=MAX_PAGE).contains(&page) || !(1..=MAX_PER_PAGE).contains(&per_page) {
            return Err(GithubError::new(
                "invalid_arguments",
                "Use page 1..100 and per_page 1..100.",
            ));
        }
        let (rows, pagination) = match &self.source {
            Source::Fixture { commits, .. } => {
                let start = ((page - 1) * per_page) as usize;
                let rows: Vec<_> = commits
                    .iter()
                    .skip(start)
                    .take(per_page as usize)
                    .cloned()
                    .collect();
                let has_more = start + rows.len() < commits.len();
                (
                    rows,
                    Pagination {
                        next_page: has_more.then_some(page + 1),
                        source: "fixture",
                    },
                )
            }
            Source::Live(client) => {
                let request = client.get(self.repository.api_url("/commits")).query(&[
                    ("page", page.to_string()),
                    ("per_page", per_page.to_string()),
                ]);
                let (body, headers) = fetch_json(request).await?;
                let rows = body.as_array().ok_or_else(invalid_response)?.clone();
                if rows.len() > per_page as usize {
                    return Err(invalid_response());
                }
                let pagination = parse_collection_pagination(
                    &headers,
                    &self.repository,
                    "/commits",
                    page,
                    per_page,
                    "all",
                    rows.len(),
                )?;
                (rows, pagination)
            }
        };
        let finish = |brief_view: bool, rows: &[Value], pagination: &Pagination| {
            let mut items = Vec::new();
            for row in rows {
                items.push(compact_commit(row, brief_view)?);
            }
            Ok(json!({
                "repository": self.repository.full_name,
                "page": page,
                "per_page": per_page,
                "next_page": pagination.next_page,
                "has_more": pagination.next_page.is_some(),
                "pagination_source": pagination.source,
                "items": items,
            }))
        };
        match brief {
            Some(brief_view) => finish(brief_view, &rows, &pagination),
            None => {
                let labeled = finish(false, &rows, &pagination)?;
                if !crate::select::list_exceeds_auto_threshold(&labeled) {
                    return Ok(labeled);
                }
                let brief = finish(true, &rows, &pagination)?;
                Ok(crate::select::prefer_brief(labeled, brief))
            }
        }
    }

    pub async fn get_commit(&self, sha: &str, include_patch: bool) -> Result<Value, GithubError> {
        validate_sha(sha)?;
        let commit = match &self.source {
            Source::Fixture {
                commits,
                commit_details,
                ..
            } => {
                if let Some(detail) = commit_details.get(sha) {
                    detail.clone()
                } else {
                    commits
                        .iter()
                        .find(|row| row["sha"].as_str() == Some(sha))
                        .cloned()
                        .ok_or_else(|| {
                            GithubError::new(
                                "not_found",
                                "The requested commit was not found or is not accessible.",
                            )
                        })?
                }
            }
            Source::Live(client) => {
                fetch_json(client.get(self.repository.api_url(&format!("/commits/{sha}"))))
                    .await?
                    .0
            }
        };
        let mut files = Vec::new();
        if let Some(rows) = commit.get("files").and_then(Value::as_array) {
            for row in rows.iter().take(MAX_COMMIT_FILES) {
                let mut item = json!({
                    "filename": row["filename"],
                    "status": row["status"],
                    "additions": row["additions"],
                    "deletions": row["deletions"],
                });
                if include_patch {
                    item["patch"] = row.get("patch").cloned().unwrap_or(Value::Null);
                }
                files.push(item);
            }
        }
        let file_count = commit
            .get("files")
            .and_then(Value::as_array)
            .map(|rows| rows.len())
            .unwrap_or(0);
        Ok(json!({
            "repository": self.repository.full_name,
            "sha": commit["sha"],
            "html_url": commit["html_url"],
            "message": commit["commit"]["message"],
            "author": commit["commit"]["author"]["name"],
            "date": commit["commit"]["author"]["date"],
            "files": files,
            "files_incomplete": file_count > files.len(),
            "patches_included": include_patch,
        }))
    }
}

fn compact_commit(row: &Value, brief: bool) -> Result<Value, GithubError> {
    let sha = row["sha"].as_str().ok_or_else(invalid_response)?;
    validate_sha(sha).map_err(|_| invalid_response())?;
    let message = row["commit"]["message"]
        .as_str()
        .ok_or_else(invalid_response)?;
    let subject = message.lines().next().unwrap_or(message);
    if brief {
        return Ok(json!({
            "sha": sha,
            "subject": subject,
            "html_url": row["html_url"],
        }));
    }
    Ok(json!({
        "sha": sha,
        "subject": subject,
        "html_url": row["html_url"],
        "author": row["commit"]["author"]["name"],
        "date": row["commit"]["author"]["date"],
    }))
}

fn validate_sha(sha: &str) -> Result<(), GithubError> {
    if (7..=40).contains(&sha.len()) && sha.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(GithubError::new(
            "invalid_arguments",
            "sha must be a 7 to 40 character hexadecimal commit id.",
        ))
    }
}
