//! Changes that an agent suggests. They wait in `.lattice/proposals/` until a person applies or
//! discards them in `lattice explore`; saving one touches no project file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::change::{self, Change, Preview};
use crate::files::{ensure_real_directory, link_problem, write_files_atomic};

#[derive(Serialize, Deserialize)]
pub(crate) struct Proposal {
    pub(crate) id: String,
    pub(crate) summary: String,
    pub(crate) changes: Vec<Change>,
}

fn folder(project_dir: &Path) -> PathBuf {
    project_dir.join(".lattice").join("proposals")
}

/// The file of a proposal. An id is only digits of base 16 and `-`, so it cannot name another file.
fn file(project_dir: &Path, id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return Err("there is no such suggestion".to_string());
    }
    Ok(folder(project_dir).join(format!("{id}.json")))
}

/// Checks the changes as a preview does, then saves them.
pub(crate) fn save(
    project_dir: &Path,
    summary: String,
    changes: Vec<Change>,
) -> Result<(String, Preview), String> {
    let preview = change::preview(project_dir, &changes).map_err(|error| error.0)?;
    // Ids sort by the time they were made.
    let id = format!(
        "{:x}-{:x}",
        OffsetDateTime::now_utc().unix_timestamp_nanos(),
        std::process::id()
    );
    let proposal = Proposal {
        id: id.clone(),
        summary,
        changes,
    };
    let text = serde_json::to_vec_pretty(&proposal).map_err(|error| error.to_string())?;
    let path = file(project_dir, &id)?;
    ensure_real_directory(&project_dir.join(".lattice"))
        .and_then(|()| ensure_real_directory(&folder(project_dir)))
        .and_then(|()| write_files_atomic(&[(path.as_path(), text.as_slice())]))
        .map_err(|error| format!("cannot save the suggestion: {error}"))?;
    Ok((id, preview))
}

pub(crate) fn load(project_dir: &Path, id: &str) -> Result<Proposal, String> {
    let path = file(project_dir, id)?;
    if let Some(problem) = link_problem(&path) {
        return Err(problem);
    }
    let text = std::fs::read(&path).map_err(|_| "there is no such suggestion".to_string())?;
    let mut proposal: Proposal = serde_json::from_slice(&text)
        .map_err(|error| format!("cannot read the suggestion: {error}"))?;
    // Review, discard and forget must always refer to the file we actually read.
    id.clone_into(&mut proposal.id);
    Ok(proposal)
}

/// The waiting proposals, oldest first. A file that is not a proposal is left out.
pub(crate) fn list(project_dir: &Path) -> Vec<Proposal> {
    let Ok(entries) = std::fs::read_dir(folder(project_dir)) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter_map(|name| name.strip_suffix(".json").map(str::to_string))
        .collect();
    ids.sort();
    ids.iter()
        .filter_map(|id| load(project_dir, id).ok())
        .collect()
}

pub(crate) fn remove(project_dir: &Path, id: &str) -> Result<(), String> {
    std::fs::remove_file(file(project_dir, id)?)
        .map_err(|error| format!("cannot remove the suggestion: {error}"))
}

/// Removes every proposal that holds this text value, so that `forget` leaves no copy behind.
pub(crate) fn remove_mentioning(project_dir: &Path, value: &str) -> std::io::Result<()> {
    let quoted = serde_json::to_string(value)?;
    for proposal in list(project_dir) {
        if serde_json::to_string(&proposal.changes)?.contains(&quoted) {
            std::fs::remove_file(folder(project_dir).join(format!("{}.json", proposal.id)))?;
        }
    }
    Ok(())
}
