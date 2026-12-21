//! Project setup, diagnosis, and removal for local MCP client configuration.
//!
//! `init` prints the files it would change and writes them only after `--yes`.
//! Generated entries launch this binary as a read-only local workspace server.
//! They do not store GitHub tokens or turn on automatic tool approval.

use serde::Serialize;
use serde_json::{Map, Value, json};
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use toolpack::usage;

const SERVER: &str = "toolpack";
const GITHUB_SERVER: &str = "toolpack-github";
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Client {
    Codex,
    Claude,
    Cursor,
    Gemini,
}

impl Client {
    fn parse(name: &str) -> Result<Self, String> {
        match name {
            "codex" => Ok(Self::Codex),
            "claude" => Ok(Self::Claude),
            "cursor" => Ok(Self::Cursor),
            "gemini" => Ok(Self::Gemini),
            _ => Err(format!(
                "unknown client {name}; choose codex, claude, cursor, or gemini"
            )),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Cursor => "cursor",
            Self::Gemini => "gemini",
        }
    }

    fn command(self) -> &'static str {
        self.name()
    }

    fn config_path(self, root: &Path) -> PathBuf {
        match self {
            Self::Codex => root.join(".codex").join("config.toml"),
            Self::Claude => root.join(".mcp.json"),
            Self::Cursor => root.join(".cursor").join("mcp.json"),
            Self::Gemini => root.join(".gemini").join("settings.json"),
        }
    }

    fn installed(self) -> bool {
        if command_exists(self.command()) {
            return true;
        }
        let Some(home) = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE")) else {
            return false;
        };
        let home = PathBuf::from(home);
        match self {
            Self::Codex => home.join(".codex").is_dir(),
            Self::Claude => home.join(".claude").is_dir() || home.join(".claude.json").is_file(),
            Self::Cursor => home.join(".cursor").is_dir(),
            Self::Gemini => home.join(".gemini").is_dir(),
        }
    }
}

#[derive(Clone, Debug)]
struct Launch {
    binary: String,
    root: String,
    usage: String,
    github: Option<String>,
    max_tokens: Option<usize>,
}

#[derive(Debug, Serialize)]
struct PlannedFile {
    client: &'static str,
    path: String,
    action: &'static str,
}

pub struct InitOptions {
    pub root: PathBuf,
    pub clients: Vec<String>,
    pub binary: Option<PathBuf>,
    pub github: Option<String>,
    pub max_tokens: Option<usize>,
    pub yes: bool,
    pub force: bool,
    pub json: bool,
}

pub struct DoctorOptions {
    pub root: PathBuf,
    pub json: bool,
}

pub struct StatsOptions {
    pub root: PathBuf,
    pub json: bool,
}

pub struct UninstallOptions {
    pub root: PathBuf,
    pub clients: Vec<String>,
    pub yes: bool,
    pub purge_stats: bool,
    pub json: bool,
}

