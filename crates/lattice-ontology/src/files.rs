//! The file operations that the commands share: the check for links, and the atomic write.

use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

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
    // On Linux and macOS a folder always has several names, one for each folder in it.
    if !metadata.is_dir() && link_count(file).is_some_and(|names| names > 1) {
        return Some(format!(
            "{name} has more than one name (a hard link), so lattice will not replace it."
        ));
    }
    None
}

/// Creates one directory, or accepts an existing real directory without following a link.
pub(crate) fn ensure_real_directory(path: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => Ok(()),
        Ok(_) => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "expected a real directory",
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            match std::fs::create_dir(path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    match std::fs::symlink_metadata(path) {
                        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {
                            Ok(())
                        }
                        Ok(_) => Err(std::io::Error::new(
                            std::io::ErrorKind::InvalidInput,
                            "expected a real directory",
                        )),
                        Err(error) => Err(error),
                    }
                }
                Err(error) => Err(error),
            }
        }
        Err(error) => Err(error),
    }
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

/// Replaces an existing regular file through a new temporary file in the same folder, then
/// renames it over the old one, so that an interrupted write leaves the old file in place. The
/// temporary file must not exist yet, so a link planted at its name is never followed. Existing
/// mode and ownership are kept; Windows also keeps the owner, group, and DACL. A read-only file
/// is refused with `PermissionDenied`. Data is flushed before the rename.
pub fn write_file_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "refusing to replace a symbolic link",
        ));
    }
    if !metadata.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "refusing to replace a non-file",
        ));
    }
    write_file_atomic_bytes(path, text.as_bytes())
}

/// Replaces a regular file atomically, or creates it if it does not exist. Existing mode and
/// ownership are preserved; Windows also preserves owner, group, and DACL. A read-only file is
/// refused with `PermissionDenied`. Callers that replace user data must reject links before
/// calling this function.
pub(crate) fn write_file_atomic_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(problem) = link_problem(path) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            problem,
        ));
    }
    let original = match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "refusing to replace a symbolic link",
            ));
        }
        Ok(metadata) if !metadata.is_file() => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "refusing to replace a non-file",
            ));
        }
        Ok(metadata) => {
            let permissions = metadata.permissions();
            if permissions.readonly() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "refusing to replace a read-only file",
                ));
            }
            Some((permissions, capture_file_security(path)?))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let (permissions, security) = original
        .map(|(permissions, security)| (Some(permissions), Some(security)))
        .unwrap_or((None, None));
    write_atomic_bytes(path, bytes, permissions, security)
}

/// Replaces several files as one staged operation. Every target is checked before any write, then
/// each file is replaced atomically; if a later write fails, the files already written are restored
/// to their prior bytes (or removed when they did not exist). Callers need distinct paths.
pub(crate) fn write_files_atomic(files: &[(&Path, &[u8])]) -> std::io::Result<()> {
    let mut originals = Vec::with_capacity(files.len());
    for &(path, _) in files {
        if let Some(problem) = link_problem(path) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                problem,
            ));
        }
        match std::fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "refusing to replace a symbolic link",
                ));
            }
            Ok(metadata) if !metadata.is_file() => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "refusing to replace a non-file",
                ));
            }
            Ok(metadata) if metadata.permissions().readonly() => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "refusing to replace a read-only file",
                ));
            }
            Ok(_) => originals.push(Some(std::fs::read(path)?)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => originals.push(None),
            Err(error) => return Err(error),
        }
    }
    for (index, &(path, bytes)) in files.iter().enumerate() {
        if let Err(error) = write_file_atomic_bytes(path, bytes) {
            for done in 0..index {
                let done_path = files[done].0;
                match &originals[done] {
                    Some(original) => {
                        let _ = write_file_atomic_bytes(done_path, original);
                    }
                    None => {
                        let _ = std::fs::remove_file(done_path);
                    }
                }
            }
            return Err(error);
        }
    }
    Ok(())
}

