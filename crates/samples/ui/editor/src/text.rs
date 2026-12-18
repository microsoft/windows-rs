//! Decoding a file's bytes into editable text and encoding it back in the same format.
//!
//! The text area inserts `\n` for Enter and pastes CRLF as `\n`, so text is edited with `\n`
//! breaks and saved with the file's own line ending; keeping CRLF in memory would mix endings.
//! A file is saved with its most common ending, so a consistent file saves byte for byte and a
//! mixed one is reported.

use windows_ui::Rope;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
}

impl Encoding {
    pub fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 with BOM",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Crlf,
    Lf,
    Cr,
}

impl Ending {
    pub fn name(self) -> &'static str {
        match self {
            Self::Crlf => "Windows (CRLF)",
            Self::Lf => "Unix (LF)",
            Self::Cr => "Macintosh (CR)",
        }
    }

    fn text(self) -> &'static str {
        match self {
            Self::Crlf => "\r\n",
            Self::Lf => "\n",
            Self::Cr => "\r",
        }
    }
}

/// How a document is written to its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub encoding: Encoding,
    pub ending: Ending,
}

impl Default for Format {
    fn default() -> Self {
        Self {
            encoding: Encoding::Utf8,
            ending: Ending::Crlf,
        }
    }
}

/// A file's text with `\n` breaks and the format to save it in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decoded {
    pub text: Rope,
    pub format: Format,
    /// The file mixed line endings; saving writes `format.ending` throughout.
    pub mixed: bool,
}

/// Decodes UTF-8, with or without a byte order mark, or UTF-16 with one. Anything else is
/// rejected rather than guessed, since saving a misread file would corrupt it: invalid UTF-8,
/// malformed UTF-16, and text with NUL characters, which is binary data or UTF-16 or UTF-32
/// without a byte order mark.
pub fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    let (encoding, text) = if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        (Encoding::Utf8Bom, utf8(rest)?)
    } else if let Some(rest) = bytes.strip_prefix(b"\xFF\xFE") {
        (Encoding::Utf16Le, utf16(rest, u16::from_le_bytes)?)
    } else if let Some(rest) = bytes.strip_prefix(b"\xFE\xFF") {
        (Encoding::Utf16Be, utf16(rest, u16::from_be_bytes)?)
    } else {
        (Encoding::Utf8, utf8(bytes)?)
    };
    if text.contains('\0') {
        return Err(
            "The file contains NUL characters. It may be binary, or text in an encoding \
                    without a byte order mark, which is not supported."
                .to_string(),
        );
    }
    let (ending, mixed) = ending(&text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    Ok(Decoded {
        text: text.into(),
        format: Format { encoding, ending },
        mixed,
    })
}

/// Encodes `text`, whose breaks are `\n`, in `format`.
pub fn encode(text: &Rope, format: Format) -> Vec<u8> {
    let utf8: fn(&mut Vec<u8>, &str) = |bytes, text| bytes.extend_from_slice(text.as_bytes());
    let (bom, push): (&[u8], fn(&mut Vec<u8>, &str)) = match format.encoding {
        Encoding::Utf8 => (b"", utf8),
        Encoding::Utf8Bom => (b"\xEF\xBB\xBF", utf8),
        Encoding::Utf16Le => (b"\xFF\xFE", |bytes, text| {
            bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        }),
        Encoding::Utf16Be => (b"\xFE\xFF", |bytes, text| {
            bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
        }),
    };
    let mut bytes = Vec::with_capacity(bom.len() + text.len());
    bytes.extend_from_slice(bom);
    // A break is one byte, so no piece of the text splits one.
    for chunk in text.chunks() {
        for (index, line) in chunk.split('\n').enumerate() {
            if index > 0 {
                push(&mut bytes, format.ending.text());
            }
            push(&mut bytes, line);
        }
    }
    bytes
}

