//! Reading and writing a document's file.
//!
//! A save writes a temporary file beside the target, flushes it, and renames it over the target.
//! It first compares the [`Stamp`] (length and modified time) from the last read or write, so a
//! change, creation, or deletion by another program asks before overwriting. Changes are noticed
//! only at save, and the rename does not keep the target's ACLs, hard links, or alternate
//! streams.

use super::text::{Decoded, decode};
use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::time::SystemTime;

/// What a file looked like when it was read or last written, to notice changes by other
/// programs before saving over them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    len: u64,
    modified: SystemTime,
}

impl Stamp {
    fn of(metadata: &std::fs::Metadata) -> std::io::Result<Self> {
        Ok(Self {
            len: metadata.len(),
            modified: metadata.modified()?,
        })
    }
}

/// What a save expects to find at the path before replacing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expect {
    /// The file as it was read or last written.
    Unchanged(Stamp),
    /// No file: the document was opened from a path that did not exist yet.
    Missing,
    /// Anything, because the user chose to replace it.
    Any,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadError {
    NotFound,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteError {
    /// Another program changed, created, or deleted the file; the reason completes "The file ...".
    Changed(&'static str),
    Failed(String),
}

pub fn read(path: &Path) -> Result<(Decoded, Stamp), ReadError> {
    let failed = |error: std::io::Error| match error.kind() {
        ErrorKind::NotFound => ReadError::NotFound,
        _ => ReadError::Failed(error.to_string()),
    };
    let mut file = File::open(path).map_err(failed)?;
    let stamp = Stamp::of(&file.metadata().map_err(failed)?).map_err(failed)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(failed)?;
    Ok((decode(&bytes).map_err(ReadError::Failed)?, stamp))
}

/// Replaces the file at `path` with `bytes` if it is as `expect` says, returning its new stamp.
///
/// The bytes are written and flushed to a temporary file beside it, which then replaces the file,
/// so a failure leaves the old file whole. A change between the check and the replacement is not
/// noticed, and the new file does not keep the old one's permissions, hard links, or streams.
pub fn write(path: &Path, bytes: &[u8], expect: Expect) -> Result<Stamp, WriteError> {
    let failed = |error: std::io::Error| WriteError::Failed(error.to_string());
    let current = match std::fs::metadata(path) {
        Ok(metadata) => Some(Stamp::of(&metadata).map_err(failed)?),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(failed(error)),
    };
    match (expect, current) {
        (Expect::Unchanged(_), None) => return Err(WriteError::Changed("was deleted")),
        (Expect::Unchanged(stamp), Some(current)) if stamp != current => {
            return Err(WriteError::Changed("was changed by another program"));
        }
        (Expect::Missing, Some(_)) => {
            return Err(WriteError::Changed("was created by another program"));
        }
        _ => {}
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = path.with_file_name(format!("{name}.{}.tmp", std::process::id()));
    // A file already at the temporary path belongs to someone else, so only a temporary this
    // save created is removed when the save fails.
    let mut file = File::create_new(&temp).map_err(failed)?;
    let result = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| {
            drop(file);
            std::fs::rename(&temp, path)
        });
    if let Err(error) = result {
        _ = std::fs::remove_file(&temp);
        return Err(failed(error));
    }
    std::fs::metadata(path)
        .and_then(|metadata| Stamp::of(&metadata))
        .map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("editor-{name}-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn entries(folder: &Path) -> usize {
        std::fs::read_dir(folder).unwrap().count()
    }

    #[test]
    fn saves_refuse_to_replace_changes_by_other_programs() {
        let folder = folder("stamp");
        let path = folder.join("a.txt");

        let stamp = write(&path, b"one", Expect::Missing).unwrap();
        assert_eq!(
            write(&path, b"two", Expect::Missing),
            Err(WriteError::Changed("was created by another program"))
        );
        let (decoded, read_stamp) = read(&path).unwrap();
        assert_eq!(decoded.text, "one");
        assert_eq!(read_stamp, stamp);

        let stamp = write(&path, b"two", Expect::Unchanged(stamp)).unwrap();
        std::fs::write(&path, b"other").unwrap();
        assert_eq!(
            write(&path, b"three", Expect::Unchanged(stamp)),
            Err(WriteError::Changed("was changed by another program"))
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"other");
        write(&path, b"three", Expect::Any).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"three");

        let stamp = read(&path).unwrap().1;
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            write(&path, b"four", Expect::Unchanged(stamp)),
            Err(WriteError::Changed("was deleted"))
        );
        assert_eq!(entries(&folder), 0);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_failed_write_keeps_the_old_file_and_leaves_no_temporary() {
        let folder = folder("failed");
        assert!(matches!(
            write(&folder.join("missing").join("a.txt"), b"x", Expect::Any),
            Err(WriteError::Failed(_))
        ));
        // A directory cannot be replaced by a file.
        let path = folder.join("dir");
        std::fs::create_dir(&path).unwrap();
        assert!(matches!(
            write(&path, b"x", Expect::Any),
            Err(WriteError::Failed(_))
        ));
        assert!(path.is_dir());
        assert_eq!(entries(&folder), 1);

        assert_eq!(read(&folder.join("none.txt")), Err(ReadError::NotFound));
        assert!(matches!(read(&path), Err(ReadError::Failed(_))));

        // A file another program left at the temporary path stays, as does the target.
        let path = folder.join("taken.txt");
        std::fs::write(&path, b"old").unwrap();
        let temp = folder.join(format!("taken.txt.{}.tmp", std::process::id()));
        std::fs::write(&temp, b"theirs").unwrap();
        assert!(matches!(
            write(&path, b"new", Expect::Any),
            Err(WriteError::Failed(_))
        ));
        assert_eq!(std::fs::read(&temp).unwrap(), b"theirs");
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        std::fs::write(folder.join("bin"), b"\0").unwrap();
        assert!(
            matches!(read(&folder.join("bin")), Err(ReadError::Failed(e)) if e.contains("NUL"))
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
