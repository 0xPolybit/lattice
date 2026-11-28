//! The `lattice` command line. Each command is a thin layer over the library.
//!
//! Exit codes (docs/07): 0 when there are no errors, 1 when the check finds errors, and 2
//! when the command is used wrongly or a file cannot be read.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Arg, ArgAction, Command};
use lattice_ontology::canon::{format_bytes, FormatError};
use lattice_ontology::{check_bytes, init, load_bytes, render, show, summary};

fn main() -> ExitCode {
    let cli = Command::new("lattice")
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
            Command::new("show")
                .about("Print the design in ontology.yaml, or one class from it")
                .arg(Arg::new("name").value_name("NAME").help(
                    "A class to show, such as Order. Without it, the whole design is shown.",
                )),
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
        );
    let matches = cli.get_matches();
    match matches.subcommand() {
        Some(("init", sub)) => {
            let name = sub.get_one::<String>("name").map_or("", String::as_str);
            let template = sub
                .get_one::<String>("template")
                .map_or(init::DEFAULT_TEMPLATE, String::as_str);
            create_project(name, template)
        }
        Some(("check", sub)) => {
            let path = PathBuf::from(sub.get_one::<String>("path").map_or(".", String::as_str));
            check(&path)
        }
        Some(("show", sub)) => {
            let name = sub.get_one::<String>("name").map(String::as_str);
            show_design(name)
        }
        Some(("fmt", sub)) => format_file(sub.get_flag("check")),
        _ => ExitCode::from(2),
    }
}

/// Creates the project folder in the current folder. Refusals are usage errors (exit 2).
fn create_project(name: &str, template: &str) -> ExitCode {
    match init::create(Path::new("."), name, template) {
        Ok(_) => {
            println!("Created {name}/ from the {template} template.");
            println!("Next: cd {name}, then run `lattice check`.");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("lattice: {error}");
            ExitCode::from(2)
        }
    }
}

fn check(path: &Path) -> ExitCode {
    let file = if path.is_dir() {
        path.join("ontology.yaml")
    } else {
        path.to_path_buf()
    };
    let bytes = match std::fs::read(&file) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("lattice: cannot read {}: {error}", file.display());
            return ExitCode::from(2);
        }
    };
    let name = file.display().to_string();
    let text = String::from_utf8_lossy(&bytes);
    let report = check_bytes(&bytes);
    print!("{}", render(&report, &name, &text));
    println!("{name}: {}", summary(&report));
    if report.has_errors() {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// Prints the design in ontology.yaml, or one class from it. The file must pass the checks with
/// no errors first, so that a view is never drawn from a broken design.
fn show_design(name: Option<&str>) -> ExitCode {
    let file = Path::new("ontology.yaml");
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("lattice: cannot read {}: {error}", file.display());
            return ExitCode::from(2);
        }
    };
    let (schema, report) = load_bytes(&bytes);
    let schema = match schema {
        Some(schema) if !report.has_errors() => schema,
        _ => {
            let text = String::from_utf8_lossy(&bytes);
            print!("{}", render(&report, "ontology.yaml", &text));
            println!("ontology.yaml: {}", summary(&report));
            return ExitCode::from(1);
        }
    };
    let text = match name {
        None => show::overview(&schema),
        Some(name) => match show::class(&schema, name) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("lattice: {error} in ontology.yaml");
                if let Some(help) = error.help() {
                    eprintln!("help: {help}");
                }
                return ExitCode::from(2);
            }
        },
    };
    print!("{text}");
    ExitCode::SUCCESS
}

/// Why `fmt` will not replace this file, if it is a link. Replacing a link would leave its target
/// unformatted, and replacing a file with other names would leave those names with the old text.
fn link_problem(file: &Path) -> Option<&'static str> {
    let metadata = std::fs::symlink_metadata(file).ok()?;
    if metadata.file_type().is_symlink() {
        return Some(
            "ontology.yaml is a link to another file, so fmt will not replace it. Run fmt on the \
             file it points to instead.",
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink() > 1 {
            return Some(
                "ontology.yaml has more than one name (a hard link), so fmt will not replace it.",
            );
        }
    }
    None
}

