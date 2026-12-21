//! Compact pull-request reads for the configured repository.

use super::{
    GithubError, GithubService, MAX_LIST_BYTES, MAX_LIST_TOKENS, MAX_PAGE, MAX_PER_PAGE,
    Pagination, Source,
    comments::{check_page, tail_pages},
    fetch_json, invalid_response, parse_collection_pagination, trusted_url, valid_timestamp,
};
use reqwest::Url;
use serde_json::{Value, json};

pub const MAX_PULL_FILES: u32 = 100;
pub const MAX_DIFF_BYTES: usize = 64 * 1024;
pub const MAX_DIFF_TOKENS: usize = 12_000;
const MAX_REVIEW_COMMENTS: u32 = 10;
const MAX_REVIEW_BODY_BYTES: usize = 2_000;
const MAX_PULL_FILE_PAGES: u32 = 30;
const GITHUB_PULL_FILE_LIMIT: u64 = 3_000;

impl GithubService {
    pub async fn list_pull_requests(
        &self,
        page: u32,
        per_page: u32,
        state: &str,
        brief: bool,
    ) -> Result<Value, GithubError> {
        self.list_pull_requests_view(page, per_page, state, Some(brief))
            .await
    }

    pub async fn list_pull_requests_view(
        &self,
        page: u32,
        per_page: u32,
        state: &str,
        brief: Option<bool>,
    ) -> Result<Value, GithubError> {
        validate_page(page, per_page, state)?;
        let (rows, pagination) = match &self.source {
            Source::Fixture { pulls, issues, .. } => {
                let source = fixture_pulls(pulls, issues, &self.repository)?;
                let filtered: Vec<_> = source
                    .into_iter()
                    .filter(|pull| state == "all" || pull["state"].as_str() == Some(state))
                    .collect();
                page_rows(filtered, page, per_page)
            }
            Source::Live(client) => {
                let request = client.get(self.repository.api_url("/pulls")).query(&[
                    ("page", page.to_string()),
                    ("per_page", per_page.to_string()),
                    ("state", state.to_owned()),
                    ("sort", "created".to_owned()),
                    ("direction", "desc".to_owned()),
                ]);
                live_page(request, &self.repository, "/pulls", page, per_page, state).await?
            }
        };
        match brief {
            Some(brief_view) => compact_pull_list(
                &self.repository,
                rows,
                page,
                per_page,
                state,
                pagination,
                brief_view,
            ),
            None => {
                let labeled = compact_pull_list(
                    &self.repository,
                    rows.clone(),
                    page,
                    per_page,
                    state,
                    pagination.clone(),
                    false,
                )?;
                if !crate::select::list_exceeds_auto_threshold(&labeled) {
                    return Ok(labeled);
                }
                let brief = compact_pull_list(
                    &self.repository,
                    rows,
                    page,
                    per_page,
                    state,
                    pagination,
                    true,
                )?;
                Ok(crate::select::prefer_brief(labeled, brief))
            }
        }
    }

    pub async fn get_pull_request(&self, number: u64, brief: bool) -> Result<Value, GithubError> {
        let pull = self.load_pull(number).await?;
        let view = if brief {
            compact_pull(&pull, true)?
        } else {
            pull
        };
        bound_detail(json!({
            "repository": self.repository.full_name,
            "number": number,
            "pull_request": view,
            "view": if brief { "brief" } else { "full" },
        }))
    }

    pub async fn list_pull_files(
        &self,
        number: u64,
        page: u32,
        per_page: u32,
        include_patch: bool,
    ) -> Result<Value, GithubError> {
        if number == 0
            || !(1..=MAX_PAGE).contains(&page)
            || !(1..=MAX_PULL_FILES).contains(&per_page)
        {
            return Err(GithubError::new(
                "invalid_arguments",
                "Use a positive pull request number, page 1..100, and per_page 1..100.",
            ));
        }
        self.load_pull(number).await?;
        let (rows, pagination) = match &self.source {
            Source::Fixture { pull_files, .. } => {
                let files = fixture_map_array(pull_files, number)?;
                page_rows(files, page, per_page)
            }
            Source::Live(client) => {
                let request = client
                    .get(self.repository.api_url(&format!("/pulls/{number}/files")))
                    .query(&[
                        ("page", page.to_string()),
                        ("per_page", per_page.to_string()),
                    ]);
                let path = format!("/pulls/{number}/files");
                live_page(request, &self.repository, &path, page, per_page, "all").await?
            }
        };
        let mut items = Vec::new();
        for row in rows {
            items.push(compact_file(&row, include_patch)?);
        }
        bound_list(json!({
            "repository": self.repository.full_name,
            "number": number,
            "page": page,
            "per_page": per_page,
            "next_page": pagination.next_page,
            "has_more": pagination.next_page.is_some(),
            "pagination_source": pagination.source,
            "patches_included": include_patch,
            "items": items,
        }))
    }

