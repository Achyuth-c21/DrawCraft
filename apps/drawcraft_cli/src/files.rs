//! Canonical paths and short-lived OS locks for cooperating CLI writers.
use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
};

/// Resolve the parent directory without following the destination's final entry.
/// A new file or export must not follow or silently destroy an existing shortcut.
pub fn destination(path: &Path) -> Result<PathBuf, String> {
    let name = path.file_name().ok_or("Choose a file name")?;
    // A bare filename lives in the current directory; aliases resolve to one directory.
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // Keep the final filename untouched so symlink_metadata can identify a shortcut.
    Ok(parent.canonicalize().map_err(|e| e.to_string())?.join(name))
}

/// Follow a valid drawing shortcut to its actual file before opening or replacing it.
/// Reject other target types, including named pipes, instead of blocking or replacing them.
pub fn existing_drawing(path: &Path) -> Result<PathBuf, String> {
    // Resolve the existing target first, ensuring aliases share one writer lock.
    let target = path.canonicalize().map_err(|e| e.to_string())?;
    // Reject unexpected extensions and special file types before opening a drawing.
    if target.extension().is_none_or(|e| e != "drawcraft")
        || !target.metadata().map_err(|e| e.to_string())?.is_file()
    {
        return Err("Choose an existing regular .drawcraft drawing".into());
    }
    Ok(target)
}

/// Fail fast instead of waiting indefinitely for an interactive batch reading stdin.
/// Lock a stable sibling entry, not the drawing inode that atomic replacement changes.
/// Empty lock files persist under a hidden directory; the OS releases the lock on process exit.
pub fn lock_drawing(path: &Path) -> Result<File, String> {
    let parent = path.parent().ok_or("Drawing has no parent")?;
    let name = path.file_name().ok_or("Drawing has no name")?;
    // A stable separate inode is necessary because atomic save replaces the drawing inode.
    let directory = parent.join(".drawcraft-locks");
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let lock_path = directory.join(name);
    // Inspect an existing entry before opening it: write-opening a FIFO would block
    // before try_lock could enforce the fail-fast contract. Do not follow lock aliases.
    match fs::symlink_metadata(&lock_path) {
        Ok(info) if !info.is_file() => return Err("Drawing lock is not a regular file".into()),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    // Reuse the empty lock entry across processes; never truncate or remove it while locked.
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)
        .map_err(|e| e.to_string())?;
    // Verify the opened entry too rather than locking a different file type.
    if !lock.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Drawing lock is not a regular file".into());
    }
    // Fail promptly on contention, including an interactive batch waiting for stdin.
    lock.try_lock().map_err(|e| {
        format!("Cannot acquire drawing write lock; another CLI may be editing it: {e}")
    })?;
    // Ownership of this handle keeps the OS lock alive until save, error, or process exit.
    Ok(lock)
}

/// Check directory entries without following symlinks (even broken shortcuts exist).
/// Forced output only replaces regular files; existing-drawing edits resolve their target instead.
pub fn check_destination(path: &Path, force: bool) -> Result<(), String> {
    // Unlike try_exists, metadata without following links recognizes dangling symbolic links.
    match fs::symlink_metadata(path) {
        // Without force, even an empty file or broken link is an existing destination.
        Ok(_) if !force => {
            Err("Destination already exists; use --force to replace a regular file".into())
        }
        // Force permits replacing regular files only, never a shortcut or directory.
        Ok(info) if !info.is_file() => {
            Err("Destination is not a regular file; choose another path".into())
        }
        Ok(_) => Ok(()),
        // A missing entry is safe to attempt creating; other errors do not mean absence.
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}
