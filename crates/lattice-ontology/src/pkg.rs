//! Ontology package imports, version constraints, discovery, and canonical package digests.
//!
//! Discovery is offline: npm packages are read from the project's `node_modules`, and Python
//! packages are found through a metadata-only `importlib.metadata` query. No package manager is
//! invoked, no package code is imported, and no registry is contacted.

use std::cmp::Ordering;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::canon;
use crate::schema::Mapping;

/// The ecosystems a package import may name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ecosystem {
    PyPI,
    Npm,
}

impl Ecosystem {
    pub fn parse(text: &str) -> Result<Ecosystem, String> {
        match text {
            "pypi" => Ok(Ecosystem::PyPI),
            "npm" => Ok(Ecosystem::Npm),
            _ => Err(format!(
                "the ecosystem '{text}' is not supported; use pypi or npm"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Ecosystem::PyPI => "pypi",
            Ecosystem::Npm => "npm",
        }
    }
}

/// An exact `MAJOR.MINOR.PATCH` version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
}

impl Version {
    /// Parses an exact numeric version, refusing leading zeros, prereleases, and build metadata.
    pub fn parse_exact(text: &str) -> Result<Version, String> {
        if text.is_empty() {
            return Err("expected an exact X.Y.Z version".to_string());
        }
        if text.contains('-') {
            return Err("prereleases are not supported".to_string());
        }
        if text.contains('+') {
            return Err("build metadata is not supported".to_string());
        }
        if text.chars().any(|ch| ch.is_whitespace()) {
            return Err("whitespace is not allowed".to_string());
        }
        let parts: Vec<&str> = text.split('.').collect();
        if parts.len() != 3 {
            return Err("expected an exact X.Y.Z version".to_string());
        }
        Ok(Version {
            major: parse_component(parts[0])?,
            minor: parse_component(parts[1])?,
            patch: parse_component(parts[2])?,
        })
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

fn parse_component(text: &str) -> Result<u64, String> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("expected numeric version components".to_string());
    }
    if text.len() > 1 && text.starts_with('0') {
        return Err("leading zeros are not allowed in versions".to_string());
    }
    text.parse::<u64>()
        .map_err(|_| "the version component is too large".to_string())
}

/// A supported package version constraint: an exact `X.Y.Z` version or a caret range with one to
/// three numeric components. Ordinary semver caret rules apply, including 0.x ranges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionReq {
    lower: Version,
    upper: Version,
    upper_inclusive: bool,
}

impl VersionReq {
    pub fn parse(text: &str) -> Result<VersionReq, String> {
        if text.is_empty() {
            return Err("the version constraint is empty".to_string());
        }
        if text.starts_with("git") || text.contains("git+") || text.contains("://") {
            return Err("Git version sources are not supported".to_string());
        }
        if text.contains("||") {
            return Err("union ranges are not supported".to_string());
        }
        if text.contains('*') || text.contains('x') || text.contains('X') {
            return Err("wildcards are not supported".to_string());
        }
        if text.contains('-') {
            return Err("prereleases are not supported".to_string());
        }
        if text.contains('+') {
            return Err("build metadata is not supported".to_string());
        }
        if text.chars().any(|ch| ch.is_whitespace()) {
            return Err("whitespace is not allowed in version constraints".to_string());
        }
        if text.chars().any(|ch| ch.is_ascii_alphabetic()) {
            return Err("tags and named versions are not supported".to_string());
        }
        if let Some(rest) = text.strip_prefix('^') {
            return parse_caret(rest);
        }
        if text.contains(['<', '>', '=', '~']) {
            return Err("only exact X.Y.Z versions and caret ranges are supported".to_string());
        }
        let version = Version::parse_exact(text)?;
        Ok(VersionReq {
            lower: version,
            upper: version,
            upper_inclusive: true,
        })
    }

