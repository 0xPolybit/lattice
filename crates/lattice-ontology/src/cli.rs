//! The `lattice` command line, as a function of the library. The binary runs it, and so does the Python
//! package, so that each command gives the same output and exit code in each of them.
//!
//! Exit codes (docs/cli.md): 0 when there are no errors, 1 when the check finds errors, and 2 when the command
//! is used wrongly, a file cannot be read, or the output cannot be written.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use clap::{Arg, ArgAction, ArgMatches, Command};

use crate::add::{add_to_file, AddError, AttributeSpec, Change, RelationSpec};
use crate::canon::{format_authored_text, FormatError};
use crate::diff::{compare, render as render_changes, Category};
use crate::export::{export, ExportError, Format};
use crate::files::{link_problem, write_file_atomic};
use crate::report::load_file;
use crate::schema::Schema;
use crate::{init, render, show, summary};

mod pkg;
mod records;
#[cfg(feature = "sparql")]
mod sparql;

/// Runs the `lattice` command with the arguments, which start with the program name as they do on the command
/// line. The command writes to the two streams it is given, which the binary takes from the process and a host
/// takes from its own, and it returns its exit code. A write that fails makes the code 2, and nothing panics.
pub fn run_with<I, T>(args: I, stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let mut console = Console {
        stdout,
        stderr,
        failed: None,
    };
    let code = dispatch(args, &mut console);
    console.finish(code)
}

/// The two output streams of a run, and the first write that failed. A command writes through this, so that a
/// failed write becomes exit code 2 rather than a panic.
struct Console<'a> {
    stdout: &'a mut dyn Write,
    stderr: &'a mut dyn Write,
    failed: Option<io::Error>,
}

impl Console<'_> {
    /// Writes text to standard output, with no line break added.
    fn say(&mut self, text: impl AsRef<str>) {
        let result = self.stdout.write_all(text.as_ref().as_bytes());
        self.remember(result);
    }

    /// Writes text and a line break to standard output.
    fn say_line(&mut self, text: impl AsRef<str>) {
        self.say(format!("{}\n", text.as_ref()));
    }

    /// Writes text to standard error, with no line break added.
    fn warn(&mut self, text: impl AsRef<str>) {
        let result = self.stderr.write_all(text.as_ref().as_bytes());
        self.remember(result);
    }

    /// Writes text and a line break to standard error.
    fn warn_line(&mut self, text: impl AsRef<str>) {
        self.warn(format!("{}\n", text.as_ref()));
    }

    /// Flushes a prompt before the command waits for input.
    fn flush_stdout(&mut self) {
        let result = self.stdout.flush();
        self.remember(result);
    }

    /// Keeps the first write error, which decides the exit code.
    fn remember(&mut self, result: io::Result<()>) {
        if let Err(error) = result {
            self.failed.get_or_insert(error);
        }
    }

    /// Flushes both streams, and gives the exit code of the run. When a write failed, the code is 2, whatever the
    /// command returned, and the reason is written to standard error if that still works.
    fn finish(mut self, code: u8) -> u8 {
        let flushed = self.stdout.flush();
        self.remember(flushed);
        let flushed = self.stderr.flush();
        self.remember(flushed);
        match self.failed {
            None => code,
            Some(error) => {
                let _ = writeln!(self.stderr, "lattice: cannot write the output: {error}");
                2
            }
        }
    }
}

/// Parses the command line, and runs the command that it names.
fn dispatch<I, T>(args: I, console: &mut Console<'_>) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let matches = match command().try_get_matches_from(args) {
        Ok(matches) => matches,
        Err(error) => {
            // clap writes help and the version to standard output, and a usage error to standard error.
            let text = error.render().to_string();
            if error.use_stderr() {
                console.warn(text);
            } else {
                console.say(text);
            }
            return u8::try_from(error.exit_code()).unwrap_or(2);
        }
    };
    match matches.subcommand() {
        Some(("init", sub)) => {
            let name = sub.get_one::<String>("name").map_or("", String::as_str);
            let template = sub
                .get_one::<String>("template")
                .map_or(init::DEFAULT_TEMPLATE, String::as_str);
            create_project(name, template, console)
        }
        Some(("check", sub)) => {
            let path = PathBuf::from(sub.get_one::<String>("path").map_or(".", String::as_str));
            check(&path, console)
        }
        Some(("lock", sub)) => {
            let path = PathBuf::from(sub.get_one::<String>("path").map_or(".", String::as_str));
            update_import_lock(&path, console)
        }
        Some(("show", sub)) => {
            let name = sub.get_one::<String>("name").map(String::as_str);
            show_design(name, console)
        }
        Some(("find", sub)) => find_terms(sub, console),
        Some(("fmt", sub)) => format_file(sub.get_flag("check"), console),
        Some(("add", sub)) => add_from_args(sub, console),
        Some(("mark-reviewed", sub)) => mark_reviewed(sub, console),
        Some(("link", sub)) => records::write_from_args("link", sub, console),
        Some(("unlink", sub)) => records::write_from_args("unlink", sub, console),
        Some(("delete", sub)) => records::write_from_args("delete", sub, console),
        Some(("check-data", _)) => records::check_data(console),
        Some(("import", sub)) => records::import_from_args(sub, console),
        Some(("query", sub)) => records::query_from_args(sub, console),
        Some(("show-record", sub)) => records::show_record_from_args(sub, console),
        Some(("test", sub)) => records::test_questions(sub, console),
        Some(("forget", sub)) => records::forget_from_args(sub, console),
        Some(("duplicates", sub)) => records::duplicates_from_args(sub, console),
        Some(("merge", sub)) => records::merge_from_args(sub, console),
        Some(("ingest", sub)) => ingest_from_args(sub, console),
        Some(("draft", sub)) => draft_from_args(sub, console),
        Some(("review", sub)) => review_from_args(sub, console),
        Some(("mcp", args)) => mcp_server(args, console),
        Some(("explore", sub)) => explore(sub, console),
        #[cfg(feature = "sparql")]
        Some(("sparql", sub)) => sparql::from_args(sub, console),
        Some(("pkg", sub)) => pkg::pkg_from_args(sub, console),
        Some(("diff", sub)) => {
            let old = PathBuf::from(sub.get_one::<String>("old").map_or("", String::as_str));
            let new = PathBuf::from(sub.get_one::<String>("new").map_or("", String::as_str));
            let fail_on_breaking = sub.get_one::<String>("fail-on").is_some();
            diff_designs(&old, &new, fail_on_breaking, console)
        }
        Some(("export", sub)) => export_design(
            sub.get_one::<String>("format").map_or("", String::as_str),
            console,
        ),
        _ => 2,
    }
}

