//! Running the checks on a file, and printing the findings for people.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};

use serde::{Deserialize, Serialize};

use crate::check;
use crate::diagnostic::{Diagnostic, Severity};
use crate::files::{ensure_real_directory, write_file_atomic_bytes};
use crate::schema;
use crate::schema::Import;
use crate::yaml;

/// Every finding about one file, in the order they appear in the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub diagnostics: Vec<Diagnostic>,
}

impl Report {
    pub fn count(&self, severity: Severity) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity() == severity)
            .count()
    }

    pub fn has_errors(&self) -> bool {
        self.count(Severity::Error) > 0
    }
}

/// The contents of a design file as it was read, or the size of a file that is over the limit. A file over the
/// limit is not read into memory at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Contents {
    Bytes(Vec<u8>),
    TooLarge(u64),
}

/// Reads a design file, unless it is over the size limit. Only a regular file is read, so that a pipe or a device
/// cannot block the reader. The size is checked before anything is read.
pub fn read_contents(path: &Path) -> std::io::Result<Contents> {
    let file = std::fs::File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    if metadata.len() > yaml::MAX_BYTES as u64 {
        return Ok(Contents::TooLarge(metadata.len()));
    }
    read_bounded(file)
}

/// Reads a reader's contents to the limit and no further: one byte past the limit is read, so a reader that yields
/// more than the limit is refused whatever it claimed about its length. That covers a file that grows while it is read.
fn read_bounded(reader: impl Read) -> std::io::Result<Contents> {
    let limit = yaml::MAX_BYTES as u64;
    let mut bytes = Vec::new();
    reader.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Ok(Contents::TooLarge(bytes.len() as u64));
    }
    Ok(Contents::Bytes(bytes))
}

/// The report for a file over the size limit: its one finding, and no text to point into.
pub fn too_large_report(len: u64) -> Report {
    Report {
        diagnostics: vec![yaml::too_large(len)],
    }
}

/// A design file as the commands use it: its schema, if the reader could read it, its findings, and the text that
/// the findings point into. A file over the size limit is not read, so it has no text.
///
/// The schema of a file-based design also holds the classes and enums of its direct local imports, which follow the
/// file's own terms. `authored_classes` says how many of the schema's classes the file itself declares, so a caller
/// can tell its own terms from imported ones.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub schema: Option<schema::Schema>,
    pub report: Report,
    pub text: String,
    pub authored_classes: usize,
}

/// Reads a design file and checks it. The size limit applies before the file is read.
pub fn load_file(path: &Path) -> std::io::Result<Loaded> {
    Ok(match read_contents(path)? {
        Contents::TooLarge(len) => Loaded {
            schema: None,
            report: too_large_report(len),
            text: String::new(),
            authored_classes: 0,
        },
        Contents::Bytes(bytes) => load_file_bytes(path, &bytes),
    })
}

/// Checks file contents with the path needed to resolve local imports.
pub(crate) fn load_file_bytes(path: &Path, bytes: &[u8]) -> Loaded {
    if bytes.len() > yaml::MAX_BYTES {
        return Loaded {
            schema: None,
            report: too_large_report(bytes.len() as u64),
            text: String::new(),
            authored_classes: 0,
        };
    }
    load_project_bytes(path, bytes)
}

/// Creates or refreshes the explicit lock for a project's import graph.
pub fn write_import_lock(path: &Path) -> Result<usize, LockError> {
    let bytes = match read_contents(path).map_err(|error| {
        LockError::Io(std::io::Error::new(
            error.kind(),
            format!("cannot read ontology file {}: {error}", path.display()),
        ))
    })? {
        Contents::Bytes(bytes) => bytes,
        Contents::TooLarge(len) => {
            return Err(LockError::Invalid(format!(
                "the ontology file is {len} bytes, over the {} byte limit",
                yaml::MAX_BYTES
            )))
        }
    };
    let (schema, mut report) = parse_bytes(&bytes);
    let Some(mut schema) = schema else {
        return Err(LockError::Invalid(format!(
            "the ontology file cannot be read as YAML ({}): {}",
            summary(&report),
            error_details(&report)
        )));
    };
    if report.has_errors() {
        return Err(LockError::Invalid(format!(
            "the ontology file has errors ({}): {}",
            summary(&report),
            error_details(&report)
        )));
    }
    let authored_classes = schema.classes.len();
    let authored_enums = schema.enums.len();
    let locked_imports = resolve_imports(path, &mut schema, &mut report, GitAccess::Network);
    load_mappings(path, &mut schema, &mut report);
    check::check_resolved(
        &schema,
        authored_classes,
        authored_enums,
        &mut report.diagnostics,
    );
    if report.has_errors() {
        return Err(LockError::Invalid(format!(
            "the ontology or one of its imports has errors ({}): {}",
            summary(&report),
            error_details(&report)
        )));
    }
    if locked_imports.is_empty() {
        let lock_path = import_lock_path(path);
        match std::fs::remove_file(&lock_path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(LockError::Io(std::io::Error::new(
                    error.kind(),
                    format!("cannot remove {}: {error}", lock_path.display()),
                )))
            }
        }
        return Ok(0);
    }

    let lock = ImportLock {
        format: LOCK_FORMAT,
        imports: locked_imports,
    };
    let mut lock_bytes = serde_json::to_vec_pretty(&lock).map_err(|error| {
        LockError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("cannot encode ontology.lock.json: {error}"),
        ))
    })?;
    lock_bytes.push(b'\n');
    if lock_bytes.len() > yaml::MAX_BYTES {
        return Err(LockError::Invalid(format!(
            "ontology.lock.json is {} bytes, over the {} byte limit",
            lock_bytes.len(),
            yaml::MAX_BYTES
        )));
    }
    let lock_path = import_lock_path(path);
    write_file_atomic_bytes(&lock_path, &lock_bytes).map_err(|error| {
        LockError::Io(std::io::Error::new(
            error.kind(),
            format!("cannot write {}: {error}", lock_path.display()),
        ))
    })?;
    Ok(lock.imports.len())
}

