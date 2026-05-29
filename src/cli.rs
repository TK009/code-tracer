use crate::check::check;
use crate::config::Config;
use crate::query::{orphans, paths, show, OrphansArgs};
use crate::render::{self, Format};
use crate::scan::{force_rescan, scan, cache_path};
use crate::store::Store;
use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use std::ffi::OsString;
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(name = "trace", version, about = "Compact CLI traceability tool")]
pub struct Cli {
    /// Output format
    #[arg(long, value_enum, default_value_t = OutputFormat::Human, global = true)]
    pub format: OutputFormat,
    /// Suppress the trailing summary line
    #[arg(long, global = true)]
    pub quiet: bool,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Validate the graph
    Check {
        #[arg(long)]
        fail_on_warnings: bool,
        #[arg(long)]
        show_skipped: bool,
    },
    /// Show a single node
    Show { id: String },
    /// Show all simple paths between two nodes
    Path {
        from: String,
        to: String,
        #[arg(long, default_value_t = 8)]
        max_depth: usize,
        #[arg(long)]
        all: bool,
    },
    /// List orphan nodes
    Orphans {
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        without: Option<String>,
        #[arg(long)]
        unreferenced: bool,
    },
    /// Export the full graph
    Export {
        #[arg(long, default_value = "json")]
        kind: ExportKind,
    },
    /// Wipe the cache and rebuild from scratch
    ForceRescan,
    /// Write a starter trace.toml
    Init,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum OutputFormat { Human, Json }

impl From<OutputFormat> for Format {
    fn from(o: OutputFormat) -> Self {
        match o { OutputFormat::Human => Format::Human, OutputFormat::Json => Format::Json }
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum ExportKind { Json, Dot }

/// The subset of `Command` variants that go through the scan-then-query
/// pipeline. Splitting this out lets the inner `match` be exhaustive
/// without an `unreachable!` arm for Init/ForceRescan.
enum ScanCommand {
    Check { fail_on_warnings: bool, show_skipped: bool },
    Show { id: String },
    Path { from: String, to: String, max_depth: usize, all: bool },
    Orphans { kind: Option<String>, without: Option<String>, unreferenced: bool },
    Export { kind: ExportKind },
}

// The literal strings below are built at runtime so the source does not
// contain `REQ-<tail>` tokens; otherwise `trace check` on this repo would
// flag its own CLI strings as DANGLING_REF references. The user-visible
// output is identical.
fn starter_toml() -> String {
    let req = "REQ";
    format!(
        "# trace.toml \u{2014} see https://docs.rs/trace for full reference\n\
         [ids.prefixes]\n\
         {req} = \"requirement\"\n\
         DES = \"design\"\n\
         TST = \"test\"\n\
         \n\
         [check]\n\
         # promote = {{ ORPHAN_CODE = \"error\" }}\n"
    )
}

// implements REQ-026
fn onboarding() -> String {
    let req = "REQ";
    format!(
        "trace: no nodes found yet.\n\
         \n\
         Next steps:\n  \
         1. Define a requirement in a markdown file:\n       \
         ### {req}-1: My first requirement\n  \
         2. Reference it from code with a comment:\n       \
         // implements {req}-1\n       \
         fn foo() {{}}\n  \
         3. Re-run `trace check` to see the graph.\n\
         \n\
         Run `trace init` to write a starter trace.toml.\n"
    )
}

pub fn run<I, T>(args: I) -> ExitCode
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = match Cli::try_parse_from(args) {
        Ok(c) => c,
        Err(e) => {
            let _ = e.print();
            return ExitCode::from(2);
        }
    };
    match run_inner(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

// implements REQ-015
fn run_inner(cli: Cli) -> Result<ExitCode> {
    let root = std::env::current_dir()?;
    let format: Format = cli.format.into();

    let cfg = match Config::load_or_default(&root.join("trace.toml")) {
        Ok(c) => c,
        Err(e) => {
            let msg = format!("{e:#}");
            let issue = crate::store::Issue {
                code: "BAD_CONFIG".into(),
                severity: "error".into(),
                file: "trace.toml".into(),
                line: None,
                message: msg,
            };
            let out = match format {
                Format::Human => render::human::render_check(std::slice::from_ref(&issue)),
                Format::Json => render::json::render_check(std::slice::from_ref(&issue))?,
            };
            print!("{out}");
            return Ok(ExitCode::from(2));
        }
    };

    match cli.command {
        None => {
            let cache = cache_path(&root);
            if cache.exists() {
                let store = Store::open(&cache)?;
                if !store.all_nodes()?.is_empty() {
                    print_help();
                    return Ok(ExitCode::SUCCESS);
                }
            }
            println!("{}", onboarding());
            Ok(ExitCode::SUCCESS)
        }
        Some(Command::Init) => {
            let target = root.join("trace.toml");
            if target.exists() {
                eprintln!("trace.toml already exists at {}", target.display());
                return Ok(ExitCode::from(1));
            }
            std::fs::write(&target, starter_toml()).context("writing trace.toml")?;
            println!("wrote {}", target.display());
            Ok(ExitCode::SUCCESS)
        }
        Some(Command::ForceRescan) => {
            let mut store = Store::open(&cache_path(&root))?;
            let stats = force_rescan(&root, &mut store, &cfg)?;
            if !cli.quiet {
                let issues = check(&store, &cfg)?;
                eprintln!("{}", render::summary_line(stats.scanned, store.all_nodes()?.len(), store.all_edges()?.len(), &issues));
            }
            Ok(ExitCode::SUCCESS)
        }
        Some(cmd) => {
            // Narrow the enum so the compiler enforces exhaustiveness over
            // exactly the variants that take the scan-then-query path.
            let scan_cmd = match cmd {
                Command::Init | Command::ForceRescan => {
                    // Both variants are dispatched in earlier arms; this is
                    // dead code at runtime and only exists so the outer
                    // `match` is exhaustive.
                    unreachable!("Init/ForceRescan are handled in their own arms above")
                }
                Command::Check { fail_on_warnings, show_skipped } =>
                    ScanCommand::Check { fail_on_warnings, show_skipped },
                Command::Show { id } => ScanCommand::Show { id },
                Command::Path { from, to, max_depth, all } =>
                    ScanCommand::Path { from, to, max_depth, all },
                Command::Orphans { kind, without, unreferenced } =>
                    ScanCommand::Orphans { kind, without, unreferenced },
                Command::Export { kind } => ScanCommand::Export { kind },
            };
            let quiet = cli.quiet;
            let mut store = Store::open(&cache_path(&root))?;
            let stats = scan(&root, &mut store, &cfg)?;
            let result = match scan_cmd {
                ScanCommand::Check { fail_on_warnings, show_skipped } => {
                    let mut issues = check(&store, &cfg)?;
                    if !show_skipped {
                        issues.retain(|i| !matches!(i.code.as_str(),
                            "CASE_MISMATCH" | "SKIPPED_PREFIX"));
                    }
                    let errs = issues.iter().any(|i| i.severity == "error");
                    let warns = issues.iter().any(|i| i.severity == "warn");
                    let out = match format {
                        Format::Human => render::human::render_check(&issues),
                        Format::Json => render::json::render_check(&issues)?,
                    };
                    print!("{out}");
                    let code = if errs || (fail_on_warnings && warns) { ExitCode::from(1) } else { ExitCode::SUCCESS };
                    summary_if_needed(quiet, &store, &cfg, stats.scanned, &issues, format)?;
                    Ok::<_, anyhow::Error>(code)
                }
                ScanCommand::Show { id } => {
                    let r = show(&store, &id)?;
                    match r {
                        None => {
                            eprintln!("no node found with id {id}");
                            Ok(ExitCode::from(1))
                        }
                        Some(r) => {
                            let out = match format {
                                Format::Human => render::human::render_show(&r),
                                Format::Json => render::json::render_show(&r)?,
                            };
                            print!("{out}");
                            let issues = check(&store, &cfg)?;
                            summary_if_needed(quiet, &store, &cfg, stats.scanned, &issues, format)?;
                            Ok(ExitCode::SUCCESS)
                        }
                    }
                }
                ScanCommand::Path { from, to, max_depth, all } => {
                    let cap = if all { None } else { Some(crate::query::path::DEFAULT_PRINT_CAP) };
                    let r = paths(&store, &from, &to, max_depth, cap)?;
                    let out = match format {
                        Format::Human => render::human::render_path(&r),
                        Format::Json => render::json::render_path(&r)?,
                    };
                    print!("{out}");
                    let issues = check(&store, &cfg)?;
                    summary_if_needed(quiet, &store, &cfg, stats.scanned, &issues, format)?;
                    Ok(ExitCode::SUCCESS)
                }
                ScanCommand::Orphans { kind, without, unreferenced } => {
                    let r = orphans(&store, &OrphansArgs {
                        kind: kind.as_deref(), without: without.as_deref(), unreferenced
                    })?;
                    let out = match format {
                        Format::Human => render::human::render_orphans(&r),
                        Format::Json => render::json::render_orphans(&r)?,
                    };
                    print!("{out}");
                    let issues = check(&store, &cfg)?;
                    summary_if_needed(quiet, &store, &cfg, stats.scanned, &issues, format)?;
                    Ok(ExitCode::SUCCESS)
                }
                ScanCommand::Export { kind } => {
                    let out = match kind {
                        ExportKind::Json => export_json(&store)?,
                        ExportKind::Dot => export_dot(&store)?,
                    };
                    print!("{out}");
                    Ok(ExitCode::SUCCESS)
                }
            }?;
            Ok(result)
        }
    }
}

fn summary_if_needed(quiet: bool, store: &Store, _cfg: &Config, scanned: usize, issues: &[crate::store::Issue], format: Format) -> Result<()> {
    if quiet || matches!(format, Format::Json) { return Ok(()); }
    let n = store.all_nodes()?.len();
    let e = store.all_edges()?.len();
    eprintln!("{}", render::summary_line(scanned, n, e, issues));
    Ok(())
}

fn print_help() {
    use clap::CommandFactory;
    let mut cmd = Cli::command();
    if let Err(e) = cmd.print_help() {
        eprintln!("trace: failed to print help: {e}");
    }
    println!();
}

fn export_json(store: &Store) -> Result<String> {
    #[derive(serde::Serialize)]
    struct Graph<'a> {
        nodes: &'a [crate::store::Node],
        edges: &'a [crate::store::Edge],
        issues: &'a [crate::store::Issue],
    }
    let nodes = store.all_nodes()?;
    let edges = store.all_edges()?;
    let issues = store.all_issues()?;
    Ok(serde_json::to_string_pretty(&Graph { nodes: &nodes, edges: &edges, issues: &issues })?)
}

fn export_dot(store: &Store) -> Result<String> {
    let mut s = String::from("digraph trace {\n");
    for n in store.all_nodes()? {
        s.push_str(&format!("  \"{}\" [label=\"{}\\n({})\"];\n", n.id, n.id, n.kind));
    }
    for e in store.all_edges()? {
        s.push_str(&format!("  \"{}\" -> \"{}\" [label=\"{}\"];\n", e.src_node, e.dst_node, e.verb));
    }
    s.push_str("}\n");
    Ok(s)
}
