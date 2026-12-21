//! GitHub's per-issue comments endpoint orders by ascending ID. Use the issue's
//! count to request just the last one or two pages, never a repository-wide feed.
//! https://docs.github.com/en/rest/issues/comments#list-issue-comments

use super::{GithubError, GithubService, Source, fetch_json, invalid_response, valid_timestamp};
use reqwest::header::{HeaderMap, LINK};
use serde_json::{Value, json};
use std::ops::RangeInclusive;
use std::time::Duration;

pub const MAX_COMMENTS: u32 = 10;
pub const MAX_COMMENT_BODY_BYTES: usize = 2_000;
pub const MAX_COMMENTS_BYTES: usize = 64 * 1024;
pub const MAX_COMMENTS_TOKENS: usize = 12_000;

impl GithubService {
    /// Read bounded conversation comments. Inline pull request reviews are separate.
    pub async fn get_recent_comments(&self, number: u64, limit: u32) -> Result<Value, GithubError> {
        if number == 0 || !(1..=MAX_COMMENTS).contains(&limit) {
            return Err(GithubError::new(
                "invalid_arguments",
                "Use a positive issue number and a limit from 1 to 10.",
            ));
        }
        // Offline fixtures remain usable on runtimes without a timer driver.
        if self.is_fixture() {
            return self.recent_comments(number, limit).await;
        }
        tokio::time::timeout(Duration::from_secs(30), self.recent_comments(number, limit))
            .await
            .map_err(|_| {
                GithubError::new(
                    "request_timeout",
                    "Timed out reading comments. No partial response was returned.",
                )
            })?
    }

    async fn recent_comments(&self, number: u64, limit: u32) -> Result<Value, GithubError> {
        // Re-read the count on each call. Never reuse an agent's potentially stale list.
        let detail = self.get_issue(number).await?;
        let issue = &detail["issue"];
        let count = issue["comments"].as_u64().ok_or_else(invalid_response)?;
        let issue_url = issue["html_url"].as_str().ok_or_else(invalid_response)?;
        let rows = match &self.source {
            Source::Fixture { comments, .. } => {
                let source = match comments.get(&number.to_string()) {
                    Some(value) => value.as_array().ok_or_else(invalid_response)?.as_slice(),
                    None => &[],
                };
                if source.len() as u64 != count {
                    return Err(GithubError::new(
                        "fixture_comments_unavailable",
                        "The fixture lacks a complete comment set for this issue.",
                    ));
                }
                source.to_vec()
            }
            Source::Live(client) => {
                let mut rows = Vec::new();
                let url = format!("{}/comments", self.repository.issue_url(Some(number)));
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
                rows
            }
        };
        // Cross-check order across the page boundary, including any overlapping rows.
        let mut previous = 0;
        for row in &rows {
            let id = row["id"].as_u64().ok_or_else(invalid_response)?;
            if id <= previous || row["html_url"] != format!("{issue_url}#issuecomment-{id}") {
                return Err(invalid_response());
            }
            previous = id;
        }
        let comments = rows
            .iter()
            .rev()
            .take(limit as usize)
            .map(project_comment)
            .collect::<Result<Vec<_>, _>>()?;
        let truncated = comments
            .iter()
            .any(|comment| comment["body_truncated"] == true);
        let has_more = count > comments.len() as u64;
        let result = json!({
            "repository": self.repository(), "number": number, "limit": limit,
            "total_comments": count, "returned_count": comments.len(),
            "has_more": has_more, "truncated": truncated, "incomplete": has_more || truncated,
            "order": "id_desc", "comments": comments,
        });
        let text = result.to_string();
        if text.len() > MAX_COMMENTS_BYTES
            || crate::report::measure(&text, "o200k_base")
                .map_err(|_| invalid_response())?
                .tokens
                > MAX_COMMENTS_TOKENS
        {
            return Err(GithubError::new(
                "comments_output_too_large",
                "Comments exceed the response budget. Try a smaller limit.",
            ));
        }
        Ok(result)
    }
}

// A window of at most 'limit' entries spans at most two pages of that size.
pub(crate) fn tail_pages(count: u64, limit: u32) -> RangeInclusive<u64> {
    let size = u64::from(limit);
    (count.saturating_sub(size) / size + 1)..=count.div_ceil(size)
}

pub(crate) fn check_page(
    headers: &HeaderMap,
    len: usize,
    count: u64,
    page: u64,
    limit: u32,
) -> Result<(), GithubError> {
    let size = u64::from(limit);
    let remaining = count - (page - 1) * size;
    // Inspect relations only. All request URLs come from our validated repository.
    let mut has_next = false;
    for link in headers.get_all(LINK).iter() {
        let text = link.to_str().map_err(|_| invalid_response())?;
        for entry in text.split(',') {
            let (_, relation) = entry.rsplit_once(';').ok_or_else(invalid_response)?;
            match relation.trim() {
                "rel=\"next\"" => has_next = true,
                "rel=\"prev\"" | "rel=\"first\"" | "rel=\"last\"" => {}
                _ => return Err(invalid_response()),
            }
        }
    }
    if len as u64 != remaining.min(size) || has_next != (remaining > size) {
        return Err(GithubError::new(
            "comments_changed",
            "Comment pagination changed during the read. Retry to get a fresh result.",
        ));
    }
    Ok(())
}

fn project_comment(row: &Value) -> Result<Value, GithubError> {
    let author = match row.get("user") {
        Some(Value::Null) => Value::Null,
        Some(user) if user["login"].as_str().is_some_and(|name| !name.is_empty()) => {
            user["login"].clone()
        }
        _ => return Err(invalid_response()),
    };
    for field in ["created_at", "updated_at"] {
        if !row[field].as_str().is_some_and(valid_timestamp) {
            return Err(invalid_response());
        }
    }
    let body = row["body"].as_str().ok_or_else(invalid_response)?;
    let mut end = body.len().min(MAX_COMMENT_BODY_BYTES);
    while !body.is_char_boundary(end) {
        end -= 1;
    }
    Ok(json!({
        "id": row["id"], "author": author, "body": &body[..end], "body_truncated": end < body.len(),
        "html_url": row["html_url"], "created_at": row["created_at"], "updated_at": row["updated_at"],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_window_handles_empty_exact_and_partial_pages_in_two_reads() {
        for count in 0..=200_u64 {
            for limit in 1..=MAX_COMMENTS {
                let pages = tail_pages(count, limit);
                assert!(pages.clone().count() <= 2);
                let size = u64::from(limit);
                let ids: Vec<_> = pages
                    .flat_map(|page| ((page - 1) * size + 1)..=(page * size).min(count))
                    .rev()
                    .take(limit as usize)
                    .collect();
                assert_eq!(
                    ids,
                    (1..=count).rev().take(limit as usize).collect::<Vec<_>>()
                );
            }
        }
        assert_eq!(tail_pages(u64::MAX, 1).count(), 1);
    }

    #[test]
    fn changing_page_size_or_unexpected_next_link_fails_closed() {
        let mut headers = HeaderMap::new();
        headers.insert(
            LINK,
            "<https://api.github.com/repositories/123/issues/1/comments?page=2>; rel=\"next\""
                .parse()
                .unwrap(),
        );
        check_page(&headers, 3, 5, 1, 3).unwrap();
        assert!(check_page(&headers, 3, 3, 1, 3).is_err());
        headers.clear();
        assert!(check_page(&headers, 3, 5, 1, 3).is_err());
        assert!(check_page(&headers, 1, 5, 2, 3).is_err());
        check_page(&headers, 2, 5, 2, 3).unwrap();
    }
}