/// Why the ontology import lock could not be written.
#[derive(Debug)]
pub enum LockError {
    Invalid(String),
    Io(std::io::Error),
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LockError::Invalid(message) => f.write_str(message),
            LockError::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for LockError {}

const LOCK_FORMAT: u8 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportLock {
    format: u8,
    imports: Vec<LockedImport>,
}

/// One file in the import graph. A local import records its path relative to the root ontology's
/// folder. A pinned Git import records the repository, the revision, and the file path inside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LockedImport {
    #[serde(skip_serializing_if = "Option::is_none")]
    git: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rev: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    blake3: String,
}

impl LockedImport {
    fn local(path: String, blake3: String) -> Self {
        LockedImport {
            git: None,
            rev: None,
            path: Some(path),
            blake3,
        }
    }

    fn git(git: String, rev: String, path: String, blake3: String) -> Self {
        LockedImport {
            git: Some(git),
            rev: Some(rev),
            path: Some(path),
            blake3,
        }
    }

    /// The entry without its content hash, which is what identifies it in the lock.
    fn same_file(&self, other: &LockedImport) -> bool {
        self.git == other.git && self.path == other.path
    }

    fn describe(&self) -> String {
        match (&self.git, &self.path) {
            (Some(git), Some(path)) => format!("git {git} path {path}"),
            (None, Some(path)) => path.clone(),
            _ => "(unknown file)".to_string(),
        }
    }
}

fn import_lock_path(ontology_path: &Path) -> std::path::PathBuf {
    let folder = ontology_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    folder.join("ontology.lock.json")
}

fn import_diagnostic(
    import: &Import,
    source_file: &Path,
    message: impl Into<String>,
) -> Diagnostic {
    Diagnostic::new("LAT-E009", import.name.pos, import.name.len, message)
        .with_help(
            "fix the import path or the imported ontology, then run `lattice lock` to record the current contents",
        )
        .with_file(source_file)
}

fn lock_diagnostic(
    import: &Import,
    ontology_path: &Path,
    message: impl Into<String>,
) -> Diagnostic {
    import_diagnostic(import, ontology_path, message)
}

/// Resolves and checks direct local imports for file-based operations.
fn load_project_bytes(path: &Path, bytes: &[u8]) -> Loaded {
    let text = String::from_utf8_lossy(bytes).into_owned();
    let (mut schema, mut report) = parse_bytes(bytes);
    let Some(mut schema) = schema.take() else {
        return Loaded {
            schema,
            report,
            text,
            authored_classes: 0,
        };
    };
    if schema.imports.is_empty() {
        let authored_classes = schema.classes.len();
        check::check(&schema, &mut report.diagnostics);
        load_mappings(path, &mut schema, &mut report);
        verify_no_imports_lock(path, &mut report);
        sort_diagnostics(&mut report);
        return Loaded {
            schema: Some(schema),
            report,
            text,
            authored_classes,
        };
    }
    let authored_classes = schema.classes.len();
    let authored_enums = schema.enums.len();
    let locked_imports = resolve_imports(path, &mut schema, &mut report, GitAccess::CacheOnly);
    load_mappings(path, &mut schema, &mut report);
    if !locked_imports.is_empty() {
        verify_import_lock(path, &schema.imports, &locked_imports, &mut report);
    }
    check::check_resolved(
        &schema,
        authored_classes,
        authored_enums,
        &mut report.diagnostics,
    );
    sort_diagnostics(&mut report);
    Loaded {
        schema: Some(schema),
        report,
        text,
        authored_classes,
    }
}

/// Reads and validates the optional mappings file beside the root ontology. Each finding points into
/// `mappings.yaml`, not into the ontology file that it was checked against.
fn load_mappings(path: &Path, schema: &mut schema::Schema, report: &mut Report) {
    let folder = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mapping_path = folder.join("mappings.yaml");
    let start = report.diagnostics.len();
    load_mappings_file(&mapping_path, schema, report);
    for diagnostic in &mut report.diagnostics[start..] {
        diagnostic.file = Some(mapping_path.clone());
    }
}

fn load_mappings_file(mapping_path: &Path, schema: &mut schema::Schema, report: &mut Report) {
    let bytes = match read_contents(mapping_path) {
        Ok(Contents::Bytes(bytes)) => bytes,
        Ok(Contents::TooLarge(len)) => {
            report.diagnostics.push(Diagnostic::new(
                "LAT-E011",
                crate::diagnostic::Pos::START,
                0,
                format!(
                    "mappings.yaml is {len} bytes, over the {} byte limit",
                    yaml::MAX_BYTES
                ),
            ));
            return;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            report.diagnostics.push(Diagnostic::new(
                "LAT-E009",
                crate::diagnostic::Pos::START,
                0,
                format!("cannot read {}: {error}", mapping_path.display()),
            ));
            return;
        }
    };
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        Err(error) => {
            report.diagnostics.push(Diagnostic::new(
                "LAT-E010",
                crate::diagnostic::Pos::START,
                1,
                format!("{} is not valid UTF-8 text", mapping_path.display()),
            ));
            let _ = error;
            return;
        }
    };
    match yaml::read(text) {
        Ok(root) => {
            schema.mappings.extend(schema::build_mappings(
                root.as_ref(),
                &mut report.diagnostics,
            ));
            check::check_mappings(schema, &mut report.diagnostics);
        }
        Err(mut diagnostic) => {
            diagnostic.message = format!("{}: {}", mapping_path.display(), diagnostic.message);
            report.diagnostics.push(diagnostic);
        }
    }
}

/// Whether resolving a Git import may reach the network. Only `lattice lock` may clone or fetch; every
/// read-only command uses the cache that `lock` wrote.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GitAccess {
    CacheOnly,
    Network,
}

