//! Git commands for pinned imports, the cache folder, and path handling.

use super::*;

/// Accepts a real cache folder inside `root`, creating it when `create` is set. A link, a folder that
/// resolves outside the project, or a missing folder in read-only mode is refused with the reason.
pub(super) fn ensure_cache_root(path: &Path, root: &Path, create: bool) -> Result<(), String> {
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
pub(super) fn git_command() -> Command {
    let mut command = Command::new("git");
    command.env("GIT_TERMINAL_PROMPT", "0");
    command
}

pub(super) fn git_commit_exists(repo: &Path, rev: &str) -> bool {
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
pub(super) fn git_succeeded(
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

pub(super) fn git_detail(output: &Output) -> String {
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
pub(super) fn git_blob(repo: &Path, rev: &str, path: &str) -> Result<Vec<u8>, String> {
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
pub(super) fn relative_path(base: &Path, target: &Path) -> Option<PathBuf> {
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
pub(super) fn plain_path(path: &Path) -> PathBuf {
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
pub(super) fn normalize_path(path: &Path) -> PathBuf {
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
