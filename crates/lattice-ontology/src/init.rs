//! Creating a project folder from a starter template: the work behind `lattice init` (docs/cli.md).

use std::fmt;
use std::path::{Path, PathBuf};

use crate::names;

/// The starter used when none is named.
pub const DEFAULT_TEMPLATE: &str = "blank";

/// The starters that ship with Lattice, by name. In each `ontology.yaml`, `{{name}}` marks where
/// the project name goes.
pub const TEMPLATES: [(&str, &str); 2] = [
    ("blank", include_str!("../templates/blank/ontology.yaml")),
    ("shop", include_str!("../templates/shop/ontology.yaml")),
];

const SETTINGS: &str = "\
# Settings for this project. Every setting is optional, and the built-in defaults apply to
# anything not written here. API keys and other secrets never go in this file. Use
# environment variables for them instead.
";

const GITIGNORE: &str = ".lattice/\n";

/// Why a project was not created. Every refusal is checked before anything is written.
#[derive(Debug)]
pub enum InitError {
    /// The name is not lowercase letters, digits, and hyphens.
    InvalidName(String),
    /// No starter has this name.
    UnknownTemplate(String),
    /// The folder exists and already holds something.
    NotEmpty(PathBuf),
    /// A file could not be written.
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

impl fmt::Display for InitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InitError::InvalidName(name) => write!(
                f,
                "'{name}' is not a valid project name. Use lowercase letters, digits, and hyphens, such as my-shop"
            ),
            InitError::UnknownTemplate(name) => {
                let choices: Vec<&str> = TEMPLATES.iter().map(|(known, _)| *known).collect();
                write!(
                    f,
                    "there is no template called '{name}'. Choose one of: {}",
                    choices.join(", ")
                )
            }
            InitError::NotEmpty(path) => write!(
                f,
                "'{}' already exists and is not an empty folder. Choose another name, or an empty folder",
                path.display()
            ),
            InitError::Io { path, source } => {
                write!(f, "cannot write '{}': {source}", path.display())
            }
        }
    }
}

impl std::error::Error for InitError {}

/// Creates the folder `parent/name` with `ontology.yaml`, `lattice.toml`, `.gitignore`, and an
/// empty `data/` folder. The name is used as the folder name and as the `name` in
/// `ontology.yaml`. Returns the new folder.
pub fn create(parent: &Path, name: &str, template: &str) -> Result<PathBuf, InitError> {
    if !names::is_package_name(name) {
        return Err(InitError::InvalidName(name.to_string()));
    }
    let (_, text) = TEMPLATES
        .iter()
        .find(|(known, _)| *known == template)
        .ok_or_else(|| InitError::UnknownTemplate(template.to_string()))?;
    let dir = parent.join(name);
    if dir.exists() && !is_empty_folder(&dir) {
        return Err(InitError::NotEmpty(dir));
    }
    let files = [
        (dir.join("ontology.yaml"), text.replace("{{name}}", name)),
        (dir.join("lattice.toml"), SETTINGS.to_string()),
        (dir.join(".gitignore"), GITIGNORE.to_string()),
        (dir.join("data").join(".gitkeep"), String::new()),
    ];
    for (path, contents) in files {
        write_file(&path, &contents)?;
    }
    Ok(dir)
}

fn is_empty_folder(dir: &Path) -> bool {
    dir.is_dir()
        && std::fs::read_dir(dir)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false)
}

fn write_file(path: &Path, contents: &str) -> Result<(), InitError> {
    let folder_ready = match path.parent() {
        Some(folder) => std::fs::create_dir_all(folder),
        None => Ok(()),
    };
    folder_ready
        .and_then(|()| std::fs::write(path, contents))
        .map_err(|source| InitError::Io {
            path: path.to_path_buf(),
            source,
        })
}