fn write_atomic_bytes(
    path: &Path,
    bytes: &[u8],
    permissions: Option<std::fs::Permissions>,
    security: Option<ExistingFileSecurity>,
) -> std::io::Result<()> {
    let folder = match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let sequence = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
    let temp = folder.join(format!(
        ".lattice-{}-{nanos}-{sequence}.tmp",
        std::process::id()
    ));
    // On Unix the temporary file has the old mode from the moment it exists. The old owner and,
    // on Windows, the old owner, group, and DACL are applied before writing any replacement data.
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        if let Some(permissions) = &permissions {
            options.mode(permissions.mode() & 0o7777);
        }
    }
    let file = options.open(&temp)?;
    if let Some(security) = &security {
        if let Err(error) = apply_file_security(&temp, security) {
            drop(file);
            let _ = std::fs::remove_file(&temp);
            return Err(error);
        }
    }
    let written = write_and_flush(file, bytes)
        .and_then(|()| match permissions {
            Some(permissions) => std::fs::set_permissions(&temp, permissions),
            None => Ok(()),
        })
        .and_then(|()| std::fs::rename(&temp, path));
    if let Err(error) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(error);
    }
    sync_folder(folder);
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
struct ExistingFileSecurity {
    #[cfg(unix)]
    uid: u32,
    #[cfg(unix)]
    gid: u32,
    #[cfg(windows)]
    descriptor: Vec<u8>,
}

fn capture_file_security(path: &Path) -> std::io::Result<ExistingFileSecurity> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let metadata = std::fs::symlink_metadata(path)?;
        Ok(ExistingFileSecurity {
            uid: metadata.uid(),
            gid: metadata.gid(),
        })
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Security::{
            GetFileSecurityW, DACL_SECURITY_INFORMATION, GROUP_SECURITY_INFORMATION,
            OWNER_SECURITY_INFORMATION,
        };
        let path = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        let information =
            OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
        let mut needed = 0u32;
        // SAFETY: The null buffer and zero length request the required descriptor size.
        let found = unsafe {
            GetFileSecurityW(
                path.as_ptr(),
                information,
                std::ptr::null_mut(),
                0,
                &mut needed,
            )
        };
        if found == 0 && needed == 0 {
            return Err(std::io::Error::last_os_error());
        }
        if needed == 0 {
            return Err(std::io::Error::other(
                "Windows returned an empty security descriptor",
            ));
        }
        let mut descriptor = vec![0u8; needed as usize];
        // SAFETY: The descriptor buffer is writable and has the size requested by Windows.
        let found = unsafe {
            GetFileSecurityW(
                path.as_ptr(),
                information,
                descriptor.as_mut_ptr().cast(),
                descriptor.len() as u32,
                &mut needed,
            )
        };
        if found == 0 {
            return Err(std::io::Error::last_os_error());
        }
        descriptor.truncate(needed as usize);
        Ok(ExistingFileSecurity { descriptor })
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        Ok(ExistingFileSecurity {})
    }
}