    pub async fn get_pull_diff(
        &self,
        number: u64,
        path: Option<&str>,
    ) -> Result<Value, GithubError> {
        if number == 0 {
            return Err(GithubError::new(
                "invalid_arguments",
                "Pull request number must be a positive integer.",
            ));
        }
        if let Some(path) = path {
            validate_repo_path(path)?;
        }
        let coverage = self.all_pull_files(number).await?;
        let mut selected = Vec::new();
        for file in &coverage.files {
            let filename = file["filename"].as_str().ok_or_else(invalid_response)?;
            if path.is_none_or(|wanted| wanted == filename) {
                selected.push(file);
            }
        }
        if path.is_some() && selected.is_empty() {
            if coverage.incomplete {
                return Err(GithubError::new(
                    "incomplete_coverage",
                    "The pull request file list was incomplete, so the requested path could not be confirmed.",
                ));
            }
            return Err(GithubError::new(
                "not_found",
                "The requested pull request file was not found.",
            ));
        }
        let mut diff = String::new();
        let mut omitted_files = 0_u64;
        let mut truncated = false;
        for file in &selected {
            let filename = file["filename"].as_str().ok_or_else(invalid_response)?;
            let patch = file.get("patch").and_then(Value::as_str);
            let chunk = match patch {
                Some(patch) => format!("diff -- {filename}\n{patch}\n"),
                None => format!("diff -- {filename}\n[no patch]\n"),
            };
            if diff.len() + chunk.len() > MAX_DIFF_BYTES {
                truncated = true;
                omitted_files += 1;
                continue;
            }
            diff.push_str(&chunk);
        }
        fit_pull_diff(json!({
            "repository": self.repository.full_name,
            "number": number,
            "path": path,
            "files": selected.len(),
            "files_fetched": coverage.files.len(),
            "changed_files": coverage.changed_files,
            "omitted_files": omitted_files,
            "truncated": truncated,
            "incomplete": truncated || omitted_files > 0 || coverage.incomplete,
            "diff": diff,
        }))
    }

    pub async fn get_review_comments(&self, number: u64, limit: u32) -> Result<Value, GithubError> {
        if number == 0 || !(1..=MAX_REVIEW_COMMENTS).contains(&limit) {
            return Err(GithubError::new(
                "invalid_arguments",
                "Use a positive pull request number and a limit from 1 to 10.",
            ));
        }
        let pull = self.load_pull(number).await?;
        let mut rows = match &self.source {
            Source::Fixture {
                review_comments, ..
            } => fixture_map_array(review_comments, number)?,
            Source::Live(client) => {
                let count = pull["review_comments"]
                    .as_u64()
                    .ok_or_else(invalid_response)?;
                let mut rows = Vec::new();
                if count > 0 {
                    let url = self
                        .repository
                        .api_url(&format!("/pulls/{number}/comments"));
                    for page in tail_pages(count, limit) {
                        let request = client
                            .get(&url)
                            .query(&[("page", page), ("per_page", u64::from(limit))]);
                        let (body, headers) = fetch_json(request).await?;
                        let Value::Array(batch) = body else {
                            return Err(invalid_response());
                        };
                        check_page(&headers, batch.len(), count, page, limit)?;
                        rows.extend(batch);
                    }
                }
                rows
            }
        };
        rows.sort_by_key(|row| row["id"].as_u64().unwrap_or(0));
        let total = match &self.source {
            Source::Live(_) => pull["review_comments"]
                .as_u64()
                .ok_or_else(invalid_response)? as usize,
            Source::Fixture { .. } => rows.len(),
        };
        let start = rows.len().saturating_sub(limit as usize);
        let newest = &rows[start..];
        let mut comments = Vec::new();
        let mut truncated = false;
        for row in newest.iter().rev() {
            let (body, clipped) = clip_body(row["body"].as_str().unwrap_or(""));
            truncated |= clipped;
            comments.push(json!({
                "id": row["id"],
                "path": row["path"],
                "line": row.get("line").cloned().unwrap_or(Value::Null),
                "user": { "login": row["user"]["login"] },
                "body": body,
                "body_truncated": clipped,
                "html_url": row["html_url"],
                "created_at": row["created_at"],
            }));
        }
        let has_more = total > comments.len();
        bound_list(json!({
            "repository": self.repository.full_name,
            "number": number,
            "total_comments": total,
            "returned_count": comments.len(),
            "has_more": has_more,
            "truncated": truncated,
            "incomplete": has_more || truncated,
            "comments": comments,
        }))
    }