/// The command definitions, which clap reads. The program is named `lattice` in every usage line, whatever the
/// file it was started from.
fn command() -> Command {
    let command = Command::new("lattice")
        .bin_name("lattice")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Design, check, and export ontologies from plain YAML files")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new("init")
                .about(
                    "Create a project folder with a starter ontology.yaml and an empty data folder",
                )
                .arg(
                    Arg::new("name")
                        .value_name("NAME")
                        .required(true)
                        .help("The project name, which is also the folder name, such as shop"),
                )
                .arg(
                    Arg::new("template")
                        .long("template")
                        .value_name("TEMPLATE")
                        .default_value(init::DEFAULT_TEMPLATE)
                        .help("The starter to use: blank, or shop"),
                ),
        )
        .subcommand(
            Command::new("check")
                .about("Check ontology.yaml and list its errors, warnings, and hints")
                .arg(
                    Arg::new("path")
                        .value_name("PATH")
                        .default_value(".")
                        .help("A folder that contains ontology.yaml, or the file itself"),
                ),
        )
        .subcommand(
            Command::new("lock")
                .about("Write or refresh ontology.lock.json for local imports")
                .arg(
                    Arg::new("path")
                        .value_name("PATH")
                        .default_value(".")
                        .help("A project folder or the ontology.yaml file"),
                ),
        )
        .subcommand(
            Command::new("show")
                .about("Print the design in ontology.yaml, or one class from it")
                .arg(Arg::new("name").value_name("NAME").help(
                    "A class to show, such as Order. Without it, the whole design is shown.",
                )),
        )
        .subcommand(
            Command::new("find")
                .about("Find the class, attribute, or relation that some words are about")
                .arg(
                    Arg::new("words")
                        .value_name("WORDS")
                        .required(true)
                        .num_args(1..)
                        .help("Words to look for in names, synonyms, values, and descriptions, such as client"),
                )
                .arg(
                    Arg::new("format")
                        .long("format")
                        .value_name("FORMAT")
                        .value_parser(["text", "json"])
                        .default_value("text")
                        .help("Output as text or JSON"),
                ),
        )
        .subcommand(
            Command::new("fmt")
                .about("Rewrite ontology.yaml in the canonical layout")
                .arg(
                    Arg::new("check")
                        .long("check")
                        .action(ArgAction::SetTrue)
                        .help("Do not write. Exit 1 when the file would change."),
                ),
        )
        .subcommand(
            Command::new("add")
                .about("Add a class, attribute, relation, or record")
                .subcommand_required(true)
                .arg_required_else_help(true)
                .subcommand(
                    Command::new("class")
                        .about("Add a class, which starts with no attributes or relations")
                        .arg(
                            Arg::new("name")
                                .value_name("NAME")
                                .required(true)
                                .help("The class name, in CamelCase, such as Invoice"),
                        ),
                )
                .subcommand(
                    Command::new("attr")
                        .about("Add an attribute to a class")
                        .arg(
                            Arg::new("class")
                                .value_name("CLASS")
                                .required(true)
                                .help("The class to add to"),
                        )
                        .arg(
                            Arg::new("spec")
                                .value_name("NAME:TYPE[:FLAGS]")
                                .required(true)
                                .help(
                                    "Such as total:decimal:required. The flags are required, unique, and many.",
                                ),
                        ),
                )
                .subcommand(
                    Command::new("rel")
                        .about("Add a relation to a class")
                        .arg(
                            Arg::new("class")
                                .value_name("CLASS")
                                .required(true)
                                .help("The class to add to"),
                        )
                        .arg(
                            Arg::new("spec")
                                .value_name("NAME:TARGET:one|many[:required]")
                                .required(true)
                                .help("Such as customer:Customer:one:required"),
                        ),
                )
                .subcommand(records::record_command()),
        )
        .subcommand(
            Command::new("mark-reviewed")
                .about("Record that a person agrees with a definition, so that check warns when it changes")
                .arg(
                    Arg::new("terms")
                        .value_name("TERM")
                        .required(true)
                        .num_args(1..)
                        .help("A class, metric, or enum, such as Order, Order.revenue, or OrderStatus"),
                )
                .arg(
                    Arg::new("by")
                        .long("by")
                        .value_name("NAME")
                        .required(true)
                        .help("Who read the definition"),
                ),
        )
        .subcommand(
            Command::new("diff")
                .about("Compare two versions of a design and classify each change as breaking, additive, or cosmetic")
                .arg(
                    Arg::new("old")
                        .value_name("OLD")
                        .required(true)
                        .help("The older design: a file, or a folder with ontology.yaml"),
                )
                .arg(
                    Arg::new("new")
                        .value_name("NEW")
                        .required(true)
                        .help("The newer design: a file, or a folder with ontology.yaml"),
                )
                .arg(
                    Arg::new("fail-on")
                        .long("fail-on")
                        .value_name("CATEGORY")
                        .value_parser(["breaking"])
                        .help("Exit with 1 when a change in this category is found"),
                ),
        )
        .subcommand(
            Command::new("export")
                .about("Write the design in a format that other tools read, to standard output")
                .arg(
                    Arg::new("format")
                        .value_name("FORMAT")
                        .required(true)
                        .value_parser(clap::builder::PossibleValuesParser::new(Format::ALL.map(Format::name)))
                        .help("The format: owl, shacl, jsonschema, python, typescript, markdown, linkml, or ossie"),
                ),
        )
        .subcommand(records::relation_command(
            "link",
            "Add a relation target to a record",
        ))
        .subcommand(records::relation_command(
            "unlink",
            "Remove a relation target from a record",
        ))
        .subcommand(records::delete_command())
        .subcommand(records::check_data_command())
        .subcommand(records::import_command())
        .subcommand(records::query_command())
        .subcommand(records::show_record_command())
        .subcommand(
            Command::new("test")
                .about("Run competency questions against project records")
                .arg(Arg::new("file").default_value("competency-questions.json"))
                .arg(
                    Arg::new("question-numbers")
                        .long("question-numbers")
                        .help("Print question numbers and outcomes without result values")
                        .action(ArgAction::SetTrue),
                )
                .arg(records::database_arg()),
        )
        .subcommand(records::forget_command())
        .subcommand(records::duplicates_command())
        .subcommand(records::merge_command())
        .subcommand(
            Command::new("ingest")
                .about("Read documents, exports, git revisions, PDF text, or an explicit source plugin into the ingest file")
                .arg(
                    Arg::new("input")
                        .value_name("FILE_OR_FOLDER")
                        .required(true)
                        .help("A file or folder, a SQLite file, env:NAME for the PostgreSQL address in an environment variable, an export ZIP, a git repository, or a plugin's input location"),
                )
                .arg(
                    Arg::new("as")
                        .long("as")
                        .value_name("SOURCE")
                        .value_parser(["documents", "chatgpt", "slack", "pdf"])
                        .default_value("documents")
                        .help("Read local documents, a ChatGPT export, a Slack export, or PDFs"),
                )
                .arg(
                    Arg::new("git")
                        .long("git")
                        .action(ArgAction::SetTrue)
                        .help("Read supported text files from a git repository revision"),
                )
                .arg(
                    Arg::new("rev")
                        .long("rev")
                        .value_name("REVISION")
                        .default_value("HEAD")
                        .requires("git")
                        .help("Git commit or revision to read (default: HEAD)"),
                )
                .arg(
                    Arg::new("plugin")
                        .long("plugin")
                        .value_name("PATH")
                        .help("Run an explicit source plugin executable (unsandboxed; asks for confirmation unless --consent-plugin)"),
                )
                .arg(
                    Arg::new("plugin-timeout")
                        .long("plugin-timeout")
                        .value_name("SECONDS")
                        .value_parser(clap::value_parser!(u64).range(1..))
                        .default_value("60")
                        .requires("plugin")
                        .help("Maximum seconds for each plugin run (default: 60)"),
                )
                .arg(
                    Arg::new("consent-plugin")
                        .long("consent-plugin")
                        .action(ArgAction::SetTrue)
                        .requires("plugin")
                        .help("Explicitly allow this unsandboxed plugin run without an interactive confirmation"),
                ),
        )
        .subcommand(
            Command::new("draft")
                .about("Create a grounded ontology proposal from ingested documents")
                .arg(
                    Arg::new("provider")
                        .long("provider")
                        .value_name("PROVIDER")
                        .value_parser(["none", "ollama", "openai-compatible"])
                        .default_value("none")
                        .help("Use heuristic extraction, a local Ollama model, or an OpenAI-compatible model"),
                )
                .arg(
                    Arg::new("model")
                        .long("model")
                        .value_name("MODEL")
                        .help("Model name required for Ollama and OpenAI-compatible providers"),
                )
                .arg(
                    Arg::new("base-url")
                        .long("base-url")
                        .value_name("URL")
                        .help("Provider URL (defaults to localhost Ollama or the OpenAI API)"),
                )
                .arg(
                    Arg::new("consent-hosted")
                        .long("consent-hosted")
                        .action(ArgAction::SetTrue)
                        .help("Explicitly allow a remote model endpoint to receive document text"),
                )
                .arg(
                    Arg::new("max-tokens")
                        .long("max-tokens")
                        .value_name("TOKENS")
                        .value_parser(clap::value_parser!(usize))
                        .default_value("1024")
                        .help("Maximum generated tokens per document chunk"),
                )
                .arg(
                    Arg::new("min-support")
                        .long("min-support")
                        .value_name("DOCUMENTS")
                        .value_parser(clap::value_parser!(usize))
                        .help("Require support from this many distinct documents"),
                ),
        )
        .subcommand(
            Command::new("mcp")
                .about("Run an MCP server over standard input and output; it changes no project file")
                .arg(Arg::new("read-only").long("read-only").action(ArgAction::SetTrue).help("Disable saving suggestions"))
                .arg(records::database_arg())
                .arg(
                    Arg::new("dir")
                        .value_name("DIR")
                        .value_parser(clap::value_parser!(PathBuf))
                        .help("The project folder, when it is not the current one"),
                ),
        )
        .subcommand(
            Command::new("explore")
                .about("Look at and edit the ontology and records in a browser, on this machine")
                .arg(
                    Arg::new("read-only")
                        .long("read-only")
                        .action(ArgAction::SetTrue)
                        .help("Turn off editing"),
                )
                .arg(
                    Arg::new("port")
                        .long("port")
                        .value_name("PORT")
                        .value_parser(clap::value_parser!(u16))
                        .default_value("0")
                        .help("Local port to listen on (default: any free port)"),
                )
                .arg(
                    Arg::new("no-open")
                        .long("no-open")
                        .action(ArgAction::SetTrue)
                        .help("Print the address without opening a browser"),
                ),
        )
        .subcommand(pkg::pkg_command())
        .subcommand(
            Command::new("review")
                .about("Review draft proposals and add approved items to ontology.yaml")
                .arg(
                    Arg::new("draft")
                        .value_name("DRAFT")
                        .default_value("draft")
                        .help("The folder created by `lattice draft` (default: draft)"),
                )
                .arg(
                    Arg::new("min-support")
                        .long("min-support")
                        .value_name("DOCUMENTS")
                        .value_parser(clap::value_parser!(usize))
                        .default_value("1")
                        .help("Only review proposals supported by this many distinct documents"),
                )
                .arg(
                    Arg::new("accept-all")
                        .long("accept-all")
                        .action(ArgAction::SetTrue)
                        .help("Accept every eligible proposal, then ask before writing"),
                ),
        );
    #[cfg(feature = "sparql")]
    let command = command.subcommand(sparql::command());
    let help = grouped_help(&command);
    command.help_template(help)
}

