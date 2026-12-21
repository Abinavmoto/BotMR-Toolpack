//! Read-only GitHub views for the local MCP adapter.
//!
//! Live requests are bound to one repository and api.github.com. Redirects,
//! arbitrary URLs, automatic retries, and persistent response snapshots are
//! deliberately absent. Fixture mode reads one bounded synthetic data set and
//! never constructs an HTTP client.

use crate::model::{Budget, Policy, Projection};
use reqwest::header::{
    ACCEPT, ACCEPT_ENCODING, AUTHORIZATION, HeaderMap, HeaderValue, LINK, RETRY_AFTER,
};
use reqwest::{Client, StatusCode, Url};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

mod checks;
mod comments;
mod commits;
mod pulls;
mod search;
pub use checks::MAX_CHECK_RUNS;
pub use comments::{MAX_COMMENT_BODY_BYTES, MAX_COMMENTS, MAX_COMMENTS_BYTES, MAX_COMMENTS_TOKENS};
pub use commits::MAX_COMMIT_FILES;
pub use pulls::{MAX_DIFF_BYTES, MAX_DIFF_TOKENS, MAX_PULL_FILES};
pub use search::MAX_SEARCH_QUERY_BYTES;

pub const MAX_PAGE: u32 = 100;
pub const MAX_PER_PAGE: u32 = 100;
pub const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_LIST_BYTES: usize = 256 * 1024;
pub const MAX_LIST_TOKENS: usize = 12_000;
pub const MAX_DETAIL_BYTES: usize = 1024 * 1024;
const API_VERSION: &str = "2026-03-10";
const LIST_FIELDS: &[&str] = &[
    "id",
    "number",
    "title",
    "state",
    "html_url",
    "labels",
    "assignees",
    "comments",
    "created_at",
    "updated_at",
    "pull_request",
    "kind",
];
const BRIEF_FIELDS: &[&str] = &["number", "title", "html_url", "state", "kind"];
const REQUIRED_FIELDS: &[&str] = &[
    "id",
    "number",
    "title",
    "state",
    "html_url",
    "labels",
    "assignees",
    "comments",
    "created_at",
    "updated_at",
    "kind",
];
const METADATA_FIELDS: &[&str] = &[
    "repository",
    "page",
    "per_page",
    "state",
    "next_page",
    "has_more",
    "pagination_source",
    "page_limit",
    "page_limit_reached",
];

/// A safe diagnostic. Messages never include upstream bodies, tokens, or URLs.
#[derive(Debug, Clone, Serialize)]
pub struct GithubError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate_limit_reset: Option<u64>,
}

impl GithubError {
    fn new(code: &str, message: &str) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            http_status: None,
            retry_after_seconds: None,
            rate_limit_reset: None,
        }
    }
}

impl fmt::Display for GithubError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for GithubError {}

#[derive(Clone, Debug)]
struct Repository {
    full_name: String,
    owner: String,
    name: String,
}

impl Repository {
    fn parse(repository: &str) -> Result<Self, GithubError> {
        let invalid = || {
            GithubError::new(
                "invalid_repository",
                "Repository must be one GitHub owner/name, with no URL, whitespace, or extra path.",
            )
        };
        let (owner, name) = repository.split_once('/').ok_or_else(invalid)?;
        let owner_ok = !owner.is_empty()
            && owner.len() <= 39
            && owner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !owner.starts_with('-')
            && !owner.ends_with('-');
        let name_ok = !name.is_empty()
            && name.len() <= 100
            && name != "."
            && name != ".."
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
        if !owner_ok || !name_ok {
            return Err(invalid());
        }
        Ok(Self {
            full_name: repository.into(),
            owner: owner.into(),
            name: name.into(),
        })
    }

    fn issue_url(&self, number: Option<u64>) -> String {
        let base = format!(
            "https://api.github.com/repos/{}/{}/issues",
            self.owner, self.name
        );
        match number {
            Some(number) => format!("{base}/{number}"),
            None => base,
        }
    }

    fn api_url(&self, suffix: &str) -> String {
        format!(
            "https://api.github.com/repos/{}/{}{suffix}",
            self.owner, self.name
        )
    }

    fn accepts_issue_link(&self, url: &Url) -> bool {
        let named = format!("/repos/{}/{}/issues", self.owner, self.name);
        if url.path().eq_ignore_ascii_case(&named) {
            return true;
        }
        // GitHub can canonicalize Link metadata to its numeric repository ID.
        // These URLs are inspected for page numbers only, never fetched.
        let segments: Vec<_> = url.path().split('/').collect();
        segments.len() == 4
            && segments[0].is_empty()
            && segments[1] == "repositories"
            && segments[2].parse::<u64>().is_ok_and(|id| id > 0)
            && segments[3] == "issues"
    }
}

#[derive(Clone)]
enum Source {
    Live(Client),
    Fixture {
        issues: Arc<[Value]>,
        comments: Arc<serde_json::Map<String, Value>>,
        pulls: Arc<[Value]>,
        pull_files: Arc<serde_json::Map<String, Value>>,
        review_comments: Arc<serde_json::Map<String, Value>>,
        checks: Arc<serde_json::Map<String, Value>>,
        commits: Arc<[Value]>,
        commit_details: Arc<serde_json::Map<String, Value>>,
    },
}

/// Clone-safe service bound at startup to one repository.
#[derive(Clone)]
pub struct GithubService {
    repository: Repository,
    source: Source,
}

impl fmt::Debug for GithubService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GithubService")
            .field("repository", &self.repository.full_name)
            .field("fixture", &self.is_fixture())
            .finish_non_exhaustive()
    }
}

