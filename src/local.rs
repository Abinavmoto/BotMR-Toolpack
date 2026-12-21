//! Read-only local workspace and Git views for one directory.
//!
//! Paths stay inside the configured root. Git runs as a fixed argument list,
//! never through a shell. Secret-like files and `.git` internals are refused.

use serde_json::{Value, json};
use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub const MAX_LIST_ENTRIES: usize = 200;
pub const MAX_SEARCH_HITS: usize = 50;
pub const MAX_SEARCH_FILES: usize = 2_000;
pub const MAX_READ_BYTES: usize = 64 * 1024;
pub const MAX_DIFF_BYTES: usize = 64 * 1024;
pub const MAX_DIFF_TOKENS: usize = 12_000;
pub const MAX_LOG: u32 = 50;
pub const MAX_BLAME_LINES: u32 = 80;
pub const MAX_BRANCHES: usize = 50;
pub const MAX_TREE_ENTRIES: usize = 200;
const MAX_GIT_OUTPUT: usize = 4 * 1024 * 1024;
const GIT_TIMEOUT: Duration = Duration::from_secs(15);
const SKIP_DIRS: &[&str] = &[".git", "target", "node_modules", "dist"];

#[derive(Debug, Clone)]
pub struct LocalError {
    pub code: &'static str,
    pub message: String,
}

impl LocalError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for LocalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

#[derive(Clone)]
pub struct LocalService {
    root: PathBuf,
}

impl LocalService {
    pub fn open(root: &Path) -> Result<Self, LocalError> {
        let root = fs::canonicalize(root).map_err(|_| {
            LocalError::new(
                "invalid_root",
                "The workspace root must be an existing directory.",
            )
        })?;
        if !root.is_dir() {
            return Err(LocalError::new(
                "invalid_root",
                "The workspace root must be an existing directory.",
            ));
        }
        Ok(Self { root })
    }

    pub fn root_display(&self) -> String {
        self.root
            .file_name()
            .and_then(OsStr::to_str)
            .unwrap_or("workspace")
            .to_owned()
    }

    pub fn workspace_info(&self) -> Result<Value, LocalError> {
        let git = self.git_available();
        let branch = if git {
            self.git_text(&["rev-parse", "--abbrev-ref", "HEAD"])
                .ok()
                .map(|text| text.trim().to_owned())
        } else {
            None
        };
        Ok(json!({
            "root": self.root_display(),
            "git": git,
            "branch": branch,
        }))
    }