pub fn init(options: InitOptions) -> Result<u8, String> {
    let root = canonical_dir(&options.root)?;
    let binary = resolve_binary(options.binary.as_deref())?;
    let clients = selected_clients(&options.clients)?;
    let launch = Launch {
        binary,
        root: display_path(&root),
        usage: display_path(&usage::usage_path(&root)),
        github: options.github,
        max_tokens: options.max_tokens,
    };
    if let Some(repo) = &launch.github {
        validate_repo(repo)?;
    }
    if options.max_tokens == Some(0) {
        return Err("--max-tokens must be a positive integer".into());
    }

    let mut planned = Vec::new();
    let mut writes = Vec::new();
    for client in &clients {
        let path = client.config_path(&root);
        let existing = read_optional(&path)?;
        let updated = match client {
            Client::Codex => {
                upsert_codex(existing.as_deref().unwrap_or(""), &launch, options.force)?
            }
            _ => upsert_json(existing.as_deref(), &launch, *client, options.force)?,
        };
        let action = match (&existing, &updated) {
            (None, _) => "create",
            (Some(before), after) if before == after => "unchanged",
            _ => "update",
        };
        planned.push(PlannedFile {
            client: client.name(),
            path: display_path(&path),
            action,
        });
        if action != "unchanged" {
            writes.push((path, updated));
        }
    }
    let gitignore = gitignore_update(&root)?;

    if options.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "applied": options.yes,
                "root": launch.root,
                "binary": launch.binary,
                "clients": planned,
                "gitignore": gitignore.as_ref().map(|(_, action)| action),
                "approval": "Re-run with --yes to write these files."
            }))
            .map_err(|error| error.to_string())?
        );
    } else {
        println!("Toolpack setup for {}", launch.root);
        println!("Binary: {}", launch.binary);
        println!("Local server: toolpack mcp local --root {}", launch.root);
        if let Some(repo) = &launch.github {
            println!("GitHub server: toolpack mcp github --repo {repo}");
        }
        println!("Usage log: {}", launch.usage);
        if let Some(limit) = launch.max_tokens {
            println!("Response budget: {limit} o200k_base tokens");
        }
        for file in &planned {
            println!("{}  {}  {}", file.action, file.client, file.path);
        }
        if let Some((path, action)) = &gitignore {
            println!("{action}  gitignore  {}", display_path(path));
        }
        println!("Generated paths are absolute for this machine. Review them before committing.");
        println!("Codex reads .codex/config.toml only after the project is trusted.");
        println!(
            "No GitHub token is written. Private repositories still need GITHUB_TOKEN in the client environment."
        );
    }

    if !options.yes {
        if !options.json {
            println!("No files written. Re-run with --yes to apply this plan.");
        }
        return Ok(0);
    }

    for (path, contents) in writes {
        write_config(&path, &contents)?;
    }
    if let Some((path, action)) = gitignore
        && action != "unchanged"
    {
        append_gitignore(&path)?;
    }
    fs::create_dir_all(root.join(".toolpack")).map_err(|error| {
        format!(
            "cannot create {}: {error}",
            root.join(".toolpack").display()
        )
    })?;
    if !options.json {
        println!("Setup written. Reconnect the client, then run toolpack doctor.");
    }
    Ok(0)
}

pub fn doctor(options: DoctorOptions) -> Result<u8, String> {
    let root = canonical_dir(&options.root)?;
    let mut checks = Vec::new();
    checks.push(check(
        "binary",
        "pass",
        format!("toolpack {}", env!("CARGO_PKG_VERSION")),
    ));
    checks.push(check(
        "workspace",
        "pass",
        format!("readable directory {}", display_path(&root)),
    ));
    checks.push(git_check(&root));

    let mut configured = 0;
    for client in [
        Client::Codex,
        Client::Claude,
        Client::Cursor,
        Client::Gemini,
    ] {
        let path = client.config_path(&root);
        if !path.exists() {
            let status = if client.installed() { "warn" } else { "pass" };
            let detail = if client.installed() {
                format!(
                    "{} is installed, but {} is missing",
                    client.name(),
                    display_path(&path)
                )
            } else {
                format!("no {} config", client.name())
            };
            checks.push(check(client.name(), status, detail));
            continue;
        }
        configured += 1;
        match inspect_client(client, &path, &root) {
            Ok(detail) => checks.push(check(client.name(), "pass", detail)),
            Err(detail) => checks.push(check(client.name(), "fail", detail)),
        }
    }
    if configured == 0 {
        checks.push(check(
            "config",
            "fail",
            "no Toolpack client config found; run toolpack init --yes".into(),
        ));
    }

    let binary = resolve_binary(None)?;
    match probe_local(&binary, &root) {
        Ok(count) => checks.push(check(
            "local_mcp",
            "pass",
            format!("workspace server listed {count} tools"),
        )),
        Err(detail) => checks.push(check("local_mcp", "fail", detail)),
    }

    let usage_path = usage::usage_path(&root);
    if usage_path.exists() {
        match usage::summarize(&usage_path) {
            Ok(summary) => checks.push(check(
                "stats",
                "pass",
                format!("{} recorded tool calls", summary.calls),
            )),
            Err(detail) => checks.push(check("stats", "fail", detail)),
        }
    } else {
        checks.push(check(
            "stats",
            "warn",
            "no usage log yet; coding through the configured server creates .toolpack/usage.jsonl"
                .into(),
        ));
    }
    if root.join(".git").exists() && !gitignore_mentions_toolpack(&root) {
        checks.push(check(
            "gitignore",
            "warn",
            ".toolpack/ is not ignored; toolpack init --yes adds it when .gitignore can be updated"
                .into(),
        ));
    }

    let failed = checks.iter().any(|item| item.status == "fail");
    if options.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "passed": !failed,
                "root": display_path(&root),
                "checks": checks
            }))
            .map_err(|error| error.to_string())?
        );
    } else {
        for item in &checks {
            println!("{}  {}  {}", item.status, item.name, item.detail);
        }
        if failed {
            println!(
                "Doctor found a problem. Fix the failed checks, then run toolpack doctor again."
            );
        } else {
            println!("Doctor checks passed. Warnings do not block a local setup.");
        }
    }
    Ok(if failed { 3 } else { 0 })
}