impl GithubService {
    pub fn live(repository: &str, token: Option<String>) -> Result<Self, GithubError> {
        let repository = Repository::parse(repository)?;
        let mut headers = HeaderMap::new();
        headers.insert(
            ACCEPT,
            HeaderValue::from_static("application/vnd.github+json"),
        );
        headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
        headers.insert(
            "x-github-api-version",
            HeaderValue::from_static(API_VERSION),
        );
        if let Some(token) = token {
            if token.is_empty()
                || token.len() > 4096
                || token
                    .bytes()
                    .any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
            {
                return Err(GithubError::new(
                    "invalid_token",
                    "GITHUB_TOKEN contains invalid header characters or has an invalid length.",
                ));
            }
            let mut authorization =
                HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| {
                    GithubError::new("invalid_token", "GITHUB_TOKEN is not a valid header value.")
                })?;
            authorization.set_sensitive(true);
            headers.insert(AUTHORIZATION, authorization);
        }
        let client = Client::builder()
            .default_headers(headers)
            .user_agent(concat!("botmr-toolpack/", env!("CARGO_PKG_VERSION")))
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|_| {
                GithubError::new(
                    "client_setup_failed",
                    "Unable to initialize the GitHub HTTPS client.",
                )
            })?;
        Ok(Self {
            repository,
            source: Source::Live(client),
        })
    }

    /// Load one immutable fixture without inspecting credentials or making requests.
    pub fn fixture(repository: &str, fixture_path: &Path) -> Result<Self, GithubError> {
        let repository = Repository::parse(repository)?;
        let mut data = Vec::new();
        File::open(fixture_path)
            .map_err(|_| {
                GithubError::new(
                    "fixture_unreadable",
                    "Unable to open the GitHub fixture file.",
                )
            })?
            .take(MAX_RESPONSE_BYTES as u64 + 1)
            .read_to_end(&mut data)
            .map_err(|_| {
                GithubError::new(
                    "fixture_unreadable",
                    "Unable to read the GitHub fixture file.",
                )
            })?;
        Self::parse_fixture(repository, &data)
    }

    /// Validate an in-memory fixture using the same bounds and checks as a local file.
    pub fn fixture_bytes(repository: &str, data: &[u8]) -> Result<Self, GithubError> {
        Self::parse_fixture(Repository::parse(repository)?, data)
    }

    fn parse_fixture(repository: Repository, data: &[u8]) -> Result<Self, GithubError> {
        let document = parse_response(data)?;
        let object = document.as_object().ok_or_else(invalid_response)?;
        let configured = object
            .get("repository")
            .and_then(Value::as_str)
            .ok_or_else(invalid_response)?;
        if !configured.eq_ignore_ascii_case(&repository.full_name) {
            return Err(GithubError::new(
                "fixture_repository_mismatch",
                "The fixture repository does not match the configured repository.",
            ));
        }
        let issues = object
            .get("issues")
            .and_then(Value::as_array)
            .ok_or_else(invalid_response)?;
        let mut numbers = HashSet::new();
        let mut ids = HashSet::new();
        for issue in issues {
            validate_issue(issue, &repository, None, true)?;
            if !numbers.insert(issue["number"].as_u64()) || !ids.insert(issue["id"].as_u64()) {
                return Err(GithubError::new(
                    "invalid_fixture",
                    "Fixture issue numbers and IDs must be unique within the repository.",
                ));
            }
        }
        let pulls = optional_array(object, "pulls")?;
        for pull in &pulls {
            pulls::validate_pull(pull, &repository, None, true)?;
        }
        Ok(Self {
            repository,
            source: Source::Fixture {
                issues: issues.clone().into(),
                comments: Arc::new(optional_object(object, "comments")?),
                pulls: pulls.into(),
                pull_files: Arc::new(optional_object(object, "pull_files")?),
                review_comments: Arc::new(optional_object(object, "review_comments")?),
                checks: Arc::new(optional_object(object, "checks")?),
                commits: optional_array(object, "commits")?.into(),
                commit_details: Arc::new(optional_object(object, "commit_details")?),
            },
        })
    }

    pub fn repository(&self) -> &str {
        &self.repository.full_name
    }

    pub fn is_fixture(&self) -> bool {
        matches!(self.source, Source::Fixture { .. })
    }

    /// Return one checked, bounded page. A page includes both issues and PRs.
    pub async fn list_issues(
        &self,
        page: u32,
        per_page: u32,
        state: &str,
    ) -> Result<Value, GithubError> {
        self.list_issues_with_view(page, per_page, state, false)
            .await
    }

    /// The brief view keeps only identifiers needed to distinguish issues and
    /// PRs, the title, state, link, and the same checked page metadata.
    pub async fn list_issues_with_view(
        &self,
        page: u32,
        per_page: u32,
        state: &str,
        brief: bool,
    ) -> Result<Value, GithubError> {
        self.list_issues_query(&IssueListQuery {
            page,
            per_page,
            state: state.to_owned(),
            brief,
            ..IssueListQuery::default()
        })
        .await
    }

    /// List issues with optional GitHub filters. Kind filtering happens after
    /// the fetched page, so a filtered page can contain fewer rows than
    /// `per_page` while `next_page` still follows the GitHub page.
    pub async fn list_issues_query(&self, query: &IssueListQuery) -> Result<Value, GithubError> {
        query.validate()?;
        let (mut rows, pagination) = match &self.source {
            Source::Fixture { issues, .. } => {
                let mut filtered: Vec<_> = issues
                    .iter()
                    .filter(|issue| query.matches_fixture(issue))
                    .cloned()
                    .collect();
                query.sort_fixture(&mut filtered);
                let start = ((query.page - 1) * query.per_page) as usize;
                let rows: Vec<_> = filtered
                    .iter()
                    .skip(start)
                    .take(query.per_page as usize)
                    .cloned()
                    .collect();
                let has_more = start + rows.len() < filtered.len();
                (
                    rows,
                    Pagination {
                        next_page: has_more.then_some(query.page + 1),
                        source: "fixture",
                    },
                )
            }
            Source::Live(client) => {
                let mut request = client.get(self.repository.issue_url(None)).query(&[
                    ("page", query.page.to_string()),
                    ("per_page", query.per_page.to_string()),
                    ("state", query.state.clone()),
                    ("sort", query.sort.clone()),
                    ("direction", query.direction.clone()),
                ]);
                if let Some(labels) = &query.labels {
                    request = request.query(&[("labels", labels)]);
                }
                if let Some(assignee) = &query.assignee {
                    request = request.query(&[("assignee", assignee)]);
                }
                if let Some(creator) = &query.creator {
                    request = request.query(&[("creator", creator)]);
                }
                if let Some(since) = &query.since {
                    request = request.query(&[("since", since)]);
                }
                let (body, headers) = fetch_json(request).await?;
                let rows = body.as_array().ok_or_else(invalid_response)?.clone();
                if rows.len() > query.per_page as usize {
                    return Err(invalid_response());
                }
                let pagination = parse_pagination(
                    &headers,
                    &self.repository,
                    query.page,
                    query.per_page,
                    &query.state,
                    rows.len(),
                )?;
                (rows, pagination)
            }
        };
        let source_rows = rows.len();
        if query.kind != "all" {
            rows.retain(|row| {
                let is_pull = row.get("pull_request").is_some();
                if query.kind == "pull_request" {
                    is_pull
                } else {
                    !is_pull
                }
            });
        }
        let finish = |mut result: Value| -> Result<Value, GithubError> {
            let filtered = query.kind != "all"
                || query.labels.is_some()
                || query.assignee.is_some()
                || query.creator.is_some()
                || query.since.is_some()
                || query.sort != "created"
                || query.direction != "desc";
            if filtered {
                let object = result.as_object_mut().ok_or_else(invalid_response)?;
                object.insert("kind".into(), json!(query.kind));
                object.insert("sort".into(), json!(query.sort));
                object.insert("direction".into(), json!(query.direction));
                if query.kind != "all" {
                    object.insert("source_rows".into(), json!(source_rows));
                    object.insert("kind_filtered".into(), json!(true));
                }
            }
            Ok(result)
        };
        if query.auto_brief && !query.brief {
            let labeled = finish(checked_list(
                &self.repository,
                rows.clone(),
                query.page,
                query.per_page,
                &query.state,
                pagination.clone(),
                false,
            )?)?;
            if !crate::select::list_exceeds_auto_threshold(&labeled) {
                return Ok(labeled);
            }
            let brief = finish(checked_list(
                &self.repository,
                rows,
                query.page,
                query.per_page,
                &query.state,
                pagination,
                true,
            )?)?;
            return Ok(crate::select::prefer_brief(labeled, brief));
        }
        finish(checked_list(
            &self.repository,
            rows,
            query.page,
            query.per_page,
            &query.state,
            pagination,
            query.brief,
        )?)
    }

    /// Fetch a full issue record afresh. Comments are counted, not fetched.
    pub async fn get_issue(&self, number: u64) -> Result<Value, GithubError> {
        self.get_issue_view(number, false).await
    }

    /// `brief` keeps the body and the compact triage fields. The full GitHub
    /// record remains available when `brief` is false.
    pub async fn get_issue_view(&self, number: u64, brief: bool) -> Result<Value, GithubError> {
        if number == 0 {
            return Err(GithubError::new(
                "invalid_arguments",
                "Issue number must be a positive integer.",
            ));
        }
        let issue = match &self.source {
            Source::Fixture { issues, .. } => issues
                .iter()
                .find(|issue| issue["number"].as_u64() == Some(number))
                .cloned()
                .ok_or_else(|| {
                    GithubError::new(
                        "not_found",
                        "The requested issue was not found or is not accessible.",
                    )
                })?,
            Source::Live(client) => {
                fetch_json(client.get(self.repository.issue_url(Some(number))))
                    .await?
                    .0
            }
        };
        let kind = validate_issue(&issue, &self.repository, Some(number), true)?;
        let issue = if brief {
            compact_issue_detail(&issue, kind)?
        } else {
            issue
        };
        let mut result = json!({
            "repository": self.repository.full_name,
            "kind": kind,
            "issue": issue,
            "comments_included": false,
        });
        if brief {
            result
                .as_object_mut()
                .ok_or_else(invalid_response)?
                .insert("view".into(), json!("brief"));
        }
        let encoded = serde_json::to_vec(&result).map_err(|_| invalid_response())?;
        if encoded.len() > MAX_DETAIL_BYTES {
            return Err(GithubError::new(
                "detail_output_too_large",
                "The full issue record exceeds the 1 MiB detail output limit. It was not truncated or returned.",
            ));
        }
        Ok(result)
    }
}