    pub(super) async fn load_pull(&self, number: u64) -> Result<Value, GithubError> {
        if number == 0 {
            return Err(GithubError::new(
                "invalid_arguments",
                "Pull request number must be a positive integer.",
            ));
        }
        let pull = match &self.source {
            Source::Fixture { pulls, issues, .. } => {
                fixture_pulls(pulls, issues, &self.repository)?
                    .into_iter()
                    .find(|pull| pull["number"].as_u64() == Some(number))
                    .ok_or_else(|| {
                        GithubError::new(
                            "not_found",
                            "The requested pull request was not found or is not accessible.",
                        )
                    })?
            }
            Source::Live(client) => {
                fetch_json(client.get(self.repository.api_url(&format!("/pulls/{number}"))))
                    .await?
                    .0
            }
        };
        validate_pull(&pull, &self.repository, Some(number), true)?;
        Ok(pull)
    }

    async fn all_pull_files(&self, number: u64) -> Result<PullFileCoverage, GithubError> {
        let pull = self.load_pull(number).await?;
        let changed_files = pull["changed_files"].as_u64();
        match &self.source {
            Source::Fixture { pull_files, .. } => Ok(PullFileCoverage {
                files: fixture_map_array(pull_files, number)?,
                changed_files,
                incomplete: false,
            }),
            Source::Live(client) => {
                let mut files = Vec::new();
                let mut incomplete =
                    changed_files.is_some_and(|count| count > GITHUB_PULL_FILE_LIMIT);
                for page in 1..=MAX_PULL_FILE_PAGES {
                    let request = client
                        .get(self.repository.api_url(&format!("/pulls/{number}/files")))
                        .query(&[("page", page.to_string()), ("per_page", "100".to_owned())]);
                    let (body, headers) = fetch_json(request).await?;
                    let batch = body.as_array().ok_or_else(invalid_response)?.clone();
                    let pagination = parse_collection_pagination(
                        &headers,
                        &self.repository,
                        &format!("/pulls/{number}/files"),
                        page,
                        100,
                        "all",
                        batch.len(),
                    )?;
                    files.extend(batch);
                    if pagination.next_page.is_none() {
                        break;
                    }
                    if page == MAX_PULL_FILE_PAGES {
                        incomplete = true;
                    }
                }
                if changed_files.is_some_and(|count| count > files.len() as u64) {
                    incomplete = true;
                }
                Ok(PullFileCoverage {
                    files,
                    changed_files,
                    incomplete,
                })
            }
        }
    }
}

struct PullFileCoverage {
    files: Vec<Value>,
    changed_files: Option<u64>,
    incomplete: bool,
}

pub(super) fn validate_pull(
    pull: &Value,
    repository: &super::Repository,
    expected_number: Option<u64>,
    require_body: bool,
) -> Result<(), GithubError> {
    let number = pull["number"].as_u64().ok_or_else(invalid_response)?;
    if number == 0 || expected_number.is_some_and(|expected| expected != number) {
        return Err(invalid_response());
    }
    if !pull["title"].is_string()
        || !matches!(pull["state"].as_str(), Some("open" | "closed"))
        || (pull.get("draft").is_some() && pull["draft"].as_bool().is_none())
    {
        return Err(invalid_response());
    }
    for field in ["created_at", "updated_at"] {
        let text = pull[field].as_str().ok_or_else(invalid_response)?;
        if !valid_timestamp(text) {
            return Err(invalid_response());
        }
    }
    let html_url = pull["html_url"].as_str().ok_or_else(invalid_response)?;
    let url = Url::parse(html_url).map_err(|_| invalid_response())?;
    let expected = format!("/{}/{}/pull/{number}", repository.owner, repository.name);
    if !trusted_url(&url, "github.com") || !url.path().eq_ignore_ascii_case(&expected) {
        return Err(invalid_response());
    }
    let sha = pull["head"]["sha"].as_str().ok_or_else(invalid_response)?;
    if !valid_sha(sha)
        || pull["head"]["ref"].as_str().is_none()
        || pull["base"]["ref"].as_str().is_none()
    {
        return Err(invalid_response());
    }
    if require_body {
        match pull.get("body") {
            Some(Value::String(_) | Value::Null) | None => {}
            _ => return Err(invalid_response()),
        }
    }
    Ok(())
}

