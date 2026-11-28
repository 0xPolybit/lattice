//! The `lattice` command line. Each command is a thin layer over the library.
//!
//! Exit codes (docs/07): 0 when there are no errors, 1 when the check finds errors, and 2
//! when the command is used wrongly or a file cannot be read.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Arg, Command};
use lattice_ontology::{check_bytes, init, render, summary};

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
