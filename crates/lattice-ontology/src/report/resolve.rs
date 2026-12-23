//! Resolving local, pinned Git, and package imports, and the mappings file.

use super::*;

/// Resolves and checks direct local imports for file-based operations.
pub(super) fn load_project_bytes(path: &Path, bytes: &[u8], mappings: Option<&str>) -> Loaded {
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
        load_mappings(path, &mut schema, &mut report, mappings);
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
    load_mappings(path, &mut schema, &mut report, mappings);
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
pub(super) fn load_mappings(
    path: &Path,
    schema: &mut schema::Schema,
    report: &mut Report,
    text: Option<&str>,
) {
    let folder = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mapping_path = folder.join("mappings.yaml");
    let start = report.diagnostics.len();
    match text {
        Some(text) => check_mappings_text(&mapping_path, text, schema, report),
        None => load_mappings_file(&mapping_path, schema, report),
    }
    for diagnostic in &mut report.diagnostics[start..] {
        diagnostic.file = Some(mapping_path.clone());
    }
}

pub(super) fn load_mappings_file(
    mapping_path: &Path,
    schema: &mut schema::Schema,
    report: &mut Report,
) {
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
    check_mappings_text(mapping_path, text, schema, report);
}

fn check_mappings_text(
    mapping_path: &Path,
    text: &str,
    schema: &mut schema::Schema,
    report: &mut Report,
) {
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
pub(super) fn parse_mappings_bytes(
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
pub(super) enum GitAccess {
    CacheOnly,
    Network,
}

/// Resolves, validates, and adds the whole local, pinned Git, and package import graph to the
/// in-memory view.
pub(super) fn resolve_imports(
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
pub(super) struct KnownTerms {
    pub(super) classes: Vec<schema::Class>,
    pub(super) class_sources: Vec<String>,
    pub(super) enums: Vec<schema::Enum>,
    pub(super) enum_sources: Vec<String>,
}

impl KnownTerms {
    pub(super) fn extend(&mut self, other: &KnownTerms) {
        self.classes.extend(other.classes.iter().cloned());
        self.class_sources
            .extend(other.class_sources.iter().cloned());
        self.enums.extend(other.enums.iter().cloned());
        self.enum_sources.extend(other.enum_sources.iter().cloned());
    }

    pub(super) fn is_empty(&self) -> bool {
        self.classes.is_empty() && self.enums.is_empty()
    }
}

#[derive(Clone, Copy)]
pub(super) struct SourceSite<'a> {
    pub(super) file: &'a Path,
    pub(super) label: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct ImportSite<'a> {
    pub(super) import: &'a Import,
    pub(super) file: &'a Path,
    pub(super) label: &'a str,
}

#[derive(Clone)]
pub(super) struct PackageRequirement {
    pub(super) ecosystem: String,
    pub(super) constraint: VersionReq,
    pub(super) raw_version: String,
    pub(super) source: String,
}

#[derive(Clone)]
pub(super) struct CachedPackage {
    pub(super) version: String,
    pub(super) terms: KnownTerms,
}

pub(super) struct ResolveState<'a> {
    pub(super) root_dir: PathBuf,
    pub(super) git_access: GitAccess,
    pub(super) report: &'a mut Report,
    /// Files whose terms are already in the resolved view, with their terms and sources.
    pub(super) visited: HashMap<PathBuf, KnownTerms>,
    /// The files on the current import path, which is how a cycle is found.
    pub(super) stack: Vec<PathBuf>,
    pub(super) locked: Vec<LockedImport>,
    /// Successfully loaded packages, with the terms and version they resolved to.
    pub(super) package_cache: HashMap<String, CachedPackage>,
    /// Every package requirement seen anywhere in the graph, for conflict and one-version checks.
    pub(super) package_requirements: HashMap<String, Vec<PackageRequirement>>,
    /// Packages currently being loaded, which is how a package dependency cycle is found.
    pub(super) package_stack: Vec<String>,
    /// Resolved package lock entries, ordered by name.
    pub(super) locked_packages: BTreeMap<String, LockedPackage>,
    /// Direct package dependencies of each resolved package, used to refresh one dependency tree.
    pub(super) package_edges: HashMap<String, Vec<String>>,
}

impl ResolveState<'_> {
    /// Resolves each import of `source_file` into `schema`, in the order the file lists them. An
    /// import that is already resolved adds its terms to `reused` instead.
    pub(super) fn merge_imports(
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

    pub(super) fn load_import(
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

    pub(super) fn load_local_import(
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

    pub(super) fn load_git_import(
        &mut self,
        source_file: &Path,
        import: &Import,
    ) -> Option<KnownTerms> {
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

    pub(super) fn load_package_import(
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

    pub(super) fn record_package_requirement(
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

    pub(super) fn push_package_version_mismatch(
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
    pub(super) fn git_checkout(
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
    pub(super) fn lock_name(&self, path: &Path) -> String {
        relative_path(&self.root_dir, path)
            .unwrap_or_else(|| path.to_path_buf())
            .to_string_lossy()
            .replace('\\', "/")
    }
}

/// Finds every class or enum term in `imported` that already exists in `schema`. Class and enum
/// namespaces are separate, and each result carries the imported and existing source labels.
pub(super) fn conflicting_terms(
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