fn invalid_response() -> GithubError {
    GithubError::new(
        "invalid_response",
        "GitHub data has missing, malformed, or inconsistent required fields. No partial response was returned.",
    )
}

fn optional_object(
    object: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<serde_json::Map<String, Value>, GithubError> {
    match object.get(key) {
        None => Ok(serde_json::Map::new()),
        Some(value) => value.as_object().cloned().ok_or_else(invalid_response),
    }
}

fn optional_array(
    object: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<Vec<Value>, GithubError> {
    match object.get(key) {
        None => Ok(Vec::new()),
        Some(value) => value.as_array().cloned().ok_or_else(invalid_response),
    }
}

/// Filters accepted by `list_issues`. Defaults preserve the previous list.
#[derive(Clone, Debug)]
pub struct IssueListQuery {
    pub page: u32,
    pub per_page: u32,
    pub state: String,
    pub brief: bool,
    /// When `brief` is omitted, select the brief view only if the labeled page is large.
    pub auto_brief: bool,
    pub labels: Option<String>,
    pub assignee: Option<String>,
    pub creator: Option<String>,
    pub since: Option<String>,
    pub sort: String,
    pub direction: String,
    pub kind: String,
}

impl Default for IssueListQuery {
    fn default() -> Self {
        Self {
            page: 1,
            per_page: 20,
            state: "open".into(),
            brief: false,
            auto_brief: false,
            labels: None,
            assignee: None,
            creator: None,
            since: None,
            sort: "created".into(),
            direction: "desc".into(),
            kind: "all".into(),
        }
    }
}

impl IssueListQuery {
    fn validate(&self) -> Result<(), GithubError> {
        validate_list_arguments(self.page, self.per_page, &self.state)?;
        if !matches!(self.sort.as_str(), "created" | "updated" | "comments")
            || !matches!(self.direction.as_str(), "asc" | "desc")
            || !matches!(self.kind.as_str(), "all" | "issue" | "pull_request")
        {
            return Err(GithubError::new(
                "invalid_arguments",
                "Use sort created, updated, or comments; direction asc or desc; and kind all, issue, or pull_request.",
            ));
        }
        if let Some(labels) = &self.labels {
            validate_labels(labels)?;
        }
        if let Some(assignee) = &self.assignee {
            validate_login_filter(assignee, true)?;
        }
        if let Some(creator) = &self.creator {
            validate_login_filter(creator, false)?;
        }
        if let Some(since) = &self.since
            && !valid_timestamp(since)
        {
            return Err(GithubError::new(
                "invalid_arguments",
                "since must be a UTC timestamp like 2026-12-01T00:00:00Z.",
            ));
        }
        Ok(())
    }

    fn matches_fixture(&self, issue: &Value) -> bool {
        if self.state != "all" && issue["state"].as_str() != Some(self.state.as_str()) {
            return false;
        }
        if let Some(labels) = &self.labels {
            let present: Vec<&str> = issue["labels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|label| {
                    label
                        .as_str()
                        .or_else(|| label.get("name").and_then(Value::as_str))
                })
                .collect();
            if labels.split(',').any(|wanted| !present.contains(&wanted)) {
                return false;
            }
        }
        if let Some(assignee) = &self.assignee {
            let logins: Vec<&str> = issue["assignees"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|row| row.get("login").and_then(Value::as_str))
                .collect();
            let matched = match assignee.as_str() {
                "none" => logins.is_empty(),
                "*" => !logins.is_empty(),
                login => logins.contains(&login),
            };
            if !matched {
                return false;
            }
        }
        if let Some(creator) = &self.creator
            && issue["user"]["login"].as_str() != Some(creator.as_str())
        {
            return false;
        }
        if let Some(since) = &self.since
            && issue["updated_at"]
                .as_str()
                .is_none_or(|updated| updated < since.as_str())
        {
            return false;
        }
        true
    }

    fn sort_fixture(&self, rows: &mut [Value]) {
        let explicit = self.sort != "created"
            || self.direction != "desc"
            || self.labels.is_some()
            || self.assignee.is_some()
            || self.creator.is_some()
            || self.since.is_some();
        if !explicit {
            return;
        }
        rows.sort_by(|left, right| {
            let ordering = match self.sort.as_str() {
                "updated" => left["updated_at"]
                    .as_str()
                    .cmp(&right["updated_at"].as_str()),
                "comments" => left["comments"].as_u64().cmp(&right["comments"].as_u64()),
                _ => left["created_at"]
                    .as_str()
                    .cmp(&right["created_at"].as_str()),
            };
            if self.direction == "desc" {
                ordering.reverse()
            } else {
                ordering
            }
        });
    }
}

fn validate_labels(labels: &str) -> Result<(), GithubError> {
    let parts: Vec<_> = labels.split(',').collect();
    if parts.is_empty()
        || parts.len() > 20
        || parts.iter().any(|label| {
            label.is_empty()
                || label.len() > 50
                || label.bytes().any(|byte| byte.is_ascii_control())
        })
    {
        return Err(GithubError::new(
            "invalid_arguments",
            "labels must be 1 to 20 comma-separated names.",
        ));
    }
    Ok(())
}

fn validate_login_filter(value: &str, allow_assignee_tokens: bool) -> Result<(), GithubError> {
    if allow_assignee_tokens && matches!(value, "none" | "*") {
        return Ok(());
    }
    let ok = !value.is_empty()
        && value.len() <= 39
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        && !value.starts_with('-')
        && !value.ends_with('-');
    if ok {
        Ok(())
    } else {
        Err(GithubError::new(
            "invalid_arguments",
            "Use a GitHub login, or none and * for assignee.",
        ))
    }
}

fn compact_issue_detail(issue: &Value, kind: &str) -> Result<Value, GithubError> {
    let labels = issue["labels"]
        .as_array()
        .ok_or_else(invalid_response)?
        .iter()
        .map(|label| {
            let name = label
                .as_str()
                .or_else(|| label.get("name").and_then(Value::as_str))
                .ok_or_else(invalid_response)?;
            Ok(json!({ "name": name }))
        })
        .collect::<Result<Vec<_>, GithubError>>()?;
    let assignees = issue["assignees"]
        .as_array()
        .ok_or_else(invalid_response)?
        .iter()
        .map(|assignee| {
            let login = assignee
                .get("login")
                .and_then(Value::as_str)
                .ok_or_else(invalid_response)?;
            Ok(json!({ "login": login }))
        })
        .collect::<Result<Vec<_>, GithubError>>()?;
    let login = issue["user"]["login"].as_str().unwrap_or("");
    Ok(json!({
        "number": issue["number"],
        "title": issue["title"],
        "state": issue["state"],
        "html_url": issue["html_url"],
        "kind": kind,
        "body": issue["body"],
        "labels": labels,
        "assignees": assignees,
        "user": { "login": login },
        "comments": issue["comments"],
        "created_at": issue["created_at"],
        "updated_at": issue["updated_at"],
    }))
}

fn validate_list_arguments(page: u32, per_page: u32, state: &str) -> Result<(), GithubError> {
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

fn validate_issue(
    issue: &Value,
    repository: &Repository,
    expected_number: Option<u64>,
    require_body: bool,
) -> Result<&'static str, GithubError> {
    let object = issue.as_object().ok_or_else(invalid_response)?;
    let id = object
        .get("id")
        .and_then(Value::as_u64)
        .ok_or_else(invalid_response)?;
    let number = object
        .get("number")
        .and_then(Value::as_u64)
        .ok_or_else(invalid_response)?;
    if id == 0 || number == 0 || expected_number.is_some_and(|expected| expected != number) {
        return Err(invalid_response());
    }
    if !object.get("title").is_some_and(Value::is_string)
        || !matches!(
            object.get("state").and_then(Value::as_str),
            Some("open" | "closed")
        )
        || object.get("comments").and_then(Value::as_u64).is_none()
    {
        return Err(invalid_response());
    }
    for field in ["created_at", "updated_at"] {
        let text = object
            .get(field)
            .and_then(Value::as_str)
            .ok_or_else(invalid_response)?;
        if !valid_timestamp(text) {
            return Err(invalid_response());
        }
    }
    let labels = object
        .get("labels")
        .and_then(Value::as_array)
        .ok_or_else(invalid_response)?;
    for label in labels {
        if !(label.is_string()
            || label
                .as_object()
                .is_some_and(|label| label.get("name").is_some_and(Value::is_string)))
        {
            return Err(invalid_response());
        }
    }
    let assignees = object
        .get("assignees")
        .and_then(Value::as_array)
        .ok_or_else(invalid_response)?;
    for assignee in assignees {
        let assignee = assignee.as_object().ok_or_else(invalid_response)?;
        if !assignee
            .get("login")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty())
            || !assignee
                .get("id")
                .and_then(Value::as_u64)
                .is_some_and(|id| id > 0)
        {
            return Err(invalid_response());
        }
    }
    let kind = match object.get("pull_request") {
        None => "issue",
        Some(Value::Object(_)) => "pull_request",
        Some(_) => return Err(invalid_response()),
    };
    let html_url = object
        .get("html_url")
        .and_then(Value::as_str)
        .ok_or_else(invalid_response)?;
    let url = Url::parse(html_url).map_err(|_| invalid_response())?;
    let segment = if kind == "pull_request" {
        "pull"
    } else {
        "issues"
    };
    let expected_path = format!(
        "/{}/{}/{segment}/{number}",
        repository.owner, repository.name
    );
    if !trusted_url(&url, "github.com")
        || !url.path().eq_ignore_ascii_case(&expected_path)
        || url.query().is_some()
    {
        return Err(invalid_response());
    }
    match object.get("body") {
        Some(Value::String(_) | Value::Null) => {}
        None if !require_body => {}
        _ => return Err(invalid_response()),
    }
    // `kind` is a derived adapter field, never an untrusted source override.
    if object.contains_key("kind") {
        return Err(invalid_response());
    }
    Ok(kind)
}