    pub fn list_files(&self, path: Option<&str>) -> Result<Value, LocalError> {
        let directory = self.resolve_dir(path.unwrap_or(""))?;
        let mut entries = Vec::new();
        let mut omitted = 0_u64;
        let mut reader = fs::read_dir(&directory)
            .map_err(|_| LocalError::new("unreadable", "The directory could not be listed."))?;
        let mut rows = Vec::new();
        for entry in reader.by_ref() {
            let entry = entry.map_err(|_| {
                LocalError::new("unreadable", "A directory entry could not be read.")
            })?;
            rows.push(entry);
        }
        rows.sort_by_key(|entry| entry.file_name());
        for entry in rows {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                omitted += 1;
                continue;
            };
            if name == ".git" || secret_name(name) {
                omitted += 1;
                continue;
            }
            if entries.len() == MAX_LIST_ENTRIES {
                omitted += 1;
                continue;
            }
            let metadata = entry.metadata().ok();
            let kind = match metadata.as_ref() {
                Some(meta) if meta.is_dir() => "dir",
                Some(meta) if meta.is_file() => "file",
                Some(_) => "other",
                None => "unreadable",
            };
            entries.push(json!({
                "name": name,
                "kind": kind,
                "bytes": metadata.as_ref().filter(|meta| meta.is_file()).map(|meta| meta.len()),
            }));
        }
        Ok(json!({
            "root": self.root_display(),
            "path": relative_display(&self.root, &directory),
            "items": entries,
            "omitted": omitted,
            "incomplete": omitted > 0,
        }))
    }

    pub fn read_file(&self, path: &str, start_line: u32) -> Result<Value, LocalError> {
        if start_line == 0 {
            return Err(LocalError::new(
                "invalid_arguments",
                "start_line must be a positive integer.",
            ));
        }
        let file = self.resolve_file(path)?;
        let mut bytes = Vec::new();
        fs::File::open(&file)
            .and_then(|mut handle| handle.read_to_end(&mut bytes))
            .map_err(|_| LocalError::new("unreadable", "The file could not be read."))?;
        if bytes.contains(&0) {
            return Err(LocalError::new(
                "binary_file",
                "Binary files are not returned.",
            ));
        }
        let text = String::from_utf8(bytes)
            .map_err(|_| LocalError::new("binary_file", "The file is not valid UTF-8."))?;
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let start = (start_line as usize).saturating_sub(1);
        if start > lines.len() {
            return Err(LocalError::new(
                "invalid_arguments",
                "start_line is past the end of the file.",
            ));
        }
        let mut body = String::new();
        let mut returned = 0_u32;
        let mut truncated = false;
        for line in lines.iter().skip(start) {
            if body.len() + line.len() > MAX_READ_BYTES {
                truncated = true;
                break;
            }
            body.push_str(line);
            returned += 1;
        }
        let remaining = lines.len().saturating_sub(start + returned as usize);
        Ok(json!({
            "root": self.root_display(),
            "path": path,
            "start_line": start_line,
            "returned_lines": returned,
            "total_lines": lines.len(),
            "truncated": truncated || remaining > 0,
            "incomplete": truncated || remaining > 0,
            "text": body,
        }))
    }

    pub fn search_files(&self, query: &str, mode: &str) -> Result<Value, LocalError> {
        if query.is_empty() || query.len() > 200 {
            return Err(LocalError::new(
                "invalid_arguments",
                "query must contain 1 to 200 bytes.",
            ));
        }
        if !matches!(mode, "name" | "content") {
            return Err(LocalError::new(
                "invalid_arguments",
                "mode must be name or content.",
            ));
        }
        let needle = query.to_lowercase();
        let mut hits = Vec::new();
        let mut scanned = 0_usize;
        let mut skipped = 0_usize;
        let mut incomplete = false;
        self.walk(&self.root, &mut |path| {
            if hits.len() >= MAX_SEARCH_HITS || scanned >= MAX_SEARCH_FILES {
                incomplete = true;
                return false;
            }
            scanned += 1;
            let relative = relative_display(&self.root, path);
            let matched = if mode == "name" {
                path.file_name()
                    .and_then(OsStr::to_str)
                    .is_some_and(|name| name.to_lowercase().contains(&needle))
            } else {
                match file_contains(path, &needle) {
                    ContentScan::Match => true,
                    ContentScan::Miss => false,
                    ContentScan::Skipped => {
                        skipped += 1;
                        incomplete = true;
                        false
                    }
                }
            };
            if matched {
                hits.push(json!({"path": relative}));
            }
            true
        })?;
        Ok(json!({
            "root": self.root_display(),
            "query": query,
            "mode": mode,
            "items": hits,
            "scanned_files": scanned,
            "skipped_files": skipped,
            "incomplete": incomplete,
        }))
    }

    pub fn git_status(&self) -> Result<Value, LocalError> {
        let text =
            self.git_text(&["status", "--porcelain=v1", "-b", "--untracked-files=normal"])?;
        let mut branch = None;
        let mut upstream = None;
        let mut items = Vec::new();
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("## ") {
                let (name, tracking) = rest.split_once("...").unwrap_or((rest, ""));
                branch = Some(name.to_owned());
                if !tracking.is_empty() {
                    upstream = Some(tracking.to_owned());
                }
                continue;
            }
            if line.len() < 4 {
                continue;
            }
            let code = line[..2].to_owned();
            let path = line[3..].to_owned();
            items.push(json!({"code": code, "path": path}));
        }
        Ok(json!({
            "root": self.root_display(),
            "branch": branch,
            "upstream": upstream,
            "changed": items.len(),
            "items": items,
        }))
    }

    pub fn git_log(&self, limit: u32, path: Option<&str>) -> Result<Value, LocalError> {
        if !(1..=MAX_LOG).contains(&limit) {
            return Err(LocalError::new("invalid_arguments", "limit must be 1..50."));
        }
        let format = "--format=%H%x09%an%x09%aI%x09%s";
        let limit_arg = format!("-n{limit}");
        let mut args = vec!["log", &limit_arg, format];
        let relative;
        if let Some(path) = path {
            relative = self.resolve_git_path(path)?;
            args.push("--");
            args.push(&relative);
        }
        let text = self.git_text(&args)?;
        let mut items = Vec::new();
        for line in text.lines() {
            let mut parts = line.splitn(4, '\t');
            let (Some(sha), Some(author), Some(date), Some(subject)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                return Err(LocalError::new(
                    "invalid_response",
                    "Git log output was malformed.",
                ));
            };
            items.push(json!({
                "sha": sha,
                "author": author,
                "date": date,
                "subject": subject,
            }));
        }
        Ok(json!({
            "root": self.root_display(),
            "items": items,
        }))
    }

    pub fn git_diff(&self, path: Option<&str>, staged: bool) -> Result<Value, LocalError> {
        let mut args = vec!["diff", "--no-ext-diff", "--no-textconv"];
        if staged {
            args.push("--cached");
        }
        let relative;
        if let Some(path) = path {
            relative = self.resolve_git_path(path)?;
            args.push("--");
            args.push(&relative);
        }
        let diff = self.git_text(&args)?;
        bound_diff(self.root_display(), path, staged, diff)
    }

    pub fn git_branches(&self) -> Result<Value, LocalError> {
        let text = self.git_text(&[
            "for-each-ref",
            "--format=%(refname:short)%09%(HEAD)%09%(objectname:short)",
            "refs/heads",
        ])?;
        let mut items = Vec::new();
        for line in text.lines() {
            let mut parts = line.splitn(3, '\t');
            let (Some(name), Some(head), Some(sha)) = (parts.next(), parts.next(), parts.next())
            else {
                return Err(LocalError::new(
                    "invalid_response",
                    "Git branch output was malformed.",
                ));
            };
            if items.len() == MAX_BRANCHES {
                break;
            }
            items.push(json!({
                "name": name,
                "current": head.trim() == "*",
                "sha": sha,
            }));
        }
        let incomplete = text.lines().count() > items.len();
        Ok(json!({
            "root": self.root_display(),
            "items": items,
            "incomplete": incomplete,
        }))
    }

    pub fn git_blame(
        &self,
        path: &str,
        start_line: u32,
        end_line: u32,
    ) -> Result<Value, LocalError> {
        if start_line == 0 || end_line < start_line || end_line - start_line + 1 > MAX_BLAME_LINES {
            return Err(LocalError::new(
                "invalid_arguments",
                "blame a range of 1 to 80 lines, with end_line at or after start_line.",
            ));
        }
        self.resolve_file(path)?;
        let range = format!("{start_line},{end_line}");
        let text = self.git_text(&["blame", "--line-porcelain", "-L", &range, "--", path])?;
        let mut items = Vec::new();
        let mut sha = String::new();
        let mut author = String::new();
        let mut line_no = 0_u32;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix('\t') {
                items.push(json!({
                    "line": line_no,
                    "sha": sha,
                    "author": author,
                    "text": rest,
                }));
                continue;
            }
            if let Some(rest) = line.strip_prefix("author ") {
                author = rest.to_owned();
                continue;
            }
            let mut parts = line.split(' ');
            if let (Some(candidate), Some(_original), Some(final_line)) =
                (parts.next(), parts.next(), parts.next())
                && candidate.len() == 40
                && candidate.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                sha = candidate.to_owned();
                line_no = final_line.parse().unwrap_or(0);
            }
        }
        Ok(json!({
            "root": self.root_display(),
            "path": path,
            "start_line": start_line,
            "end_line": end_line,
            "items": items,
        }))
    }

    pub fn file_info(&self, path: &str) -> Result<Value, LocalError> {
        let resolved = self.resolve_existing(path)?;
        let metadata = fs::metadata(&resolved)
            .map_err(|_| LocalError::new("unreadable", "The path could not be inspected."))?;
        let kind = if metadata.is_dir() {
            "dir"
        } else if metadata.is_file() {
            "file"
        } else {
            "other"
        };
        let mut lines = None;
        let mut binary = false;
        if metadata.is_file() && metadata.len() <= 1024 * 1024 {
            let bytes = fs::read(&resolved)
                .map_err(|_| LocalError::new("unreadable", "The file could not be read."))?;
            binary = bytes.contains(&0);
            if !binary {
                lines = std::str::from_utf8(&bytes)
                    .ok()
                    .map(|text| text.lines().count());
            }
        }
        Ok(json!({
            "root": self.root_display(),
            "path": path,
            "kind": kind,
            "bytes": metadata.len(),
            "lines": lines,
            "binary": binary,
        }))
    }

    pub fn list_tree(&self, path: Option<&str>, depth: u32) -> Result<Value, LocalError> {
        if !(1..=3).contains(&depth) {
            return Err(LocalError::new("invalid_arguments", "depth must be 1..3."));
        }
        let start = self.resolve_dir(path.unwrap_or(""))?;
        let mut items = Vec::new();
        let mut omitted = 0_u64;
        self.collect_tree(&start, depth, &mut items, &mut omitted)?;
        Ok(json!({
            "root": self.root_display(),
            "path": relative_display(&self.root, &start),
            "depth": depth,
            "items": items,
            "omitted": omitted,
            "incomplete": omitted > 0,
        }))
    }

    fn collect_tree(
        &self,
        directory: &Path,
        depth: u32,
        items: &mut Vec<Value>,
        omitted: &mut u64,
    ) -> Result<(), LocalError> {
        let mut entries = Vec::new();
        for entry in fs::read_dir(directory)
            .map_err(|_| LocalError::new("unreadable", "The directory could not be listed."))?
        {
            entries.push(entry.map_err(|_| {
                LocalError::new("unreadable", "A directory entry could not be read.")
            })?);
        }
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                *omitted += 1;
                continue;
            };
            if name == ".git" || SKIP_DIRS.contains(&name) || secret_name(name) {
                *omitted += 1;
                continue;
            }
            if items.len() == MAX_TREE_ENTRIES {
                *omitted += 1;
                continue;
            }
            let path = entry.path();
            let Ok(resolved) = fs::canonicalize(&path) else {
                *omitted += 1;
                continue;
            };
            if !resolved.starts_with(&self.root) {
                *omitted += 1;
                continue;
            }
            let metadata = fs::metadata(&resolved).ok();
            let kind = match metadata.as_ref() {
                Some(meta) if meta.is_dir() => "dir",
                Some(meta) if meta.is_file() => "file",
                _ => "other",
            };
            items.push(json!({
                "path": relative_display(&self.root, &resolved),
                "kind": kind,
            }));
            if kind == "dir" && depth > 1 {
                self.collect_tree(&resolved, depth - 1, items, omitted)?;
            }
        }
        Ok(())
    }

    pub fn git_show(&self, sha: &str) -> Result<Value, LocalError> {
        if !(7..=40).contains(&sha.len()) || !sha.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(LocalError::new(
                "invalid_arguments",
                "sha must be 7 to 40 hexadecimal characters.",
            ));
        }
        let header = self.git_text(&["show", "-s", "--format=%H%x09%an%x09%aI%x09%s", sha])?;
        let mut parts = header.trim().splitn(4, '\t');
        let (Some(full), Some(author), Some(date), Some(subject)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(LocalError::new("not_found", "The commit was not found."));
        };
        let diff = self.git_text(&["show", "--no-ext-diff", "--no-textconv", "--format=", sha])?;
        let mut value = bound_diff(self.root_display(), None, false, diff)?;
        if let Some(object) = value.as_object_mut() {
            object.insert("sha".into(), json!(full));
            object.insert("author".into(), json!(author));
            object.insert("date".into(), json!(date));
            object.insert("subject".into(), json!(subject));
        }
        fit_diff_response(value)
    }

    fn git_available(&self) -> bool {
        self.root.join(".git").exists()
    }

    fn git_text(&self, args: &[&str]) -> Result<String, LocalError> {
        if !self.git_available() {
            return Err(LocalError::new(
                "not_a_repository",
                "The workspace root is not a Git repository.",
            ));
        }
        let mut command = Command::new("git");
        command
            .arg("-C")
            .arg(&self.root)
            .arg("--no-pager")
            .arg("-c")
            .arg("core.quotepath=false")
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE");
        let mut child = command
            .spawn()
            .map_err(|_| LocalError::new("git_unavailable", "Git could not be started."))?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| LocalError::new("git_unavailable", "Git output could not be read."))?;
        let mut stderr = child
            .stderr
            .take()
            .ok_or_else(|| LocalError::new("git_unavailable", "Git output could not be read."))?;
        // Read both pipes while Git runs. Waiting for exit first can fill the
        // pipe buffer and stall a large diff until the timeout.
        let stdout_reader = thread::spawn(move || read_capped(&mut stdout, MAX_GIT_OUTPUT + 1));
        let stderr_reader = thread::spawn(move || read_capped(&mut stderr, 64 * 1024));
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() > GIT_TIMEOUT => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    return Err(LocalError::new(
                        "git_timeout",
                        "Git did not finish within 15 seconds.",
                    ));
                }
                Ok(None) => thread::sleep(Duration::from_millis(20)),
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    return Err(LocalError::new(
                        "git_unavailable",
                        "Git could not be started.",
                    ));
                }
            }
        };
        let stdout = stdout_reader
            .join()
            .map_err(|_| LocalError::new("git_unavailable", "Git output could not be read."))?
            .map_err(|_| LocalError::new("git_unavailable", "Git output could not be read."))?;
        let _ = stderr_reader.join();
        if stdout.len() > MAX_GIT_OUTPUT {
            return Err(LocalError::new(
                "response_too_large",
                "Git returned more than 4 MiB. Narrow the path or commit.",
            ));
        }
        if !status.success() {
            return Err(LocalError::new(
                "git_failed",
                "Git could not complete that read.",
            ));
        }
        String::from_utf8(stdout)
            .map_err(|_| LocalError::new("invalid_response", "Git output was not UTF-8."))
    }

    fn resolve_git_path(&self, path: &str) -> Result<String, LocalError> {
        let relative = safe_relative(path)?;
        let joined = self.root.join(&relative);
        if joined.symlink_metadata().is_ok() {
            self.resolve_existing(path)?;
        } else {
            let mut ancestor = joined.parent();
            while let Some(directory) = ancestor {
                if directory.symlink_metadata().is_ok() {
                    let resolved = fs::canonicalize(directory)
                        .map_err(|_| LocalError::new("not_found", "The path was not found."))?;
                    if !resolved.starts_with(&self.root) {
                        return Err(LocalError::new(
                            "path_escape",
                            "The path leaves the workspace root.",
                        ));
                    }
                    break;
                }
                ancestor = directory.parent();
            }
        }
        Ok(relative.to_string_lossy().replace('\\', "/"))
    }

    fn resolve_dir(&self, path: &str) -> Result<PathBuf, LocalError> {
        if path.is_empty() {
            return Ok(self.root.clone());
        }
        let resolved = self.resolve_existing(path)?;
        if !resolved.is_dir() {
            return Err(LocalError::new("not_found", "The path is not a directory."));
        }
        Ok(resolved)
    }

    fn resolve_file(&self, path: &str) -> Result<PathBuf, LocalError> {
        let resolved = self.resolve_existing(path)?;
        if !resolved.is_file() {
            return Err(LocalError::new("not_found", "The path is not a file."));
        }
        Ok(resolved)
    }

    fn resolve_existing(&self, path: &str) -> Result<PathBuf, LocalError> {
        let relative = safe_relative(path)?;
        let joined = self.root.join(&relative);
        let resolved = fs::canonicalize(&joined)
            .map_err(|_| LocalError::new("not_found", "The path was not found."))?;
        if !resolved.starts_with(&self.root) {
            return Err(LocalError::new(
                "path_escape",
                "The path leaves the workspace root.",
            ));
        }
        if resolved
            .strip_prefix(&self.root)
            .ok()
            .is_some_and(|tail| tail.components().any(|part| part.as_os_str() == ".git"))
        {
            return Err(LocalError::new(
                "refused",
                "Git internals are available only through the Git tools.",
            ));
        }
        if resolved
            .file_name()
            .and_then(OsStr::to_str)
            .is_some_and(secret_name)
        {
            return Err(LocalError::new(
                "refused",
                "Secret-like files are not returned.",
            ));
        }
        Ok(resolved)
    }

    fn walk(
        &self,
        directory: &Path,
        visit: &mut impl FnMut(&Path) -> bool,
    ) -> Result<(), LocalError> {
        let mut stack = vec![directory.to_path_buf()];
        while let Some(current) = stack.pop() {
            let entries = fs::read_dir(&current)
                .map_err(|_| LocalError::new("unreadable", "A directory could not be searched."))?;
            for entry in entries {
                let entry = entry.map_err(|_| {
                    LocalError::new("unreadable", "A directory entry could not be read.")
                })?;
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                if SKIP_DIRS.contains(&name) || secret_name(name) {
                    continue;
                }
                let path = entry.path();
                let Ok(resolved) = fs::canonicalize(&path) else {
                    continue;
                };
                if !resolved.starts_with(&self.root) {
                    continue;
                }
                let Ok(metadata) = fs::metadata(&resolved) else {
                    continue;
                };
                if metadata.is_dir() {
                    stack.push(resolved);
                } else if metadata.is_file() && !visit(&resolved) {
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}

fn safe_relative(path: &str) -> Result<PathBuf, LocalError> {
    if path.is_empty() || path.len() > 400 {
        return Err(LocalError::new(
            "invalid_arguments",
            "path must be a relative path inside the workspace.",
        ));
    }
    let candidate = Path::new(path);
    if candidate.is_absolute() {
        return Err(LocalError::new(
            "path_escape",
            "Absolute paths are not accepted.",
        ));
    }
    let mut clean = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::Normal(part) => {
                if part == ".git" {
                    return Err(LocalError::new(
                        "refused",
                        "Git internals are available only through the Git tools.",
                    ));
                }
                if part.to_str().is_some_and(secret_name) {
                    return Err(LocalError::new(
                        "refused",
                        "Secret-like files are not returned.",
                    ));
                }
                clean.push(part);
            }
            Component::CurDir => {}
            _ => {
                return Err(LocalError::new(
                    "path_escape",
                    "The path leaves the workspace root.",
                ));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(LocalError::new(
            "invalid_arguments",
            "path must be a relative path inside the workspace.",
        ));
    }
    Ok(clean)
}

fn secret_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == ".env"
        || lower.starts_with(".env.")
        || matches!(
            lower.as_str(),
            "id_rsa" | "id_ed25519" | "id_ecdsa" | "credentials" | "credentials.json"
        )
}

fn relative_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .ok()
        .and_then(|tail| tail.to_str())
        .unwrap_or("")
        .replace('\\', "/")
}

fn read_capped(reader: &mut impl Read, keep: usize) -> std::io::Result<Vec<u8>> {
    let mut kept = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            return Ok(kept);
        }
        if kept.len() < keep {
            let room = keep - kept.len();
            kept.extend_from_slice(&chunk[..read.min(room)]);
        }
    }
}

