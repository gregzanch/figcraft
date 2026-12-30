//! `figcraft-cli`: FigCraft without a window. Inspect, export, convert and render documents, run
//! command scripts, list commands, serve MCP on stdio, publish code connect mappings to a design file
//! and measure performance. Nothing here opens a network connection. `run` is the whole program, so it can be tested in-process as well as through the binary. The conventions are
//! RFC-0018's: exit 0, 1 (a command failed) or 2 (a usage error), results on stdout,
//! `error: <message>` on stderr.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

/// Writes a line to `$io.out`. A closed pipe (`figcraft-cli commands | head`) is not worth an error:
/// the rest of the output is dropped.
macro_rules! outln {
    ($io:expr) => {
        drop(writeln!($io.out))
    };
    ($io:expr, $($arg:tt)*) => {
        drop(writeln!($io.out, $($arg)*))
    };
}

/// Writes a line to `$io.err`.
macro_rules! errln {
    ($io:expr, $($arg:tt)*) => {
        drop(writeln!($io.err, $($arg)*))
    };
}

mod args;
mod diff;
mod files;
mod perf;

use std::ffi::OsString;
use std::io::Write;

use args::{Cli, Command, ConnectCommand, McpArgs, RootArgs};
use serde_json::{Value, json};

/// The automation roots a file subcommand was given, if any. Omitting both leaves the run
/// unconfined, as before; giving either confines every file the subcommand touches (#833).
fn roots_of(r: &RootArgs) -> CliResult<Option<figcraft_engine::file_access::Roots>> {
    if r.automation_read_root.is_empty() && r.automation_write_root.is_empty() {
        return Ok(None);
    }
    Ok(Some(figcraft_engine::file_access::Roots::new(&r.automation_read_root, &r.automation_write_root).map_err(CliError::Failed)?))
}

/// Runs `f` confined to the roots `r` carries.
fn confined<R>(r: &RootArgs, f: impl FnOnce() -> CliResult<R>) -> CliResult<R> {
    let roots = roots_of(r)?.map(std::sync::Arc::new);
    figcraft_engine::file_access::confined(roots.as_ref(), f)
}

/// Why a command did not succeed. The variant is the exit code: a usage error is 2, a failure 1.
#[derive(Debug, thiserror::Error)]
pub enum CliError {
    /// Bad arguments found after parsing (an output extension no format writes): exit code 2.
    #[error("{0}")]
    Usage(String),
    /// The operation failed: exit code 1.
    #[error("{0}")]
    Failed(String),
}

/// The two output streams a command writes to: results to `out`, diagnostics to `err`.
pub(crate) struct Io<'a> {
    pub(crate) out: &'a mut dyn Write,
    pub(crate) err: &'a mut dyn Write,
}

impl From<String> for CliError {
    fn from(s: String) -> Self {
        CliError::Failed(s)
    }
}

pub type CliResult<T> = Result<T, CliError>;

fn dispatch(cli: Cli, io: &mut Io) -> CliResult<i32> {
    check(&cli.command)?;
    // MCP is always confined (AGENTS.md: agent entry points refuse to start without both roots);
    // checked before the fonts are scanned, so a usage error comes back at once.
    let mcp_roots = match &cli.command {
        Command::Mcp(a) => Some(mcp_roots(a)?),
        _ => None,
    };
    if !cli.no_system_fonts {
        // Text lays out with the installed fonts, like the desktop app, so headless renders and
        // auto layout sizes match what users see.
        figcraft_text::scan_system_fonts_on_demand();
    } else {
        // Nothing scans them then, not even a `.sketch` import matching its fonts.
        figcraft_text::opt_out_of_system_fonts();
    }
    match cli.command {
        Command::Info(a) => confined(&a.roots, || files::info(&a.file, a.json, io)),
        Command::Diff(a) => confined(&a.roots, || diff::diff(&a.a, &a.b, a.json, io)),
        Command::Export(a) => {
            let target = files::Target {
                print: a.print(),
                vd_compat: a.vd_compat,
                scale: a.scale.scale,
                format: a.format,
                page: a.page,
                node: a.node,
                strict: a.strict,
                layout: a.layout,
            };
            confined(&a.roots, || files::export(&a.file, &a.out, &target, io))
        }
        Command::Convert(a) => confined(&a.roots, || files::convert(&a.input, &a.output, &a.library, a.strict, io)),
        Command::Render(a) => confined(&a.roots, || files::render(&a.file, &a.out, a.scale.scale, a.page.as_deref(), io)),
        Command::Run(a) => confined(&a.roots, || files::run_script(&a.script, a.input.as_deref(), a.out.as_deref(), a.strict, io)),
        Command::Commands(a) => commands(&a, io),
        Command::Mcp(_) => mcp(mcp_roots.ok_or_else(|| CliError::Failed("mcp has no roots".into()))?, io),
        Command::Connect { command: ConnectCommand::Publish(a) } => {
            confined(&a.roots, || files::connect_publish(&a.file, &a.mappings, a.dry_run, io))
        }
        Command::Perf(a) => {
            let sizes: Vec<usize> = a.layers.into_iter().map(|n| n.clamp(10, 2_000_000)).collect();
            let instances: Vec<usize> = a.instances.into_iter().filter(|n| *n > 0).map(|n| n.min(100_000)).collect();
            perf::run(&sizes, &instances, !cli.no_system_fonts, io)
        }
    }
}