fn valid_timestamp(text: &str) -> bool {
    // GitHub issue timestamps use this documented UTC ISO 8601 form.
    let b = text.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return false;
    }
    let number = |range: std::ops::Range<usize>| -> Option<u32> {
        let digits = b.get(range)?;
        digits.iter().all(u8::is_ascii_digit).then(|| {
            digits
                .iter()
                .fold(0, |value, digit| value * 10 + u32::from(*digit - b'0'))
        })
    };
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
        number(0..4),
        number(5..7),
        number(8..10),
        number(11..13),
        number(14..16),
        number(17..19),
    ) else {
        return false;
    };
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => return false,
    };
    year > 0 && (1..=days).contains(&day) && hour < 24 && minute < 60 && second < 60
}

fn trusted_url(url: &Url, host: &str) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some(host)
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
}

fn parse_response(data: &[u8]) -> Result<Value, GithubError> {
    if data.len() > MAX_RESPONSE_BYTES {
        return Err(GithubError::new(
            "response_too_large",
            "GitHub data exceeds the 4 MiB response limit.",
        ));
    }
    let text = std::str::from_utf8(data).map_err(|_| invalid_response())?;
    crate::input::parse_json(text).map_err(|_| invalid_response())
}

fn append_chunk(data: &mut Vec<u8>, chunk: &[u8]) -> Result<(), GithubError> {
    if data.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
        return Err(GithubError::new(
            "response_too_large",
            "GitHub data exceeds the 4 MiB response limit.",
        ));
    }
    data.extend_from_slice(chunk);
    Ok(())
}

