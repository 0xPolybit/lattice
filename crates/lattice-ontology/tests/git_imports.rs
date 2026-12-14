//! Integration tests for pinned Git imports. They use a local repository and a `file://` URL, so
//! they do not need the network.

use std::path::{Path, PathBuf};
use std::process::Command;

use lattice_ontology::project::Project;
use lattice_ontology::report::load_file;

fn folder(label: &str) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("lattice-git-import-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("the folder is created");
    path
}

fn clean(path: PathBuf) {
    let _ = std::fs::remove_dir_all(path);
}

fn git(dir: &Path, arguments: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(arguments)
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {arguments:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// Creates a repository whose `shared/ontology.yaml` defines one class, and returns its URL and SHA.
fn repository(root: &Path) -> (String, String) {
    repository_file(
        root,
        "shared/ontology.yaml",
        "name: shared\nversion: 1.0.0\nclasses:\n  Employee:\n    attributes:\n      name: {type: string, required: true}\n",
    )
}

/// Creates a repository with one committed file at `path`, and returns its URL and SHA.
fn repository_file(root: &Path, path: &str, body: &str) -> (String, String) {
    let repo = root.join("repository");
    let file = repo.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, body).unwrap();
    git(&repo, &["init", "--quiet"]);
    git(&repo, &["add", "."]);
    git(
        &repo,
        &[
            "-c",
            "user.name=Lattice Test",
            "-c",
            "user.email=lattice@example.test",
            "commit",
            "--quiet",
            "-m",
            "shared ontology",
        ],
    );
    let sha = git(&repo, &["rev-parse", "HEAD"]);
    let url = format!("file:///{}", repo.to_string_lossy().replace('\\', "/"));
    (url, sha)
}

fn git_raw(dir: &Path, arguments: &[&str]) -> Vec<u8> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(arguments)
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {arguments:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn git_with_input(dir: &Path, arguments: &[&str], input: &[u8]) -> String {
    use std::io::Write;
    use std::process::Stdio;

    let mut child = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("git runs");
    child
        .stdin
        .take()
        .expect("git reads its input")
        .write_all(input)
        .expect("git input is written");
    let output = child.wait_with_output().expect("git finishes");
    assert!(
        output.status.success(),
        "git {arguments:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// Adds one index entry without touching the working tree, commits it, and returns the new SHA.
fn commit_entry(repo: &Path, mode_and_object: &str, path: &str, message: &str) -> String {
    git(
        repo,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("{mode_and_object},{path}"),
        ],
    );
    let tree = git(repo, &["write-tree"]);
    let commit = git(
        repo,
        &[
            "-c",
            "user.name=Lattice Test",
            "-c",
            "user.email=lattice@example.test",
            "commit-tree",
            &tree,
            "-p",
            "HEAD",
            "-m",
            message,
        ],
    );
    git(repo, &["update-ref", "HEAD", &commit]);
    commit
}

fn app(root: &Path, import: &str) {
    app_named(root, "app", import);
}

fn app_named(root: &Path, name: &str, import: &str) {
    let folder = root.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("ontology.yaml"),
        format!(
            "name: app\nversion: 0.1.0\nimports:\n  - {import}\nclasses:\n  Contractor:\n    is_a: Employee\n"
        ),
    )
    .unwrap();
}

fn run_in(dir: &Path, arguments: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(arguments)
        .current_dir(dir)
        .output()
        .expect("the lattice binary runs");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn a_pinned_git_file_is_locked_hashed_and_used() {
    let dir = folder("resolve");
    let (url, sha) = repository(&dir);
    app(
        &dir,
        &format!("git: {url}\n    rev: {sha}\n    path: shared/ontology.yaml"),
    );

    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let entry: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("app/ontology.lock.json")).unwrap())
            .unwrap();
    assert_eq!(entry["format"], 2);
    let import = &entry["imports"][0];
    assert_eq!(import["git"], url);
    assert_eq!(import["rev"], sha);
    assert_eq!(import["path"], "shared/ontology.yaml");
    assert_eq!(import["blake3"].as_str().unwrap().len(), 64, "{import}");
    assert!(
        dir.join("app/.lattice/git").is_dir(),
        "the cache is in the project"
    );

    let (code, out, err) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    let project = Project::open(&dir.join("app")).expect("the project opens");
    assert_eq!(project.classes().unwrap(), ["Contractor", "Employee"]);

    // A second lock reads the fetch path of the same cache and writes the same entry and bytes.
    let before = std::fs::read(dir.join("app/ontology.lock.json")).unwrap();
    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        std::fs::read(dir.join("app/ontology.lock.json")).unwrap(),
        before,
        "the lock is deterministic"
    );
    clean(dir);
}