pub fn stats(options: StatsOptions) -> Result<u8, String> {
    let root = canonical_dir(&options.root)?;
    let path = usage::usage_path(&root);
    let summary = usage::summarize(&path)?;
    if options.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&summary).map_err(|error| error.to_string())?
        );
    } else if summary.calls == 0 {
        println!("No Toolpack usage recorded in {}.", path.display());
        println!("Run toolpack init --yes, reconnect the client, and use the workspace tools.");
        println!("Counts cover MCP response text with o200k_base. They are not provider billing.");
    } else {
        println!(
            "{} calls, {} errors, {} response tokens, {} response bytes",
            summary.calls, summary.errors, summary.response_tokens, summary.response_bytes
        );
        for (tool, totals) in &summary.tools {
            println!(
                "{tool}: {} calls, {} errors, {} tokens",
                totals.calls, totals.errors, totals.response_tokens
            );
        }
        if summary.unreadable_lines > 0 {
            println!(
                "{} unreadable usage lines were skipped.",
                summary.unreadable_lines
            );
        }
        println!("o200k_base counts of MCP response text only. Not provider billing.");
    }
    Ok(0)
}

pub fn uninstall(options: UninstallOptions) -> Result<u8, String> {
    let root = canonical_dir(&options.root)?;
    if options.purge_stats {
        let dir = root.join(".toolpack");
        match fs::symlink_metadata(&dir) {
            Ok(meta) if !meta.is_dir() => {
                return Err(format!("expected a real directory at {}", dir.display()));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("cannot inspect {}: {error}", dir.display())),
        }
    }
    let clients = if options.clients.is_empty() {
        vec![
            Client::Codex,
            Client::Claude,
            Client::Cursor,
            Client::Gemini,
        ]
    } else {
        selected_clients(&options.clients)?
    };
    let mut planned = Vec::new();
    let mut writes = Vec::new();
    for client in clients {
        let path = client.config_path(&root);
        let Some(existing) = read_optional(&path)? else {
            planned.push(PlannedFile {
                client: client.name(),
                path: display_path(&path),
                action: "absent",
            });
            continue;
        };
        let updated = match client {
            Client::Codex => remove_codex(&existing),
            _ => remove_json(&existing)?,
        };
        let action = if updated == existing {
            "unchanged"
        } else {
            "update"
        };
        planned.push(PlannedFile {
            client: client.name(),
            path: display_path(&path),
            action,
        });
        if action == "update" {
            writes.push((path, updated));
        }
    }
    if options.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "applied": options.yes,
                "clients": planned,
                "purge_stats": options.purge_stats
            }))
            .map_err(|error| error.to_string())?
        );
    } else {
        for file in &planned {
            println!("{}  {}  {}", file.action, file.client, file.path);
        }
        if options.purge_stats {
            println!("remove  stats  {}", display_path(&usage::usage_path(&root)));
        }
    }
    if !options.yes {
        if !options.json {
            println!("No files written. Re-run with --yes to remove Toolpack client entries.");
        }
        return Ok(0);
    }
    for (path, contents) in writes {
        write_config(&path, &contents)?;
    }
    if options.purge_stats {
        let path = usage::usage_path(&root);
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("cannot remove {}: {error}", path.display())),
        }
    }
    if !options.json {
        println!("Toolpack client entries removed. Other MCP servers were left in place.");
    }
    Ok(0)
}