/// The groups of `lattice --help`, as in docs/cli.md. A test keeps every command in one of them.
const GROUPS: [(&str, &[&str]); 4] = [
    (
        "The ontology",
        &[
            "init",
            "check",
            "show",
            "find",
            "fmt",
            "add",
            "mark-reviewed",
            "diff",
            "export",
        ],
    ),
    (
        "Records",
        &[
            "link",
            "unlink",
            "delete",
            "forget",
            "duplicates",
            "merge",
            "check-data",
            "show-record",
            "import",
            "query",
            "test",
            "explore",
        ],
    ),
    ("Drafting", &["ingest", "draft", "review"]),
    (
        "Sharing and integration",
        &["lock", "pkg", "mcp", "sparql", "help"],
    ),
];

/// Clap lists all commands under one heading, so the list is written here from their descriptions.
fn grouped_help(command: &Command) -> String {
    let mut help = String::from("{about}\n\n{usage-heading} {usage}\n");
    for (title, names) in GROUPS {
        help.push_str(&format!("\n{title}:\n"));
        for name in names {
            // `sparql` exists only in some builds, and clap adds `help` itself.
            let about = match command.find_subcommand(name) {
                Some(found) => found.get_about().map(ToString::to_string),
                None => (*name == "help")
                    .then(|| "Print this message or the help of a command".to_string()),
            };
            if let Some(about) = about {
                help.push_str(&format!("  {name:<12} {about}\n"));
            }
        }
    }
    help.push_str("\nOptions:\n{options}");
    help
}

