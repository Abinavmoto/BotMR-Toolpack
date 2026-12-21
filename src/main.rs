mod demo;
mod setup;

use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use toolpack::{input, model::Policy, projection, report};

#[derive(Parser)]
#[command(
    name = "toolpack",
    version,
    about = "Smaller AI tool responses, checked against explicit contracts."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Measure a compact issue list and one full detail using embedded offline data.
    Demo {
        #[arg(long)]
        json: bool,
    },
    /// Run a local, read-only MCP connector over standard input/output.
    Mcp {
        #[command(subcommand)]
        command: McpCommand,
    },
    /// Count UTF-8 bytes and named-encoder tokens; '-' reads stdin.
    Measure {
        file: PathBuf,
        #[arg(long, default_value = "o200k_base")]
        encoding: String,
        #[arg(long)]
        json: bool,
    },
    /// Create an explicit JSON view plus original, policy and reports in a new directory.
    Optimize {
        file: PathBuf,
        #[arg(long)]
        policy: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = "o200k_base")]
        encoding: String,
    },
    /// Check a candidate against the declared view, required facts and budgets.
    Verify {
        original: PathBuf,
        candidate: PathBuf,
        #[arg(long)]
        policy: PathBuf,
        #[arg(long, default_value = "o200k_base")]
        encoding: String,
        #[arg(long)]
        json: bool,
    },
    /// Run a fixture suite. Expected failures prove broken optimizations are rejected.
    Test {
        file: PathBuf,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        report: Option<PathBuf>,
    },
    /// Preview local MCP client setup. Writes files only with --yes.
    Init {
        /// Project directory. Defaults to the current directory.
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// Client to configure. Repeatable. Defaults to detected clients.
        #[arg(long = "client")]
        clients: Vec<String>,
        /// Binary path written into client config. Defaults to this executable.
        #[arg(long)]
        binary: Option<PathBuf>,
        /// Also add a read-only GitHub server for owner/name.
        #[arg(long)]
        github: Option<String>,
        /// Optional o200k_base response budget stored in the client environment.
        #[arg(long)]
        max_tokens: Option<usize>,
        /// Write the previewed configuration.
        #[arg(long)]
        yes: bool,
        /// Replace an existing Toolpack server entry that differs from this plan.
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
    /// Check the local binary, client configuration, and workspace server.
    Doctor {
        /// Project directory. Defaults to the current directory.
        #[arg(long, default_value = ".")]
        root: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Summarize local MCP response sizes recorded by a configured server.
    Stats {
        /// Project directory. Defaults to the current directory.
        #[arg(long, default_value = ".")]
        root: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Preview removal of Toolpack client entries. Writes only with --yes.
    Uninstall {
        /// Project directory. Defaults to the current directory.
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// Client to update. Repeatable. Defaults to every supported client.
        #[arg(long = "client")]
        clients: Vec<String>,
        /// Remove the Toolpack client entries.
        #[arg(long)]
        yes: bool,
        /// Also delete .toolpack usage records.
        #[arg(long)]
        purge_stats: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum McpCommand {
    /// Expose checked issue lists and explicit issue details for one repository.
    Github {
        /// Exactly one GitHub repository in owner/name form.
        #[arg(long)]
        repo: String,
        /// Use a synthetic fixture instead of making any network requests.
        #[arg(long)]
        fixture: Option<PathBuf>,
    },
    /// Expose read-only Git and file tools for one local workspace.
    Local {
        /// Workspace directory. Paths cannot leave this root.
        #[arg(long)]
        root: PathBuf,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Suite {
    version: u32,
    #[serde(default = "default_encoding")]
    encoding: String,
    cases: Vec<Case>,
}
fn default_encoding() -> String {
    "o200k_base".into()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    original: PathBuf,
    candidate: Option<PathBuf>,
    policy: PathBuf,
    #[serde(default)]
    expect: Expectation,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Expectation {
    #[default]
    Pass,
    Fail,
}

#[derive(Serialize)]
struct CaseResult {
    name: String,
    expected: Expectation,
    passed: bool,
    evaluation: Option<report::Report>,
    error: Option<String>,
}
#[derive(Serialize)]
struct SuiteReport {
    schema_version: u32,
    encoding: String,
    passed: bool,
    cases: Vec<CaseResult>,
}

fn json<T: Serialize>(value: &T) -> Result<String, String> {
    serde_json::to_string_pretty(value).map_err(|e| e.to_string())
}
fn policy_from(raw: &str) -> Result<Policy, String> {
    let policy: Policy = serde_json::from_value(input::parse_json(raw)?)
        .map_err(|e| format!("invalid policy: {e}"))?;
    projection::validate_policy(&policy)?;
    Ok(policy)
}
fn load_policy(path: &Path) -> Result<Policy, String> {
    policy_from(&input::read_text(path)?)
}

fn new_file(path: &Path, content: &[u8]) -> Result<(), String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|e| format!("cannot create {}: {e}", path.display()))?;
    if let Err(e) = file.write_all(content).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(format!("cannot write {}: {e}", path.display()));
    }
    Ok(())
}

fn new_private_dir(path: &Path) -> Result<(), String> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path).map_err(|e| {
        format!(
            "cannot create output directory {}: {e}; choose a new path",
            path.display()
        )
    })
}

fn run_case(case: &Case, parent: &Path, encoding: &str) -> Result<report::Report, String> {
    let original = input::read_text(&parent.join(&case.original))?;
    let policy = load_policy(&parent.join(&case.policy))?;
    let candidate = if let Some(path) = &case.candidate {
        input::read_text(&parent.join(path))?
    } else {
        serde_json::to_string(&projection::project(&input::parse_json(&original)?, &policy)?.value)
            .map_err(|e| e.to_string())?
    };
    report::evaluate(&original, &candidate, &policy, encoding)
}

fn run(cli: Cli) -> Result<u8, String> {
    match cli.command {
        Command::Demo { json } => {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .build()
                .map_err(|_| "cannot initialize the demo runtime".to_owned())?;
            runtime.block_on(demo::run(json))?;
            Ok(0)
        }
        Command::Mcp {
            command: McpCommand::Github { repo, fixture },
        } => {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .map_err(|_| "cannot initialize the MCP runtime".to_owned())?;
            runtime.block_on(async {
                let service = match fixture {
                    Some(path) => toolpack::github::GithubService::fixture(&repo, &path),
                    None => toolpack::github::GithubService::live(
                        &repo,
                        std::env::var("GITHUB_TOKEN").ok(),
                    ),
                }
                .map_err(|error| error.to_string())?;
                toolpack::mcp::serve(service).await?;
                Ok(0)
            })
        }
        Command::Mcp {
            command: McpCommand::Local { root },
        } => {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .map_err(|_| "cannot initialize the MCP runtime".to_owned())?;
            runtime.block_on(async {
                let service = toolpack::local::LocalService::open(&root)
                    .map_err(|error| error.to_string())?;
                toolpack::local_mcp::serve(service).await?;
                Ok(0)
            })
        }
        Command::Measure {
            file,
            encoding,
            json: as_json,
        } => {
            let metrics = report::measure(&input::read_text(&file)?, &encoding)?;
            if as_json {
                println!(
                    "{}",
                    json(
                        &serde_json::json!({"encoding":encoding,"representation":"supplied UTF-8 text; not provider billing","metrics":metrics})
                    )?
                );
            } else {
                println!(
                    "{} bytes | {} tokens ({encoding})\nSupplied UTF-8 text; not provider billing.\nSHA-256: {}",
                    metrics.bytes, metrics.tokens, metrics.sha256
                );
            }
            Ok(0)
        }
        Command::Optimize {
            file,
            policy,
            out,
            encoding,
        } => {
            // Fully evaluate before creating any directory. No partially parsed
            // input or invalid policy is written as an apparent successful run.
            let original = input::read_text(&file)?;
            let policy = load_policy(&policy)?;
            let value = input::parse_json(&original)?;
            let projected = projection::project(&value, &policy)?;
            let candidate = serde_json::to_string(&projected.value).map_err(|e| e.to_string())?;
            let result = report::evaluate(&original, &candidate, &policy, &encoding)?;
            let report_json = json(&result)? + "\n";
            let report_md = report::markdown(&result);
            let policy_json = json(&policy)? + "\n";
            new_private_dir(&out)?;
            let files = [
                ("original.json", original.as_bytes()),
                ("optimized.json", candidate.as_bytes()),
                ("policy.json", policy_json.as_bytes()),
                ("report.json", report_json.as_bytes()),
                ("report.md", report_md.as_bytes()),
            ];
            for (name, data) in files {
                if let Err(error) = new_file(&out.join(name), data) {
                    return Err(format!(
                        "{error}; partial run remains at {} for inspection",
                        out.display()
                    ));
                }
            }
            print!("{report_md}");
            println!(
                "\nSaved original, optimized view, policy and reports to {}",
                out.display()
            );
            Ok(if result.passed { 0 } else { 3 })
        }
        Command::Verify {
            original,
            candidate,
            policy,
            encoding,
            json: as_json,
        } => {
            if original == Path::new("-") && candidate == Path::new("-") {
                return Err("only one input can read stdin".into());
            }
            let policy = load_policy(&policy)?;
            let result = report::evaluate(
                &input::read_text(&original)?,
                &input::read_text(&candidate)?,
                &policy,
                &encoding,
            )?;
            if as_json {
                println!("{}", json(&result)?);
            } else {
                print!("{}", report::markdown(&result));
            }
            Ok(if result.passed { 0 } else { 3 })
        }
        Command::Test {
            file,
            json: as_json,
            report: output,
        } => {
            let suite: Suite =
                serde_json::from_value(input::parse_json(&input::read_text(&file)?)?)
                    .map_err(|e| format!("invalid suite: {e}"))?;
            if suite.version != 1 || suite.cases.is_empty() {
                return Err("suite needs version 1 and at least one case".into());
            }
            // Validate the encoder even if every case has a malformed input.
            report::measure("", &suite.encoding)?;
            let parent = file.parent().unwrap_or(Path::new("."));
            let mut names = std::collections::BTreeSet::new();
            let mut cases = Vec::new();
            for case in suite.cases {
                if case.name.trim().is_empty() || !names.insert(case.name.clone()) {
                    return Err("suite case names must be nonempty and unique".into());
                }
                let result = run_case(&case, parent, &suite.encoding);
                let (passed, evaluation, error) = match result {
                    Ok(evaluation) => {
                        let passed = match case.expect {
                            Expectation::Pass => evaluation.passed,
                            Expectation::Fail => !evaluation.passed,
                        };
                        (passed, Some(evaluation), None)
                    }
                    Err(error) => (false, None, Some(error)),
                };
                cases.push(CaseResult {
                    name: case.name,
                    expected: case.expect,
                    passed,
                    evaluation,
                    error,
                });
            }
            let summary = SuiteReport {
                schema_version: 1,
                encoding: suite.encoding,
                passed: cases.iter().all(|c| c.passed),
                cases,
            };
            let output_json = json(&summary)? + "\n";
            if let Some(path) = output {
                new_file(&path, output_json.as_bytes())?;
            }
            if as_json {
                print!("{output_json}");
            } else {
                for c in &summary.cases {
                    println!(
                        "{} {} (expected {:?})",
                        if c.passed { "PASS" } else { "FAIL" },
                        c.name,
                        c.expected
                    );
                    if let Some(error) = &c.error {
                        println!("  input error: {error}");
                    }
                    if let Some(evaluation) = &c.evaluation {
                        println!(
                            "  {} -> {} tokens; {} contract/budget violations",
                            evaluation.original.tokens,
                            evaluation.candidate.tokens,
                            evaluation.violations.len()
                        );
                    }
                }
                println!(
                    "\n{} / {} cases matched their expectation.",
                    summary.cases.iter().filter(|c| c.passed).count(),
                    summary.cases.len()
                );
            }
            Ok(if summary.passed { 0 } else { 3 })
        }
        Command::Init {
            root,
            clients,
            binary,
            github,
            max_tokens,
            yes,
            force,
            json,
        } => setup::init(setup::InitOptions {
            root,
            clients,
            binary,
            github,
            max_tokens,
            yes,
            force,
            json,
        }),
        Command::Doctor { root, json } => setup::doctor(setup::DoctorOptions { root, json }),
        Command::Stats { root, json } => setup::stats(setup::StatsOptions { root, json }),
        Command::Uninstall {
            root,
            clients,
            yes,
            purge_stats,
            json,
        } => setup::uninstall(setup::UninstallOptions {
            root,
            clients,
            yes,
            purge_stats,
            json,
        }),
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(2)
        }
    }
}