    pub fn matches(&self, version: &Version) -> bool {
        let above = version.cmp(&self.lower) != Ordering::Less;
        let below = if self.upper_inclusive {
            version.cmp(&self.upper) != Ordering::Greater
        } else {
            version.cmp(&self.upper) == Ordering::Less
        };
        above && below
    }

    /// Whether at least one version could satisfy both constraints.
    pub fn compatible(&self, other: &VersionReq) -> bool {
        let lower = self.lower.max(other.lower);
        let (upper, upper_inclusive) = match self.upper.cmp(&other.upper) {
            Ordering::Less => (self.upper, self.upper_inclusive),
            Ordering::Greater => (other.upper, other.upper_inclusive),
            Ordering::Equal => (self.upper, self.upper_inclusive && other.upper_inclusive),
        };
        match lower.cmp(&upper) {
            Ordering::Less => true,
            Ordering::Equal => upper_inclusive,
            Ordering::Greater => false,
        }
    }
}

fn parse_caret(text: &str) -> Result<VersionReq, String> {
    if text.is_empty() {
        return Err("a caret range needs at least a major version, such as ^1".to_string());
    }
    let parts: Vec<&str> = text.split('.').collect();
    if parts.is_empty() || parts.len() > 3 {
        return Err("caret ranges have one to three numeric components".to_string());
    }
    let mut numbers = [0u64; 3];
    for (index, part) in parts.iter().enumerate() {
        numbers[index] = parse_component(part)?;
    }
    let lower = Version {
        major: numbers[0],
        minor: numbers[1],
        patch: numbers[2],
    };
    let upper = match parts.len() {
        1 => {
            if numbers[0] > 0 {
                Version {
                    major: checked_increment(numbers[0])?,
                    minor: 0,
                    patch: 0,
                }
            } else {
                Version {
                    major: 1,
                    minor: 0,
                    patch: 0,
                }
            }
        }
        2 => {
            if numbers[0] > 0 {
                Version {
                    major: checked_increment(numbers[0])?,
                    minor: 0,
                    patch: 0,
                }
            } else {
                Version {
                    major: 0,
                    minor: checked_increment(numbers[1])?,
                    patch: 0,
                }
            }
        }
        _ => {
            if numbers[0] > 0 {
                Version {
                    major: checked_increment(numbers[0])?,
                    minor: 0,
                    patch: 0,
                }
            } else if numbers[1] > 0 {
                Version {
                    major: 0,
                    minor: checked_increment(numbers[1])?,
                    patch: 0,
                }
            } else {
                Version {
                    major: 0,
                    minor: 0,
                    patch: checked_increment(numbers[2])?,
                }
            }
        }
    };
    Ok(VersionReq {
        lower,
        upper,
        upper_inclusive: false,
    })
}

fn checked_increment(value: u64) -> Result<u64, String> {
    value
        .checked_add(1)
        .ok_or_else(|| "the version component is too large".to_string())
}

/// The canonical fixed-order serialization of parsed mapping fields. No mappings and absent
/// mappings both produce the empty string.
pub fn canonical_mappings(mappings: &[Mapping]) -> String {
    let mut text = String::new();
    for mapping in mappings {
        for (key, value) in [
            ("from", &mapping.from),
            ("to", &mapping.to),
            ("match", &mapping.match_type),
            ("evidence", &mapping.evidence),
        ] {
            text.push_str(key);
            text.push_str(": ");
            text.push_str(&canon::text_value(&value.value));
            text.push('\n');
        }
        text.push_str("---\n");
    }
    text
}

/// Hashes a package's canonical authored ontology and canonical mappings with a domain tag and
/// UTF-8 byte length prefixes, returning `blake3:<hex>`.
pub fn package_digest(canonical_ontology: &str, mappings: &[Mapping]) -> String {
    let ontology = canonical_ontology.as_bytes();
    let mappings = canonical_mappings(mappings);
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"lattice-package-v1\0");
    update_prefixed(&mut hasher, ontology);
    update_prefixed(&mut hasher, mappings.as_bytes());
    format!("blake3:{}", hasher.finalize().to_hex())
}

