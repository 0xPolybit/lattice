//! Running the checks on a file, and printing the findings for people.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};

use serde::{Deserialize, Serialize};

use crate::canon;
use crate::check;
use crate::diagnostic::{Diagnostic, Severity};
use crate::files::{ensure_real_directory, write_file_atomic_bytes};
use crate::pkg::{self, Ecosystem, LockedPackage, Version, VersionReq};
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
    let resolved = resolve_imports(path, &mut schema, &mut report, GitAccess::Network);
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
    if resolved.imports.is_empty() && resolved.packages.is_empty() {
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

    let count = resolved.imports.len() + resolved.packages.len();
    let format = if resolved.packages.is_empty() {
        LOCK_FORMAT_2
    } else {
        LOCK_FORMAT_3
    };
    let lock = ImportLock {
        format,
        imports: resolved.imports,
        packages: resolved.packages,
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
    Ok(count)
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

const LOCK_FORMAT_2: u8 = 2;
const LOCK_FORMAT_3: u8 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportLock {
    format: u8,
    imports: Vec<LockedImport>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    packages: Vec<LockedPackage>,
}

/// The resolved lock entries for one project: local/Git files in traversal order and packages
/// ordered by package name.
#[derive(Debug, Clone, Default)]
pub(crate) struct ResolvedLock {
    imports: Vec<LockedImport>,
    packages: Vec<LockedPackage>,
    package_edges: HashMap<String, Vec<String>>,
}

/// The result of resolving a project's import graph without checking a committed lock.
pub(crate) struct ProjectCheck {
    pub(crate) report: Report,
    pub(crate) resolved: ResolvedLock,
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

pub(crate) fn import_lock_path(ontology_path: &Path) -> std::path::PathBuf {
    let folder = ontology_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    folder.join("ontology.lock.json")
}

/// Resolves and validates the whole local, pinned Git, and package graph for `bytes` without
/// reading or writing a lock file, and without cloning, fetching, or creating a Git cache.
pub(crate) fn resolve_project_bytes(path: &Path, bytes: &[u8]) -> ProjectCheck {
    let (schema, mut report) = parse_bytes(bytes);
    let Some(mut schema) = schema else {
        sort_diagnostics(&mut report);
        return ProjectCheck {
            report,
            resolved: ResolvedLock::default(),
        };
    };
    if report.has_errors() {
        sort_diagnostics(&mut report);
        return ProjectCheck {
            report,
            resolved: ResolvedLock::default(),
        };
    }
    let authored_classes = schema.classes.len();
    let authored_enums = schema.enums.len();
    let resolved = resolve_imports(path, &mut schema, &mut report, GitAccess::CacheOnly);
    load_mappings(path, &mut schema, &mut report);
    check::check_resolved(
        &schema,
        authored_classes,
        authored_enums,
        &mut report.diagnostics,
    );
    sort_diagnostics(&mut report);
    ProjectCheck { report, resolved }
}

/// Encodes a resolved project lock in the existing format: format 2 when only local/Git imports
/// are present, and format 3 when packages are present. The bytes are deterministic JSON with a
/// final line break.
pub(crate) fn resolved_lock_bytes(resolved: &ResolvedLock) -> Result<Vec<u8>, String> {
    let format = if resolved.packages.is_empty() {
        LOCK_FORMAT_2
    } else {
        LOCK_FORMAT_3
    };
    let lock = ImportLock {
        format,
        imports: resolved.imports.clone(),
        packages: resolved.packages.clone(),
    };
    encode_lock_bytes(&lock)
}

fn encode_lock_bytes(lock: &ImportLock) -> Result<Vec<u8>, String> {
    let mut bytes = serde_json::to_vec_pretty(lock)
        .map_err(|error| format!("cannot encode ontology.lock.json: {error}"))?;
    bytes.push(b'\n');
    if bytes.len() > yaml::MAX_BYTES {
        return Err(format!(
            "ontology.lock.json is {} bytes, over the {} byte limit",
            bytes.len(),
            yaml::MAX_BYTES
        ));
    }
    Ok(bytes)
}

/// The lock entries refreshed by `lattice pkg update`.
pub(crate) struct PackageLockUpdate {
    pub(crate) bytes: Vec<u8>,
    pub(crate) changed: bool,
    pub(crate) old_version: String,
    pub(crate) old_digest: String,
    pub(crate) new_version: String,
    pub(crate) new_digest: String,
    pub(crate) refreshed: Vec<String>,
}

/// Updates the lock for one direct package and every package reached through its dependencies,
/// preserving unrelated lock entries and the locked local/Git imports.
pub(crate) fn update_package_lock(
    ontology_path: &Path,
    resolved: &ResolvedLock,
    target: &str,
) -> Result<PackageLockUpdate, LockError> {
    let lock_path = import_lock_path(ontology_path);
    let original = match read_contents(&lock_path) {
        Ok(Contents::Bytes(bytes)) => bytes,
        Ok(Contents::TooLarge(len)) => {
            return Err(LockError::Invalid(format!(
                "{} is {} bytes, over the {} byte limit",
                lock_path.display(),
                len,
                yaml::MAX_BYTES
            )))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(LockError::Invalid(format!(
                "{} is missing; run `lattice pkg add` or `lattice lock` to write it",
                lock_path.display()
            )))
        }
        Err(error) => {
            return Err(LockError::Io(std::io::Error::new(
                error.kind(),
                format!("cannot read {}: {error}", lock_path.display()),
            )))
        }
    };
    let lock = match serde_json::from_slice::<ImportLock>(&original) {
        Ok(lock) if matches!(lock.format, LOCK_FORMAT_2 | LOCK_FORMAT_3) => lock,
        Ok(lock) => {
            return Err(LockError::Invalid(format!(
                "ontology.lock.json has an unsupported format version {}",
                lock.format
            )))
        }
        Err(error) => {
            return Err(LockError::Invalid(format!(
                "ontology.lock.json is invalid: {error}"
            )))
        }
    };
    if lock.format == LOCK_FORMAT_2 {
        return Err(LockError::Invalid(format!(
            "ontology.lock.json format 2 cannot record packages and is missing package entries for {target}; run `lattice lock` to write format 3"
        )));
    }
    if lock.imports != resolved.imports {
        return Err(LockError::Invalid(
            "ontology.lock.json does not match the current imports or their contents (import entries changed); run `lattice lock`"
                .to_string(),
        ));
    }
    let new_package = resolved
        .packages
        .iter()
        .find(|package| package.name == target)
        .ok_or_else(|| {
            LockError::Invalid(format!(
                "the direct package import '{target}' did not resolve to a package entry; run `lattice lock`"
            ))
        })?;
    let old_package = lock
        .packages
        .iter()
        .find(|package| package.name == target)
        .ok_or_else(|| {
            LockError::Invalid(format!(
                "ontology.lock.json does not match the current imports or their contents (missing package entry for {target}); run `lattice lock`"
            ))
        })?;
    let refreshed = package_closure(resolved, target);
    let mut merged: BTreeMap<String, LockedPackage> = BTreeMap::new();
    for package in &resolved.packages {
        if refreshed.contains(&package.name) {
            merged.insert(package.name.clone(), package.clone());
        } else if let Some(previous) = lock
            .packages
            .iter()
            .find(|previous| previous.name == package.name)
        {
            merged.insert(package.name.clone(), previous.clone());
        } else {
            merged.insert(package.name.clone(), package.clone());
        }
    }
    let packages: Vec<LockedPackage> = merged.into_values().collect();
    let updated = ImportLock {
        format: LOCK_FORMAT_3,
        imports: lock.imports.clone(),
        packages,
    };
    let bytes = encode_lock_bytes(&updated).map_err(|message| {
        LockError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            message,
        ))
    })?;
    Ok(PackageLockUpdate {
        changed: bytes != original,
        bytes,
        old_version: old_package.version.clone(),
        old_digest: old_package.digest.clone(),
        new_version: new_package.version.clone(),
        new_digest: new_package.digest.clone(),
        refreshed: refreshed.into_iter().collect(),
    })
}

fn package_closure(resolved: &ResolvedLock, target: &str) -> std::collections::BTreeSet<String> {
    let mut found = std::collections::BTreeSet::new();
    let mut queue = std::collections::VecDeque::new();
    found.insert(target.to_string());
    queue.push_back(target.to_string());
    while let Some(name) = queue.pop_front() {
        if let Some(dependencies) = resolved.package_edges.get(&name) {
            for dependency in dependencies {
                if found.insert(dependency.clone()) {
                    queue.push_back(dependency.clone());
                }
            }
        }
    }
    found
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
    let resolved = resolve_imports(path, &mut schema, &mut report, GitAccess::CacheOnly);
    load_mappings(path, &mut schema, &mut report);
    if !resolved.imports.is_empty() || !resolved.packages.is_empty() {
        verify_import_lock(path, &schema.imports, &resolved, &mut report);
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

/// Parses the mappings sidecar bytes without reading the file again. Diagnostics are not given a
/// file here; the caller names the mapping file they point into.
fn parse_mappings_bytes(
    bytes: &[u8],
    mapping_path: &Path,
    diags: &mut Vec<Diagnostic>,
) -> Option<Vec<schema::Mapping>> {
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => {
            diags.push(Diagnostic::new(
                "LAT-E010",
                crate::diagnostic::Pos::START,
                1,
                format!("{} is not valid UTF-8 text", mapping_path.display()),
            ));
            return None;
        }
    };
    match yaml::read(text) {
        Ok(root) => Some(schema::build_mappings(root.as_ref(), diags)),
        Err(mut diagnostic) => {
            diagnostic.message = format!("{}: {}", mapping_path.display(), diagnostic.message);
            diags.push(diagnostic);
            None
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

/// Resolves, validates, and adds the whole local, pinned Git, and package import graph to the
/// in-memory view.
fn resolve_imports(
    path: &Path,
    schema: &mut schema::Schema,
    report: &mut Report,
    git_access: GitAccess,
) -> ResolvedLock {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let root_dir = std::fs::canonicalize(parent).unwrap_or_else(|_| normalize_path(parent));
    let root_identity = std::fs::canonicalize(path).ok();
    let root_label = match &root_identity {
        Some(root) => relative_path(&root_dir, root)
            .unwrap_or_else(|| PathBuf::from("ontology.yaml"))
            .to_string_lossy()
            .replace('\\', "/"),
        None => path.file_name().map_or_else(
            || "ontology.yaml".to_string(),
            |name| name.to_string_lossy().into_owned(),
        ),
    };
    let mut state = ResolveState {
        root_dir,
        git_access,
        report,
        visited: HashMap::new(),
        stack: Vec::new(),
        locked: Vec::new(),
        package_cache: HashMap::new(),
        package_requirements: HashMap::new(),
        package_stack: Vec::new(),
        locked_packages: BTreeMap::new(),
        package_edges: HashMap::new(),
    };
    if let Some(root) = root_identity {
        state.stack.push(root);
    }
    let mut class_sources = vec![root_label.clone(); schema.classes.len()];
    let mut enum_sources = vec![root_label.clone(); schema.enums.len()];
    let mut reused = KnownTerms::default();
    state.merge_imports(
        SourceSite {
            file: path,
            label: &root_label,
        },
        schema,
        &mut class_sources,
        &mut enum_sources,
        &mut reused,
        None,
    );
    ResolvedLock {
        imports: state.locked,
        packages: state.locked_packages.into_values().collect(),
        package_edges: state.package_edges,
    }
}

/// The classes and enums of files that are already in the resolved view, with the source label of
/// each term so a later collision can name both sources. A second path to a shared file
/// contributes these terms to the importing file's check without adding them to the view again.
#[derive(Default, Clone)]
struct KnownTerms {
    classes: Vec<schema::Class>,
    class_sources: Vec<String>,
    enums: Vec<schema::Enum>,
    enum_sources: Vec<String>,
}

impl KnownTerms {
    fn extend(&mut self, other: &KnownTerms) {
        self.classes.extend(other.classes.iter().cloned());
        self.class_sources
            .extend(other.class_sources.iter().cloned());
        self.enums.extend(other.enums.iter().cloned());
        self.enum_sources.extend(other.enum_sources.iter().cloned());
    }

    fn is_empty(&self) -> bool {
        self.classes.is_empty() && self.enums.is_empty()
    }
}

#[derive(Clone, Copy)]
struct SourceSite<'a> {
    file: &'a Path,
    label: &'a str,
}

#[derive(Clone, Copy)]
struct ImportSite<'a> {
    import: &'a Import,
    file: &'a Path,
    label: &'a str,
}

#[derive(Clone)]
struct PackageRequirement {
    ecosystem: String,
    constraint: VersionReq,
    raw_version: String,
    source: String,
}

#[derive(Clone)]
struct CachedPackage {
    version: String,
    terms: KnownTerms,
}

struct ResolveState<'a> {
    root_dir: PathBuf,
    git_access: GitAccess,
    report: &'a mut Report,
    /// Files whose terms are already in the resolved view, with their terms and sources.
    visited: HashMap<PathBuf, KnownTerms>,
    /// The files on the current import path, which is how a cycle is found.
    stack: Vec<PathBuf>,
    locked: Vec<LockedImport>,
    /// Successfully loaded packages, with the terms and version they resolved to.
    package_cache: HashMap<String, CachedPackage>,
    /// Every package requirement seen anywhere in the graph, for conflict and one-version checks.
    package_requirements: HashMap<String, Vec<PackageRequirement>>,
    /// Packages currently being loaded, which is how a package dependency cycle is found.
    package_stack: Vec<String>,
    /// Resolved package lock entries, ordered by name.
    locked_packages: BTreeMap<String, LockedPackage>,
    /// Direct package dependencies of each resolved package, used to refresh one dependency tree.
    package_edges: HashMap<String, Vec<String>>,
}

impl ResolveState<'_> {
    /// Resolves each import of `source_file` into `schema`, in the order the file lists them. An
    /// import that is already resolved adds its terms to `reused` instead.
    fn merge_imports(
        &mut self,
        source: SourceSite<'_>,
        schema: &mut schema::Schema,
        class_sources: &mut Vec<String>,
        enum_sources: &mut Vec<String>,
        reused: &mut KnownTerms,
        package_context: Option<&str>,
    ) {
        let source_file = source.file;
        let source_label = source.label;
        let imports = schema.imports.clone();
        let mut seen_packages = HashSet::new();
        for import in &imports {
            if let Some(package_name) = package_context {
                if !import.is_package() {
                    let kind = if import.is_git() {
                        "Git import"
                    } else if import.is_legacy_package() {
                        "legacy package import"
                    } else {
                        "local import"
                    };
                    self.report.diagnostics.push(import_diagnostic(
                        import,
                        source_file,
                        format!(
                            "installed package '{package_name}' may import only packages; {kind} '{}' is not allowed",
                            import.name.value
                        ),
                    ));
                    continue;
                }
            }
            if import.is_package() && !seen_packages.insert(import.name.value.clone()) {
                continue;
            }
            let Some(imported) =
                self.load_import(source_file, source_label, import, reused, package_context)
            else {
                continue;
            };
            let conflicts = conflicting_terms(schema, class_sources, enum_sources, &imported);
            if !conflicts.is_empty() {
                for (name, imported_source, existing_source) in conflicts {
                    self.report.diagnostics.push(import_diagnostic(
                        import,
                        source_file,
                        format!(
                            "the imported ontology {imported_source} repeats the term '{name}' from {existing_source}"
                        ),
                    ));
                }
                continue;
            }
            schema.enums.extend(imported.enums.iter().cloned());
            enum_sources.extend(imported.enum_sources.iter().cloned());
            schema.classes.extend(imported.classes.iter().cloned());
            class_sources.extend(imported.class_sources.iter().cloned());
        }
    }

    fn load_import(
        &mut self,
        source_file: &Path,
        source_label: &str,
        import: &Import,
        reused: &mut KnownTerms,
        package_context: Option<&str>,
    ) -> Option<KnownTerms> {
        if import.is_legacy_package() {
            return None;
        }
        if import.is_package() {
            return self.load_package_import(source_file, source_label, import, reused);
        }
        if import.name.value.trim().is_empty() {
            return None;
        }
        if import.is_git() {
            return self.load_git_import(source_file, import);
        }
        self.load_local_import(source_file, import, reused, package_context)
    }

    fn load_local_import(
        &mut self,
        source_file: &Path,
        import: &Import,
        reused: &mut KnownTerms,
        package_context: Option<&str>,
    ) -> Option<KnownTerms> {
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
        let imported_label = self.lock_name(&identity);
        let mut imported_class_sources = vec![imported_label.clone(); imported.classes.len()];
        let mut imported_enum_sources = vec![imported_label.clone(); imported.enums.len()];
        if !imported.imports.is_empty() {
            let authored_classes = imported.classes.len();
            let authored_enums = imported.enums.len();
            self.stack.push(identity.clone());
            let mut reused_here = KnownTerms::default();
            self.merge_imports(
                SourceSite {
                    file: &resolved,
                    label: &imported_label,
                },
                &mut imported,
                &mut imported_class_sources,
                &mut imported_enum_sources,
                &mut reused_here,
                package_context,
            );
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
                view.classes.extend(reused_here.classes.iter().cloned());
                view.enums.extend(reused_here.enums.iter().cloned());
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
        let known = KnownTerms {
            classes: imported.classes,
            class_sources: imported_class_sources,
            enums: imported.enums,
            enum_sources: imported_enum_sources,
        };
        self.visited.insert(identity, known.clone());
        Some(known)
    }

    fn load_git_import(&mut self, source_file: &Path, import: &Import) -> Option<KnownTerms> {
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
        let label = format!("git {} path {}", git.value, import.name.value);
        Some(KnownTerms {
            classes: imported.classes.clone(),
            class_sources: vec![label.clone(); imported.classes.len()],
            enums: imported.enums.clone(),
            enum_sources: vec![label; imported.enums.len()],
        })
    }

    fn load_package_import(
        &mut self,
        source_file: &Path,
        source_label: &str,
        import: &Import,
        reused: &mut KnownTerms,
    ) -> Option<KnownTerms> {
        let ecosystem_text = &import.ecosystem.as_ref()?.value;
        let ecosystem = match Ecosystem::parse(ecosystem_text) {
            Ok(ecosystem) => ecosystem,
            Err(_) => return None,
        };
        let version_text = &import.version.as_ref()?.value;
        let req = match VersionReq::parse(version_text) {
            Ok(req) => req,
            Err(_) => return None,
        };
        let name = import.name.value.clone();
        if !crate::names::is_package_name(&name) {
            return None;
        }
        let ecosystem_name = ecosystem.as_str();
        if !self.record_package_requirement(
            ImportSite {
                import,
                file: source_file,
                label: source_label,
            },
            &name,
            ecosystem_name,
            &req,
            version_text,
        ) {
            return None;
        }
        if let Some(cached) = self.package_cache.get(&name).cloned() {
            let version = match Version::parse_exact(&cached.version) {
                Ok(version) => version,
                Err(_) => return None,
            };
            if !req.matches(&version) {
                self.push_package_version_mismatch(
                    import,
                    source_file,
                    &name,
                    &cached.version,
                    version_text,
                    source_label,
                );
                return None;
            }
            reused.extend(&cached.terms);
            return None;
        }
        if let Some(index) = self.package_stack.iter().position(|entry| entry == &name) {
            let mut chain: Vec<String> = self.package_stack[index..].to_vec();
            chain.push(name.clone());
            self.report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                format!("package import cycle: {}", chain.join(" -> ")),
            ));
            return None;
        }
        let discovered = match pkg::discover(ecosystem, &name, &self.root_dir) {
            Ok(discovered) => discovered,
            Err(message) => {
                self.report.diagnostics.push(import_diagnostic(
                    import,
                    source_file,
                    format!("cannot load {ecosystem_name} package '{name}': {message}"),
                ));
                return None;
            }
        };
        if discovered.name != name {
            self.report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                format!(
                    "the package metadata name '{}' does not match the imported package '{name}'",
                    discovered.name
                ),
            ));
            return None;
        }
        let installed_version = match Version::parse_exact(&discovered.version) {
            Ok(version) => version,
            Err(reason) => {
                self.report.diagnostics.push(import_diagnostic(
                    import,
                    source_file,
                    format!(
                        "package '{name}' metadata version '{}' is invalid: {reason}",
                        discovered.version
                    ),
                ));
                return None;
            }
        };
        let (authored, authored_report) = parse_bytes(&discovered.ontology_bytes);
        let Some(authored) = authored else {
            self.report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                format!(
                    "installed package '{name}' ontology cannot be read: {}",
                    error_details(&authored_report)
                ),
            ));
            return None;
        };
        if authored_report.has_errors() {
            self.report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                format!(
                    "installed package '{name}' ontology has errors: {}",
                    first_error(&authored_report)
                ),
            ));
            return None;
        }
        let ontology_name = authored
            .name
            .as_ref()
            .map_or("", |value| value.value.as_str());
        if ontology_name != discovered.name {
            self.report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                format!(
                    "package '{}' metadata name '{}' does not match its ontology top-level name '{}'",
                    discovered.name, discovered.name, ontology_name
                ),
            ));
            return None;
        }
        let ontology_version = authored
            .version
            .as_ref()
            .map_or("", |value| value.value.as_str());
        if ontology_version != discovered.version {
            self.report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                format!(
                    "package '{}' metadata version '{}' does not match its ontology top-level version '{}'",
                    discovered.name, discovered.version, ontology_version
                ),
            ));
            return None;
        }
        if !req.matches(&installed_version) {
            self.push_package_version_mismatch(
                import,
                source_file,
                &name,
                &discovered.version,
                version_text,
                source_label,
            );
            return None;
        }
        let mappings = match &discovered.mappings {
            Some(mapping_file) => {
                let mut mapping_diags = Vec::new();
                let parsed = parse_mappings_bytes(
                    &mapping_file.bytes,
                    &mapping_file.path,
                    &mut mapping_diags,
                );
                for diagnostic in &mut mapping_diags {
                    if diagnostic.file.is_none() {
                        diagnostic.file = Some(mapping_file.path.clone());
                    }
                }
                let mapping_report = Report {
                    diagnostics: mapping_diags,
                };
                if parsed.is_none() || mapping_report.has_errors() {
                    self.report.diagnostics.push(import_diagnostic(
                        import,
                        source_file,
                        format!(
                            "installed package '{name}' mappings.yaml has errors: {}",
                            first_error(&mapping_report)
                        ),
                    ));
                    return None;
                }
                parsed.unwrap_or_default()
            }
            None => Vec::new(),
        };
        let canonical = canon::canonical_text(&authored);
        let digest = pkg::package_digest(&canonical, &mappings);
        let authored_classes = authored.classes.len();
        let authored_enums = authored.enums.len();
        let mut package_schema = authored;
        let direct_dependencies = package_schema
            .imports
            .iter()
            .filter(|import| import.is_package())
            .map(|import| import.name.value.clone())
            .collect::<Vec<_>>();
        self.package_edges.insert(name.clone(), direct_dependencies);
        let ontology_location = relative_path(&self.root_dir, &discovered.ontology_path)
            .map(|path| path.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|| discovered.ontology_path.display().to_string());
        let package_label = format!(
            "package '{}' ({}) at {}",
            discovered.name, ecosystem_name, ontology_location
        );
        let mut package_class_sources = vec![package_label.clone(); package_schema.classes.len()];
        let mut package_enum_sources = vec![package_label.clone(); package_schema.enums.len()];
        let errors_before = self.report.diagnostics.len();
        self.package_stack.push(name.clone());
        let mut reused_here = KnownTerms::default();
        self.merge_imports(
            SourceSite {
                file: &discovered.ontology_path,
                label: &package_label,
            },
            &mut package_schema,
            &mut package_class_sources,
            &mut package_enum_sources,
            &mut reused_here,
            Some(&name),
        );
        self.package_stack.pop();
        if self.report.diagnostics[errors_before..]
            .iter()
            .any(|diagnostic| diagnostic.severity() == Severity::Error)
        {
            return None;
        }
        let mut view = package_schema.clone();
        view.classes.extend(reused_here.classes.iter().cloned());
        view.enums.extend(reused_here.enums.iter().cloned());
        let mut package_report = Report::default();
        check::check_resolved(
            &view,
            authored_classes,
            authored_enums,
            &mut package_report.diagnostics,
        );
        if !mappings.is_empty() {
            view.mappings = mappings;
            let mapping_start = package_report.diagnostics.len();
            check::check_mappings(&view, &mut package_report.diagnostics);
            if let Some(mapping_file) = &discovered.mappings {
                for diagnostic in &mut package_report.diagnostics[mapping_start..] {
                    if diagnostic.file.is_none() {
                        diagnostic.file = Some(mapping_file.path.clone());
                    }
                }
            }
        }
        if package_report.has_errors() {
            self.report.diagnostics.push(import_diagnostic(
                import,
                source_file,
                format!(
                    "installed package '{name}' has errors: {}",
                    first_error(&package_report)
                ),
            ));
            return None;
        }
        let terms = KnownTerms {
            classes: package_schema.classes,
            class_sources: package_class_sources,
            enums: package_schema.enums,
            enum_sources: package_enum_sources,
        };
        self.package_cache.insert(
            name.clone(),
            CachedPackage {
                version: discovered.version.clone(),
                terms: terms.clone(),
            },
        );
        self.locked_packages.insert(
            name.clone(),
            LockedPackage {
                name,
                ecosystem: ecosystem_name.to_string(),
                version: discovered.version,
                digest,
            },
        );
        Some(terms)
    }

    fn record_package_requirement(
        &mut self,
        site: ImportSite<'_>,
        name: &str,
        ecosystem: &str,
        req: &VersionReq,
        raw_version: &str,
    ) -> bool {
        let import = site.import;
        let source_file = site.file;
        let source_label = site.label;
        if let Some(prior) = self.package_requirements.get(name) {
            for previous in prior {
                if previous.ecosystem != ecosystem {
                    self.report.diagnostics.push(import_diagnostic(
                        import,
                        source_file,
                        format!(
                            "package '{name}' is imported as {} by {} and as {} by {}; one package name must use one ecosystem",
                            previous.ecosystem, previous.source, ecosystem, source_label
                        ),
                    ));
                    return false;
                }
                if !previous.constraint.compatible(req) {
                    self.report.diagnostics.push(import_diagnostic(
                        import,
                        source_file,
                        format!(
                            "package '{name}' has conflicting version constraints: '{}' required by {} and '{}' required by {}",
                            previous.raw_version, previous.source, raw_version, source_label
                        ),
                    ));
                    return false;
                }
            }
        }
        self.package_requirements
            .entry(name.to_string())
            .or_default()
            .push(PackageRequirement {
                ecosystem: ecosystem.to_string(),
                constraint: req.clone(),
                raw_version: raw_version.to_string(),
                source: source_label.to_string(),
            });
        true
    }

    fn push_package_version_mismatch(
        &mut self,
        import: &Import,
        source_file: &Path,
        name: &str,
        installed_version: &str,
        raw_version: &str,
        source_label: &str,
    ) {
        let mut others = Vec::new();
        if let Some(requirements) = self.package_requirements.get(name) {
            for requirement in requirements {
                if requirement.source != source_label {
                    others.push(format!(
                        "'{}' by {}",
                        requirement.raw_version, requirement.source
                    ));
                }
            }
        }
        let mut message = format!(
            "package '{name}' version {installed_version} does not satisfy version '{raw_version}' required by {source_label}"
        );
        if !others.is_empty() {
            message.push_str(&format!("; it is also required as {}", others.join(", ")));
        }
        self.report
            .diagnostics
            .push(import_diagnostic(import, source_file, message));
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
}