#[derive(Serialize)]
struct Check {
    name: &'static str,
    status: &'static str,
    detail: String,
}

fn check(name: &'static str, status: &'static str, detail: String) -> Check {
    Check {
        name,
        status,
        detail,
    }
}

fn selected_clients(names: &[String]) -> Result<Vec<Client>, String> {
    if names.is_empty() {
        let detected: Vec<Client> = [
            Client::Codex,
            Client::Claude,
            Client::Cursor,
            Client::Gemini,
        ]
        .into_iter()
        .filter(|client| client.installed())
        .collect();
        if detected.is_empty() {
            return Ok(vec![
                Client::Codex,
                Client::Claude,
                Client::Cursor,
                Client::Gemini,
            ]);
        }
        return Ok(detected);
    }
    let mut clients = Vec::new();
    for name in names {
        let client = Client::parse(name)?;
        if !clients.contains(&client) {
            clients.push(client);
        }
    }
    Ok(clients)
}

fn canonical_dir(path: &Path) -> Result<PathBuf, String> {
    let root = fs::canonicalize(path).map_err(|_| {
        format!(
            "workspace root must be an existing directory: {}",
            path.display()
        )
    })?;
    if !root.is_dir() {
        return Err(format!(
            "workspace root must be an existing directory: {}",
            path.display()
        ));
    }
    Ok(root)
}

fn resolve_binary(explicit: Option<&Path>) -> Result<String, String> {
    let path = match explicit {
        Some(path) => path.to_path_buf(),
        None => env::current_exe()
            .map_err(|error| format!("cannot find this toolpack binary: {error}"))?,
    };
    let path = fs::canonicalize(&path).unwrap_or(path);
    if !path.is_file() {
        return Err(format!("toolpack binary not found: {}", path.display()));
    }
    Ok(display_path(&path))
}

fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\")
        .unwrap_or(text.as_ref())
        .to_owned()
}

fn validate_repo(repo: &str) -> Result<(), String> {
    let mut parts = repo.split('/');
    let owner = parts.next().unwrap_or("");
    let name = parts.next().unwrap_or("");
    if owner.is_empty() || name.is_empty() || parts.next().is_some() || repo.contains("..") {
        return Err("--github must be owner/name".into());
    }
    Ok(())
}

fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