/// Resolves, validates, and adds the whole local and pinned Git import graph to the in-memory view.
fn resolve_imports(
    path: &Path,
    schema: &mut schema::Schema,
    report: &mut Report,
    git_access: GitAccess,
) -> Vec<LockedImport> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let root_dir = std::fs::canonicalize(parent).unwrap_or_else(|_| normalize_path(parent));
    let mut state = ResolveState {
        root_dir,
        git_access,
        report,
        visited: HashMap::new(),
        stack: Vec::new(),
        locked: Vec::new(),
    };
    if let Ok(root) = std::fs::canonicalize(path) {
        state.stack.push(root);
    }
    let mut reused = KnownTerms::default();
    state.merge_imports(path, schema, &mut reused);
    state.locked
}

/// The classes and enums of files that are already in the resolved view. A second path to a shared
/// file contributes these terms to the importing file's check without adding them to the view again.
#[derive(Default)]
struct KnownTerms {
    classes: Vec<schema::Class>,
    enums: Vec<schema::Enum>,
}

impl KnownTerms {
    fn extend(&mut self, other: &KnownTerms) {
        self.classes.extend(other.classes.iter().cloned());
        self.enums.extend(other.enums.iter().cloned());
    }

    fn is_empty(&self) -> bool {
        self.classes.is_empty() && self.enums.is_empty()
    }
}

struct ResolveState<'a> {
    root_dir: PathBuf,
    git_access: GitAccess,
    report: &'a mut Report,
    /// Files whose terms are already in the resolved view, with their terms.
    visited: HashMap<PathBuf, KnownTerms>,
    /// The files on the current import path, which is how a cycle is found.
    stack: Vec<PathBuf>,
    locked: Vec<LockedImport>,
}

