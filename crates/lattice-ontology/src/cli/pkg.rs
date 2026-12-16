//! The Phase 03 package commands: `lattice pkg add`, `lattice pkg check`, and
//! `lattice pkg update`. They discover installed packages offline, never run a package manager or
//! installed package code, and change files only through the staged atomic writers.

use std::path::{Path, PathBuf};

use clap::{Arg, ArgMatches, Command};

use super::Console;
use crate::add::{add_package_import_to_text, AddError};
use crate::files::{link_problem, write_file_atomic_bytes, write_files_atomic};
use crate::names::is_package_name;
use crate::pkg::{self, DiscoveredPackage, Ecosystem, VersionReq};
use crate::report::{
    self, import_lock_path, load_file, read_contents, render, resolve_project_bytes,
    resolved_lock_bytes, summary, too_large_report, update_package_lock, Contents, LockError,
};

pub(super) fn pkg_command() -> Command {
    Command::new("pkg")
        .about("Manage ontology package imports and verify or refresh ontology.lock.json")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new("add")
                .about("Add an installed package import and update ontology.lock.json")
                .arg(
                    Arg::new("name")
                        .value_name("NAME")
                        .required(true)
                        .help("The installed package name, such as acme-party"),
                )
                .arg(
                    Arg::new("constraint")
                        .long("constraint")
                        .value_name("RANGE")
                        .help(
                            "The version constraint to record: exact X.Y.Z or caret such as ^2.1.0 (default: the installed exact version)",
                        ),
                )
                .arg(
                    Arg::new("ecosystem")
                        .long("ecosystem")
                        .value_name("ECOSYSTEM")
                        .value_parser(["pypi", "npm"])
                        .help(
                            "Read only this ecosystem; inferred when the package is found in exactly one ecosystem",
                        ),
                ),
        )
        .subcommand(
            Command::new("check")
                .about("Verify installed packages and ontology.lock.json without writing")
                .arg(
                    Arg::new("path")
                        .value_name("PATH")
                        .default_value(".")
                        .help("A project folder or the ontology.yaml file"),
                ),
        )
        .subcommand(
            Command::new("update")
                .about("Refresh one direct package's installed version and digests in ontology.lock.json")
                .arg(
                    Arg::new("name")
                        .value_name("NAME")
                        .required(true)
                        .help("A direct package import in ontology.yaml"),
                )
                .arg(
                    Arg::new("path")
                        .value_name("PATH")
                        .default_value(".")
                        .help("A project folder or the ontology.yaml file"),
                ),
        )
}

pub(super) fn pkg_from_args(sub: &ArgMatches, console: &mut Console<'_>) -> u8 {
    match sub.subcommand() {
        Some(("add", args)) => add(args, console),
        Some(("check", args)) => check(args, console),
        Some(("update", args)) => update(args, console),
        _ => 2,
    }
}

struct FindFailure {
    code: u8,
    message: String,
    help: Option<String>,
}

fn install_help(name: &str, ecosystem: Option<Ecosystem>) -> String {
    let command = match ecosystem {
        Some(Ecosystem::Npm) => format!("`npm install {name}`"),
        Some(Ecosystem::PyPI) => format!("`pip install {name}`"),
        None => format!("`npm install {name}` or `pip install {name}`"),
    };
    format!(
        "install it with {command}, then run `lattice pkg add {name}` again; Lattice never runs package managers"
    )
}