fn ingest_from_args(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let input = args.get_one::<String>("input").map_or("", String::as_str);
    let format = match args
        .get_one::<String>("as")
        .map_or("documents", String::as_str)
    {
        "chatgpt" => crate::ingest::SourceFormat::Chatgpt,
        "slack" => crate::ingest::SourceFormat::Slack,
        "pdf" => crate::ingest::SourceFormat::Pdf,
        _ => crate::ingest::SourceFormat::Documents,
    };
    let git = args.get_flag("git");
    if let Some(plugin) = args.get_one::<String>("plugin") {
        if format != crate::ingest::SourceFormat::Documents || git {
            console.warn_line(
                "lattice: --plugin cannot be combined with --as or --git. Use --plugin alone with its input location.",
            );
            return 2;
        }
        return ingest_plugin(
            Path::new(input),
            Path::new(plugin),
            Duration::from_secs(args.get_one::<u64>("plugin-timeout").copied().unwrap_or(60)),
            args.get_flag("consent-plugin"),
            console,
        );
    }
    let options = crate::ingest::IngestOptions {
        format,
        git,
        revision: args.get_one::<String>("rev").map_or("HEAD", String::as_str),
    };
    match crate::ingest::ingest(Path::new("."), Path::new(input), options) {
        Ok(summary) => {
            console.say_line(format!(
                "Ingested {} document(s) into .lattice/ingest/documents.jsonl.",
                summary.documents
            ));
            0
        }
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            2
        }
    }
}