impl ResolveState<'_> {
    /// Resolves each import of `source_file` into `schema`, in the order the file lists them. An
    /// import that is already resolved adds its terms to `reused` instead.
    fn merge_imports(
        &mut self,
        source_file: &Path,
        schema: &mut schema::Schema,
        reused: &mut KnownTerms,
    ) {
        let imports = schema.imports.clone();
        for import in &imports {
            let Some(imported) = self.load_import(source_file, import, reused) else {
                continue;
            };
            if let Some(name) = conflicting_term(schema, &imported) {
                self.report.diagnostics.push(import_diagnostic(
                    import,
                    source_file,
                    format!(
                        "imported ontology {} repeats the term '{name}'",
                        self.describe_source(source_file)
                    ),
                ));
                continue;
            }
            schema.enums.extend(imported.enums);
            schema.classes.extend(imported.classes);
        }
    }

    fn load_import(
        &mut self,
        source_file: &Path,
        import: &Import,
        reused: &mut KnownTerms,
    ) -> Option<schema::Schema> {
        if import.range.is_some() || import.name.value.trim().is_empty() {
            return None;
        }
        if import.is_git() {
            return self.load_git_import(source_file, import);
        }
        self.load_local_import(source_file, import, reused)
    }

    fn load_local_import(
        &mut self,
        source_file: &Path,
        import: &Import,
        reused: &mut KnownTerms,
    ) -> Option<schema::Schema> {
        if !schema::is_relative_import_path(&import.name.value) {
            return None;
        }
        let folder = source_file
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let resolved = normalize_path(&folder.join(&import.name.value));
        let identity = match std::fs::canonicalize(&resolved) {
            Ok(path) => {
                if relative_path(&self.root_dir, &path).is_none() {
                    self.report.diagnostics.push(import_diagnostic(
                        import,
                        source_file,
                        format!(
                            "the imported ontology {} is on another volume, so the lock cannot record it relative to the project",
                            resolved.display()
                        ),
                    ));
                    return None;
                }
                path
            }
            Err(_) => resolved.clone(),
        };
        if let Some(index) = self.stack.iter().position(|path| path == &identity) {
            let cycle = self
                .stack
                .iter()
                .skip(index)
                .chain(std::iter::once(&identity))
                .map(|path| self.lock_name(path))
                .collect::<Vec<_>>()
                .join(" -> ");
            self.report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                format!("import cycle: {cycle}"),
            ));
            return None;
        }
        if let Some(known) = self.visited.get(&identity) {
            reused.extend(known);
            return None;
        }
        let bytes = match read_contents(&resolved) {
            Ok(Contents::Bytes(bytes)) => bytes,
            Ok(Contents::TooLarge(len)) => {
                self.report.diagnostics.push(import_diagnostic(
                    import,
                    source_file,
                    format!(
                        "imported ontology is {len} bytes, over the {} byte limit",
                        yaml::MAX_BYTES
                    ),
                ));
                return None;
            }
            Err(error) => {
                self.report.diagnostics.push(import_diagnostic(
                    import,
                    source_file,
                    format!(
                        "cannot read imported ontology {}: {error}",
                        resolved.display()
                    ),
                ));
                return None;
            }
        };
        self.locked.push(LockedImport::local(
            self.lock_name(&identity),
            blake3::hash(&bytes).to_hex().to_string(),
        ));
        let (mut imported, mut imported_report) = parse_bytes(&bytes);
        let Some(mut imported) = imported.take() else {
            self.report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                format!(
                    "imported ontology {} cannot be read: {}",
                    resolved.display(),
                    error_details(&imported_report)
                ),
            ));
            return None;
        };
        if !imported.imports.is_empty() {
            let authored_classes = imported.classes.len();
            let authored_enums = imported.enums.len();
            self.stack.push(identity.clone());
            let mut reused_here = KnownTerms::default();
            self.merge_imports(&resolved, &mut imported, &mut reused_here);
            self.stack.pop();
            if reused_here.is_empty() {
                check::check_resolved(
                    &imported,
                    authored_classes,
                    authored_enums,
                    &mut imported_report.diagnostics,
                );
            } else {
                let mut view = imported.clone();
                view.classes.extend(reused_here.classes);
                view.enums.extend(reused_here.enums);
                check::check_resolved(
                    &view,
                    authored_classes,
                    authored_enums,
                    &mut imported_report.diagnostics,
                );
            }
        } else {
            check::check(&imported, &mut imported_report.diagnostics);
        }
        if imported_report.has_errors() {
            self.report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                format!(
                    "imported ontology {} has errors: {}",
                    resolved.display(),
                    first_error(&imported_report)
                ),
            ));
            return None;
        }
        self.visited.insert(
            identity,
            KnownTerms {
                classes: imported.classes.clone(),
                enums: imported.enums.clone(),
            },
        );
        Some(imported)
    }

    fn load_git_import(&mut self, source_file: &Path, import: &Import) -> Option<schema::Schema> {
        let git = import.git.as_ref()?;
        let rev = import.rev.as_ref()?;
        if !schema::is_allowed_git_url(&git.value)
            || !schema::is_full_commit_sha(&rev.value)
            || !schema::is_repository_path(&import.name.value)
        {
            return None;
        }
        let rev = rev.value.as_str();
        let repo = self.git_checkout(source_file, &git.value, rev, import)?;
        let bytes = match git_blob(&repo, rev, &import.name.value) {
            Ok(bytes) => bytes,
            Err(message) => {
                self.report
                    .diagnostics
                    .push(import_diagnostic(import, source_file, message));
                return None;
            }
        };
        self.locked.push(LockedImport::git(
            git.value.clone(),
            rev.to_string(),
            import.name.value.clone(),
            blake3::hash(&bytes).to_hex().to_string(),
        ));
        let (imported, mut imported_report) = parse_bytes(&bytes);
        let Some(imported) = imported else {
            self.report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                format!(
                    "the pinned ontology cannot be read: {}",
                    error_details(&imported_report)
                ),
            ));
            return None;
        };
        if !imported.imports.is_empty() {
            self.report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                "a pinned Git ontology cannot have imports of its own yet",
            ));
            return None;
        }
        check::check(&imported, &mut imported_report.diagnostics);
        if imported_report.has_errors() {
            self.report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                format!(
                    "the pinned ontology has errors: {}",
                    first_error(&imported_report)
                ),
            ));
            return None;
        }
        Some(imported)
    }

    /// Returns the cached repository for `url`. Only `lattice lock` clones or fetches and checks out the
    /// exact commit; a read-only command reads an existing cache and refuses when it is missing. Every
    /// Git call receives its arguments as an array.
    fn git_checkout(
        &mut self,
        source_file: &Path,
        url: &str,
        rev: &str,
        import: &Import,
    ) -> Option<PathBuf> {
        let lattice = plain_path(&self.root_dir).join(".lattice");
        let cache = lattice.join("git");
        let network = self.git_access == GitAccess::Network;
        for folder in [&lattice, &cache] {
            if let Err(message) = ensure_cache_root(folder, &self.root_dir, network) {
                self.report
                    .diagnostics
                    .push(import_diagnostic(import, source_file, message));
                return None;
            }
        }
        let name = blake3::hash(url.as_bytes()).to_hex().to_string();
        let repo = cache.join(name);
        let exists = match std::fs::symlink_metadata(&repo) {
            Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => true,
            Ok(_) => {
                self.report.diagnostics.push(import_diagnostic(
                    import,
                    source_file,
                    format!("the Git cache {} is not a real folder", repo.display()),
                ));
                return None;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => {
                self.report.diagnostics.push(import_diagnostic(
                    import,
                    source_file,
                    format!("cannot inspect the Git cache {}: {error}", repo.display()),
                ));
                return None;
            }
        };
        if exists {
            match std::fs::canonicalize(&repo) {
                Ok(path) if path.starts_with(&self.root_dir) => {}
                Ok(_) => {
                    self.report.diagnostics.push(import_diagnostic(
                        import,
                        source_file,
                        format!(
                            "the Git cache {} resolves outside the project",
                            repo.display()
                        ),
                    ));
                    return None;
                }
                Err(error) => {
                    self.report.diagnostics.push(import_diagnostic(
                        import,
                        source_file,
                        format!("cannot read the Git cache {}: {error}", repo.display()),
                    ));
                    return None;
                }
            }
        } else if !network {
            self.report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                format!(
                    "the Git cache {} is missing; run `lattice lock` to clone it",
                    repo.display()
                ),
            ));
            return None;
        }
        if !exists {
            let output = git_command()
                .arg("clone")
                .arg("--quiet")
                .arg("--")
                .arg(url)
                .arg(&repo)
                .output();
            if !git_succeeded(
                output,
                import,
                source_file,
                "clone the repository",
                self.report,
            ) {
                return None;
            }
        } else if network {
            let output = git_command()
                .arg("-C")
                .arg(&repo)
                .args(["fetch", "--quiet", "--", "origin"])
                .output();
            if !git_succeeded(
                output,
                import,
                source_file,
                "fetch the repository",
                self.report,
            ) {
                return None;
            }
        }
        let mut found = git_commit_exists(&repo, rev);
        if !found && network {
            let output = git_command()
                .arg("-C")
                .arg(&repo)
                .args(["fetch", "--quiet", "--", "origin", rev])
                .output();
            if !git_succeeded(
                output,
                import,
                source_file,
                "fetch the pinned revision",
                self.report,
            ) {
                return None;
            }
            found = git_commit_exists(&repo, rev);
        }
        if !found {
            let message = if network {
                format!("the pinned revision {rev} is not in the repository")
            } else {
                format!("the pinned revision {rev} is not in the Git cache; run `lattice lock`")
            };
            self.report
                .diagnostics
                .push(import_diagnostic(import, source_file, message));
            return None;
        }
        if network {
            let output = git_command()
                .arg("-C")
                .arg(&repo)
                .args([
                    "-c",
                    "advice.detachedHead=false",
                    "checkout",
                    "--quiet",
                    "--detach",
                    "--force",
                    rev,
                ])
                .output();
            if !git_succeeded(
                output,
                import,
                source_file,
                "check out the pinned revision",
                self.report,
            ) {
                return None;
            }
            let head = git_command()
                .arg("-C")
                .arg(&repo)
                .args(["rev-parse", "HEAD"])
                .output();
            match head {
                Ok(output) if output.status.success() => {
                    let actual = String::from_utf8_lossy(&output.stdout).trim().to_string();
                    if actual != rev {
                        self.report.diagnostics.push(import_diagnostic(
                            import,
                            source_file,
                            format!("the checked-out revision is {actual}, not {rev}"),
                        ));
                        return None;
                    }
                }
                Ok(output) => {
                    let detail = git_detail(&output);
                    self.report.diagnostics.push(import_diagnostic(
                        import,
                        source_file,
                        format!("cannot read the checked-out revision: {detail}"),
                    ));
                    return None;
                }
                Err(error) => {
                    self.report.diagnostics.push(import_diagnostic(
                        import,
                        source_file,
                        format!("cannot run git: {error}"),
                    ));
                    return None;
                }
            }
        }
        Some(repo)
    }

    /// A path for a message or lock entry: relative to the root ontology's folder, with `/` separators.
    fn lock_name(&self, path: &Path) -> String {
        relative_path(&self.root_dir, path)
            .unwrap_or_else(|| path.to_path_buf())
            .to_string_lossy()
            .replace('\\', "/")
    }

    fn describe_source(&self, source_file: &Path) -> String {
        self.lock_name(source_file)
    }
}

