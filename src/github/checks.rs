//! Compact check-run status for one pull request head commit.

use super::{GithubError, GithubService, Source, fetch_json, invalid_response};
use serde_json::{Value, json};

pub const MAX_CHECK_RUNS: u32 = 50;

impl GithubService {
    pub async fn get_check_runs(&self, number: u64) -> Result<Value, GithubError> {
        let pull = self.load_pull(number).await?;
        let sha = pull["head"]["sha"]
            .as_str()
            .ok_or_else(invalid_response)?
            .to_owned();
        let (runs, total) = match &self.source {
            Source::Fixture { checks, .. } => {
                let runs = match checks.get(&number.to_string()) {
                    None => Vec::new(),
                    Some(value) => value.as_array().cloned().ok_or_else(invalid_response)?,
                };
                let total = runs.len() as u64;
                (runs, total)
            }
            Source::Live(client) => {
                let request = client
                    .get(
                        self.repository
                            .api_url(&format!("/commits/{sha}/check-runs")),
                    )
                    .query(&[("per_page", MAX_CHECK_RUNS.to_string())]);
                let (body, _) = fetch_json(request).await?;
                let total = body["total_count"].as_u64().ok_or_else(invalid_response)?;
                let runs = body["check_runs"]
                    .as_array()
                    .ok_or_else(invalid_response)?
                    .clone();
                (runs, total)
            }
        };
        let mut items = Vec::new();
        for run in runs.iter().take(MAX_CHECK_RUNS as usize) {
            items.push(json!({
                "name": run["name"],
                "status": run["status"],
                "conclusion": run.get("conclusion").cloned().unwrap_or(Value::Null),
                "html_url": run.get("html_url").cloned().unwrap_or(Value::Null),
            }));
        }
        let incomplete = total > items.len() as u64;
        Ok(json!({
            "repository": self.repository.full_name,
            "number": number,
            "head_sha": sha,
            "total_count": total,
            "returned_count": items.len(),
            "incomplete": incomplete,
            "items": items,
        }))
    }
}