/// Rewrites ontology.yaml in the canonical layout. With `check_only`, it reports whether the file
/// would change, and writes nothing.
fn format_file(check_only: bool) -> ExitCode {
    let file = Path::new("ontology.yaml");
    if let Some(problem) = link_problem(file) {
        eprintln!("lattice: {problem} The file was not changed.");
        return ExitCode::from(2);
    }
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("lattice: cannot read {}: {error}", file.display());
            return ExitCode::from(2);
        }
    };
    let layout = match format_bytes(&bytes) {
        Ok(layout) => layout,
        Err(FormatError::Invalid(report)) => {
            let text = String::from_utf8_lossy(&bytes);
            print!("{}", render(&report, "ontology.yaml", &text));
            println!("ontology.yaml: {}", summary(&report));
            println!("lattice fmt did not change the file.");
            return ExitCode::from(1);
        }
        Err(FormatError::Comment { line }) => {
            eprintln!(
                "lattice: fmt cannot keep comments yet. Line {line} has a '#' that may start a \
                 comment. Remove it, or move it into a description. If the '#' is part of a \
                 text, write it as \\x23 and run fmt again. The file was not changed."
            );
            return ExitCode::from(2);
        }
        Err(FormatError::NotSafe) => {
            eprintln!("lattice: fmt could not check its own output, so the file was not changed.");
            return ExitCode::from(2);
        }
    };
    if layout.as_bytes() == bytes.as_slice() {
        println!("ontology.yaml is already formatted.");
        return ExitCode::SUCCESS;
    }
    if check_only {
        println!("ontology.yaml would change. Run `lattice fmt` to format it.");
        return ExitCode::from(1);
    }
    if let Err(error) = write_atomic(file, &layout) {
        eprintln!(
            "lattice: cannot write ontology.yaml: {error}. If another program has the file open, \
             close it. If the file is read-only, make it writable. Then run fmt again. The file \
             was not changed."
        );
        return ExitCode::from(2);
    }
    println!("Formatted ontology.yaml.");
    ExitCode::SUCCESS
}

/// Writes a file through a new temporary file in the same folder, then renames it over the old
/// one, so that an interrupted write leaves the old file in place. The temporary file must not
/// exist yet, so a link planted at its name is never followed. The old file's permissions are
/// kept, and the data is flushed to disk before the rename.
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let folder = match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };
    let name = path.file_name().map_or_else(
        || "ontology.yaml".to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let temp = folder.join(format!(
        ".{name}.{}-{nanos}.lattice-tmp",
        std::process::id()
    ));
    // The temporary file has the old file's permissions from the moment it exists, so no other
    // user can read the new text before the permissions are right. Owners, extended attributes,
    // and access control lists are not copied.
    let original = std::fs::metadata(path)?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(original.permissions().mode());
    }
    let file = options.open(&temp)?;
    let written = write_and_flush(file, text.as_bytes())
        .and_then(|()| std::fs::set_permissions(&temp, original.permissions()))
        .and_then(|()| std::fs::rename(&temp, path));
    if let Err(error) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(error);
    }
    sync_folder(folder);
    Ok(())
}

/// Writes the bytes and flushes them to disk. The file is closed when this returns.
fn write_and_flush(mut file: std::fs::File, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Flushes a folder's entries to disk, so that a rename survives a power cut. Only Unix lets a
/// folder be opened and synced this way, so elsewhere this does nothing.
fn sync_folder(folder: &Path) {
    #[cfg(unix)]
    {
        if let Ok(dir) = std::fs::File::open(folder) {
            let _ = dir.sync_all();
        }
    }
    #[cfg(not(unix))]
    {
        let _ = folder;
    }
}