fn conflicting_term(schema: &schema::Schema, imported: &schema::Schema) -> Option<String> {
    imported
        .classes
        .iter()
        .map(|class| class.name.value.as_str())
        .find(|name| schema.classes.iter().any(|class| class.name.value == *name))
        .or_else(|| {
            imported
                .enums
                .iter()
                .map(|enum_def| enum_def.name.value.as_str())
                .find(|name| {
                    schema
                        .enums
                        .iter()
                        .any(|enum_def| enum_def.name.value == *name)
                })
        })
        .map(str::to_string)
}

/// Accepts a real cache folder inside `root`, creating it when `create` is set. A link, a folder that
/// resolves outside the project, or a missing folder in read-only mode is refused with the reason.
fn ensure_cache_root(path: &Path, root: &Path, create: bool) -> Result<(), String> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => {
            return Err(format!(
                "the Git cache {} is not a real folder",
                path.display()
            ))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if !create {
                return Err(format!(
                    "the Git cache {} is missing; run `lattice lock` to create it",
                    path.display()
                ));
            }
            ensure_real_directory(path).map_err(|error| {
                format!("cannot create the Git cache {}: {error}", path.display())
            })?;
        }
        Err(error) => {
            return Err(format!(
                "cannot inspect the Git cache {}: {error}",
                path.display()
            ))
        }
    }
    let canonical = std::fs::canonicalize(path)
        .map_err(|error| format!("cannot read the Git cache {}: {error}", path.display()))?;
    if !canonical.starts_with(root) {
        return Err(format!(
            "the Git cache {} resolves outside the project",
            path.display()
        ));
    }
    Ok(())
}

/// A command for Git with prompting turned off, so that a missing credential fails instead of waiting.
fn git_command() -> Command {
    let mut command = Command::new("git");
    command.env("GIT_TERMINAL_PROMPT", "0");
    command
}

fn git_commit_exists(repo: &Path, rev: &str) -> bool {
    let commit = format!("{rev}^{{commit}}");
    git_command()
        .arg("-C")
        .arg(repo)
        .args([
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &commit,
        ])
        .output()
        .is_ok_and(|output| output.status.success())
}

/// Reports a failed Git command with its stderr. Returns whether the command succeeded.
fn git_succeeded(
    output: std::io::Result<Output>,
    import: &Import,
    source_file: &Path,
    action: &str,
    report: &mut Report,
) -> bool {
    match output {
        Ok(output) if output.status.success() => true,
        Ok(output) => {
            report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                format!("cannot {action}: {}", git_detail(&output)),
            ));
            false
        }
        Err(error) => {
            report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                format!("cannot run git to {action}: {error}"),
            ));
            false
        }
    }
}

fn git_detail(output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr.trim();
    let detail = if detail.is_empty() {
        output.status.to_string()
    } else {
        detail.to_string()
    };
    detail.chars().take(2000).collect()
}

/// Reads a regular file at a pinned revision from the repository's object database. The working tree
/// is not consulted, so a symbolic link or submodule recorded in the repository cannot make Lattice
/// read a file outside the cache.
fn git_blob(repo: &Path, rev: &str, path: &str) -> Result<Vec<u8>, String> {
    let listing = git_command()
        .arg("-C")
        .arg(repo)
        .args(["ls-tree", "-l", "-z", rev, "--"])
        .arg(path)
        .output()
        .map_err(|error| format!("cannot run git to look up the pinned file {path}: {error}"))?;
    if !listing.status.success() {
        return Err(format!(
            "cannot look up the pinned file {path}: {}",
            git_detail(&listing)
        ));
    }
    let entries = String::from_utf8_lossy(&listing.stdout);
    let mut entries = entries.split('\0').filter(|entry| !entry.is_empty());
    let entry = match (entries.next(), entries.next()) {
        (Some(entry), None) => entry,
        (None, _) => return Err(format!("the pinned file {path} is not in the revision")),
        (Some(_), Some(_)) => {
            return Err(format!(
                "the pinned path {path} is not a single file in the revision"
            ))
        }
    };
    let (fields, listed) = entry
        .split_once('\t')
        .ok_or_else(|| format!("cannot read the pinned file {path}: unexpected Git output"))?;
    let fields: Vec<&str> = fields.split_whitespace().collect();
    if fields.len() != 4 || listed != path {
        return Err(format!("the pinned file {path} is not in the revision"));
    }
    let (mode, kind, object, size) = (fields[0], fields[1], fields[2], fields[3]);
    let what = match mode {
        "120000" => Some("a symbolic link"),
        "160000" => Some("a submodule"),
        "040000" => Some("a folder"),
        _ if kind != "blob" => Some("not a regular file"),
        _ => None,
    };
    if let Some(what) = what {
        return Err(format!(
            "the pinned path {path} is {what}, not a regular file"
        ));
    }
    if !matches!(mode, "100644" | "100755") {
        return Err(format!(
            "the pinned path {path} is not a regular file (mode {mode})"
        ));
    }
    let Ok(size) = size.parse::<u64>() else {
        return Err(format!(
            "cannot read the pinned file {path}: unexpected Git output"
        ));
    };
    if size > yaml::MAX_BYTES as u64 {
        return Err(format!(
            "the pinned file is {size} bytes, over the {} byte limit",
            yaml::MAX_BYTES
        ));
    }
    let blob = git_command()
        .arg("-C")
        .arg(repo)
        .args(["cat-file", "blob", object])
        .output()
        .map_err(|error| format!("cannot run git to read the pinned file {path}: {error}"))?;
    if !blob.status.success() {
        return Err(format!(
            "cannot read the pinned file {path}: {}",
            git_detail(&blob)
        ));
    }
    if blob.stdout.len() > yaml::MAX_BYTES {
        return Err(format!(
            "the pinned file is {} bytes, over the {} byte limit",
            blob.stdout.len(),
            yaml::MAX_BYTES
        ));
    }
    Ok(blob.stdout)
}