fn update_prefixed(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(bytes.len().to_string().as_bytes());
    hasher.update(b":");
    hasher.update(bytes);
}

/// One file of an installed package: its package-relative path and exact bytes.
#[derive(Debug, Clone)]
pub struct PackageFile {
    pub rel: String,
    pub path: PathBuf,
    pub bytes: Vec<u8>,
}

/// An installed package discovered offline. Its ontology and mappings are checked and digested by
/// the resolver.
#[derive(Debug, Clone)]
pub struct DiscoveredPackage {
    pub name: String,
    pub version: String,
    pub ecosystem: Ecosystem,
    pub ontology_rel: String,
    pub ontology_path: PathBuf,
    pub ontology_bytes: Vec<u8>,
    pub mappings: Option<PackageFile>,
}

/// Finds an installed package. `project_dir` is the root ontology's folder, used only for npm's
/// `node_modules/<name>` lookup. No parent directories, package managers, or registries are
/// searched.
pub fn discover(
    ecosystem: Ecosystem,
    name: &str,
    project_dir: &Path,
) -> Result<DiscoveredPackage, String> {
    match ecosystem {
        Ecosystem::Npm => discover_npm(name, project_dir),
        Ecosystem::PyPI => discover_python(name),
    }
}

fn discover_npm(name: &str, project_dir: &Path) -> Result<DiscoveredPackage, String> {
    if !crate::names::is_package_name(name) {
        return Err(format!("'{name}' is not a valid package name"));
    }
    let node_modules = project_dir.join("node_modules");
    match std::fs::symlink_metadata(&node_modules) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => {
            return Err(format!(
                "node_modules at {} must be a real directory, not a link",
                node_modules.display()
            ))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "node_modules is missing at {}; cannot find npm package '{name}'",
                node_modules.display()
            ))
        }
        Err(error) => {
            return Err(format!(
                "cannot inspect node_modules at {}: {error}",
                node_modules.display()
            ))
        }
    }
    let package_dir = node_modules.join(name);
    match std::fs::symlink_metadata(&package_dir) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(format!(
                "the npm package directory {} must not be a link",
                package_dir.display()
            ))
        }
        Ok(_) => {
            return Err(format!(
                "the npm package path {} is not a directory",
                package_dir.display()
            ))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "npm package '{name}' is not installed at {}",
                package_dir.display()
            ))
        }
        Err(error) => {
            return Err(format!(
                "cannot inspect npm package directory {}: {error}",
                package_dir.display()
            ))
        }
    }
    let canonical_root = std::fs::canonicalize(project_dir).map_err(|error| {
        format!(
            "cannot resolve project folder {}: {error}",
            project_dir.display()
        )
    })?;
    let canonical_package = std::fs::canonicalize(&package_dir).map_err(|error| {
        format!(
            "cannot resolve npm package directory {}: {error}",
            package_dir.display()
        )
    })?;
    if !canonical_package.starts_with(&canonical_root) {
        return Err(format!(
            "the npm package directory {} resolves outside the project",
            package_dir.display()
        ));
    }
    let package_json_path = checked_file(&package_dir, "package.json", "package.json", true)?
        .expect("required package.json exists");
    let package_json_bytes = read_file_bytes(&package_json_path, "package.json")?;
    let package_json: serde_json::Value = serde_json::from_slice(&package_json_bytes)
        .map_err(|error| format!("package.json is not valid JSON: {error}"))?;
    let object = package_json
        .as_object()
        .ok_or_else(|| "package.json must be a JSON object".to_string())?;
    let metadata_name = object
        .get("name")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "package.json must declare a string 'name'".to_string())?;
    if metadata_name != name {
        return Err(format!(
            "package.json name '{metadata_name}' does not match the imported package '{name}'"
        ));
    }
    let metadata_version = object
        .get("version")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "package.json must declare a string 'version'".to_string())?;
    Version::parse_exact(metadata_version).map_err(|reason| {
        format!("package.json version '{metadata_version}' is invalid: {reason}")
    })?;
    let lattice = object
        .get("lattice")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "package.json must declare a string 'lattice' ontology path".to_string())?;
    let ontology_components = safe_relative_components(lattice).map_err(|reason| {
        format!("package.json 'lattice' path '{lattice}' is invalid: {reason}")
    })?;
    let ontology_rel = ontology_components.join("/");
    let ontology_path = checked_file(&package_dir, &ontology_rel, "declared ontology", true)?
        .expect("required ontology exists");
    let ontology_bytes = read_file_bytes(&ontology_path, "declared ontology")?;
    let mappings_rel = sibling_mappings_path(&ontology_components);
    let mappings = match checked_file(&package_dir, &mappings_rel, "mappings.yaml", false)? {
        Some(path) => {
            let bytes = read_file_bytes(&path, "mappings.yaml")?;
            Some(PackageFile {
                rel: mappings_rel,
                path,
                bytes,
            })
        }
        None => None,
    };
    Ok(DiscoveredPackage {
        name: metadata_name.to_string(),
        version: metadata_version.to_string(),
        ecosystem: Ecosystem::Npm,
        ontology_rel,
        ontology_path,
        ontology_bytes,
        mappings,
    })
}