/// Finds every class or enum term in `imported` that already exists in `schema`. Class and enum
/// namespaces are separate, and each result carries the imported and existing source labels.
fn conflicting_terms(
    schema: &schema::Schema,
    class_sources: &[String],
    enum_sources: &[String],
    imported: &KnownTerms,
) -> Vec<(String, String, String)> {
    let mut conflicts = Vec::new();
    for (index, class) in imported.classes.iter().enumerate() {
        if let Some(position) = schema
            .classes
            .iter()
            .position(|existing| existing.name.value == class.name.value)
        {
            let imported_source = imported
                .class_sources
                .get(index)
                .cloned()
                .unwrap_or_else(|| "an imported ontology".to_string());
            let existing_source = class_sources
                .get(position)
                .cloned()
                .unwrap_or_else(|| "this ontology".to_string());
            conflicts.push((class.name.value.clone(), imported_source, existing_source));
        }
    }
    for (index, enum_def) in imported.enums.iter().enumerate() {
        if let Some(position) = schema
            .enums
            .iter()
            .position(|existing| existing.name.value == enum_def.name.value)
        {
            let imported_source = imported
                .enum_sources
                .get(index)
                .cloned()
                .unwrap_or_else(|| "an imported ontology".to_string());
            let existing_source = enum_sources
                .get(position)
                .cloned()
                .unwrap_or_else(|| "this ontology".to_string());
            conflicts.push((
                enum_def.name.value.clone(),
                imported_source,
                existing_source,
            ));
        }
    }
    conflicts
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
    actual: &ResolvedLock,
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
        Ok(lock) if matches!(lock.format, LOCK_FORMAT_2 | LOCK_FORMAT_3) => lock,
        Ok(lock) => {
            report.diagnostics.push(lock_diagnostic(
                first,
                ontology_path,
                format!(
                    "ontology.lock.json has an unsupported format version {}",
                    lock.format
                ),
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
    if lock.format == LOCK_FORMAT_2 {
        if !actual.packages.is_empty() {
            let names = actual
                .packages
                .iter()
                .map(|package| package.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            report.diagnostics.push(lock_diagnostic(
                first,
                ontology_path,
                format!(
                    "ontology.lock.json format 2 cannot record packages and is missing package entries for {names}; run `lattice lock` to write format 3"
                ),
            ));
            return;
        }
        if !lock.packages.is_empty() {
            report.diagnostics.push(lock_diagnostic(
                first,
                ontology_path,
                "ontology.lock.json format 2 cannot contain package entries; run `lattice lock` to upgrade to format 3",
            ));
            return;
        }
    }
    let mut details = Vec::new();
    if lock.imports != actual.imports {
        match lock_difference(&lock.imports, &actual.imports) {
            Some(detail) => details.push(detail),
            None => details.push("import entries changed".to_string()),
        }
    }
    if let Some(detail) = package_lock_difference(&lock.packages, &actual.packages) {
        details.push(detail);
    } else if lock.packages != actual.packages {
        details.push("package entries changed order".to_string());
    }
    if !details.is_empty() {
        report.diagnostics.push(lock_diagnostic(
            first,
            ontology_path,
            format!(
                "ontology.lock.json does not match the current imports or their contents ({})",
                details.join("; ")
            ),
        ));
    }
}

/// The first difference between the locked package entries and the resolved packages.
fn package_lock_difference(locked: &[LockedPackage], actual: &[LockedPackage]) -> Option<String> {
    for entry in actual {
        match locked.iter().find(|package| package.name == entry.name) {
            None => return Some(format!("missing package entry for {}", entry.name)),
            Some(package) if package.ecosystem != entry.ecosystem => {
                return Some(format!(
                    "ecosystem changed for package {} from {} to {}",
                    entry.name, package.ecosystem, entry.ecosystem
                ))
            }
            Some(package) if package.version != entry.version => {
                return Some(format!(
                    "version changed for package {} from {} to {}",
                    entry.name, package.version, entry.version
                ))
            }
            Some(package) if package.digest != entry.digest => {
                return Some(format!("content changed for package {}", entry.name))
            }
            Some(_) => {}
        }
    }
    for entry in locked {
        if !actual.iter().any(|package| package.name == entry.name) {
            return Some(format!("stale entry for package {}", entry.name));
        }
    }
    None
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
        Ok(lock) if !matches!(lock.format, LOCK_FORMAT_2 | LOCK_FORMAT_3) => {
            "ontology.lock.json has an unsupported format version".to_string()
        }
        Ok(lock) if lock.format == LOCK_FORMAT_2 && !lock.packages.is_empty() => {
            "ontology.lock.json format 2 cannot contain package entries".to_string()
        }
        Ok(lock) if lock.imports.is_empty() && lock.packages.is_empty() => return,
        Ok(lock) => format!(
            "ontology.lock.json lists {} import(s), but the ontology imports nothing",
            lock.imports.len() + lock.packages.len()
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
pub(crate) fn parse_bytes(bytes: &[u8]) -> (Option<schema::Schema>, Report) {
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