/// Runs one explicitly requested source plugin after showing its path,
/// description, and the unsandboxed warning. Refusal or failure publishes
/// nothing and leaves the previous ingest file intact.
fn ingest_plugin(
    input: &Path,
    plugin: &Path,
    timeout: Duration,
    consent: bool,
    console: &mut Console<'_>,
) -> u8 {
    let resolved = match crate::ingest::plugin::resolve_plugin_path(plugin) {
        Ok(resolved) => resolved,
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            return 2;
        }
    };
    let description = {
        let mut forward = |chunk: &str| console.warn(chunk);
        match crate::ingest::plugin::describe(&resolved, timeout, &mut forward) {
            Ok(description) => description,
            Err(error) => {
                console.warn_line(format!("lattice: {error}"));
                return 2;
            }
        }
    };
    console.say_line(format!("Plugin executable: {}", resolved.display()));
    console.say_line(format!("Plugin name: {}", description.name));
    console.say_line(format!("Description: {}", description.description));
    console.say_line(
        "Warning: this plugin runs as a separate process with your user permissions and is not sandboxed (there is no sandbox). Lattice does not restrict its file, environment, or network access. Run only plugins you trust.",
    );
    if consent {
        console.say_line("Using explicit --consent-plugin approval for this run.");
    } else {
        console.say("Run this unsandboxed plugin? [y/N]: ");
        console.flush_stdout();
        let mut answer = String::new();
        let confirmed = match io::stdin().read_line(&mut answer) {
            Ok(_) => matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes"),
            Err(error) => {
                console.warn_line(format!("lattice: cannot read confirmation: {error}"));
                return 2;
            }
        };
        if !confirmed {
            console.warn_line("lattice: plugin consent was not given; the plugin was not run.");
            return 2;
        }
    }
    let result = {
        let mut forward = |chunk: &str| console.warn(chunk);
        crate::ingest::plugin::ingest(Path::new("."), input, &resolved, timeout, &mut forward)
    };
    match result {
        Ok(summary) => {
            console.say_line(format!(
                "Ingested {} document(s) into .lattice/ingest/documents.jsonl.",
                summary.documents
            ));
            0
        }
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            2
        }
    }
}

fn draft_from_args(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let provider = match args
        .get_one::<String>("provider")
        .map_or("none", String::as_str)
    {
        "ollama" => crate::model::Provider::Ollama,
        "openai-compatible" => crate::model::Provider::OpenAiCompatible,
        _ => crate::model::Provider::Heuristic,
    };
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let options = crate::draft::DraftOptions {
        provider,
        model: args.get_one::<String>("model").cloned(),
        base_url: args.get_one::<String>("base-url").cloned(),
        min_support: args.get_one::<usize>("min-support").copied(),
        consent_hosted: args.get_flag("consent-hosted"),
        max_tokens: args.get_one::<usize>("max-tokens").copied().unwrap_or(1024),
    };
    match crate::draft::draft(Path::new("."), options, &mut input, |text| {
        console.say(text);
        if !text.ends_with('\n') {
            console.flush_stdout();
        }
    }) {
        Ok(summary) => {
            let hidden = if summary.remembered > 0 {
                format!(
                    " {} of them were rejected in an earlier review and left out; delete .lattice/review-rejections.jsonl to see them again.",
                    summary.remembered
                )
            } else {
                String::new()
            };
            if summary.ontology_written {
                console.say_line(format!(
                    "Created draft/ with {} class, {} attribute, and {} relation proposal(s); {} proposal(s) rejected.{hidden} Review the evidence before using it.",
                    summary.classes, summary.attributes, summary.relations, summary.rejected
                ));
            } else {
                console.say_line(format!(
                    "No class proposal met the support threshold. Saved {} rejected proposal(s) in draft/rejected.jsonl. Move or remove draft/ before rerunning with a lower --min-support.",
                    summary.rejected
                ));
            }
            0
        }
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            if error.external {
                3
            } else {
                2
            }
        }
    }
}

fn review_from_args(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let draft = PathBuf::from(
        args.get_one::<String>("draft")
            .map_or("draft", String::as_str),
    );
    let min_support = args.get_one::<usize>("min-support").copied().unwrap_or(1);
    let accept_all = args.get_flag("accept-all");
    let stdin = io::stdin();
    let mut input = stdin.lock();
    match crate::review::review(
        Path::new("."),
        &draft,
        min_support,
        accept_all,
        &mut input,
        |text| {
            console.say(text);
            if !text.ends_with('\n') {
                console.flush_stdout();
            }
        },
    ) {
        Ok(summary) => {
            if summary.applied > 0 {
                console.say_line(format!(
                    "Added {} reviewed proposal(s) to ontology.yaml.",
                    summary.applied
                ));
            }
            0
        }
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            2
        }
    }
}

/// Runs the MCP server over standard input and output, in the current folder or the one named.
fn mcp_server(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    if let Some(dir) = args.get_one::<PathBuf>("dir") {
        if let Err(error) = std::env::set_current_dir(dir) {
            console.warn_line(format!("lattice: cannot open {}: {error}", dir.display()));
            return 2;
        }
    }
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let result = crate::mcp::serve_with_mode(
        &mut input,
        &mut *console.stdout,
        args.get_flag("read-only"),
        args.get_one::<PathBuf>("database").cloned(),
    );
    match result {
        Ok(()) => 0,
        Err(error) => {
            console.warn_line(format!("lattice: cannot exchange MCP messages: {error}"));
            2
        }
    }
}