fn discover_python(name: &str) -> Result<DiscoveredPackage, String> {
    let candidates = python_candidates();
    let mut errors = Vec::new();
    for candidate in candidates {
        match query_python(&candidate, name) {
            Ok(distributions) if distributions.is_empty() => {
                errors.push(format!(
                    "Python package '{name}' is not installed in the environment of {}",
                    candidate.to_string_lossy()
                ));
            }
            Ok(distributions) => {
                return python_package(name, distributions);
            }
            Err(error) => errors.push(error),
        }
    }
    Err(if errors.is_empty() {
        format!("cannot find a Python interpreter to locate package '{name}'")
    } else {
        errors.join("; ")
    })
}

#[derive(Debug, Deserialize)]
struct PythonDistribution {
    name: String,
    version: String,
    #[serde(default)]
    entry_points: Option<Vec<PythonEntryPoint>>,
    #[serde(default)]
    entry_points_error: Option<String>,
    #[serde(default)]
    files: Option<Vec<String>>,
    #[serde(default)]
    base: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PythonEntryPoint {
    #[allow(dead_code)]
    name: String,
    value: String,
}

const PYTHON_QUERY: &str = r#"
import json, re, sys
from importlib import metadata
wanted = sys.argv[1]
def canon(value):
    return re.sub(r"[-_.]+", "-", value or "").lower()
want = canon(wanted)
result = []
for dist in metadata.distributions():
    try:
        raw_name = dist.metadata.get("Name")
    except Exception:
        continue
    if canon(raw_name) != want:
        continue
    eps = None
    eps_error = None
    try:
        available = dist.entry_points
        if hasattr(available, "select"):
            selected = list(available.select(group="lattice.ontology"))
        else:
            selected = [ep for ep in available if ep.group == "lattice.ontology"]
        eps = [{"name": ep.name, "value": ep.value} for ep in selected]
    except Exception as exc:
        eps_error = str(exc)
    files = None
    try:
        entries = dist.files
        if entries is not None:
            files = [str(entry).replace("\\", "/") for entry in entries]
    except Exception:
        files = None
    try:
        base = str(dist.locate_file(""))
    except Exception:
        base = None
    result.append({
        "name": raw_name,
        "version": str(dist.version) if dist.version is not None else "",
        "entry_points": eps,
        "entry_points_error": eps_error,
        "files": files,
        "base": base,
    })
sys.stdout.write(json.dumps(result))
"#;

fn python_candidates() -> Vec<OsString> {
    if let Some(value) = std::env::var_os("LATTICE_PYTHON") {
        if !value.is_empty() {
            return vec![value];
        }
    }
    vec![OsString::from("python3"), OsString::from("python")]
}

fn query_python(candidate: &OsString, name: &str) -> Result<Vec<PythonDistribution>, String> {
    let output = std::process::Command::new(candidate)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .arg("-c")
        .arg(PYTHON_QUERY)
        .arg(name)
        .output()
        .map_err(|error| {
            format!(
                "cannot run Python interpreter {}: {error}",
                candidate.to_string_lossy()
            )
        })?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "Python metadata query with {} failed: {}",
            candidate.to_string_lossy(),
            detail.trim()
        ));
    }
    serde_json::from_slice::<Vec<PythonDistribution>>(&output.stdout).map_err(|error| {
        format!(
            "Python metadata query with {} returned invalid JSON: {error}",
            candidate.to_string_lossy()
        )
    })
}