/// How many `commands --filter` matches are shown with their parameters; more are listed one a line.
const FILTER_SHOWN: usize = 10;

/// `commands`: the ids given, everything (`--all`, `--json`), the matches of `--filter`, or else an
/// overview of ids and labels grouped by prefix, short enough to read whole.
fn commands(a: &args::CommandsArgs, io: &mut Io) -> CliResult<i32> {
    use figcraft_engine::CommandSpec;
    if !a.ids.is_empty() {
        let list = a
            .ids
            .iter()
            .map(|id| {
                figcraft_engine::find_command(id)
                    .ok_or_else(|| CliError::Failed(figcraft_engine::EngineError::UnknownCommand(id.clone()).to_string()))
            })
            .collect::<CliResult<Vec<&CommandSpec>>>()?;
        print_commands(&list, a.json, io);
        return Ok(0);
    }
    let f = a.filter.as_deref().map(str::to_lowercase).unwrap_or_default();
    let matching = |params: bool| -> Vec<&CommandSpec> {
        figcraft_engine::all_commands()
            .iter()
            .filter(|c| {
                f.is_empty()
                    || c.id.to_lowercase().contains(&f)
                    || c.label.to_lowercase().contains(&f)
                    || (params && c.params.to_lowercase().contains(&f))
            })
            .collect()
    };
    if a.json || a.all {
        print_commands(&matching(true), a.json, io);
    } else if f.is_empty() {
        overview(io);
    } else {
        let mut list = matching(false);
        if list.is_empty() {
            list = matching(true);
        }
        if list.len() <= FILTER_SHOWN {
            print_commands(&list, false, io);
        } else {
            for c in &list {
                outln!(io, "{}  {}", c.id, c.label);
            }
            outln!(io, "\n{} commands match; `figcraft-cli commands ID...` shows their parameters", list.len());
        }
    }
    Ok(0)
}

/// Every command id, a line per prefix, with its label unless each of its words is already in the
/// id (`select: next (Select next sibling), …`, but `branch: merge, …` for Merge branch).
fn overview(io: &mut Io) {
    let all = figcraft_engine::all_commands();
    let mut groups: std::collections::BTreeMap<&str, Vec<String>> = std::collections::BTreeMap::new();
    for c in all {
        let (prefix, rest) = c.id.split_once('.').unwrap_or(("", c.id));
        let id = c.id.to_lowercase();
        let restates = c.label.split(|ch: char| !ch.is_alphanumeric()).all(|w| id.contains(&w.to_lowercase()));
        let entry = if restates { rest.to_string() } else { format!("{rest} ({})", c.label) };
        groups.entry(prefix).or_default().push(entry);
    }
    for (prefix, entries) in groups {
        outln!(io, "{prefix}: {}", entries.join(", "));
    }
    outln!(
        io,
        "\n{} commands. `figcraft-cli commands ID...` shows parameters, `--filter TEXT` searches, `--all` lists every command with its parameters, `--json` for machines.",
        all.len()
    );
}

/// `list` with labels, shortcuts, undoable flags (`*`) and parameters, as text or JSON.
fn print_commands(list: &[&figcraft_engine::CommandSpec], as_json: bool, io: &mut Io) {
    if as_json {
        let v: Vec<Value> = list
            .iter()
            .map(|c| json!({"id": c.id, "label": c.label, "params": c.params, "menu": c.menu(), "shortcut": c.shortcut(), "undoable": c.history}))
            .collect();
        outln!(io, "{}", serde_json::to_string_pretty(&v).unwrap_or_default());
        return;
    }
    for c in list {
        let sc = c.shortcut().map(|s| format!(" ({s})")).unwrap_or_default();
        let undo = if c.history { "*" } else { "" };
        outln!(io, "{}{undo}  {}{sc}\n    {}", c.id, c.label, c.params);
    }
}