fn find_installed(
    name: &str,
    explicit: Option<Ecosystem>,
    project_dir: &Path,
) -> Result<(Ecosystem, DiscoveredPackage), FindFailure> {
    if let Some(ecosystem) = explicit {
        return pkg::discover(ecosystem, name, project_dir)
            .map(|package| (ecosystem, package))
            .map_err(|message| FindFailure {
                code: 1,
                message: format!(
                    "cannot load {} package '{name}': {message}",
                    ecosystem.as_str()
                ),
                help: Some(install_help(name, Some(ecosystem))),
            });
    }
    let npm = pkg::discover(Ecosystem::Npm, name, project_dir);
    let pypi = pkg::discover(Ecosystem::PyPI, name, project_dir);
    match (npm, pypi) {
        (Ok(_), Ok(_)) => Err(FindFailure {
            code: 2,
            message: format!(
                "package '{name}' is installed as both npm and pypi; pass --ecosystem npm or --ecosystem pypi to choose one"
            ),
            help: Some(
                "choose the ecosystem whose installed metadata and ontology should be locked"
                    .to_string(),
            ),
        }),
        (Ok(package), Err(_)) => Ok((Ecosystem::Npm, package)),
        (Err(_), Ok(package)) => Ok((Ecosystem::PyPI, package)),
        (Err(npm_error), Err(pypi_error)) => Err(FindFailure {
            code: 1,
            message: format!(
                "cannot find installed package '{name}' in npm or pypi (npm: {npm_error}; pypi: {pypi_error})"
            ),
            help: Some(install_help(name, None)),
        }),
    }
}

fn add(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let name = args.get_one::<String>("name").map_or("", String::as_str);
    if !is_package_name(name) {
        console.warn_line(format!("lattice: '{name}' is not a valid package name"));
        console
            .warn_line("help: use lowercase letters, digits, and hyphens only, such as acme-party");
        return 2;
    }
    let constraint_arg = args.get_one::<String>("constraint").map(String::as_str);
    if let Some(text) = constraint_arg {
        if let Err(reason) = VersionReq::parse(text) {
            console.warn_line(format!(
                "lattice: the package version constraint '{text}' is not supported: {reason}"
            ));
            console.warn_line("help: use an exact X.Y.Z version or a caret range such as ^2.1.0");
            return 2;
        }
    }
    let explicit_ecosystem = args
        .get_one::<String>("ecosystem")
        .map(|text| Ecosystem::parse(text).expect("clap validates the ecosystem choices"));

    let file = PathBuf::from("ontology.yaml");
    if let Some(problem) = link_problem(&file) {
        console.warn_line(format!("lattice: {problem}"));
        console.warn_line("ontology.yaml and ontology.lock.json were not changed.");
        return 2;
    }
    let bytes = match read_contents(&file) {
        Ok(Contents::Bytes(bytes)) => bytes,
        Ok(Contents::TooLarge(len)) => {
            let report = too_large_report(len);
            console.say(render(&report, "ontology.yaml", ""));
            console.say_line("lattice pkg add did not change ontology.yaml or ontology.lock.json.");
            return 1;
        }
        Err(error) => {
            console.warn_line(format!("lattice: cannot read {}: {error}", file.display()));
            return 2;
        }
    };
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let (schema, report) = report::parse_bytes(&bytes);
    let Some(schema) = schema.filter(|_| !report.has_errors()) else {
        console.say(render(&report, "ontology.yaml", &text));
        console.say_line(format!("ontology.yaml: {}", summary(&report)));
        console.say_line("lattice pkg add did not change ontology.yaml or ontology.lock.json.");
        return 1;
    };
    if schema.imports.iter().any(|import| {
        import.name.value == name && (import.is_package() || import.is_legacy_package())
    }) {
        console.warn_line(format!(
            "lattice: package '{name}' is already imported in ontology.yaml"
        ));
        console.warn_line(
            "help: edit its version constraint in ontology.yaml, or remove the existing import manually before adding it with a different ecosystem",
        );
        console.warn_line("ontology.yaml and ontology.lock.json were not changed.");
        return 2;
    }
    if schema
        .imports
        .iter()
        .any(|import| import.is_legacy_package())
    {
        let checked = resolve_project_bytes(&file, &bytes);
        console.say(render(&checked.report, "ontology.yaml", &text));
        console.say_line(format!("ontology.yaml: {}", summary(&checked.report)));
        console.say_line("lattice pkg add did not change ontology.yaml or ontology.lock.json.");
        return 1;
    }

    let (ecosystem, discovered) = match find_installed(name, explicit_ecosystem, Path::new(".")) {
        Ok(found) => found,
        Err(failure) => {
            console.warn_line(format!("lattice: {}", failure.message));
            if let Some(help) = failure.help {
                console.warn_line(format!("help: {help}"));
            }
            console.warn_line("ontology.yaml and ontology.lock.json were not changed.");
            return failure.code;
        }
    };
    let constraint = constraint_arg
        .map(str::to_string)
        .unwrap_or_else(|| discovered.version.clone());
    let edited = match add_package_import_to_text(&text, name, ecosystem.as_str(), &constraint) {
        Ok(edited) => edited,
        Err(AddError::Invalid { report, .. }) => {
            console.say(render(&report, "ontology.yaml", &text));
            console.say_line(format!("ontology.yaml: {}", summary(&report)));
            console.say_line("lattice pkg add did not change ontology.yaml or ontology.lock.json.");
            return 1;
        }
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            if let Some(help) = error.help() {
                console.warn_line(format!("help: {help}"));
            }
            console.warn_line("ontology.yaml and ontology.lock.json were not changed.");
            return 2;
        }
    };

    let checked = resolve_project_bytes(&file, edited.as_bytes());
    if checked.report.has_errors() {
        console.say(render(&checked.report, "ontology.yaml", &edited));
        console.say_line(format!("ontology.yaml: {}", summary(&checked.report)));
        console.say_line("lattice pkg add did not change ontology.yaml or ontology.lock.json.");
        return 1;
    }
    let lock_bytes = match resolved_lock_bytes(&checked.resolved) {
        Ok(bytes) => bytes,
        Err(message) => {
            console.warn_line(format!("lattice: {message}"));
            console.warn_line("ontology.yaml and ontology.lock.json were not changed.");
            return 1;
        }
    };
    let lock_path = import_lock_path(&file);
    if let Err(error) = write_files_atomic(&[(&lock_path, &lock_bytes), (&file, edited.as_bytes())])
    {
        console.warn_line(format!(
            "lattice: cannot write the package changes: {error}"
        ));
        console.warn_line("ontology.yaml and ontology.lock.json were not changed.");
        return 2;
    }
    console.say_line(format!(
        "Added package '{name}' ({}, version {}) with constraint '{constraint}' to ontology.yaml.",
        ecosystem.as_str(),
        discovered.version
    ));
    console.say_line("Updated ontology.lock.json.");
    0
}