/// Serves the project in the current folder until the process is stopped.
fn explore(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let file = Path::new("ontology.yaml");
    if !file.is_file() {
        warn_missing_design(Path::new("."), file, console);
        return 2;
    }
    let port = *args.get_one::<u16>("port").expect("port has a default");
    let open = !args.get_flag("no-open");
    let read_only = args.get_flag("read-only");
    let result = crate::explore::serve(PathBuf::from("."), port, open, read_only, &mut |url| {
        console.say_line(format!("Lattice Explorer: {url}"));
        console.say_line(if read_only {
            "It is read-only and only this machine can reach it. Press Ctrl+C to stop."
        } else {
            "Only this machine can reach it. Anyone with this address can edit the project. Press Ctrl+C to stop."
        });
        console.flush_stdout();
    });
    match result {
        Ok(()) => 0,
        Err(error) => {
            console.warn_line(format!("lattice: cannot start the explorer: {error}"));
            2
        }
    }
}

/// Creates the project folder in the current folder. Refusals are usage errors (exit 2).
fn create_project(name: &str, template: &str, console: &mut Console<'_>) -> u8 {
    match init::create(Path::new("."), name, template) {
        Ok(_) => {
            console.say_line(format!("Created {name}/ from the {template} template."));
            console.say_line(format!("Next: cd {name}, then run `lattice check`."));
            0
        }
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            2
        }
    }
}

fn check(path: &Path, console: &mut Console<'_>) -> u8 {
    let file = if path.is_dir() {
        path.join("ontology.yaml")
    } else {
        path.to_path_buf()
    };
    if !file.exists() {
        warn_missing_design(path, &file, console);
        return 2;
    }
    let loaded = match load_file(&file) {
        Ok(loaded) => loaded,
        Err(error) => {
            console.warn_line(format!("lattice: cannot read {}: {error}", file.display()));
            return 2;
        }
    };
    let name = file.display().to_string();
    console.say(render(&loaded.report, &name, &loaded.text));
    console.say_line(format!("{name}: {}", summary(&loaded.report)));
    if loaded.report.has_errors() {
        1
    } else {
        0
    }
}

/// Explicitly refreshes the content hashes for the ontology import graph.
fn update_import_lock(path: &Path, console: &mut Console<'_>) -> u8 {
    let file = if path.is_dir() {
        path.join("ontology.yaml")
    } else {
        path.to_path_buf()
    };
    match crate::report::write_import_lock(&file) {
        Ok(0) => {
            console.say_line("No imports found; no lock file is needed.");
            0
        }
        Ok(count) => {
            console.say_line(format!(
                "Updated ontology.lock.json with {count} import(s)."
            ));
            0
        }
        Err(crate::report::LockError::Invalid(message)) => {
            console.warn_line(format!("lattice: {message}. No lock file was changed."));
            1
        }
        Err(crate::report::LockError::Io(error)) => {
            console.warn_line(format!("lattice: {error}"));
            2
        }
    }
}

/// Prints the design in ontology.yaml, or one class from it. The file must pass the checks with no errors
/// first, so that a view is never drawn from a broken design.
fn show_design(name: Option<&str>, console: &mut Console<'_>) -> u8 {
    let file = Path::new("ontology.yaml");
    let loaded = match load_file(file) {
        Ok(loaded) => loaded,
        Err(error) => {
            console.warn_line(format!("lattice: cannot read {}: {error}", file.display()));
            return 2;
        }
    };
    let schema = match loaded.schema {
        Some(schema) if !loaded.report.has_errors() => schema,
        _ => {
            console.say(render(&loaded.report, "ontology.yaml", &loaded.text));
            console.say_line(format!("ontology.yaml: {}", summary(&loaded.report)));
            return 1;
        }
    };
    let text = match name {
        None => show::overview(&schema),
        Some(name) => match show::class(&schema, name) {
            Ok(text) => text,
            Err(error) => {
                console.warn_line(format!("lattice: {error} in ontology.yaml"));
                if let Some(help) = error.help() {
                    console.warn_line(format!("help: {help}"));
                }
                return 2;
            }
        },
    };
    console.say(text);
    0
}

fn find_terms(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let schema = match read_design(Path::new("ontology.yaml"), console) {
        Ok(schema) => schema,
        Err(code) => return code,
    };
    let words: Vec<&str> = args
        .get_many::<String>("words")
        .into_iter()
        .flatten()
        .map(String::as_str)
        .collect();
    let words = words.join(" ");
    let found = crate::find::find(&schema, &words, 10);
    if args.get_one::<String>("format").map(String::as_str) == Some("json") {
        console.say_line(serde_json::to_string_pretty(&found).expect("terms serialize"));
    } else if found.is_empty() {
        console.say_line(format!(
            "Nothing in the ontology matches '{words}'. Try another word, or add it as a synonym."
        ));
    } else {
        for term in found {
            console.say_line(term.to_string());
        }
    }
    0
}