#[test]
fn a_branch_a_tag_a_short_sha_and_an_uppercase_sha_are_refused() {
    let dir = folder("revisions");
    let (url, sha) = repository(&dir);
    git(&dir.join("repository"), &["tag", "v1"]);
    let short = &sha[..12];
    let uppercase = sha.to_uppercase();
    for rev in ["main", "v1", short, uppercase.as_str()] {
        let project = dir.join(format!("app-{rev}"));
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(
            project.join("ontology.yaml"),
            format!(
                "name: app\nversion: 0.1.0\nimports:\n  - git: {url}\n    rev: {rev}\n    path: shared/ontology.yaml\nclasses:\n  Contractor: {{}}\n"
            ),
        )
        .unwrap();
        let (code, out, _) = run_in(&project, &["check"]);
        assert_eq!(code, 1, "{rev}: {out}");
        assert!(
            out.contains("is not a full lowercase 40-character commit SHA"),
            "{rev}: {out}"
        );
        assert!(!project.join("ontology.lock.json").exists());

        let (code, _, err) = run_in(&project, &["lock"]);
        assert_eq!(code, 1, "{rev}: {err}");
        assert!(!project.join("ontology.lock.json").exists());
    }
    clean(dir);
}

#[test]
fn a_revision_that_is_not_in_the_repository_is_refused() {
    let dir = folder("missing-rev");
    let (url, _) = repository(&dir);
    app(
        &dir,
        &format!(
            "git: {url}\n    rev: 0123456789abcdef0123456789abcdef01234567\n    path: shared/ontology.yaml"
        ),
    );
    let (code, _, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 1, "{err}");
    assert!(
        err.contains("0123456789abcdef0123456789abcdef01234567"),
        "{err}"
    );
    clean(dir);
}

#[test]
fn a_pinned_path_outside_the_repository_is_refused() {
    let dir = folder("escape");
    let (url, sha) = repository(&dir);
    app(
        &dir,
        &format!("git: {url}\n    rev: {sha}\n    path: ../outside.yaml"),
    );
    let loaded = load_file(&dir.join("app/ontology.yaml")).expect("the app is read");
    assert!(loaded.report.has_errors());
    assert!(loaded.report.diagnostics.iter().any(|diagnostic| diagnostic
        .message
        .contains("must be a relative file path inside the repository")));
    clean(dir);
}

#[test]
fn unsupported_git_urls_are_refused_before_a_repository_is_used() {
    let dir = folder("urls");
    let cases = [
        (
            "ext::sh -c touch% /tmp/lattice-ext",
            "uses an unsupported transport",
        ),
        (
            "ftp://example.org/shared.git",
            "uses an unsupported transport",
        ),
        (
            "https://user:token@example.org/shared.git",
            "contains embedded credentials",
        ),
        (
            "https://token@example.org/shared.git",
            "contains embedded credentials",
        ),
        ("--upload-pack=touch", "is not an absolute URL"),
    ];
    for (index, (url, expected)) in cases.iter().enumerate() {
        let app = dir.join(format!("app-{index}"));
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(
            app.join("ontology.yaml"),
            format!(
                "name: app\nversion: 0.1.0\nimports:\n  - git: {url}\n    rev: 0123456789abcdef0123456789abcdef01234567\n    path: shared/ontology.yaml\nclasses:\n  Contractor: {{}}\n"
            ),
        )
        .unwrap();
        let (code, out, _) = run_in(&app, &["check"]);
        assert_eq!(code, 1, "{url}: {out}");
        assert!(out.contains(expected), "{url}: {out}");
        assert!(
            !app.join(".lattice").exists(),
            "{url}: no cache is created for a refused URL"
        );
        assert!(
            !out.contains("token@"),
            "{url} echoes the credential: {out}"
        );
    }
    clean(dir);
}