fn write_config(path: &Path, contents: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    fs::write(path, contents).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn local_args(launch: &Launch) -> Vec<String> {
    vec![
        "mcp".into(),
        "local".into(),
        "--root".into(),
        launch.root.clone(),
    ]
}

fn github_args(repo: &str) -> Vec<String> {
    vec!["mcp".into(), "github".into(), "--repo".into(), repo.into()]
}

fn env_map(launch: &Launch) -> Map<String, Value> {
    let mut env = Map::new();
    env.insert("TOOLPACK_USAGE".into(), Value::String(launch.usage.clone()));
    if let Some(limit) = launch.max_tokens {
        env.insert(
            "TOOLPACK_MAX_TOKENS".into(),
            Value::String(limit.to_string()),
        );
    }
    env
}

fn json_entry(launch: &Launch, client: Client, args: Vec<String>) -> Value {
    let mut entry = Map::new();
    if matches!(client, Client::Cursor | Client::Claude) {
        entry.insert("type".into(), Value::String("stdio".into()));
    }
    entry.insert("command".into(), Value::String(launch.binary.clone()));
    entry.insert(
        "args".into(),
        Value::Array(args.into_iter().map(Value::String).collect()),
    );
    entry.insert("env".into(), Value::Object(env_map(launch)));
    Value::Object(entry)
}

fn upsert_json(
    existing: Option<&str>,
    launch: &Launch,
    client: Client,
    force: bool,
) -> Result<String, String> {
    let mut root = match existing {
        None => json!({}),
        Some(text) if text.trim().is_empty() => json!({}),
        Some(text) => serde_json::from_str::<Value>(text)
            .map_err(|error| format!("{} config is not valid JSON: {error}", client.name()))?,
    };
    let object = root
        .as_object_mut()
        .ok_or_else(|| format!("{} config must be a JSON object", client.name()))?;
    let servers = object.entry("mcpServers").or_insert_with(|| json!({}));
    let servers = servers
        .as_object_mut()
        .ok_or_else(|| format!("{} mcpServers must be a JSON object", client.name()))?;
    place_json_server(
        servers,
        SERVER,
        json_entry(launch, client, local_args(launch)),
        force,
        client,
    )?;
    if let Some(repo) = &launch.github {
        place_json_server(
            servers,
            GITHUB_SERVER,
            json_entry(launch, client, github_args(repo)),
            force,
            client,
        )?;
    }
    let mut rendered = serde_json::to_string_pretty(&root).map_err(|error| error.to_string())?;
    rendered.push('\n');
    Ok(rendered)
}

fn place_json_server(
    servers: &mut Map<String, Value>,
    name: &str,
    desired: Value,
    force: bool,
    client: Client,
) -> Result<(), String> {
    match servers.get(name) {
        Some(current) if current == &desired => Ok(()),
        Some(_) if !force => Err(format!(
            "{} already has a different {name} server; re-run with --force to replace only that entry",
            client.name()
        )),
        _ => {
            servers.insert(name.to_owned(), desired);
            Ok(())
        }
    }
}

fn remove_json(existing: &str) -> Result<String, String> {
    let mut root: Value = serde_json::from_str(existing)
        .map_err(|error| format!("config is not valid JSON: {error}"))?;
    if let Some(servers) = root.get_mut("mcpServers").and_then(Value::as_object_mut) {
        servers.remove(SERVER);
        servers.remove(GITHUB_SERVER);
    }
    let mut rendered = serde_json::to_string_pretty(&root).map_err(|error| error.to_string())?;
    rendered.push('\n');
    Ok(rendered)
}

fn toml_string(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn codex_block(launch: &Launch, name: &str, args: &[String]) -> String {
    let rendered_args = args
        .iter()
        .map(|arg| toml_string(arg))
        .collect::<Vec<_>>()
        .join(", ");
    let mut block = format!(
        "[mcp_servers.{name}]\ncommand = {}\nargs = [{rendered_args}]\n\n[mcp_servers.{name}.env]\nTOOLPACK_USAGE = {}\n",
        toml_string(&launch.binary),
        toml_string(&launch.usage)
    );
    if let Some(limit) = launch.max_tokens {
        block.push_str(&format!(
            "TOOLPACK_MAX_TOKENS = {}\n",
            toml_string(&limit.to_string())
        ));
    }
    block
}

fn upsert_codex(existing: &str, launch: &Launch, force: bool) -> Result<String, String> {
    let mut text = existing.to_owned();
    text = upsert_codex_server(
        &text,
        SERVER,
        &codex_block(launch, SERVER, &local_args(launch)),
        force,
    )?;
    if let Some(repo) = &launch.github {
        text = upsert_codex_server(
            &text,
            GITHUB_SERVER,
            &codex_block(launch, GITHUB_SERVER, &github_args(repo)),
            force,
        )?;
    }
    if !text.ends_with('\n') {
        text.push('\n');
    }
    Ok(text)
}

fn upsert_codex_server(
    existing: &str,
    name: &str,
    block: &str,
    force: bool,
) -> Result<String, String> {
    match codex_span(existing, name) {
        None => {
            let mut text = existing.to_owned();
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(block);
            Ok(text)
        }
        Some((start, end)) => {
            let current = existing[start..end].trim();
            if current == block.trim() {
                Ok(existing.to_owned())
            } else if !force {
                Err(format!(
                    "codex already has a different {name} server; re-run with --force to replace only that entry"
                ))
            } else {
                let mut text = String::new();
                text.push_str(&existing[..start]);
                text.push_str(block);
                let rest = existing[end..].trim_start_matches('\n');
                if !rest.is_empty() {
                    if !text.ends_with('\n') {
                        text.push('\n');
                    }
                    text.push('\n');
                    text.push_str(rest);
                    if !text.ends_with('\n') {
                        text.push('\n');
                    }
                }
                Ok(text)
            }
        }
    }
}

fn remove_codex(existing: &str) -> String {
    let mut text = existing.to_owned();
    for name in [SERVER, GITHUB_SERVER] {
        if let Some((start, end)) = codex_span(&text, name) {
            let mut next = String::new();
            next.push_str(text[..start].trim_end());
            let rest = text[end..].trim_start();
            if !next.is_empty() && !rest.is_empty() {
                next.push_str("\n\n");
            } else if !next.is_empty() {
                next.push('\n');
            }
            next.push_str(rest);
            if !next.is_empty() && !next.ends_with('\n') {
                next.push('\n');
            }
            text = next;
        }
    }
    text
}

fn codex_span(text: &str, name: &str) -> Option<(usize, usize)> {
    let header = format!("[mcp_servers.{name}]");
    let env_header = format!("[mcp_servers.{name}.env]");
    let mut start = None;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed == header || trimmed == env_header {
            if start.is_none() {
                start = Some(offset);
            }
        } else if start.is_some() && trimmed.starts_with('[') && trimmed != env_header {
            return Some((start.unwrap(), offset));
        }
        offset += line.len();
    }
    start.map(|start| (start, text.len()))
}

fn gitignore_update(root: &Path) -> Result<Option<(PathBuf, &'static str)>, String> {
    if !root.join(".git").exists() {
        return Ok(None);
    }
    let path = root.join(".gitignore");
    if gitignore_mentions_toolpack(root) {
        return Ok(Some((path, "unchanged")));
    }
    let action = if path.exists() { "update" } else { "create" };
    Ok(Some((path, action)))
}

fn gitignore_mentions_toolpack(root: &Path) -> bool {
    let Ok(text) = fs::read_to_string(root.join(".gitignore")) else {
        return false;
    };
    text.lines().any(|line| {
        matches!(
            line.trim(),
            ".toolpack/" | ".toolpack" | "/.toolpack/" | "/.toolpack"
        )
    })
}

fn append_gitignore(path: &Path) -> Result<(), String> {
    let mut text = read_optional(path)?.unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(".toolpack/\n");
    write_config(path, &text)
}

fn inspect_client(client: Client, path: &Path, root: &Path) -> Result<String, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let (command, args, usage_path) = match client {
        Client::Codex => codex_launch(&text)?,
        _ => json_launch(&text, client)?,
    };
    if !Path::new(&command).is_file() {
        return Err(format!("configured binary is missing: {command}"));
    }
    let expected_root = display_path(root);
    if args
        != ["mcp", "local", "--root", expected_root.as_str()]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    {
        return Err(format!(
            "{} toolpack args do not start the local server for {}",
            client.name(),
            expected_root
        ));
    }
    let expected_usage = display_path(&usage::usage_path(root));
    if usage_path.as_deref() != Some(expected_usage.as_str()) {
        return Err(format!(
            "{} is missing TOOLPACK_USAGE for {}",
            client.name(),
            expected_usage
        ));
    }
    Ok(format!("configured {}", display_path(path)))
}