fn fixture_pulls(
    pulls: &[Value],
    issues: &[Value],
    repository: &super::Repository,
) -> Result<Vec<Value>, GithubError> {
    if !pulls.is_empty() {
        return Ok(pulls.to_vec());
    }
    let mut derived = Vec::new();
    for issue in issues {
        if issue.get("pull_request").is_none() {
            continue;
        }
        derived.push(json!({
            "number": issue["number"],
            "title": issue["title"],
            "state": issue["state"],
            "html_url": issue["pull_request"]["html_url"],
            "draft": false,
            "user": { "login": issue["user"]["login"] },
            "base": { "ref": "main" },
            "head": { "ref": "fixture", "sha": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" },
            "labels": issue["labels"],
            "assignees": issue["assignees"],
            "created_at": issue["created_at"],
            "updated_at": issue["updated_at"],
            "body": issue["body"],
            "comments": issue["comments"],
        }));
        validate_pull(derived.last().unwrap(), repository, None, true)?;
    }
    Ok(derived)
}

fn fixture_map_array(
    map: &serde_json::Map<String, Value>,
    number: u64,
) -> Result<Vec<Value>, GithubError> {
    match map.get(&number.to_string()) {
        None => Ok(Vec::new()),
        Some(value) => value.as_array().cloned().ok_or_else(invalid_response),
    }
}

fn compact_pull_list(
    repository: &super::Repository,
    rows: Vec<Value>,
    page: u32,
    per_page: u32,
    state: &str,
    pagination: Pagination,
    brief: bool,
) -> Result<Value, GithubError> {
    let mut items = Vec::new();
    for row in rows {
        validate_pull(&row, repository, None, false)?;
        if state != "all" && row["state"].as_str() != Some(state) {
            return Err(invalid_response());
        }
        let mut item = compact_pull(&row, brief)?;
        if let Some(object) = item.as_object_mut() {
            object.remove("body");
        }
        items.push(item);
    }
    bound_list(json!({
        "repository": repository.full_name,
        "page": page,
        "per_page": per_page,
        "state": state,
        "next_page": pagination.next_page,
        "has_more": pagination.next_page.is_some(),
        "pagination_source": pagination.source,
        "items": items,
    }))
}

fn compact_pull(pull: &Value, brief: bool) -> Result<Value, GithubError> {
    if brief {
        return Ok(json!({
            "number": pull["number"],
            "title": pull["title"],
            "state": pull["state"],
            "html_url": pull["html_url"],
            "draft": pull["draft"].as_bool().unwrap_or(false),
        }));
    }
    Ok(json!({
        "number": pull["number"],
        "title": pull["title"],
        "state": pull["state"],
        "html_url": pull["html_url"],
        "draft": pull["draft"].as_bool().unwrap_or(false),
        "user": { "login": pull["user"]["login"] },
        "base": { "ref": pull["base"]["ref"] },
        "head": { "ref": pull["head"]["ref"], "sha": pull["head"]["sha"] },
        "created_at": pull["created_at"],
        "updated_at": pull["updated_at"],
        "body": pull.get("body").cloned().unwrap_or(Value::Null),
    }))
}

fn compact_file(row: &Value, include_patch: bool) -> Result<Value, GithubError> {
    let filename = row["filename"].as_str().ok_or_else(invalid_response)?;
    validate_repo_path(filename).map_err(|_| invalid_response())?;
    let mut item = json!({
        "filename": filename,
        "status": row["status"],
        "additions": row["additions"],
        "deletions": row["deletions"],
        "changes": row["changes"],
    });
    if include_patch {
        item["patch"] = row.get("patch").cloned().unwrap_or(Value::Null);
    }
    Ok(item)
}

fn page_rows(rows: Vec<Value>, page: u32, per_page: u32) -> (Vec<Value>, Pagination) {
    let start = ((page - 1) * per_page) as usize;
    let page_rows: Vec<_> = rows
        .iter()
        .skip(start)
        .take(per_page as usize)
        .cloned()
        .collect();
    let has_more = start + page_rows.len() < rows.len();
    (
        page_rows,
        Pagination {
            next_page: has_more.then_some(page + 1),
            source: "fixture",
        },
    )
}

async fn live_page(
    request: reqwest::RequestBuilder,
    repository: &super::Repository,
    path: &str,
    page: u32,
    per_page: u32,
    state: &str,
) -> Result<(Vec<Value>, Pagination), GithubError> {
    let (body, headers) = fetch_json(request).await?;
    let rows = body.as_array().ok_or_else(invalid_response)?.clone();
    if rows.len() > per_page as usize {
        return Err(invalid_response());
    }
    let pagination = parse_collection_pagination(
        &headers,
        repository,
        path,
        page,
        per_page,
        state,
        rows.len(),
    )?;
    Ok((rows, pagination))
}

fn validate_page(page: u32, per_page: u32, state: &str) -> Result<(), GithubError> {
    if !(1..=MAX_PAGE).contains(&page)
        || !(1..=MAX_PER_PAGE).contains(&per_page)
        || !matches!(state, "open" | "closed" | "all")
    {
        return Err(GithubError::new(
            "invalid_arguments",
            "Use page 1..100, per_page 1..100, and state open, closed, or all.",
        ));
    }
    Ok(())
}

fn validate_repo_path(path: &str) -> Result<(), GithubError> {
    if path.is_empty()
        || path.len() > 512
        || path.starts_with('/')
        || path.contains('\\')
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        || path.bytes().any(|byte| byte.is_ascii_control())
    {
        return Err(GithubError::new(
            "invalid_arguments",
            "path must be a relative repository file path.",
        ));
    }
    Ok(())
}

fn valid_sha(sha: &str) -> bool {
    (7..=40).contains(&sha.len()) && sha.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn clip_body(body: &str) -> (String, bool) {
    if body.len() <= MAX_REVIEW_BODY_BYTES {
        return (body.to_owned(), false);
    }
    (clip_utf8(body, MAX_REVIEW_BODY_BYTES), true)
}

fn clip_utf8(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

fn bound_list(value: Value) -> Result<Value, GithubError> {
    let encoded = serde_json::to_string(&value).map_err(|_| invalid_response())?;
    if encoded.len() > MAX_LIST_BYTES
        || crate::report::measure(&encoded, "o200k_base")
            .map_err(|_| invalid_response())?
            .tokens
            > MAX_LIST_TOKENS
    {
        return Err(GithubError::new(
            "list_output_too_large",
            "The pull request list exceeds its output limit. Reduce per_page. No rows were truncated.",
        ));
    }
    Ok(value)
}

fn bound_detail(value: Value) -> Result<Value, GithubError> {
    let encoded = serde_json::to_vec(&value).map_err(|_| invalid_response())?;
    if encoded.len() > super::MAX_DETAIL_BYTES {
        return Err(GithubError::new(
            "detail_output_too_large",
            "The pull request detail exceeds the 1 MiB output limit. It was not truncated or returned.",
        ));
    }
    Ok(value)
}

fn fit_pull_diff(mut value: Value) -> Result<Value, GithubError> {
    let mut text = value["diff"].as_str().unwrap_or("").to_owned();
    let mut truncated = value["truncated"].as_bool().unwrap_or(false);
    if text.len() > MAX_DIFF_BYTES {
        text = clip_utf8(&text, MAX_DIFF_BYTES);
        truncated = true;
    }
    text = clip_diff_tokens(&text, &mut truncated)?;
    loop {
        let incomplete = truncated
            || value["omitted_files"].as_u64().unwrap_or(0) > 0
            || value["incomplete"].as_bool().unwrap_or(false);
        value["diff"] = json!(text);
        value["truncated"] = json!(truncated);
        value["incomplete"] = json!(incomplete);
        let encoded = value.to_string();
        let tokens = crate::report::measure(&encoded, "o200k_base")
            .map_err(|_| invalid_response())?
            .tokens;
        if tokens <= MAX_DIFF_TOKENS {
            return bound_detail(value);
        }
        if text.is_empty() {
            return Err(GithubError::new(
                "detail_output_too_large",
                "The pull request diff exceeds its 12,000-token budget.",
            ));
        }
        let next = text.len().saturating_mul(3) / 4;
        text = clip_utf8(&text, next.min(text.len().saturating_sub(1)));
        truncated = true;
    }
}

fn clip_diff_tokens(text: &str, truncated: &mut bool) -> Result<String, GithubError> {
    let tokens = crate::report::measure(text, "o200k_base")
        .map_err(|_| invalid_response())?
        .tokens;
    if tokens <= MAX_DIFF_TOKENS {
        return Ok(text.to_owned());
    }
    *truncated = true;
    let mut low = 0;
    let mut high = text.len();
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        let candidate = clip_utf8(text, middle);
        let candidate_tokens = crate::report::measure(&candidate, "o200k_base")
            .map_err(|_| invalid_response())?
            .tokens;
        if candidate_tokens <= MAX_DIFF_TOKENS {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    let mut clipped = clip_utf8(text, low);
    while !clipped.is_empty()
        && crate::report::measure(&clipped, "o200k_base")
            .map_err(|_| invalid_response())?
            .tokens
            > MAX_DIFF_TOKENS
    {
        clipped = clip_utf8(&clipped, clipped.len() - 1);
    }
    Ok(clipped)
}