async fn fetch_json(request: reqwest::RequestBuilder) -> Result<(Value, HeaderMap), GithubError> {
    let mut response = request.send().await.map_err(network_error)?;
    if response.status() != StatusCode::OK {
        return Err(http_error(response.status(), response.headers()));
    }
    if response
        .content_length()
        .is_some_and(|size| size > MAX_RESPONSE_BYTES as u64)
    {
        return Err(GithubError::new(
            "response_too_large",
            "GitHub data exceeds the 4 MiB response limit.",
        ));
    }
    let headers = response.headers().clone();
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(network_error)? {
        append_chunk(&mut data, &chunk)?;
    }
    Ok((parse_response(&data)?, headers))
}

fn network_error(error: reqwest::Error) -> GithubError {
    if error.is_timeout() {
        GithubError::new(
            "request_timeout",
            "The GitHub request timed out. No partial response was returned.",
        )
    } else {
        GithubError::new(
            "network_error",
            "The GitHub HTTPS request failed. No partial response was returned.",
        )
    }
}

fn header_number(headers: &HeaderMap, name: &str) -> Option<u64> {
    let text = headers.get(name)?.to_str().ok()?.trim();
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn http_error(status: StatusCode, headers: &HeaderMap) -> GithubError {
    let retry_after_seconds = header_number(headers, RETRY_AFTER.as_str());
    let rate_limit_reset = header_number(headers, "x-ratelimit-reset");
    let limited = status == StatusCode::TOO_MANY_REQUESTS
        || (status == StatusCode::FORBIDDEN
            && (retry_after_seconds.is_some()
                || header_number(headers, "x-ratelimit-remaining") == Some(0)));
    let (code, message) = if limited {
        (
            "rate_limited",
            "GitHub rate-limited this request. Observe the retry metadata before trying again.",
        )
    } else if status.is_redirection() {
        (
            "redirect_blocked",
            "GitHub returned a redirect. Configure the repository using its current owner/name.",
        )
    } else {
        match status {
            StatusCode::UNAUTHORIZED => (
                "authentication_failed",
                "GitHub authentication failed. Check GITHUB_TOKEN.",
            ),
            StatusCode::FORBIDDEN => (
                "forbidden",
                "GitHub denied the request; repository permissions or a rate limit may be responsible.",
            ),
            StatusCode::NOT_FOUND => (
                "not_found",
                "The requested repository or issue was not found or is not accessible.",
            ),
            StatusCode::UNPROCESSABLE_ENTITY => (
                "invalid_request",
                "GitHub rejected the request parameters or temporarily limited the endpoint.",
            ),
            _ if status.is_server_error() => (
                "upstream_error",
                "GitHub reported a server error. No partial response was returned.",
            ),
            _ => (
                "github_http_error",
                "GitHub returned an unsupported HTTP status. No partial response was returned.",
            ),
        }
    };
    GithubError {
        code: code.into(),
        message: message.into(),
        http_status: Some(status.as_u16()),
        retry_after_seconds,
        rate_limit_reset,
    }
}

#[derive(Clone)]
struct Pagination {
    next_page: Option<u32>,
    source: &'static str,
}

fn parse_pagination(
    headers: &HeaderMap,
    repository: &Repository,
    page: u32,
    per_page: u32,
    state: &str,
    rows: usize,
) -> Result<Pagination, GithubError> {
    if !headers.contains_key(LINK) {
        return Ok(Pagination {
            next_page: (rows == per_page as usize).then_some(page + 1),
            source: "page_size_hint",
        });
    }
    let mut next_page = None;
    for header in headers.get_all(LINK).iter() {
        let text = header.to_str().map_err(|_| invalid_response())?;
        if text.is_empty() || text.len() > 16 * 1024 {
            return Err(invalid_response());
        }
        for entry in text.split(',') {
            let mut pieces = entry.trim().split(';');
            let target = pieces.next().ok_or_else(invalid_response)?.trim();
            let mut is_next = false;
            let mut has_relation = false;
            for part in pieces {
                if let Some((key, value)) = part.trim().split_once('=')
                    && key.trim() == "rel"
                {
                    has_relation = true;
                    is_next |= value
                        .trim()
                        .trim_matches('"')
                        .split_ascii_whitespace()
                        .any(|v| v == "next");
                }
            }
            if !target.starts_with('<') || !target.ends_with('>') || !has_relation {
                return Err(invalid_response());
            }
            if !is_next {
                continue;
            }
            if next_page.is_some() {
                return Err(invalid_response());
            }
            let url = Url::parse(&target[1..target.len() - 1]).map_err(|_| invalid_response())?;
            if !trusted_url(&url, "api.github.com") || !repository.accepts_issue_link(&url) {
                return Err(invalid_response());
            }
            let mut found = None;
            for (key, value) in url.query_pairs() {
                match key.as_ref() {
                    "page" => {
                        if found.is_some()
                            || value.is_empty()
                            || !value.bytes().all(|b| b.is_ascii_digit())
                        {
                            return Err(invalid_response());
                        }
                        found = Some(value.parse::<u32>().map_err(|_| invalid_response())?);
                    }
                    "per_page" if value.parse::<u32>().ok() != Some(per_page) => {
                        return Err(invalid_response());
                    }
                    "state" if value != state => return Err(invalid_response()),
                    _ => {}
                }
            }
            if found != Some(page + 1) {
                return Err(invalid_response());
            }
            next_page = found;
        }
    }
    Ok(Pagination {
        next_page,
        source: "link_header",
    })
}

fn parse_collection_pagination(
    headers: &HeaderMap,
    repository: &Repository,
    path_suffix: &str,
    page: u32,
    per_page: u32,
    state: &str,
    rows: usize,
) -> Result<Pagination, GithubError> {
    if !headers.contains_key(LINK) {
        return Ok(Pagination {
            next_page: (rows == per_page as usize).then_some(page + 1),
            source: "page_size_hint",
        });
    }
    let expected = format!(
        "/repos/{}/{}{path_suffix}",
        repository.owner, repository.name
    );
    let accepts_path = |path: &str| {
        if path.eq_ignore_ascii_case(&expected) {
            return true;
        }
        let Some(rest) = path.strip_prefix("/repositories/") else {
            return false;
        };
        let Some((id, suffix)) = rest.split_once('/') else {
            return false;
        };
        id.parse::<u64>().is_ok_and(|value| value > 0)
            && format!("/{suffix}").eq_ignore_ascii_case(path_suffix)
    };
    let mut next_page = None;
    for header in headers.get_all(LINK).iter() {
        let text = header.to_str().map_err(|_| invalid_response())?;
        if text.is_empty() || text.len() > 16 * 1024 {
            return Err(invalid_response());
        }
        for entry in text.split(',') {
            let mut pieces = entry.trim().split(';');
            let target = pieces.next().ok_or_else(invalid_response)?.trim();
            let mut is_next = false;
            let mut has_relation = false;
            for part in pieces {
                if let Some((key, value)) = part.trim().split_once('=')
                    && key.trim() == "rel"
                {
                    has_relation = true;
                    is_next |= value
                        .trim()
                        .trim_matches('"')
                        .split_ascii_whitespace()
                        .any(|value| value == "next");
                }
            }
            if !target.starts_with('<') || !target.ends_with('>') || !has_relation {
                return Err(invalid_response());
            }
            if !is_next {
                continue;
            }
            if next_page.is_some() {
                return Err(invalid_response());
            }
            let url = Url::parse(&target[1..target.len() - 1]).map_err(|_| invalid_response())?;
            if !trusted_url(&url, "api.github.com") || !accepts_path(url.path()) {
                return Err(invalid_response());
            }
            let mut found = None;
            for (key, value) in url.query_pairs() {
                match key.as_ref() {
                    "page" => {
                        if found.is_some()
                            || value.is_empty()
                            || !value.bytes().all(|byte| byte.is_ascii_digit())
                        {
                            return Err(invalid_response());
                        }
                        found = Some(value.parse::<u32>().map_err(|_| invalid_response())?);
                    }
                    "per_page" if value.parse::<u32>().ok() != Some(per_page) => {
                        return Err(invalid_response());
                    }
                    "state" if state != "all" && value != state => return Err(invalid_response()),
                    _ => {}
                }
            }
            if found != Some(page + 1) {
                return Err(invalid_response());
            }
            next_page = found;
        }
    }
    Ok(Pagination {
        next_page,
        source: "link_header",
    })
}

/// Default list rows keep label names, assignee logins and PR links.
/// Nested GitHub metadata stays on the full record from `get_issue`.
fn compact_list_nested(row: &mut Value) -> Result<(), GithubError> {
    let object = row.as_object_mut().ok_or_else(invalid_response)?;
    if let Some(labels) = object.get("labels").and_then(Value::as_array) {
        let compact = labels
            .iter()
            .map(|label| {
                let name = label
                    .as_str()
                    .or_else(|| label.get("name").and_then(Value::as_str))
                    .ok_or_else(invalid_response)?;
                Ok(json!({ "name": name }))
            })
            .collect::<Result<Vec<_>, GithubError>>()?;
        object.insert("labels".into(), Value::Array(compact));
    }
    if let Some(assignees) = object.get("assignees").and_then(Value::as_array) {
        let compact = assignees
            .iter()
            .map(|assignee| {
                let login = assignee
                    .get("login")
                    .and_then(Value::as_str)
                    .ok_or_else(invalid_response)?;
                Ok(json!({ "login": login }))
            })
            .collect::<Result<Vec<_>, GithubError>>()?;
        object.insert("assignees".into(), Value::Array(compact));
    }
    if let Some(Value::Object(pull_request)) = object.get("pull_request") {
        let mut compact = serde_json::Map::new();
        for key in ["url", "html_url"] {
            if let Some(value) = pull_request.get(key) {
                compact.insert(key.to_owned(), value.clone());
            }
        }
        object.insert("pull_request".into(), Value::Object(compact));
    }
    Ok(())
}

fn checked_list(
    repository: &Repository,
    mut rows: Vec<Value>,
    page: u32,
    per_page: u32,
    state: &str,
    pagination: Pagination,
    brief: bool,
) -> Result<Value, GithubError> {
    let (fields, required) = if brief {
        (BRIEF_FIELDS, BRIEF_FIELDS)
    } else {
        (LIST_FIELDS, REQUIRED_FIELDS)
    };
    for row in &mut rows {
        let kind = validate_issue(row, repository, None, false)?.to_owned();
        if state != "all" && row["state"].as_str() != Some(state) {
            return Err(invalid_response());
        }
        if !brief {
            compact_list_nested(row)?;
        }
        row.as_object_mut()
            .ok_or_else(invalid_response)?
            .insert("kind".into(), json!(kind));
    }
    let empty = rows.is_empty();
    let original = json!({
        "repository": repository.full_name,
        "page": page,
        "per_page": per_page,
        "state": state,
        "next_page": pagination.next_page,
        "has_more": pagination.next_page.is_some(),
        "pagination_source": pagination.source,
        "page_limit": MAX_PAGE,
        "page_limit_reached": page == MAX_PAGE && pagination.next_page.is_some(),
        "items": rows,
    });
    let mut preserve: Vec<_> = METADATA_FIELDS
        .iter()
        .map(|field| format!("/{field}"))
        .collect();
    if empty {
        // Empty pages are a real result. Check their entire empty array rather
        // than claiming that per-record assertions were exercised.
        preserve.push("/items".into());
    } else {
        preserve.extend(required.iter().map(|field| format!("/items/*/{field}")));
    }
    let policy = Policy {
        version: 1,
        name: if empty {
            "github-issue-list-empty-v1"
        } else if brief {
            "github-issue-list-brief-v1"
        } else {
            "github-issue-list-v2"
        }
        .into(),
        projections: vec![Projection {
            array_pointer: "/items".into(),
            keep: fields.iter().map(|field| (*field).into()).collect(),
        }],
        preserve,
        budget: Budget {
            max_tokens: Some(MAX_LIST_TOKENS),
            max_bytes: Some(MAX_LIST_BYTES),
            min_reduction_percent: None,
        },
    };
    let mut candidate = crate::projection::project(&original, &policy)
        .map_err(|_| invalid_response())?
        .value;
    let contract = crate::projection::verify(&original, &candidate, &policy)
        .map_err(|_| invalid_response())?;
    if !contract.violations.is_empty() || !contract.unexercised.is_empty() {
        return Err(GithubError::new(
            "contract_failed",
            "The issue view failed its preservation contract. No partial response was returned.",
        ));
    }
    candidate
        .as_object_mut()
        .ok_or_else(invalid_response)?
        .insert("checked_values".into(), json!(contract.checked_values));
    let encoded = serde_json::to_string(&candidate).map_err(|_| invalid_response())?;
    if encoded.len() > MAX_LIST_BYTES
        || crate::report::measure(&encoded, "o200k_base")
            .map_err(|_| invalid_response())?
            .tokens
            > MAX_LIST_TOKENS
    {
        return Err(GithubError::new(
            "list_output_too_large",
            "The issue list exceeds its 12,000 o200k_base token or 256 KiB output limit. Reduce per_page or use get_issue. No rows or values were truncated.",
        ));
    }
    Ok(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repository_input_cannot_supply_a_host_or_an_extra_path() {
        for value in [
            "",
            "owner",
            "/repo",
            "owner/",
            "owner/../repo",
            "owner/..",
            "owner/.",
            "https://github.com/owner/repo",
            "owner/repo?state=all",
            "owner/repo#part",
            "owner/repo%2fissues",
            "owner /repo",
            "-owner/repo",
            "owner-/repo",
            "owner/repo\n",
            "owner\\repo",
            "owner@evil/repo",
        ] {
            assert!(Repository::parse(value).is_err(), "accepted {value:?}");
        }
        let repository = Repository::parse("Abinavmoto/BotMR-Toolpack").unwrap();
        assert_eq!(
            repository.issue_url(Some(7)),
            "https://api.github.com/repos/Abinavmoto/BotMR-Toolpack/issues/7"
        );
    }

    fn pagination(
        link: Option<&str>,
        page: u32,
        per_page: u32,
        rows: usize,
    ) -> Result<Pagination, GithubError> {
        let mut headers = HeaderMap::new();
        if let Some(link) = link {
            headers.insert(LINK, HeaderValue::from_str(link).unwrap());
        }
        parse_pagination(
            &headers,
            &Repository::parse("demo/toolpack").unwrap(),
            page,
            per_page,
            "all",
            rows,
        )
    }

    #[test]
    fn next_page_is_read_from_named_or_numeric_github_links() {
        for link in [
            "<https://api.github.com/repos/demo/toolpack/issues?state=all&per_page=2&page=2>; rel=\"next\", <https://api.github.com/repos/demo/toolpack/issues?page=7>; rel=\"last\"",
            "<https://api.github.com/repositories/12345/issues?page=2>; rel=\"next\"",
        ] {
            let result = pagination(Some(link), 1, 2, 2).unwrap();
            assert_eq!(result.next_page, Some(2));
            assert_eq!(result.source, "link_header");
        }
    }

    #[test]
    fn full_pages_without_links_are_conservative_and_explicitly_marked() {
        let full = pagination(None, 1, 2, 2).unwrap();
        assert_eq!(full.next_page, Some(2));
        assert_eq!(full.source, "page_size_hint");
        assert_eq!(pagination(None, 1, 2, 1).unwrap().next_page, None);
        assert_eq!(pagination(None, 1, 2, 0).unwrap().next_page, None);
        let last = pagination(
            Some("<https://api.github.com/repos/demo/toolpack/issues?page=1>; rel=\"prev\""),
            2,
            2,
            2,
        )
        .unwrap();
        assert_eq!(last.next_page, None);
    }

    #[test]
    fn malicious_or_inconsistent_next_links_are_rejected_not_followed() {
        for link in [
            "<https://example.invalid/repos/demo/toolpack/issues?page=2>; rel=\"next\"",
            "<http://api.github.com/repos/demo/toolpack/issues?page=2>; rel=\"next\"",
            "<https://api.github.com@evil.invalid/repos/demo/toolpack/issues?page=2>; rel=\"next\"",
            "<https://api.github.com/repos/other/private/issues?page=2>; rel=\"next\"",
            "<https://api.github.com/user?page=2>; rel=\"next\"",
            "<https://api.github.com/repos/demo/toolpack/issues?page=1>; rel=\"next\"",
            "<https://api.github.com/repos/demo/toolpack/issues?page=2&page=3>; rel=\"next\"",
            "<https://api.github.com/repos/demo/toolpack/issues?page=2&per_page=100>; rel=\"next\"",
            "<https://api.github.com/repos/demo/toolpack/issues?page=2&state=closed>; rel=\"next\"",
            "<https://api.github.com/repos/demo/toolpack/issues?page=2>; rel=\"next\", <https://api.github.com/repos/demo/toolpack/issues?page=2>; rel=\"next\"",
            "not-a-link",
        ] {
            let error = pagination(Some(link), 1, 2, 2)
                .err()
                .expect("invalid pagination accepted");
            assert_eq!(error.code, "invalid_response");
            assert!(!error.to_string().contains(link));
        }
    }

    #[test]
    fn error_diagnostics_include_only_safe_rate_limit_metadata() {
        let mut headers = HeaderMap::new();
        headers.insert(RETRY_AFTER, HeaderValue::from_static("60"));
        headers.insert("x-ratelimit-remaining", HeaderValue::from_static("0"));
        headers.insert("x-ratelimit-reset", HeaderValue::from_static("1797250000"));
        let error = http_error(StatusCode::FORBIDDEN, &headers);
        assert_eq!(error.code, "rate_limited");
        assert_eq!(error.http_status, Some(403));
        assert_eq!(error.retry_after_seconds, Some(60));
        assert_eq!(error.rate_limit_reset, Some(1_797_250_000));
        headers.insert(RETRY_AFTER, HeaderValue::from_static("SECRET-NOT-A-NUMBER"));
        headers.insert(
            "x-ratelimit-reset",
            HeaderValue::from_static("SECRET-NOT-A-NUMBER"),
        );
        let error = http_error(StatusCode::TOO_MANY_REQUESTS, &headers);
        assert_eq!(error.retry_after_seconds, None);
        assert_eq!(error.rate_limit_reset, None);
        assert!(!serde_json::to_string(&error).unwrap().contains("SECRET"));
        assert_eq!(
            http_error(StatusCode::MOVED_PERMANENTLY, &headers).code,
            "redirect_blocked"
        );
    }

    #[test]
    fn response_stream_bound_is_enforced_before_appending_an_excess_chunk() {
        let mut body = vec![b' '; MAX_RESPONSE_BYTES - 2];
        append_chunk(&mut body, b"[]").unwrap();
        assert_eq!(body.len(), MAX_RESPONSE_BYTES);
        assert!(append_chunk(&mut body, b"secret").is_err());
        assert_eq!(body.len(), MAX_RESPONSE_BYTES);
        assert!(parse_response(&vec![b' '; MAX_RESPONSE_BYTES + 1]).is_err());
        assert!(parse_response(br#"{"id":1,"id":2}"#).is_err());
    }

    #[test]
    fn timestamps_reject_invalid_dates_and_accept_valid_leap_days() {
        assert!(valid_timestamp("2024-02-29T00:00:00Z"));
        assert!(valid_timestamp("2026-12-14T15:30:59Z"));
        for timestamp in [
            "2025-02-29T00:00:00Z",
            "2026-04-31T00:00:00Z",
            "2026-12-14T24:00:00Z",
            "2026-12-14T00:60:00Z",
            "invalid",
            "",
        ] {
            assert!(!valid_timestamp(timestamp));
        }
    }
}