/// The path of `target` relative to `base`, when both share a root. Both are expected to be
/// normalized or canonical.
fn relative_path(base: &Path, target: &Path) -> Option<PathBuf> {
    let base: Vec<Component<'_>> = base.components().collect();
    let target: Vec<Component<'_>> = target.components().collect();
    let common = base
        .iter()
        .zip(&target)
        .take_while(|(left, right)| left == right)
        .count();
    if common == 0 {
        return None;
    }
    let mut out = PathBuf::new();
    for _ in common..base.len() {
        out.push("..");
    }
    for component in &target[common..] {
        out.push(component.as_os_str());
    }
    Some(out)
}

/// Removes the Windows verbatim prefix from a canonical path, because Git rejects it. Elsewhere the
/// path is returned unchanged.
fn plain_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

/// Removes `.` and resolves `..` in a path without reading the file system.
fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(component.as_os_str());
                }
            }
            _ => out.push(component.as_os_str()),
        }
    }
    out
}

fn verify_import_lock(
    ontology_path: &Path,
    imports: &[Import],
    actual: &[LockedImport],
    report: &mut Report,
) {
    let lock_path = import_lock_path(ontology_path);
    let Some(first) = imports.first() else {
        return;
    };
    let bytes = match read_contents(&lock_path) {
        Ok(Contents::Bytes(bytes)) => bytes,
        Ok(Contents::TooLarge(len)) => {
            report.diagnostics.push(lock_diagnostic(
                first,
                ontology_path,
                format!(
                    "{} is {len} bytes, over the {} byte limit",
                    lock_path.display(),
                    yaml::MAX_BYTES
                ),
            ));
            return;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            report.diagnostics.push(lock_diagnostic(
                first,
                ontology_path,
                "ontology.lock.json is missing",
            ));
            return;
        }
        Err(error) => {
            report.diagnostics.push(lock_diagnostic(
                first,
                ontology_path,
                format!("cannot read {}: {error}", lock_path.display()),
            ));
            return;
        }
    };
    let lock = match serde_json::from_slice::<ImportLock>(&bytes) {
        Ok(lock) if lock.format == LOCK_FORMAT => lock,
        Ok(_) => {
            report.diagnostics.push(lock_diagnostic(
                first,
                ontology_path,
                "ontology.lock.json has an unsupported format version",
            ));
            return;
        }
        Err(error) => {
            report.diagnostics.push(lock_diagnostic(
                first,
                ontology_path,
                format!("ontology.lock.json is invalid: {error}"),
            ));
            return;
        }
    };
    if lock.imports.as_slice() != actual {
        let detail = lock_difference(&lock.imports, actual)
            .map_or_else(String::new, |detail| format!(" ({detail})"));
        report.diagnostics.push(lock_diagnostic(
            first,
            ontology_path,
            format!(
                "ontology.lock.json does not match the current imports or their contents{detail}"
            ),
        ));
    }
}

/// The first difference between the lock and the resolved graph, for a message that names the file.
fn lock_difference(locked: &[LockedImport], actual: &[LockedImport]) -> Option<String> {
    for entry in actual {
        match locked.iter().find(|locked| locked.same_file(entry)) {
            None => return Some(format!("no entry for {}", entry.describe())),
            Some(locked) if locked.blake3 != entry.blake3 || locked.rev != entry.rev => {
                return Some(format!("content changed for {}", entry.describe()))
            }
            Some(_) => {}
        }
    }
    for entry in locked {
        if !actual.iter().any(|actual| actual.same_file(entry)) {
            return Some(format!("stale entry for {}", entry.describe()));
        }
    }
    None
}

/// Rejects a lock that still lists imports when the ontology declares none. A project without
/// imports needs no lock, and a committed lock that lists removed imports is stale.
fn verify_no_imports_lock(ontology_path: &Path, report: &mut Report) {
    let lock_path = import_lock_path(ontology_path);
    let bytes = match read_contents(&lock_path) {
        Ok(Contents::Bytes(bytes)) => bytes,
        Ok(Contents::TooLarge(len)) => {
            report.diagnostics.push(
                Diagnostic::new(
                    "LAT-E009",
                    crate::diagnostic::Pos::START,
                    0,
                    format!(
                        "{} is {len} bytes, over the {} byte limit",
                        lock_path.display(),
                        yaml::MAX_BYTES
                    ),
                )
                .with_file(lock_path.clone()),
            );
            return;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            report.diagnostics.push(
                Diagnostic::new(
                    "LAT-E009",
                    crate::diagnostic::Pos::START,
                    0,
                    format!("cannot read {}: {error}", lock_path.display()),
                )
                .with_file(lock_path.clone()),
            );
            return;
        }
    };
    let message = match serde_json::from_slice::<ImportLock>(&bytes) {
        Ok(lock) if lock.format != LOCK_FORMAT => {
            "ontology.lock.json has an unsupported format version".to_string()
        }
        Ok(lock) if lock.imports.is_empty() => return,
        Ok(lock) => format!(
            "ontology.lock.json lists {} import(s), but the ontology imports nothing",
            lock.imports.len()
        ),
        Err(_) => "ontology.lock.json is invalid".to_string(),
    };
    report.diagnostics.push(
        Diagnostic::new("LAT-E009", crate::diagnostic::Pos::START, 0, message)
            .with_help("run `lattice lock` to remove the unused lock, or add the import back")
            .with_file(lock_path),
    );
}