/// A text-only check refuses a Git import for lacking a file context, which shows that the URL and
/// revision themselves were accepted.
#[test]
fn supported_git_urls_pass_validation() {
    for url in [
        "https://example.org/team/shared.git",
        "http://example.org/team/shared.git",
        "ssh://git@example.org/team/shared.git",
        "git://example.org/team/shared.git",
        "file:///srv/shared.git",
    ] {
        let report = lattice_ontology::report::check_text(&format!(
            "name: app\nversion: 0.1.0\nimports:\n  - git: {url}\n    rev: 0123456789abcdef0123456789abcdef01234567\n    path: shared/ontology.yaml\nclasses:\n  Contractor: {{}}\n"
        ));
        assert!(
            report.diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .contains("cannot be resolved without a project folder")),
            "{url}: {:?}",
            report.diagnostics
        );
    }
}

#[test]
fn a_symlink_or_submodule_cannot_be_the_pinned_file() {
    let dir = folder("entry-modes");
    let (url, _) = repository(&dir);
    let repo = dir.join("repository");
    let link_blob = git_with_input(&repo, &["hash-object", "-w", "--stdin"], b"outside.yaml");
    let symlink = commit_entry(
        &repo,
        &format!("120000,{link_blob}"),
        "shared/ontology.yaml",
        "symlink",
    );
    let submodule = commit_entry(
        &repo,
        &format!("160000,{symlink}"),
        "vendor/ontology",
        "submodule",
    );

    app_named(
        &dir,
        "app-symlink",
        &format!("git: {url}\n    rev: {symlink}\n    path: shared/ontology.yaml"),
    );
    let (code, out, err) = run_in(&dir.join("app-symlink"), &["lock"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        format!("{out}{err}").contains("shared/ontology.yaml is a symbolic link"),
        "{out}{err}"
    );

    app_named(
        &dir,
        "app-submodule",
        &format!("git: {url}\n    rev: {submodule}\n    path: vendor/ontology"),
    );
    let (code, out, err) = run_in(&dir.join("app-submodule"), &["lock"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        format!("{out}{err}").contains("vendor/ontology is a submodule"),
        "{out}{err}"
    );
    clean(dir);
}

#[test]
fn a_pinned_path_that_begins_with_a_dash_is_read_as_a_path() {
    let dir = folder("dash-path");
    let (url, sha) = repository_file(
        &dir,
        "-shared/ontology.yaml",
        "name: shared\nversion: 1.0.0\nclasses:\n  Employee: {}\n",
    );
    app(
        &dir,
        &format!("git: {url}\n    rev: {sha}\n    path: -shared/ontology.yaml"),
    );
    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    clean(dir);
}

#[test]
fn read_only_commands_use_the_cache_without_cloning_or_fetching() {
    let dir = folder("read-only");
    let (url, sha) = repository(&dir);
    app(
        &dir,
        &format!("git: {url}\n    rev: {sha}\n    path: shared/ontology.yaml"),
    );

    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("run `lattice lock`"), "{out}");
    assert!(
        !dir.join("app/.lattice").exists(),
        "check must not create the Git cache"
    );

    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    std::fs::remove_dir_all(dir.join("repository")).expect("the source repository is removed");

    let (code, out, err) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir.join("app"), &["show"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Employee"), "{out}");
    let project = Project::open(&dir.join("app")).expect("the project opens from the cache");
    assert_eq!(project.classes().unwrap(), ["Contractor", "Employee"]);

    let (code, _, _) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 1, "lock is the only command that fetches");
    clean(dir);
}

/// Creates a folder link at `link` for `target`. A Windows folder junction needs no privilege.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).expect("the folder link is created");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        let output = Command::new("cmd")
            .arg("/C")
            .raw_arg(format!(
                "mklink /J \"{}\" \"{}\"",
                link.display(),
                target.display()
            ))
            .output()
            .expect("cmd runs");
        assert!(
            output.status.success(),
            "mklink /J failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn the_locked_hash_covers_the_exact_committed_blob() {
    let dir = folder("blob-bytes");
    let repo = dir.join("repository");
    std::fs::create_dir_all(repo.join("shared")).unwrap();
    std::fs::write(repo.join(".gitattributes"), "*.yaml text eol=crlf\n").unwrap();
    std::fs::write(
        repo.join("shared/ontology.yaml"),
        "name: shared\r\nversion: 1.0.0\r\nclasses:\r\n  Employee: {}\r\n",
    )
    .unwrap();
    git(&repo, &["init", "--quiet"]);
    git(&repo, &["add", "."]);
    git(
        &repo,
        &[
            "-c",
            "user.name=Lattice Test",
            "-c",
            "user.email=lattice@example.test",
            "commit",
            "--quiet",
            "-m",
            "shared ontology",
        ],
    );
    let sha = git(&repo, &["rev-parse", "HEAD"]);
    let url = format!("file:///{}", repo.to_string_lossy().replace('\\', "/"));
    app(
        &dir,
        &format!("git: {url}\n    rev: {sha}\n    path: shared/ontology.yaml"),
    );
    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");

    let blob = git_raw(
        &repo,
        &["cat-file", "blob", &format!("{sha}:shared/ontology.yaml")],
    );
    assert!(
        blob.windows(2).all(|pair| pair != b"\r\n"),
        "the committed blob uses LF"
    );
    let cache = dir.join("app/.lattice/git");
    let repository_folder = std::fs::read_dir(&cache)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let checked_out = std::fs::read(repository_folder.join("shared/ontology.yaml")).unwrap();
    assert!(
        checked_out.windows(2).any(|pair| pair == b"\r\n"),
        "the working tree uses CRLF, so a working-tree read would hash other bytes"
    );

    let lock: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("app/ontology.lock.json")).unwrap())
            .unwrap();
    let entry = &lock["imports"][0];
    assert_eq!(
        entry["blake3"].as_str().unwrap(),
        blake3::hash(&blob).to_hex().to_string(),
        "the lock hashes the blob"
    );
    let path = entry["path"].as_str().unwrap();
    assert!(
        !Path::new(path).is_absolute(),
        "the lock records a relative path: {path}"
    );
    clean(dir);
}