enum ContentScan {
    Match,
    Miss,
    Skipped,
}

fn file_contains(path: &Path, needle: &str) -> ContentScan {
    let Ok(metadata) = fs::metadata(path) else {
        return ContentScan::Skipped;
    };
    if metadata.len() > 256 * 1024 {
        return ContentScan::Skipped;
    }
    let Ok(bytes) = fs::read(path) else {
        return ContentScan::Skipped;
    };
    if bytes.contains(&0) {
        return ContentScan::Skipped;
    }
    match String::from_utf8(bytes) {
        Ok(text) if text.to_lowercase().contains(needle) => ContentScan::Match,
        Ok(_) => ContentScan::Miss,
        Err(_) => ContentScan::Skipped,
    }
}

fn bound_diff(
    root: String,
    path: Option<&str>,
    staged: bool,
    diff: String,
) -> Result<Value, LocalError> {
    fit_diff_response(json!({
        "root": root,
        "path": path,
        "staged": staged,
        "truncated": false,
        "incomplete": false,
        "diff": diff,
    }))
}

fn fit_diff_response(mut value: Value) -> Result<Value, LocalError> {
    let mut text = value["diff"].as_str().unwrap_or("").to_owned();
    let mut truncated = value["truncated"].as_bool().unwrap_or(false);
    if text.len() > MAX_DIFF_BYTES {
        text = clip_utf8(&text, MAX_DIFF_BYTES);
        truncated = true;
    }
    text = clip_to_token_budget(&text, MAX_DIFF_TOKENS, &mut truncated);
    loop {
        value["diff"] = json!(text);
        value["truncated"] = json!(truncated);
        value["incomplete"] = json!(truncated || value["incomplete"].as_bool().unwrap_or(false));
        let encoded = value.to_string();
        let tokens = crate::report::measure(&encoded, "o200k_base")
            .map(|metrics| metrics.tokens)
            .unwrap_or(usize::MAX);
        if tokens <= MAX_DIFF_TOKENS {
            return Ok(value);
        }
        if text.is_empty() {
            return Err(LocalError::new(
                "response_too_large",
                "The diff response exceeds its 12,000-token budget.",
            ));
        }
        let next = text.len().saturating_mul(3) / 4;
        text = clip_utf8(&text, next.min(text.len().saturating_sub(1)));
        truncated = true;
    }
}

