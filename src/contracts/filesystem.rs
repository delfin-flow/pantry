//! Filesystem contract: the single seam through which the application reads or writes
//! the host filesystem.

use std::io;
use std::path::{Path, PathBuf};

pub trait FileSystem: Send + Sync {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    fn read_to_string(&self, path: &Path) -> io::Result<String>;
    /// Read at most `max` bytes from the start of the file.
    fn read_head(&self, path: &Path, max: usize) -> io::Result<Vec<u8>>;
    /// Create or truncate `path` and write `content`.
    fn write(&self, path: &Path, content: &[u8]) -> io::Result<()>;
    /// Create `path` exclusively (`create_new`), write `content`, `sync_all`, then set
    /// the unix mode. Fails when the path already exists.
    fn write_new(&self, path: &Path, content: &[u8], mode: u32) -> io::Result<()>;
    fn create_dir_all(&self, path: &Path) -> io::Result<()>;
    fn copy(&self, from: &Path, to: &Path) -> io::Result<u64>;
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    fn set_mode(&self, path: &Path, mode: u32) -> io::Result<()>;
    fn read_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>>;
    fn exists(&self, path: &Path) -> bool;
    fn is_file(&self, path: &Path) -> bool;
    fn is_dir(&self, path: &Path) -> bool;
    fn is_executable(&self, path: &Path) -> bool;
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf>;
}