#[test]
fn a_git_lock_with_a_missing_extra_or_changed_entry_is_refused() {
    let dir = folder("git-lock");
    let (url, sha) = repository(&dir);
    app(
        &dir,
        &format!("git: {url}\n    rev: {sha}\n    path: shared/ontology.yaml"),
    );
    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let lock_path = dir.join("app/ontology.lock.json");
    let original: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&lock_path).unwrap()).unwrap();

    let mut missing = original.clone();
    missing["imports"] = serde_json::json!([]);
    std::fs::write(&lock_path, serde_json::to_vec(&missing).unwrap()).unwrap();
    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("no entry for git"), "{out}");

    let mut extra = original.clone();
    extra["imports"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "git": url,
            "rev": sha,
            "path": "other/ontology.yaml",
            "blake3": "0".repeat(64),
        }));
    std::fs::write(&lock_path, serde_json::to_vec(&extra).unwrap()).unwrap();
    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("stale entry for git"), "{out}");

    let mut changed = original;
    changed["imports"][0]["rev"] = serde_json::json!("1".repeat(40));
    std::fs::write(&lock_path, serde_json::to_vec(&changed).unwrap()).unwrap();
    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("content changed for git"), "{out}");

    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    clean(dir);
}

#[test]
fn a_git_cache_that_resolves_outside_the_project_is_refused() {
    let dir = folder("outside-cache");
    let (url, sha) = repository(&dir);
    app(
        &dir,
        &format!("git: {url}\n    rev: {sha}\n    path: shared/ontology.yaml"),
    );
    let outside = dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    link_folder(&outside, &dir.join("app/.lattice"));

    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    let text = format!("{out}{err}");
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("not a real folder") || text.contains("resolves outside the project"),
        "{text}"
    );
    assert_eq!(
        std::fs::read_dir(&outside).unwrap().count(),
        0,
        "nothing is created outside the project"
    );
    clean(dir);
}