/// Checks the raw bytes of a file. A file over the size limit is refused whatever its encoding, and text that is
/// not UTF-8 is reported with its position.
pub fn check_bytes(bytes: &[u8]) -> Report {
    load_bytes(bytes).1
}

/// Reads and checks the raw bytes of a file, and returns the schema with the findings. A file over the size limit
/// is refused first, so that its encoding is never examined. Text that is not UTF-8 is reported with its position,
/// and no schema is returned for it.
pub fn load_bytes(bytes: &[u8]) -> (Option<schema::Schema>, Report) {
    let (schema, mut report) = parse_bytes(bytes);
    if let Some(schema) = &schema {
        check::check(schema, &mut report.diagnostics);
    }
    sort_diagnostics(&mut report);
    (schema, report)
}

/// Reads and builds a file without running whole-schema checks.
fn parse_bytes(bytes: &[u8]) -> (Option<schema::Schema>, Report) {
    if bytes.len() > yaml::MAX_BYTES {
        return (None, too_large_report(bytes.len() as u64));
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => parse_text(text),
        Err(error) => {
            // The position is counted in the text as render shows it, which has no byte-order mark.
            let valid = yaml::strip_bom(
                std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default(),
            );
            let pos = yaml::pos_of_byte(valid, valid.len());
            let diagnostic =
                Diagnostic::new("LAT-E010", pos, 1, "the file is not valid UTF-8 text")
                    .with_help("save the file as UTF-8");
            let report = Report {
                diagnostics: vec![diagnostic],
            };
            (None, report)
        }
    }
}

/// Checks the text of a file.
pub fn check_text(text: &str) -> Report {
    load_text(text).1
}

/// Reads the text of a file, builds the schema, and runs the checks. The schema is returned
/// whenever the reader could read the text, even when the checks found errors. It is `None` only
/// when the reader refused the text.
pub fn load_text(text: &str) -> (Option<schema::Schema>, Report) {
    let (schema, mut report) = parse_text(text);
    if let Some(schema) = &schema {
        check::check(schema, &mut report.diagnostics);
    }
    sort_diagnostics(&mut report);
    (schema, report)
}

fn sort_diagnostics(report: &mut Report) {
    report.diagnostics.sort_by_key(|diagnostic| {
        (
            diagnostic.file.clone(),
            diagnostic.pos.line,
            diagnostic.pos.col,
        )
    });
}

fn error_details(report: &Report) -> String {
    report
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity() == Severity::Error)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>()
        .join("; ")
}

/// The message of the first error, or the count line when the report has none.
fn first_error(report: &Report) -> String {
    report
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.severity() == Severity::Error)
        .map_or_else(|| summary(report), |diagnostic| diagnostic.message.clone())
}

/// Reads and builds a design without running whole-schema checks.
pub(crate) fn parse_text(text: &str) -> (Option<schema::Schema>, Report) {
    let mut diagnostics = Vec::new();
    let schema = match yaml::read(text) {
        Err(diagnostic) => {
            diagnostics.push(diagnostic);
            None
        }
        Ok(root) => {
            let schema = schema::build(root.as_ref(), &mut diagnostics);
            Some(schema)
        }
    };
    diagnostics.sort_by_key(|d| (d.pos.line, d.pos.col));
    (schema, Report { diagnostics })
}

/// The count line at the end of a check, such as `0 errors, 1 warning, 0 hints`.
pub fn summary(report: &Report) -> String {
    format!(
        "{}, {}, {}",
        plural(report.count(Severity::Error), "error"),
        plural(report.count(Severity::Warning), "warning"),
        plural(report.count(Severity::Hint), "hint"),
    )
}

fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("{n} {word}")
    } else {
        format!("{n} {word}s")
    }
}

/// Prints each finding with its code, its place in the file, the part of its line around the finding, and the hint.
/// That part and the underline are each at most a few dozen characters, so a long line does not flood the output. A
/// message can quote the file's own text, so a message is as long as the text it quotes, and the size limit bounds it.
pub fn render(report: &Report, file: &str, text: &str) -> String {
    // A text with nothing after its byte-order mark has no lines to point into. `yaml::lines` would count one empty
    // line, so it is not used then.
    let body = yaml::strip_bom(text);
    let lines = if body.is_empty() {
        Vec::new()
    } else {
        yaml::lines(body)
    };
    let mut out = String::new();
    // The characters of the line that was split last. Findings are in file order, so a line with many findings is
    // split once, not once per finding.
    let mut split_line = 0;
    let mut chars: Vec<char> = Vec::new();
    for d in &report.diagnostics {
        let width = d.pos.line.to_string().len();
        let source_file = d
            .file
            .as_ref()
            .map_or_else(|| file.to_string(), |path| path.display().to_string());
        out.push_str(&format!(
            "{}[{}]: {}\n",
            d.severity().label(),
            d.code,
            d.message
        ));
        out.push_str(&format!(
            "{:width$}--> {source_file}:{}:{}\n",
            "", d.pos.line, d.pos.col
        ));
        out.push_str(&format!("{:width$} |\n", ""));
        // A finding from another file has no source text here; its path and position still name it.
        if d.file.is_none() {
            if let Some(source) = d.pos.line.checked_sub(1).and_then(|i| lines.get(i)) {
                if split_line != d.pos.line {
                    chars = source.chars().collect();
                    split_line = d.pos.line;
                }
                let (shown, offset, carets) = snippet(&chars, d.pos.col, d.len);
                out.push_str(&format!("{:>width$} | {shown}\n", d.pos.line));
                if carets > 0 {
                    let spaces = " ".repeat(offset);
                    out.push_str(&format!("{:width$} | {spaces}{}\n", "", "^".repeat(carets)));
                }
            }
        }
        if let Some(help) = &d.help {
            out.push_str(&format!("help: {help}\n"));
        }
        out.push('\n');
    }
    out
}