fn python_package(
    name: &str,
    distributions: Vec<PythonDistribution>,
) -> Result<DiscoveredPackage, String> {
    if distributions.len() > 1 {
        let details = distributions
            .iter()
            .map(|dist| format!("{} {}", dist.name, dist.version))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!(
            "multiple installed Python distributions match package '{name}': {details}"
        ));
    }
    let dist = distributions
        .into_iter()
        .next()
        .expect("one distribution was found");
    if dist.name != name {
        return Err(format!(
            "the installed Python distribution metadata name '{}' does not match the imported package '{name}'",
            dist.name
        ));
    }
    Version::parse_exact(&dist.version).map_err(|reason| {
        format!(
            "the installed Python distribution '{name}' version '{}' is invalid: {reason}",
            dist.version
        )
    })?;
    if let Some(error) = dist.entry_points_error {
        return Err(format!(
            "cannot read the Python entry points for package '{name}': {error}"
        ));
    }
    let entry_points = dist.entry_points.unwrap_or_default();
    if entry_points.is_empty() {
        return Err(format!(
            "the installed Python distribution '{name}' does not declare a lattice.ontology entry point"
        ));
    }
    if entry_points.len() > 1 {
        return Err(format!(
            "the installed Python distribution '{name}' declares {} lattice.ontology entry points; expected exactly one",
            entry_points.len()
        ));
    }
    let value = &entry_points[0].value;
    if value.contains(':') {
        return Err(format!(
            "the lattice.ontology entry point '{value}' must be a relative file path, not a callable"
        ));
    }
    let ontology_components = safe_relative_components(value).map_err(|reason| {
        format!("the lattice.ontology entry point path '{value}' is invalid: {reason}")
    })?;
    let ontology_rel = ontology_components.join("/");
    let files = dist.files.ok_or_else(|| {
        format!(
            "the installed Python distribution '{name}' has no installed file list; cannot verify the ontology path"
        )
    })?;
    if !files
        .iter()
        .any(|entry| normalize_installed_path(entry) == ontology_rel)
    {
        return Err(format!(
            "the declared ontology path '{ontology_rel}' is not in the installed file list of Python package '{name}'"
        ));
    }
    let base = dist.base.filter(|path| !path.is_empty()).ok_or_else(|| {
        format!("cannot locate the installation folder of Python package '{name}'")
    })?;
    let base = PathBuf::from(base);
    let ontology_path = checked_file(&base, &ontology_rel, "declared ontology", true)?
        .expect("required ontology exists");
    let ontology_bytes = read_file_bytes(&ontology_path, "declared ontology")?;
    let mappings_rel = sibling_mappings_path(&ontology_components);
    let mappings_listed = files
        .iter()
        .any(|entry| normalize_installed_path(entry) == mappings_rel);
    let mappings_path = checked_file(&base, &mappings_rel, "mappings.yaml", false)?;
    let mappings = match mappings_path {
        Some(path) => {
            if !mappings_listed {
                return Err(format!(
                    "the installed Python package '{name}' contains '{mappings_rel}' beside its ontology, but that file is not in the distribution's installed file list"
                ));
            }
            let bytes = read_file_bytes(&path, "mappings.yaml")?;
            Some(PackageFile {
                rel: mappings_rel,
                path,
                bytes,
            })
        }
        None if mappings_listed => {
            return Err(format!(
            "the installed Python package '{name}' lists '{mappings_rel}' but the file is missing"
        ))
        }
        None => None,
    };
    Ok(DiscoveredPackage {
        name: dist.name,
        version: dist.version,
        ecosystem: Ecosystem::PyPI,
        ontology_rel,
        ontology_path,
        ontology_bytes,
        mappings,
    })
}