/// `mcp`: a headless session on stdio, confined to `roots`.
fn mcp(roots: figcraft_engine::file_access::Roots, io: &mut Io) -> CliResult<i32> {
    let backend = figcraft_mcp::Headless::new();
    errln!(io, "figcraft MCP server ({}) on stdio", figcraft_mcp::Backend::describe(&backend));
    errln!(io, "file access confined to {}", roots.to_json());
    let mut server = figcraft_mcp::Server::new(Box::new(backend)).with_roots(Some(roots));
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    server.serve(stdin.lock(), stdout.lock()).map_err(|e| format!("stdio: {e}"))?;
    Ok(0)
}

/// The roots an MCP session is confined to: both kinds are required.
fn mcp_roots(a: &McpArgs) -> CliResult<figcraft_engine::file_access::Roots> {
    let RootArgs { automation_read_root: read, automation_write_root: write } = &a.roots;
    if read.is_empty() || write.is_empty() {
        return Err(CliError::Usage("mcp requires both --automation-read-root and --automation-write-root".into()));
    }
    figcraft_engine::file_access::Roots::new(read, write).map_err(CliError::Failed)
}

/// What the arguments can't say alone: an output that would replace its input needs `--in-place`.
fn check(command: &Command) -> CliResult<()> {
    let refuse = |flag: &str, path: &str, input: &str, allowed: bool| -> CliResult<()> {
        if !same_file(path, input) {
            return Ok(());
        }
        if allowed {
            return Ok(());
        }
        Err(CliError::Usage(format!("{flag} {path} is the input, which it would replace: choose another file, or pass --in-place")))
    };
    // `--strict` holds a writer to what it reports, so it is refused where nothing would be checked.
    let unchecked = |what: &str, formats: &str| {
        Err(CliError::Usage(format!("--strict checks {formats}, the formats that report what they leave out; {what} isn't one of them")))
    };
    match command {
        Command::Export(a) if a.strict && !files::export_reports_losses(a.format.as_deref(), &a.out) => {
            return unchecked(&format!("--out {}", a.out), "fig, jam, penpot, xml, mp4 and webm exports");
        }
        Command::Export(a) if a.strict && a.vd_compat == figcraft_doc::VdCompat::Ignore && files::export_writes_xml(a.format.as_deref(), &a.out) => {
            return Err(CliError::Usage("--strict can't check --vd-compat ignore, which drops what it can't draw without saying so".into()));
        }
        // With --library, --strict also holds the conversion to linking every frame.
        Command::Convert(a) if a.strict && a.library.is_empty() && !files::save_reports_losses(&a.output) => {
            return unchecked(&format!("OUT {}", a.output), ".fig, .jam, .penpot and .figcraft output");
        }
        Command::Run(a) if a.strict && !a.out.as_deref().is_some_and(files::save_reports_losses) => {
            return unchecked(&format!("--out {}", a.out.as_deref().unwrap_or("")), ".fig, .jam, .penpot and .figcraft output");
        }
        _ => {}
    }
    match command {
        Command::Convert(a) => {
            refuse("OUT", &a.output, &a.input, a.in_place)?;
            // A library other files link to is never replaced by the conversion, --in-place or not.
            if let Some(library) = a.library.iter().find(|library| same_file(&a.output, library)) {
                return Err(CliError::Usage(format!("OUT {} is the --library {library}, which it would replace: choose another file", a.output)));
            }
        }
        Command::Run(a) => {
            if let (Some(out), Some(input)) = (&a.out, &a.input) {
                refuse("--out", out, input, a.in_place)?;
            }
        }
        Command::Export(a) => refuse("--out", &a.out, &a.file, false)?,
        Command::Render(a) => refuse("--out", &a.out, &a.file, false)?,
        _ => {}
    }
    if let Command::Convert(a) = command
        && a.in_place
        && !same_file(&a.output, &a.input)
    {
        return Err(CliError::Usage("--in-place is for an OUT that is the IN, and this is another file".into()));
    }
    if let Command::Run(a) = command
        && a.in_place
        && !matches!((&a.out, &a.input), (Some(out), Some(input)) if same_file(out, input))
    {
        return Err(CliError::Usage("--in-place is for an --out that is the --in file, and this is another file".into()));
    }
    Ok(())
}