fn utf8(bytes: &[u8]) -> Result<String, String> {
    String::from_utf8(bytes.to_vec()).map_err(|error| {
        format!(
            "The file is not valid UTF-8 (at byte {}). Other encodings are not supported.",
            error.utf8_error().valid_up_to()
        )
    })
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Result<String, String> {
    if !bytes.len().is_multiple_of(2) {
        return Err("The file is not valid UTF-16: it has an odd number of bytes.".to_string());
    }
    let units = bytes.as_chunks::<2>().0.iter().map(|&pair| unit(pair));
    char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .map_err(|_| "The file is not valid UTF-16: it has an unpaired surrogate.".to_string())
}

/// The most common line ending in `text`, preferring CRLF, then LF, on a tie or when there is
/// no break, and whether more than one kind appears.
fn ending(text: &str) -> (Ending, bool) {
    let bytes = text.as_bytes();
    let (mut crlf, mut lf, mut cr) = (0usize, 0usize, 0usize);
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\r' if bytes.get(index + 1) == Some(&b'\n') => {
                crlf += 1;
                index += 1;
            }
            b'\r' => cr += 1,
            b'\n' => lf += 1,
            _ => {}
        }
        index += 1;
    }
    let mixed = [crlf, lf, cr].iter().filter(|&&count| count > 0).count() > 1;
    let ending = if crlf >= lf && crlf >= cr {
        Ending::Crlf
    } else if lf >= cr {
        Ending::Lf
    } else {
        Ending::Cr
    };
    (ending, mixed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(bytes: &[u8], encoding: Encoding, ending: Ending) -> Rope {
        let decoded = decode(bytes).unwrap();
        assert_eq!(decoded.format, Format { encoding, ending });
        assert!(!decoded.mixed);
        assert_eq!(encode(&decoded.text, decoded.format), bytes);
        decoded.text
    }

    #[test]
    fn consistent_files_save_byte_for_byte() {
        let text = round_trip(b"one\r\ntwo\r\n", Encoding::Utf8, Ending::Crlf);
        assert_eq!(text, "one\ntwo\n");
        round_trip(b"one\ntwo", Encoding::Utf8, Ending::Lf);
        round_trip(b"one\rtwo\r", Encoding::Utf8, Ending::Cr);
        round_trip(
            b"\xEF\xBB\xBFcaf\xC3\xA9\r\n",
            Encoding::Utf8Bom,
            Ending::Crlf,
        );
        round_trip(b"", Encoding::Utf8, Ending::Crlf);
        round_trip(b"\xEF\xBB\xBF", Encoding::Utf8Bom, Ending::Crlf);

        let text = "\u{1F600} a\nb";
        for (encoding, unit) in [
            (Encoding::Utf16Le, u16::to_le_bytes as fn(u16) -> [u8; 2]),
            (Encoding::Utf16Be, u16::to_be_bytes),
        ] {
            let bom = unit(0xFEFF);
            let bytes: Vec<u8> = bom
                .into_iter()
                .chain(text.encode_utf16().flat_map(unit))
                .collect();
            assert_eq!(round_trip(&bytes, encoding, Ending::Lf), text);
        }
    }

    #[test]
    fn large_files_save_byte_for_byte() {
        // Long enough that the text spans many rope pieces, with breaks and wide characters at
        // their edges.
        let line = "caf\u{E9} \u{1F600} line\r\n";
        let crlf = line.repeat(2000);
        let text = round_trip(crlf.as_bytes(), Encoding::Utf8, Ending::Crlf);
        assert_eq!(text, crlf.replace("\r\n", "\n"));
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(crlf.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        round_trip(&utf16, Encoding::Utf16Le, Ending::Crlf);
    }

    #[test]
    fn mixed_endings_take_the_most_common_one() {
        let decoded = decode(b"a\nb\r\nc\nd").unwrap();
        assert_eq!(decoded.text, "a\nb\nc\nd");
        assert_eq!(decoded.format.ending, Ending::Lf);
        assert!(decoded.mixed);
        assert_eq!(encode(&decoded.text, decoded.format), b"a\nb\nc\nd");

        let decoded = decode(b"a\rb\rc\r\n").unwrap();
        assert_eq!((decoded.format.ending, decoded.mixed), (Ending::Cr, true));
        assert_eq!(decoded.text, "a\nb\nc\n");
        // A tie prefers CRLF.
        let decoded = decode(b"a\r\nb\nc").unwrap();
        assert_eq!((decoded.format.ending, decoded.mixed), (Ending::Crlf, true));
    }

    #[test]
    fn unsupported_data_is_rejected() {
        assert!(decode(b"caf\xE9").unwrap_err().contains("byte 3"));
        assert!(decode(b"\xEF\xBB\xBF\xFF").is_err());
        assert!(decode(b"\xFF\xFEa").unwrap_err().contains("odd"));
        assert!(
            decode(b"\xFF\xFE\x00\xD8a\x00")
                .unwrap_err()
                .contains("surrogate")
        );
        assert!(
            decode(b"\xFE\xFF\xDC\x00")
                .unwrap_err()
                .contains("surrogate")
        );
        // UTF-16 without a byte order mark, UTF-32 with one, and binary data.
        assert!(decode(b"a\x00b\x00").unwrap_err().contains("NUL"));
        assert!(
            decode(b"\xFF\xFE\x00\x00a\x00\x00\x00")
                .unwrap_err()
                .contains("NUL")
        );
        assert!(decode(b"\x7FELF\x02\x01\x00").unwrap_err().contains("NUL"));
    }
}