fn normalize_installed_path(text: &str) -> String {
    let mut out = text.replace('\\', "/");
    while let Some(rest) = out.strip_prefix("./") {
        out = rest.to_string();
    }
    out
}

fn sibling_mappings_path(ontology_components: &[String]) -> String {
    let mut components: Vec<&str> = ontology_components
        .iter()
        .take(ontology_components.len().saturating_sub(1))
        .map(String::as_str)
        .collect();
    components.push("mappings.yaml");
    components.join("/")
}

/// Checks a package-relative path component by component, refusing traversal, absolute paths,
/// links, and files outside `base`. Returns `None` for a missing optional file.
fn checked_file(
    base: &Path,
    rel: &str,
    what: &str,
    required: bool,
) -> Result<Option<PathBuf>, String> {
    let components = safe_relative_components(rel)?;
    let canonical_base = std::fs::canonicalize(base).map_err(|error| {
        format!(
            "cannot resolve package directory {}: {error}",
            base.display()
        )
    })?;
    let mut current = base.to_path_buf();
    for (index, component) in components.iter().enumerate() {
        current.push(component);
        let last = index + 1 == components.len();
        match std::fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(format!(
                    "{what} {} must not be a symbolic link or junction",
                    current.display()
                ))
            }
            Ok(metadata) if last && !metadata.is_file() => {
                return Err(format!(
                    "{what} {} is not a regular file",
                    current.display()
                ))
            }
            Ok(metadata) if !last && !metadata.is_dir() => {
                return Err(format!(
                    "{what} path component {} is not a directory",
                    current.display()
                ))
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if last && !required {
                    return Ok(None);
                }
                return Err(format!("{what} {} is missing", current.display()));
            }
            Err(error) => {
                return Err(format!(
                    "cannot inspect {what} {}: {error}",
                    current.display()
                ))
            }
        }
    }
    let canonical = std::fs::canonicalize(&current)
        .map_err(|error| format!("cannot resolve {what} {}: {error}", current.display()))?;
    if !canonical.starts_with(&canonical_base) {
        return Err(format!(
            "{what} {} resolves outside the package directory",
            current.display()
        ));
    }
    Ok(Some(current))
}

fn read_file_bytes(path: &Path, what: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let metadata = std::fs::symlink_metadata(path)
        .map_err(|error| format!("cannot inspect {what} {}: {error}", path.display()))?;
    if metadata.file_type().is_symlink() {
        return Err(format!(
            "{what} {} must not be a symbolic link or junction",
            path.display()
        ));
    }
    if !metadata.is_file() {
        return Err(format!("{what} {} is not a regular file", path.display()));
    }
    if metadata.len() > crate::yaml::MAX_BYTES as u64 {
        return Err(format!(
            "{what} is {} bytes, over the {} byte limit",
            metadata.len(),
            crate::yaml::MAX_BYTES
        ));
    }
    let file = std::fs::File::open(path)
        .map_err(|error| format!("cannot read {what} {}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(crate::yaml::MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read {what} {}: {error}", path.display()))?;
    if bytes.len() > crate::yaml::MAX_BYTES {
        return Err(format!(
            "{what} at {} is over the {} byte limit",
            path.display(),
            crate::yaml::MAX_BYTES
        ));
    }
    Ok(bytes)
}

