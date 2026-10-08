//! A `tempfile` stand-in with the two things the CLI's tests use: `tempdir()`
//! and `TempDir::path()`, plus the removal on drop.
//!
//! Compiled as a crate named `tempfile` and linked with `--extern tempfile=...`,
//! so `crates/linda-cli/src/tests.rs` and `dev.rs` compile unchanged where
//! crates.io is unreachable. The real crate hands out unpredictable names and
//! cleans up with more care; here uniqueness comes from process id plus a
//! counter, which is enough for one test binary and keeps the harness honest
//! about what it replaces.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// A directory that removes itself when it goes out of scope.
#[derive(Debug)]
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    /// The directory's location.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // A test that failed mid-write should not turn cleanup into a second
        // failure: the directory is best-effort removed, like the real crate.
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Creates a fresh directory under the system temporary directory.
pub fn tempdir() -> io::Result<TempDir> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir();
    for _ in 0..64 {
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = root.join(format!("linda-tempfile-{}-{unique}", std::process::id()));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(TempDir { path }),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no unique temporary directory name was free",
    ))
}

/// Creates a fresh directory inside `directory`.
pub fn tempdir_in(directory: impl AsRef<Path>) -> io::Result<TempDir> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    let path = directory
        .as_ref()
        .join(format!("linda-tempfile-{}-{unique}", std::process::id()));
    fs::create_dir(&path)?;
    Ok(TempDir { path })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    #[test]
    fn the_directory_exists_and_disappears_with_the_handle() {
        let directory = tempdir().expect("temporary directory");
        let path = directory.path().to_path_buf();
        assert!(path.is_dir());
        fs::write(path.join("file.txt"), b"contents").expect("write");
        drop(directory);
        assert!(!path.exists(), "the directory removes itself");
    }

    #[test]
    fn two_directories_never_collide() {
        let first = tempdir().expect("first");
        let second = tempdir().expect("second");
        assert_ne!(first.path(), second.path());
        let mut file = fs::File::create(first.path().join("only-in-first")).expect("create");
        file.write_all(b"x").expect("write");
    }
}
