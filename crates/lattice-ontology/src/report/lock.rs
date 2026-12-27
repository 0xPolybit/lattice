//! The import lock: writing it, reading it, and checking a project against it.

use super::*;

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
    load_beside(path, &mut schema, &mut report, Beside::default());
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

pub(super) const LOCK_FORMAT_2: u8 = 2;
pub(super) const LOCK_FORMAT_3: u8 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ImportLock {
    pub(super) format: u8,
    pub(super) imports: Vec<LockedImport>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) packages: Vec<LockedPackage>,
}

/// The resolved lock entries for one project: local/Git files in traversal order and packages
/// ordered by package name.
#[derive(Debug, Clone, Default)]
pub(crate) struct ResolvedLock {
    pub(super) imports: Vec<LockedImport>,
    pub(super) packages: Vec<LockedPackage>,
    pub(super) package_edges: HashMap<String, Vec<String>>,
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
pub(super) struct LockedImport {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) git: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) rev: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) path: Option<String>,
    pub(super) blake3: String,
}

impl LockedImport {
    pub(super) fn local(path: String, blake3: String) -> Self {
        LockedImport {
            git: None,
            rev: None,
            path: Some(path),
            blake3,
        }
    }

    pub(super) fn git(git: String, rev: String, path: String, blake3: String) -> Self {
        LockedImport {
            git: Some(git),
            rev: Some(rev),
            path: Some(path),
            blake3,
        }
    }

    /// The entry without its content hash, which is what identifies it in the lock.
    pub(super) fn same_file(&self, other: &LockedImport) -> bool {
        self.git == other.git && self.path == other.path
    }

    pub(super) fn describe(&self) -> String {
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
    load_beside(path, &mut schema, &mut report, Beside::default());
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

pub(super) fn encode_lock_bytes(lock: &ImportLock) -> Result<Vec<u8>, String> {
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

pub(super) fn package_closure(
    resolved: &ResolvedLock,
    target: &str,
) -> std::collections::BTreeSet<String> {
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

pub(super) fn import_diagnostic(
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

pub(super) fn lock_diagnostic(
    import: &Import,
    ontology_path: &Path,
    message: impl Into<String>,
) -> Diagnostic {
    import_diagnostic(import, ontology_path, message)
}

pub(super) fn verify_import_lock(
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
pub(super) fn package_lock_difference(
    locked: &[LockedPackage],
    actual: &[LockedPackage],
) -> Option<String> {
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
pub(super) fn lock_difference(locked: &[LockedImport], actual: &[LockedImport]) -> Option<String> {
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
pub(super) fn verify_no_imports_lock(ontology_path: &Path, report: &mut Report) {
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
