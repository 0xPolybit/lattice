//! The file operations that the commands share: the check for links, and the atomic write.

use std::io::Write;
use std::path::Path;

/// Why a command will not replace this file, if it is a link. Replacing a link would leave its
/// target unchanged, and replacing a file with other names would leave those names with the old
/// text. The reason names the file by its file name.
pub fn link_problem(file: &Path) -> Option<String> {
    let metadata = std::fs::symlink_metadata(file).ok()?;
    let name = file_name(file);
    if metadata.file_type().is_symlink() {
        return Some(format!(
            "{name} is a link to another file, so lattice will not replace it. Run the \
             command on the file it points to instead."
        ));
    }
    if link_count(file).is_some_and(|names| names > 1) {
        return Some(format!(
            "{name} has more than one name (a hard link), so lattice will not replace it."
        ));
    }
    None
}

/// The file's own name, such as `ontology.yaml`, for a message. A path without a name is shown whole.
fn file_name(file: &Path) -> String {
    file.file_name().map_or_else(
        || file.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// How many names a file has, where the platform says so.
#[cfg(unix)]
fn link_count(file: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(file)
        .ok()
        .map(|metadata| metadata.nlink())
}

/// How many names a file has, read from the file itself. The standard library does not offer
/// this on Windows yet.
#[cfg(windows)]
fn link_count(file: &Path) -> Option<u64> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    let handle = std::fs::File::open(file).ok()?;
    // SAFETY: the structure holds only plain integers, so all-zero is a valid value for it.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the handle belongs to an open file, and `info` is a valid structure for the call
    // to fill in.
    let found = unsafe { GetFileInformationByHandle(handle.as_raw_handle() as _, &mut info) };
    (found != 0).then_some(u64::from(info.nNumberOfLinks))
}

/// Elsewhere, the number of names is not known, so the check says nothing.
#[cfg(not(any(unix, windows)))]
fn link_count(_file: &Path) -> Option<u64> {
    None
}

/// Writes a file through a new temporary file in the same folder, then renames it over the old
/// one, so that an interrupted write leaves the old file in place. The temporary file must not
/// exist yet, so a link planted at its name is never followed. The old file's permissions are
/// kept, and the data is flushed to disk before the rename.
pub fn write_file_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let folder = match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };
    let name = path.file_name().map_or_else(
        || "ontology.yaml".to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let temp = folder.join(format!(
        ".{name}.{}-{nanos}.lattice-tmp",
        std::process::id()
    ));
    // The temporary file has the old file's permissions from the moment it exists, so no other
    // user can read the new text before the permissions are right. Owners, extended attributes,
    // and access control lists are not copied.
    let original = std::fs::metadata(path)?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(original.permissions().mode());
    }
    let file = options.open(&temp)?;
    let written = write_and_flush(file, text.as_bytes())
        .and_then(|()| std::fs::set_permissions(&temp, original.permissions()))
        .and_then(|()| std::fs::rename(&temp, path));
    if let Err(error) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(error);
    }
    sync_folder(folder);
    Ok(())
}

/// Writes the bytes and flushes them to disk. The file is closed when this returns.
fn write_and_flush(mut file: std::fs::File, bytes: &[u8]) -> std::io::Result<()> {
    file.write_all(bytes)?;
    file.sync_all()
}

/// Flushes a folder's entries to disk, so that a rename survives a power cut. Only Unix lets a
/// folder be opened and synced this way, so elsewhere this does nothing.
fn sync_folder(folder: &Path) {
    #[cfg(unix)]
    {
        if let Ok(dir) = std::fs::File::open(folder) {
            let _ = dir.sync_all();
        }
    }
    #[cfg(not(unix))]
    {
        let _ = folder;
    }
}