fn apply_file_security(path: &Path, security: &ExistingFileSecurity) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::chown;
        chown(path, Some(security.uid), Some(security.gid))?;
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Security::Authorization::{SetNamedSecurityInfoW, SE_FILE_OBJECT};
        use windows_sys::Win32::Security::{
            GetSecurityDescriptorControl, GetSecurityDescriptorDacl, GetSecurityDescriptorGroup,
            GetSecurityDescriptorOwner, DACL_SECURITY_INFORMATION, GROUP_SECURITY_INFORMATION,
            OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, SE_DACL_PROTECTED,
            UNPROTECTED_DACL_SECURITY_INFORMATION,
        };
        let path = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        let descriptor = security.descriptor.as_ptr().cast_mut().cast();
        let mut owner = std::ptr::null_mut();
        let mut group = std::ptr::null_mut();
        let mut dacl = std::ptr::null_mut();
        let mut owner_defaulted = 0;
        let mut group_defaulted = 0;
        let mut dacl_present = 0;
        let mut dacl_defaulted = 0;
        let mut control = 0u16;
        let mut revision = 0u32;
        // SAFETY: The descriptor buffer was returned by GetFileSecurityW and remains alive for
        // these calls; output pointers reference fields owned by that buffer.
        let valid = unsafe {
            GetSecurityDescriptorOwner(descriptor, &mut owner, &mut owner_defaulted) != 0
                && GetSecurityDescriptorGroup(descriptor, &mut group, &mut group_defaulted) != 0
                && GetSecurityDescriptorDacl(
                    descriptor,
                    &mut dacl_present,
                    &mut dacl,
                    &mut dacl_defaulted,
                ) != 0
                && GetSecurityDescriptorControl(descriptor, &mut control, &mut revision) != 0
        };
        if !valid {
            return Err(std::io::Error::last_os_error());
        }
        let inheritance = if control & SE_DACL_PROTECTED != 0 {
            PROTECTED_DACL_SECURITY_INFORMATION
        } else {
            UNPROTECTED_DACL_SECURITY_INFORMATION
        };
        let information = OWNER_SECURITY_INFORMATION
            | GROUP_SECURITY_INFORMATION
            | DACL_SECURITY_INFORMATION
            | inheritance;
        // SAFETY: Owner, group, and DACL pointers refer to the live self-relative descriptor;
        // the DACL is copied before that descriptor is dropped. A null DACL preserves its
        // permissive access behavior as documented by SetNamedSecurityInfoW.
        let error = unsafe {
            SetNamedSecurityInfoW(
                path.as_ptr(),
                SE_FILE_OBJECT,
                information,
                owner,
                group,
                dacl,
                std::ptr::null_mut(),
            )
        };
        if error != 0 {
            return Err(std::io::Error::from_raw_os_error(error as i32));
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (path, security);
    }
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

#[cfg(all(test, windows))]
mod tests {
    use super::{capture_file_security, write_file_atomic_bytes};
    use std::process::Command;

    #[test]
    fn atomic_replacement_preserves_windows_owner_group_and_dacl() {
        let root = std::env::temp_dir().join(format!(
            "lattice-file-security-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("record.jsonl");
        std::fs::write(&path, "old data\n").unwrap();

        let acl = Command::new("icacls")
            .arg(&path)
            .args(["/grant", "*S-1-5-18:(F)"])
            .output()
            .expect("icacls is available on Windows");
        assert!(
            acl.status.success(),
            "{}",
            String::from_utf8_lossy(&acl.stderr)
        );
        let original_security = capture_file_security(&path).unwrap();

        write_file_atomic_bytes(&path, b"new data\n").unwrap();

        assert_eq!(capture_file_security(&path).unwrap(), original_security);
        assert_eq!(std::fs::read(&path).unwrap(), b"new data\n");
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(all(test, unix))]
mod unix_tests {
    use super::write_file_atomic_bytes;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    #[test]
    fn atomic_replacement_refuses_a_read_only_file() {
        let root = std::env::temp_dir().join(format!(
            "lattice-file-readonly-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("ontology.yaml");
        std::fs::write(&path, b"old data\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();

        let error = write_file_atomic_bytes(&path, b"new data\n").unwrap_err();

        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
        assert_eq!(std::fs::read(&path).unwrap(), b"old data\n");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn atomic_replacement_preserves_unix_owner_group_and_mode() {
        let root = std::env::temp_dir().join(format!(
            "lattice-file-mode-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("record.jsonl");
        std::fs::write(&path, "old data\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
        let before = std::fs::metadata(&path).unwrap();

        write_file_atomic_bytes(&path, b"new data\n").unwrap();

        let after = std::fs::metadata(&path).unwrap();
        assert_eq!(after.uid(), before.uid());
        assert_eq!(after.gid(), before.gid());
        assert_eq!(
            after.permissions().mode() & 0o7777,
            before.permissions().mode() & 0o7777
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"new data\n");
        std::fs::remove_dir_all(root).unwrap();
    }
}