fn clip_to_token_budget(text: &str, max_tokens: usize, truncated: &mut bool) -> String {
    let tokens = crate::report::measure(text, "o200k_base")
        .map(|metrics| metrics.tokens)
        .unwrap_or(usize::MAX);
    if tokens <= max_tokens {
        return text.to_owned();
    }
    *truncated = true;
    let mut low = 0;
    let mut high = text.len();
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        let candidate = clip_utf8(text, middle);
        let candidate_tokens = crate::report::measure(&candidate, "o200k_base")
            .map(|metrics| metrics.tokens)
            .unwrap_or(usize::MAX);
        if candidate_tokens <= max_tokens {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    let mut clipped = clip_utf8(text, low);
    while !clipped.is_empty()
        && crate::report::measure(&clipped, "o200k_base")
            .map(|metrics| metrics.tokens > max_tokens)
            .unwrap_or(true)
    {
        clipped = clip_utf8(&clipped, clipped.len() - 1);
    }
    clipped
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_parent_and_absolute_paths() {
        assert!(safe_relative("../secret").is_err());
        assert!(safe_relative("/etc/passwd").is_err());
        assert!(safe_relative(".git/config").is_err());
        assert!(safe_relative(".env").is_err());
        assert_eq!(
            safe_relative("src/main.rs").unwrap(),
            PathBuf::from("src/main.rs")
        );
    }
}