fn check(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let path = PathBuf::from(args.get_one::<String>("path").map_or(".", String::as_str));
    let file = if path.is_dir() {
        path.join("ontology.yaml")
    } else {
        path
    };
    let loaded = match load_file(&file) {
        Ok(loaded) => loaded,
        Err(error) => {
            console.warn_line(format!("lattice: cannot read {}: {error}", file.display()));
            return 2;
        }
    };
    let name = file.display().to_string();
    if loaded.report.has_errors() {
        console.say(render(&loaded.report, &name, &loaded.text));
        console.say_line(format!("{name}: {}", summary(&loaded.report)));
        console.say_line("Package check failed.");
        return 1;
    }
    let packages: Vec<String> = loaded
        .schema
        .as_ref()
        .map(|schema| {
            schema
                .imports
                .iter()
                .filter(|import| import.is_package())
                .filter_map(|import| {
                    let ecosystem = import.ecosystem.as_ref()?.value.as_str();
                    let version = import.version.as_ref()?.value.as_str();
                    Some(format!("{} {version} ({ecosystem})", import.name.value))
                })
                .collect()
        })
        .unwrap_or_default();
    if packages.is_empty() {
        console.say_line(
            "Package check passed: no package imports; ontology.lock.json matches the import graph.",
        );
    } else {
        console.say_line(format!(
            "Package check passed: {} package import(s) match ontology.lock.json ({}).",
            packages.len(),
            packages.join(", ")
        ));
    }
    0
}