/// Rewrites ontology.yaml in the canonical layout. With `check_only`, it reports whether the file would change,
/// and writes nothing.
fn format_file(check_only: bool, console: &mut Console<'_>) -> u8 {
    let file = Path::new("ontology.yaml");
    if let Some(problem) = link_problem(file) {
        console.warn_line(format!("lattice: {problem} The file was not changed."));
        return 2;
    }
    let loaded = match load_file(file) {
        Ok(loaded) => loaded,
        Err(error) => {
            console.warn_line(format!("lattice: cannot read {}: {error}", file.display()));
            return 2;
        }
    };
    if loaded.report.has_errors() {
        console.say(render(&loaded.report, "ontology.yaml", &loaded.text));
        console.say_line(format!("ontology.yaml: {}", summary(&loaded.report)));
        console.say_line("lattice fmt did not change the file.");
        return 1;
    }
    let layout = match format_authored_text(&loaded.text) {
        Ok(layout) => layout,
        Err(FormatError::Invalid(report)) => {
            console.say(render(&report, "ontology.yaml", &loaded.text));
            console.say_line(format!("ontology.yaml: {}", summary(&report)));
            console.say_line("lattice fmt did not change the file.");
            return 1;
        }
        Err(FormatError::Comment { line }) => {
            console.warn_line(format!(
                "lattice: fmt cannot keep comments yet. Line {line} has a '#' that may start a \
                 comment. Remove it, or move it into a description. If the '#' is part of a \
                 text, write it as \\x23 and run fmt again. The file was not changed."
            ));
            return 2;
        }
        Err(FormatError::NotSafe) => {
            console.warn_line(
                "lattice: fmt could not check its own output, so the file was not changed.",
            );
            return 2;
        }
    };
    if layout == loaded.text {
        console.say_line("ontology.yaml is already formatted.");
        return 0;
    }
    if check_only {
        console.say_line("ontology.yaml would change. Run `lattice fmt` to format it.");
        return 1;
    }
    if let Err(error) = write_file_atomic(file, &layout) {
        console.warn_line(format!(
            "lattice: cannot write ontology.yaml: {error}. If another program has the file open, \
             close it. If the file is read-only, make it writable. Then run fmt again. The file \
             was not changed."
        ));
        return 2;
    }
    console.say_line("Formatted ontology.yaml.");
    0
}

/// Runs `add` from the arguments of its subcommand. A spec that cannot be read is refused before the file is
/// opened.
fn add_from_args(sub: &ArgMatches, console: &mut Console<'_>) -> u8 {
    if let Some(("record", args)) = sub.subcommand() {
        return records::write_from_args("put", args, console);
    }
    let change = match sub.subcommand() {
        Some(("class", args)) => Ok(Change::Class {
            name: text_arg(args, "name"),
        }),
        Some(("attr", args)) => {
            AttributeSpec::parse(&text_arg(args, "spec")).map(|spec| Change::Attribute {
                class: text_arg(args, "class"),
                spec,
            })
        }
        Some(("rel", args)) => {
            RelationSpec::parse(&text_arg(args, "spec")).map(|spec| Change::Relation {
                class: text_arg(args, "class"),
                spec,
            })
        }
        _ => return 2,
    };
    match change {
        Ok(change) => add_command(&change, console),
        Err(error) => refuse_add(&error, console),
    }
}

fn text_arg(args: &ArgMatches, key: &str) -> String {
    args.get_one::<String>(key)
        .expect("required argument is declared by clap")
        .clone()
}

/// Adds the item to ontology.yaml in the current folder. A refusal changes nothing.
fn add_command(change: &Change, console: &mut Console<'_>) -> u8 {
    let file = Path::new("ontology.yaml");
    match add_to_file(file, change) {
        Ok(_) => {
            console.say_line(added_message(change));
            0
        }
        Err(AddError::Invalid { report, text }) => {
            console.say(render(&report, "ontology.yaml", &text));
            console.say_line(format!("ontology.yaml: {}", summary(&report)));
            console.say_line("lattice add did not change the file.");
            1
        }
        Err(error) => refuse_add(&error, console),
    }
}

/// Writes `reviewed` under each term, for all of them or none.
fn mark_reviewed(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let schema = match read_design(Path::new("ontology.yaml"), console) {
        Ok(schema) => schema,
        Err(code) => return code,
    };
    let by = text_arg(args, "by");
    let date = time::OffsetDateTime::now_utc().date().to_string();
    let terms: Vec<&String> = args.get_many("terms").into_iter().flatten().collect();
    let mut changes = Vec::new();
    for term in &terms {
        let Some((mut path, digest)) = definition(&schema, term) else {
            console.warn_line(format!(
                "lattice: there is no class, metric, or enum named '{term}'. The file was not changed."
            ));
            return 2;
        };
        path.push("reviewed".to_string());
        changes.push(crate::change::Change::Set {
            file: Default::default(),
            path,
            value: serde_json::json!({"by": by, "date": date, "digest": digest}),
        });
    }
    let here = Path::new(".");
    let result = crate::change::preview(here, &changes)
        .and_then(|seen| crate::change::apply(here, &changes, &seen.base));
    match result {
        Ok(_) => {
            for term in terms {
                console.say_line(format!("Marked {term} as reviewed by {by} on {date}."));
            }
            0
        }
        Err(error) => {
            console.warn_line(format!("lattice: {error}. The file was not changed."));
            1
        }
    }
}