/// The part of a source line that a finding shows, where the underline starts within that part, and how many
/// characters it underlines. A finding shows at most `CONTEXT` characters on each side of its place, and an
/// ellipsis marks each side where the line was cut. The underline is at most `CONTEXT` characters long, so a
/// finding that spans a long value does not print the value.
fn snippet(chars: &[char], col: usize, len: usize) -> (String, usize, usize) {
    const CONTEXT: usize = 60;
    let total = chars.len();
    let focus = col.saturating_sub(1).min(total);
    let carets = len.min(CONTEXT);
    let start = focus.saturating_sub(CONTEXT);
    let end = (focus + carets.max(1) + CONTEXT).min(total);
    let mut shown = String::new();
    if start > 0 {
        shown.push('…');
    }
    shown.extend(&chars[start..end]);
    if end < total {
        shown.push('…');
    }
    let offset = focus - start + usize::from(start > 0);
    (shown, offset, carets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pos;

    #[test]
    fn the_summary_uses_singular_and_plural_forms() {
        assert_eq!(summary(&Report::default()), "0 errors, 0 warnings, 0 hints");
        let one = Report {
            diagnostics: vec![Diagnostic::new("LAT-H001", crate::Pos::START, 1, "x")],
        };
        assert_eq!(summary(&one), "0 errors, 0 warnings, 1 hint");
    }

    #[test]
    fn a_file_with_only_carriage_returns_shows_the_right_line() {
        let text = "name: shop\rversion: 0.1.0\rclasses: {}\r";
        let out = render(&check_text(text), "f.yaml", text);
        assert!(out.contains("--> f.yaml:3:1"), "{out}");
        assert!(out.contains("3 | classes: {}"), "{out}");
    }

    #[test]
    fn a_long_line_shows_only_the_part_around_the_finding() {
        let line = format!("name: {}", "x".repeat(100_000));
        let finding = Diagnostic::new(
            "LAT-E002",
            Pos {
                line: 1,
                col: 50_000,
            },
            3,
            "x",
        );
        let report = Report {
            diagnostics: vec![finding],
        };
        let out = render(&report, "f.yaml", &line);
        let source = out
            .lines()
            .find(|l| l.starts_with("1 | "))
            .expect("the source line is shown");
        assert!(
            source.chars().count() < 200,
            "{} characters",
            source.chars().count()
        );
        assert!(source.contains('…'), "{source}");
        assert!(out.contains("^^^"), "{out}");
    }

    #[test]
    fn a_finding_with_no_text_shows_no_source_line() {
        let out = render(&too_large_report(2_000_000), "f.yaml", "");
        assert!(out.contains("error[LAT-E011]"), "{out}");
        assert!(!out.contains("1 |"), "{out}");
    }

    #[test]
    fn a_text_with_only_a_byte_order_mark_shows_no_source_line() {
        let report = Report {
            diagnostics: vec![Diagnostic::new(
                "LAT-E015",
                Pos::START,
                0,
                "the file is empty",
            )],
        };
        for text in ["", "\u{feff}"] {
            let out = render(&report, "f.yaml", text);
            assert!(!out.contains("1 |"), "{text:?}: {out}");
        }
    }

    #[test]
    fn a_span_that_covers_a_long_value_is_underlined_for_a_bounded_length() {
        let line = format!("name: {}", "x".repeat(100_000));
        let finding = Diagnostic::new("LAT-E002", Pos { line: 1, col: 7 }, 100_000, "x");
        let report = Report {
            diagnostics: vec![finding],
        };
        let out = render(&report, "f.yaml", &line);
        let source = out
            .lines()
            .find(|l| l.starts_with("1 | "))
            .expect("the source line is shown");
        assert!(
            source.chars().count() < 200,
            "{} characters",
            source.chars().count()
        );
        let underline = out
            .lines()
            .find(|l| l.contains('^'))
            .expect("the underline is shown");
        assert!(
            underline.matches('^').count() <= 60,
            "{} carets",
            underline.matches('^').count()
        );
    }

    #[test]
    fn a_reader_is_read_to_one_byte_past_the_limit_and_no_further() {
        let limit = yaml::MAX_BYTES;
        let exact = vec![b'#'; limit];
        assert_eq!(
            read_bounded(&exact[..]).expect("the bytes are read"),
            Contents::Bytes(exact.clone())
        );
        let over = vec![b'#'; limit + 1];
        assert_eq!(
            read_bounded(&over[..]).expect("the bytes are read"),
            Contents::TooLarge(limit as u64 + 1)
        );
        // A reader that keeps yielding bytes, as a file does while it grows, is refused at one byte past the limit.
        assert_eq!(
            read_bounded(std::io::repeat(b'#')).expect("the bytes are read"),
            Contents::TooLarge(limit as u64 + 1)
        );
    }

    #[test]
    fn a_byte_order_mark_is_not_counted_in_the_position_of_invalid_text() {
        let (_, report) = load_bytes(b"\xEF\xBB\xBFname: \xFF\n");
        assert_eq!(report.diagnostics[0].code, "LAT-E010");
        assert_eq!(report.diagnostics[0].pos, Pos { line: 1, col: 7 });
    }
}