fn update(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let name = args.get_one::<String>("name").map_or("", String::as_str);
    if !is_package_name(name) {
        console.warn_line(format!("lattice: '{name}' is not a valid package name"));
        console
            .warn_line("help: use lowercase letters, digits, and hyphens only, such as acme-party");
        return 2;
    }
    let path = PathBuf::from(args.get_one::<String>("path").map_or(".", String::as_str));
    let file = if path.is_dir() {
        path.join("ontology.yaml")
    } else {
        path
    };
    let bytes = match read_contents(&file) {
        Ok(Contents::Bytes(bytes)) => bytes,
        Ok(Contents::TooLarge(len)) => {
            let report = too_large_report(len);
            console.say(render(&report, &file.display().to_string(), ""));
            console
                .say_line("lattice pkg update did not change ontology.yaml or ontology.lock.json.");
            return 1;
        }
        Err(error) => {
            console.warn_line(format!("lattice: cannot read {}: {error}", file.display()));
            return 2;
        }
    };
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let name_label = file.display().to_string();
    let (schema, report) = report::parse_bytes(&bytes);
    let Some(schema) = schema.filter(|_| !report.has_errors()) else {
        console.say(render(&report, &name_label, &text));
        console.say_line(format!("{name_label}: {}", summary(&report)));
        console.say_line("lattice pkg update did not change ontology.yaml or ontology.lock.json.");
        return 1;
    };
    if !schema
        .imports
        .iter()
        .any(|import| import.is_package() && import.name.value == name)
    {
        console.warn_line(format!(
            "lattice: package '{name}' is not a direct package import in {}",
            file.display()
        ));
        console.warn_line(
            "help: add the package with `lattice pkg add`, or update the direct import that depends on it; pkg update never edits ontology.yaml",
        );
        console.warn_line("ontology.yaml and ontology.lock.json were not changed.");
        return 1;
    }
    let checked = resolve_project_bytes(&file, &bytes);
    if checked.report.has_errors() {
        console.say(render(&checked.report, &name_label, &text));
        console.say_line(format!("{name_label}: {}", summary(&checked.report)));
        console.say_line("lattice pkg update did not change ontology.yaml or ontology.lock.json.");
        return 1;
    }
    let updated = match update_package_lock(&file, &checked.resolved, name) {
        Ok(updated) => updated,
        Err(LockError::Invalid(message)) => {
            console.warn_line(format!("lattice: {message}. No lock file was changed."));
            return 1;
        }
        Err(LockError::Io(error)) => {
            console.warn_line(format!("lattice: {error}"));
            console.warn_line("No lock file was changed.");
            return 2;
        }
    };
    if updated.changed {
        let lock_path = import_lock_path(&file);
        if let Err(error) = write_file_atomic_bytes(&lock_path, &updated.bytes) {
            console.warn_line(format!(
                "lattice: cannot write {}: {error}. The lock file was not changed.",
                lock_path.display()
            ));
            return 2;
        }
    }
    if !updated.changed {
        console.say_line(format!(
            "Package '{name}' is unchanged: version {} -> {}; digest {} -> {}. ontology.lock.json was not changed.",
            updated.old_version, updated.new_version, updated.old_digest, updated.new_digest
        ));
    } else {
        if updated.old_version == updated.new_version && updated.old_digest == updated.new_digest {
            console.say_line(format!(
                "Package '{name}' is unchanged: version {} -> {}; digest {} -> {}; refreshed transitive lock entries.",
                updated.old_version, updated.new_version, updated.old_digest, updated.new_digest
            ));
        } else {
            console.say_line(format!(
                "Updated package '{name}' in ontology.lock.json: version {} -> {}; digest {} -> {}.",
                updated.old_version, updated.new_version, updated.old_digest, updated.new_digest
            ));
        }
        console.say_line(format!(
            "Refreshed {} package entry(ies): {}.",
            updated.refreshed.len(),
            updated.refreshed.join(", ")
        ));
    }
    0
}