/// Where a class, metric, or enum is written, and the digest of what it says.
fn definition(schema: &crate::schema::Schema, term: &str) -> Option<(Vec<String>, String)> {
    let path = |parts: &[&str]| parts.iter().map(|part| part.to_string()).collect();
    if let Some((owner, name)) = term.split_once('.') {
        let class = schema.classes.iter().find(|c| c.name.value == owner)?;
        let metric = class.metrics.iter().find(|m| m.name.value == name)?;
        return Some((
            path(&["classes", owner, "metrics", name]),
            crate::canon::metric_digest(metric),
        ));
    }
    if let Some(class) = schema.classes.iter().find(|c| c.name.value == term) {
        return Some((path(&["classes", term]), crate::canon::class_digest(class)));
    }
    let found = schema.enums.iter().find(|e| e.name.value == term)?;
    Some((path(&["enums", term]), crate::canon::enum_digest(found)))
}

fn added_message(change: &Change) -> String {
    match change {
        Change::Class { name } => format!("Added class {name} to ontology.yaml."),
        Change::Attribute { class, spec } => {
            format!("Added attribute {} to {class} in ontology.yaml.", spec.name)
        }
        Change::Relation { class, spec } => {
            format!("Added relation {} to {class} in ontology.yaml.", spec.name)
        }
    }
}

/// Prints why `add` refused, with its hint. A refusal never changes the file.
fn refuse_add(error: &AddError, console: &mut Console<'_>) -> u8 {
    console.warn_line(format!("lattice: {error}"));
    if let Some(help) = error.help() {
        console.warn_line(format!("help: {help}"));
    }
    console.warn_line("The file was not changed.");
    2
}

/// Compares two designs, and prints each change. With `fail_on_breaking`, a breaking change exits with 1. A design
/// that has errors is reported, and the comparison stops there.
fn diff_designs(old: &Path, new: &Path, fail_on_breaking: bool, console: &mut Console<'_>) -> u8 {
    let old_design = match read_design(old, console) {
        Ok(design) => design,
        Err(code) => return code,
    };
    let new_design = match read_design(new, console) {
        Ok(design) => design,
        Err(code) => return code,
    };
    let changes = compare(&old_design, &new_design);
    console.say(render_changes(&changes));
    let breaking = changes
        .iter()
        .any(|change| change.category == Category::Breaking);
    if fail_on_breaking && breaking {
        1
    } else {
        0
    }
}

/// A folder with no ontology.yaml gets the fix; a named file that is missing keeps the plain read error.
fn warn_missing_design(path: &Path, file: &Path, console: &mut Console<'_>) {
    if path.is_dir() {
        console.warn_line(format!(
            "lattice: no {} here. Run this inside a project folder, or create one with `lattice init <folder>`.",
            file.strip_prefix(".").unwrap_or(file).display()
        ));
    } else {
        console.warn_line(format!(
            "lattice: cannot read {}: no such file",
            file.display()
        ));
    }
}

/// Reads a design: the file, or the ontology.yaml in the folder. A design with errors is printed as `check` prints
/// it, and exit code 1 is returned. A file that cannot be read is exit code 2.
fn read_design(path: &Path, console: &mut Console<'_>) -> Result<Schema, u8> {
    let file = if path.is_dir() {
        path.join("ontology.yaml")
    } else {
        path.to_path_buf()
    };
    if !file.exists() {
        warn_missing_design(path, &file, console);
        return Err(2);
    }
    let loaded = match load_file(&file) {
        Ok(loaded) => loaded,
        Err(error) => {
            console.warn_line(format!("lattice: cannot read {}: {error}", file.display()));
            return Err(2);
        }
    };
    match loaded.schema {
        Some(schema) if !loaded.report.has_errors() => Ok(schema),
        _ => {
            let name = file.display().to_string();
            console.say(render(&loaded.report, &name, &loaded.text));
            console.say_line(format!("{name}: {}", summary(&loaded.report)));
            Err(1)
        }
    }
}

/// Writes ontology.yaml in one format, to standard output, and nothing else goes there. A design with errors, and
/// a problem that the format cannot express, are reported on standard error, and nothing is written.
fn export_design(format_name: &str, console: &mut Console<'_>) -> u8 {
    let Some(format) = Format::from_name(format_name) else {
        console.warn_line(format!("lattice: '{format_name}' is not an export format"));
        return 2;
    };
    let file = Path::new("ontology.yaml");
    let loaded = match load_file(file) {
        Ok(loaded) => loaded,
        Err(error) => {
            console.warn_line(format!("lattice: cannot read {}: {error}", file.display()));
            return 2;
        }
    };
    let schema = match loaded.schema {
        Some(schema) if !loaded.report.has_errors() => schema,
        _ => {
            console.warn(render(&loaded.report, "ontology.yaml", &loaded.text));
            console.warn_line(format!("ontology.yaml: {}", summary(&loaded.report)));
            return 1;
        }
    };
    match export(&schema, format) {
        Ok(text) => {
            console.say(text);
            0
        }
        Err(ExportError::Problems(diagnostics)) => {
            let problems = crate::Report { diagnostics };
            console.warn(render(&problems, "ontology.yaml", &loaded.text));
            console.warn_line(format!("ontology.yaml: {}", summary(&problems)));
            console.warn_line("lattice export did not write anything.");
            1
        }
    }
}

#[cfg(test)]
mod help_tests {
    use super::{command, GROUPS};

    #[test]
    fn every_command_is_in_a_help_group() {
        for sub in command().get_subcommands() {
            assert!(
                GROUPS
                    .iter()
                    .any(|(_, names)| names.contains(&sub.get_name())),
                "add '{}' to a group in GROUPS",
                sub.get_name()
            );
        }
    }
}