/// A relative path with only ordinary components: no root, no `.` or `..`, no empty part, and no
/// drive prefix or colon. Both `/` and `\` are accepted as separators and normalized to `/`.
pub fn safe_relative_components(rel: &str) -> Result<Vec<String>, String> {
    let mut rel = rel;
    while let Some(rest) = rel.strip_prefix("./").or_else(|| rel.strip_prefix(".\\")) {
        rel = rest;
    }
    if rel.is_empty() {
        return Err("the path is empty".to_string());
    }
    if rel.contains('\0') {
        return Err("the path contains a NUL byte".to_string());
    }
    if rel.starts_with('/') || rel.starts_with('\\') {
        return Err("the path must be relative".to_string());
    }
    let mut components = Vec::new();
    for part in rel.split(['/', '\\']) {
        if part.is_empty() || part == "." || part == ".." {
            return Err(format!("'{part}' is not allowed in a package path"));
        }
        if part.contains(':') {
            return Err("drive prefixes and colons are not allowed in a package path".to_string());
        }
        components.push(part.to_string());
    }
    Ok(components)
}

/// The package lock entry recorded for an imported package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LockedPackage {
    pub name: String,
    pub ecosystem: String,
    pub version: String,
    pub digest: String,
}

#[cfg(test)]
mod tests {
    use super::{package_digest, Version, VersionReq};

    fn matches(constraint: &str, version: &str) -> bool {
        VersionReq::parse(constraint)
            .unwrap_or_else(|error| panic!("{constraint} should parse: {error}"))
            .matches(&Version::parse_exact(version).expect("version parses"))
    }

    #[test]
    fn exact_and_caret_ranges_follow_semver_including_zero_components() {
        assert!(matches("1.2.3", "1.2.3"));
        assert!(!matches("1.2.3", "1.2.4"));
        assert!(matches("^1.2.3", "1.2.3"));
        assert!(matches("^1.2.3", "1.9.9"));
        assert!(!matches("^1.2.3", "2.0.0"));
        assert!(!matches("^1.2.3", "1.2.2"));
        assert!(matches("^1.2", "1.2.0"));
        assert!(matches("^1", "1.0.0"));
        assert!(matches("^0.2.3", "0.2.9"));
        assert!(!matches("^0.2.3", "0.3.0"));
        assert!(matches("^0.0.3", "0.0.3"));
        assert!(!matches("^0.0.3", "0.0.4"));
        assert!(matches("^0.0", "0.0.9"));
        assert!(!matches("^0.0", "0.1.0"));
        assert!(matches("^0", "0.9.9"));
        assert!(!matches("^0", "1.0.0"));
        assert!(!matches("^0.0.0", "0.0.1"));
    }

    #[test]
    fn unsupported_constraint_forms_are_refused() {
        for text in [
            "",
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "1.2.3-beta.1",
            "1.2.x",
            "*",
            "^1 || ^2",
            "latest",
            "git+https://example.org/pkg.git",
            ">=1.2.3",
            "^1.2.3 - 2.0.0",
        ] {
            assert!(VersionReq::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn constraints_are_compatible_only_when_their_ranges_overlap() {
        let parse = |text| VersionReq::parse(text).unwrap();
        assert!(parse("^1.0.0").compatible(&parse("^1.2.0")));
        assert!(!parse("^1.0.0").compatible(&parse("^2.0.0")));
        assert!(!parse("1.0.0").compatible(&parse("1.0.1")));
        assert!(parse("1.0.0").compatible(&parse("^1.0.0")));
        assert!(parse("0.0.3").compatible(&parse("^0.0.3")));
        assert!(!parse("0.0.4").compatible(&parse("^0.0.3")));
        assert!(parse("^0.2.3").compatible(&parse("^0.2.8")));
    }

    #[test]
    fn digest_is_prefixed_and_sensitive_to_both_documents() {
        let digest = package_digest("name: a\nversion: 1.0.0\n", &[]);
        assert!(digest.starts_with("blake3:"), "{digest}");
        assert_eq!(digest.len(), 7 + 64);
        assert_ne!(digest, package_digest("name: b\nversion: 1.0.0\n", &[]));
    }
}