fn json_launch(
    text: &str,
    client: Client,
) -> Result<(String, Vec<String>, Option<String>), String> {
    let value: Value = serde_json::from_str(text)
        .map_err(|error| format!("{} config is not valid JSON: {error}", client.name()))?;
    let entry = value
        .pointer("/mcpServers/toolpack")
        .ok_or_else(|| format!("{} config has no toolpack server", client.name()))?;
    let command = entry
        .get("command")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{} toolpack command is missing", client.name()))?
        .to_owned();
    let args = entry
        .get("args")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{} toolpack args are missing", client.name()))?
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("{} toolpack args must be strings", client.name()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let usage = entry
        .pointer("/env/TOOLPACK_USAGE")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok((command, args, usage))
}

fn codex_launch(text: &str) -> Result<(String, Vec<String>, Option<String>), String> {
    let (start, end) =
        codex_span(text, SERVER).ok_or_else(|| "codex config has no toolpack server".to_owned())?;
    let block = &text[start..end];
    let command = toml_assignment(block, "command")
        .ok_or_else(|| "codex toolpack command is missing".to_owned())?;
    let args_raw = block
        .lines()
        .find_map(|line| line.trim().strip_prefix("args = "))
        .ok_or_else(|| "codex toolpack args are missing".to_owned())?;
    let args = parse_toml_string_array(args_raw)?;
    let usage = toml_assignment(block, "TOOLPACK_USAGE");
    Ok((command, args, usage))
}

fn toml_assignment(block: &str, key: &str) -> Option<String> {
    let prefix = format!("{key} = ");
    block.lines().find_map(|line| {
        let value = line.trim().strip_prefix(&prefix)?;
        parse_toml_string(value)
    })
}

fn parse_toml_string(value: &str) -> Option<String> {
    let value = value.trim();
    let inner = value.strip_prefix('"')?.strip_suffix('"')?;
    Some(inner.replace("\\\"", "\"").replace("\\\\", "\\"))
}

fn parse_toml_string_array(value: &str) -> Result<Vec<String>, String> {
    let inner = value
        .trim()
        .strip_prefix('[')
        .and_then(|item| item.strip_suffix(']'))
        .ok_or_else(|| "codex toolpack args must be a one-line string array".to_owned())?;
    if inner.trim().is_empty() {
        return Ok(Vec::new());
    }
    inner
        .split(',')
        .map(|item| {
            parse_toml_string(item)
                .ok_or_else(|| "codex toolpack args must be quoted strings".to_owned())
        })
        .collect()
}

fn git_check(root: &Path) -> Check {
    let output = Command::new("git")
        .args([
            "-C",
            &display_path(root),
            "rev-parse",
            "--is-inside-work-tree",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();
    match output {
        Ok(output) if output.status.success() => {
            check("git", "pass", "workspace is a Git checkout".into())
        }
        Ok(_) => check("git", "warn", "workspace is not a Git checkout".into()),
        Err(_) => check("git", "warn", "git is not available on PATH".into()),
    }
}

fn probe_local(binary: &str, root: &Path) -> Result<usize, String> {
    let mut child = Command::new(binary)
        .args(["mcp", "local", "--root", &display_path(root)])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove(usage::USAGE_ENV)
        .env_remove(usage::BUDGET_ENV)
        .spawn()
        .map_err(|error| format!("cannot start the local server: {error}"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or("local server stdin is unavailable")?;
    let stdout = child
        .stdout
        .take()
        .ok_or("local server stdout is unavailable")?;
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    let result = (|| {
        writeln!(
            stdin,
            "{}",
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-11-25",
                    "capabilities": {},
                    "clientInfo": {"name": "toolpack-doctor", "version": "1"}
                }
            })
        )
        .map_err(|error| format!("cannot write initialize: {error}"))?;
        stdin
            .flush()
            .map_err(|error| format!("cannot flush initialize: {error}"))?;
        let initialized = read_rpc(&receiver)?;
        if initialized
            .pointer("/result/protocolVersion")
            .and_then(Value::as_str)
            != Some("2025-11-25")
        {
            return Err("local server did not negotiate the MCP protocol".into());
        }
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
        )
        .map_err(|error| format!("cannot write initialized: {error}"))?;
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})
        )
        .map_err(|error| format!("cannot write tools/list: {error}"))?;
        stdin
            .flush()
            .map_err(|error| format!("cannot flush tools/list: {error}"))?;
        let listed = read_rpc(&receiver)?;
        let tools = listed
            .pointer("/result/tools")
            .and_then(Value::as_array)
            .ok_or_else(|| "local server did not return a tool list".to_owned())?;
        Ok(tools.len())
    })();
    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
    result
}

fn read_rpc(receiver: &mpsc::Receiver<std::io::Result<String>>) -> Result<Value, String> {
    let line = receiver
        .recv_timeout(PROBE_TIMEOUT)
        .map_err(|_| "local server timed out".to_owned())?
        .map_err(|error| format!("cannot read local server output: {error}"))?;
    serde_json::from_str(&line).map_err(|_| "local server stdout was not an MCP message".to_owned())
}

fn command_exists(name: &str) -> bool {
    let Some(paths) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&paths).any(|dir| {
        let plain = dir.join(name);
        if plain.is_file() {
            return true;
        }
        cfg!(windows) && dir.join(format!("{name}.exe")).is_file()
    })
}