/// Whether two paths name the same existing file, through links and `.` and `..`.
fn same_file(a: &str, b: &str) -> bool {
    matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

/// Run the CLI on its arguments (without the program name), writing results to `out` and
/// diagnostics to `err`. Returns the process exit code: 0 on success, 1 on failure, 2 for a usage
/// error. Help and the version go to `out`, exit 0. `mcp` speaks MCP on the process's own stdin
/// and stdout.
pub fn run<I, T>(args: I, out: &mut dyn Write, err: &mut dyn Write) -> i32
where
    I: IntoIterator<Item = T>,
    T: Into<OsString>,
{
    let argv: Vec<OsString> = std::iter::once(OsString::from("figcraft-cli")).chain(args.into_iter().map(Into::into)).collect();
    let cli = match args::parse(argv) {
        Ok(cli) => cli,
        Err(e) => {
            // Help and `--version` on stdout with 0, usage errors on stderr with 2.
            let to: &mut dyn Write = if e.use_stderr() { err } else { out };
            let _ = write!(to, "{}", e.render());
            return e.exit_code();
        }
    };
    let mut io = Io { out, err };
    // Paths and imported/plugin errors may carry terminal controls; keep diagnostics printable.
    match dispatch(cli, &mut io) {
        Ok(code) => code,
        Err(e @ CliError::Usage(_)) => {
            errln!(io, "error: {}\n\nFor more information, try '--help'.", files::plain(&e.to_string()));
            2
        }
        Err(e @ CliError::Failed(_)) => {
            errln!(io, "error: {}", files::plain(&e.to_string()));
            1
        }
    }
}

#[cfg(test)]
mod mcp_roots_tests {
    use super::{CliError, mcp_roots};
    use crate::args::{McpArgs, RootArgs};

    fn args(headless: bool, read: &[&str], write: &[&str]) -> McpArgs {
        let own = |d: &[&str]| d.iter().map(|s| s.to_string()).collect();
        McpArgs { headless, roots: RootArgs { automation_read_root: own(read), automation_write_root: own(write) } }
    }

    #[test]
    fn mcp_needs_both_roots() {
        for (read, write) in [(&[][..], &[][..]), (&["in"][..], &[][..]), (&[][..], &["out"][..])] {
            for headless in [false, true] {
                assert!(matches!(mcp_roots(&args(headless, read, write)), Err(CliError::Usage(_))), "{read:?} {write:?}");
            }
        }
        let dir = std::env::temp_dir().join(format!("figcraft-cli-mcp-roots-{}", std::process::id()));
        for sub in ["in", "out", "more"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        let at = |sub: &str| dir.join(sub).to_string_lossy().into_owned();
        let roots = mcp_roots(&args(false, &[&at("in")], &[&at("out"), &at("more")])).unwrap().to_json();
        assert_eq!(roots["write"].as_array().map(Vec::len), Some(2), "every write root is kept: {roots}");
        assert!(matches!(mcp_roots(&args(false, &[&at("missing")], &[&at("out")])), Err(CliError::Failed(_))), "a root must exist");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // #2783: every client configuration docs/mcp.md shows starts: it gives both roots (rule 18) and
    // no flag this version doesn't have. A placeholder folder that doesn't exist may fail.
    #[test]
    fn documented_client_configurations_start() {
        let docs = include_str!("../../../docs/mcp.md");
        let configs: Vec<Vec<String>> = docs
            .split("\"args\": ")
            .skip(1)
            .map(|rest| serde_json::Deserializer::from_str(rest).into_iter::<Vec<String>>().next().unwrap().unwrap())
            .chain(
                docs.lines()
                    .filter_map(|l| l.split_once("figcraft-cli mcp").filter(|_| l.starts_with("claude mcp add")))
                    .map(|(_, rest)| std::iter::once("mcp").chain(rest.split_whitespace()).map(str::to_string).collect()),
            )
            .collect();
        assert!(configs.len() >= 3, "{configs:?}");
        for args in configs {
            let argv = std::iter::once("figcraft-cli".to_string()).chain(args.iter().cloned()).map(Into::into).collect();
            let Ok(crate::args::Cli { command: crate::args::Command::Mcp(a), .. }) = crate::args::parse(argv) else { panic!("{args:?}") };
            assert!(!matches!(mcp_roots(&a), Err(CliError::Usage(_))), "{args:?}");
        }
    }
}
