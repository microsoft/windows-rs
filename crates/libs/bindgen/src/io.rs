use std::io::BufRead;
use std::path::Path;

#[track_caller]
pub fn read_file_lines(path: impl AsRef<Path>) -> Vec<String> {
    let path = path.as_ref();
    let Ok(file) = std::fs::File::open(path) else {
        panic!("failed to open file `{}`", path.display())
    };

    let file = std::io::BufReader::new(file);
    let mut lines = vec![];

    for line in file.lines() {
        let Ok(line) = line else {
            panic!("failed to read file lines `{}`", path.display());
        };

        lines.push(line);
    }

    lines
}

#[track_caller]
pub fn write_to_file<P: AsRef<Path>, C: AsRef<[u8]>>(path: P, contents: C) -> bool {
    let path = path.as_ref();
    let contents = contents.as_ref();
    let existing = std::fs::read(path).ok();
    write_if_changed(path, existing.as_deref(), contents)
}

#[track_caller]
pub fn write_if_changed(path: &Path, existing: Option<&[u8]>, contents: &[u8]) -> bool {
    if existing
        .is_some_and(|existing| existing == contents || lf_bytes(existing).eq(lf_bytes(contents)))
    {
        return false;
    }

    if let Some(parent) = path.parent() {
        assert!(
            std::fs::create_dir_all(parent).is_ok(),
            "failed to create directory `{}`",
            path.display()
        );
    }

    assert!(
        std::fs::write(path, contents).is_ok(),
        "failed to write file `{}`",
        path.display()
    );
    true
}

pub fn normalize_line_endings(contents: &str) -> String {
    String::from_utf8(lf_bytes(contents.as_bytes()).collect()).unwrap()
}

fn lf_bytes(bytes: &[u8]) -> impl Iterator<Item = u8> {
    bytes.iter().enumerate().filter_map(|(index, &byte)| {
        (byte != b'\r' || bytes.get(index + 1) != Some(&b'\n')).then_some(byte)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_file_is_not_rewritten() {
        let path = std::env::temp_dir().join(format!(
            "windows-bindgen-write-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        assert!(write_to_file(&path, b"one"));
        assert!(!write_to_file(&path, b"one"));
        assert!(write_to_file(&path, b"two"));
        assert_eq!(std::fs::read(&path).unwrap(), b"two");

        std::fs::remove_file(&path).unwrap();
        assert!(write_to_file(&path, b""));
        assert!(!write_to_file(&path, b""));
        std::fs::write(&path, [0xff]).unwrap();
        assert!(write_to_file(&path, b""));
        assert!(std::fs::read(&path).unwrap().is_empty());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn line_endings_preserve_other_differences() {
        let path = std::env::temp_dir().join(format!(
            "windows-bindgen-line-endings-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        for (existing, generated, changed) in [
            ("one\r\ntwo\r\n", "one\ntwo\n", false),
            ("one\ntwo\n", "one\r\ntwo\r\n", false),
            ("one\r\ntwo\n", "one\ntwo\r\n", false),
            ("one\rtwo\n", "one\ntwo\n", true),
            ("one\r", "one", true),
            ("one\n", "one", true),
            ("one", "one\n", true),
            ("one\n\n", "one\n", true),
            ("one \r\n", "one\n", true),
            ("one\r\r\n", "one\n", true),
        ] {
            assert_eq!(
                normalize_line_endings(existing) == normalize_line_endings(generated),
                !changed,
                "{existing:?} -> {generated:?}"
            );
            std::fs::write(&path, existing).unwrap();
            assert_eq!(
                write_to_file(&path, generated),
                changed,
                "{existing:?} -> {generated:?}"
            );
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                if changed { generated } else { existing }
            );
        }
        std::fs::remove_file(&path).unwrap();
    }
}
