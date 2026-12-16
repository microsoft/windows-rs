use super::*;
use core::ops::Deref;

/// An ([HSTRING](https://docs.microsoft.com/en-us/windows/win32/winrt/hstring))
/// is a reference-counted and immutable UTF-16 string type.
#[repr(transparent)]
pub struct HSTRING(pub(crate) *mut HStringHeader);

impl HSTRING {
    /// Creates an empty `HSTRING` without allocating.
    pub const fn new() -> Self {
        Self(core::ptr::null_mut())
    }

    /// Creates an `HSTRING` from UTF-16 code units.
    pub fn from_wide(value: &[u16]) -> Self {
        let ptr = HStringHeader::alloc(value.len().try_into().unwrap());

        if !ptr.is_null() {
            unsafe {
                core::ptr::copy_nonoverlapping(value.as_ptr(), (*ptr).data, value.len());
                (*ptr).data.add(value.len()).write(0);
            }
        }

        Self(ptr)
    }

    /// Returns a pointer to the UTF-16 buffer, including its trailing null terminator.
    ///
    /// The pointer remains valid while this string is alive, including for an empty string.
    pub fn as_ptr(&self) -> *const u16 {
        if let Some(header) = self.as_header() {
            header.data
        } else {
            const EMPTY: [u16; 1] = [0];
            EMPTY.as_ptr()
        }
    }

    /// Converts the string to a lossy UTF-8 `String`.
    pub fn to_string_lossy(&self) -> String {
        self.to_ascii_string()
            .unwrap_or_else(|| String::from_utf16_lossy(self))
    }

    /// Converts the string to an `OsString`.
    #[cfg(all(feature = "std", windows))]
    pub fn to_os_string(&self) -> std::ffi::OsString {
        match self.to_ascii_string() {
            Some(value) => value.into(),
            None => std::os::windows::ffi::OsStringExt::from_wide(self),
        }
    }

    /// Returns a display adapter for the string.
    pub fn display(&self) -> impl core::fmt::Display + '_ {
        Decode(move || core::char::decode_utf16(self.iter().copied()))
    }

    /// Creates an `HSTRING` from bytes encoded as UTF-8 or WTF-8. ASCII bytes are widened directly
    /// and the remainder is encoded with `encode`.
    ///
    /// # Safety
    /// `encode` must yield no more code units than `bytes.len() - ascii`, where `ascii` is the
    /// length of the ASCII prefix it receives.
    unsafe fn from_bytes<I: Iterator<Item = u16>>(
        bytes: &[u8],
        encode: impl FnOnce(usize) -> I,
    ) -> Self {
        let ptr = HStringHeader::alloc(bytes.len().try_into().unwrap());

        if ptr.is_null() {
            return Self(ptr);
        }

        unsafe {
            let data = (*ptr).data;
            let ascii = ascii_len(bytes);

            for (index, byte) in bytes[..ascii].iter().enumerate() {
                data.add(index).write(*byte as u16);
            }

            let mut len = ascii;

            for wide in encode(ascii) {
                debug_assert!(len < bytes.len());
                data.add(len).write(wide);
                len += 1;
            }

            (*ptr).len = len as u32;
            data.add(len).write(0);
        }

        Self(ptr)
    }

    fn as_header(&self) -> Option<&HStringHeader> {
        unsafe { self.0.as_ref() }
    }

    /// Compares with bytes encoded as UTF-8 or WTF-8, where `encode` yields the UTF-16 encoding
    /// of the bytes following the ASCII prefix it receives.
    fn eq_bytes<I: Iterator<Item = u16>>(
        &self,
        bytes: &[u8],
        encode: impl FnOnce(usize) -> I,
    ) -> bool {
        // Each UTF-16 code unit takes one to three UTF-8 or WTF-8 bytes.
        if self.len() > bytes.len() || bytes.len() > self.len() * 3 {
            return false;
        }

        let ascii = ascii_len(bytes);

        let Some((head, tail)) = self.split_at_checked(ascii) else {
            return false;
        };

        // A non-short-circuiting comparison vectorizes.
        head.iter()
            .zip(&bytes[..ascii])
            .fold(true, |eq, (wide, byte)| eq & (*wide == *byte as u16))
            && tail.iter().copied().eq(encode(ascii))
    }

    /// Converts to a `String` if every code unit is ASCII.
    fn to_ascii_string(&self) -> Option<String> {
        if self.iter().fold(0, |bits, wide| bits | wide) >= 0x80 {
            return None;
        }

        let bytes = self.iter().map(|wide| *wide as u8).collect();
        Some(unsafe { String::from_utf8_unchecked(bytes) })
    }
}

impl Deref for HSTRING {
    type Target = [u16];

    fn deref(&self) -> &[u16] {
        if let Some(header) = self.as_header() {
            unsafe { core::slice::from_raw_parts(header.data, header.len as usize) }
        } else {
            const EMPTY: [u16; 1] = [0];
            &EMPTY[..0]
        }
    }
}

impl Default for HSTRING {
    fn default() -> Self {
        Self::new()
    }
}

impl Clone for HSTRING {
    fn clone(&self) -> Self {
        unsafe { Self(HStringHeader::duplicate(self.0)) }
    }
}

impl Drop for HSTRING {
    fn drop(&mut self) {
        if let Some(header) = self.as_header() {
            // Fast-pass strings are borrowed and not reference-counted.
            unsafe {
                if header.flags & HSTRING_REFERENCE_FLAG == 0 && header.count.release() == 0 {
                    HStringHeader::free(self.0);
                }
            }
        }
    }
}

unsafe impl Send for HSTRING {}
unsafe impl Sync for HSTRING {}

impl core::fmt::Debug for HSTRING {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "{}", self.display())
    }
}

impl From<&str> for HSTRING {
    fn from(value: &str) -> Self {
        // The ASCII prefix ends on a character boundary and each UTF-8 sequence encodes to no
        // more UTF-16 code units than it has bytes.
        unsafe { Self::from_bytes(value.as_bytes(), |ascii| value[ascii..].encode_utf16()) }
    }
}

impl From<String> for HSTRING {
    fn from(value: String) -> Self {
        value.as_str().into()
    }
}

impl From<&String> for HSTRING {
    fn from(value: &String) -> Self {
        value.as_str().into()
    }
}

#[cfg(all(feature = "std", windows))]
impl From<&std::path::Path> for HSTRING {
    fn from(value: &std::path::Path) -> Self {
        value.as_os_str().into()
    }
}

#[cfg(all(feature = "std", windows))]
impl From<&std::ffi::OsStr> for HSTRING {
    fn from(value: &std::ffi::OsStr) -> Self {
        // WTF-8 encodes each code point in at least as many bytes as UTF-16 code units.
        unsafe {
            Self::from_bytes(value.as_encoded_bytes(), |ascii| {
                std::os::windows::ffi::OsStrExt::encode_wide(os_str_tail(value, ascii))
            })
        }
    }
}

#[cfg(all(feature = "std", windows))]
impl From<std::ffi::OsString> for HSTRING {
    fn from(value: std::ffi::OsString) -> Self {
        value.as_os_str().into()
    }
}

#[cfg(all(feature = "std", windows))]
impl From<&std::ffi::OsString> for HSTRING {
    fn from(value: &std::ffi::OsString) -> Self {
        value.as_os_str().into()
    }
}

impl Eq for HSTRING {}

impl Ord for HSTRING {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.deref().cmp(other)
    }
}

impl core::hash::Hash for HSTRING {
    fn hash<H: core::hash::Hasher>(&self, hasher: &mut H) {
        self.deref().hash(hasher);
    }
}

impl PartialOrd for HSTRING {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for HSTRING {
    fn eq(&self, other: &Self) -> bool {
        self.deref() == other.deref()
    }
}

impl PartialEq<String> for HSTRING {
    fn eq(&self, other: &String) -> bool {
        *self == **other
    }
}

impl PartialEq<String> for &HSTRING {
    fn eq(&self, other: &String) -> bool {
        **self == **other
    }
}

impl PartialEq<&String> for HSTRING {
    fn eq(&self, other: &&String) -> bool {
        *self == ***other
    }
}

impl PartialEq<str> for HSTRING {
    fn eq(&self, other: &str) -> bool {
        self.eq_bytes(other.as_bytes(), |ascii| other[ascii..].encode_utf16())
    }
}

impl PartialEq<str> for &HSTRING {
    fn eq(&self, other: &str) -> bool {
        **self == *other
    }
}

impl PartialEq<&str> for HSTRING {
    fn eq(&self, other: &&str) -> bool {
        *self == **other
    }
}

impl PartialEq<HSTRING> for str {
    fn eq(&self, other: &HSTRING) -> bool {
        *other == *self
    }
}

impl PartialEq<HSTRING> for &str {
    fn eq(&self, other: &HSTRING) -> bool {
        *other == **self
    }
}

impl PartialEq<&HSTRING> for str {
    fn eq(&self, other: &&HSTRING) -> bool {
        **other == *self
    }
}

impl PartialEq<HSTRING> for String {
    fn eq(&self, other: &HSTRING) -> bool {
        *other == **self
    }
}

impl PartialEq<HSTRING> for &String {
    fn eq(&self, other: &HSTRING) -> bool {
        *other == ***self
    }
}

impl PartialEq<&HSTRING> for String {
    fn eq(&self, other: &&HSTRING) -> bool {
        **other == **self
    }
}

#[cfg(all(feature = "std", windows))]
impl PartialEq<std::ffi::OsString> for HSTRING {
    fn eq(&self, other: &std::ffi::OsString) -> bool {
        *self == **other
    }
}

#[cfg(all(feature = "std", windows))]
impl PartialEq<std::ffi::OsString> for &HSTRING {
    fn eq(&self, other: &std::ffi::OsString) -> bool {
        **self == **other
    }
}

#[cfg(all(feature = "std", windows))]
impl PartialEq<&std::ffi::OsString> for HSTRING {
    fn eq(&self, other: &&std::ffi::OsString) -> bool {
        *self == ***other
    }
}

#[cfg(all(feature = "std", windows))]
impl PartialEq<std::ffi::OsStr> for HSTRING {
    fn eq(&self, other: &std::ffi::OsStr) -> bool {
        self.eq_bytes(other.as_encoded_bytes(), |ascii| {
            std::os::windows::ffi::OsStrExt::encode_wide(os_str_tail(other, ascii))
        })
    }
}

#[cfg(all(feature = "std", windows))]
impl PartialEq<std::ffi::OsStr> for &HSTRING {
    fn eq(&self, other: &std::ffi::OsStr) -> bool {
        **self == *other
    }
}

#[cfg(all(feature = "std", windows))]
impl PartialEq<&std::ffi::OsStr> for HSTRING {
    fn eq(&self, other: &&std::ffi::OsStr) -> bool {
        *self == **other
    }
}

#[cfg(all(feature = "std", windows))]
impl PartialEq<HSTRING> for std::ffi::OsStr {
    fn eq(&self, other: &HSTRING) -> bool {
        *other == *self
    }
}

#[cfg(all(feature = "std", windows))]
impl PartialEq<HSTRING> for &std::ffi::OsStr {
    fn eq(&self, other: &HSTRING) -> bool {
        *other == **self
    }
}

#[cfg(all(feature = "std", windows))]
impl PartialEq<&HSTRING> for std::ffi::OsStr {
    fn eq(&self, other: &&HSTRING) -> bool {
        **other == *self
    }
}

#[cfg(all(feature = "std", windows))]
impl PartialEq<HSTRING> for std::ffi::OsString {
    fn eq(&self, other: &HSTRING) -> bool {
        *other == **self
    }
}

#[cfg(all(feature = "std", windows))]
impl PartialEq<HSTRING> for &std::ffi::OsString {
    fn eq(&self, other: &HSTRING) -> bool {
        *other == ***self
    }
}

#[cfg(all(feature = "std", windows))]
impl PartialEq<&HSTRING> for std::ffi::OsString {
    fn eq(&self, other: &&HSTRING) -> bool {
        **other == **self
    }
}

impl TryFrom<&HSTRING> for String {
    type Error = alloc::string::FromUtf16Error;

    fn try_from(hstring: &HSTRING) -> Result<Self, Self::Error> {
        match hstring.to_ascii_string() {
            Some(value) => Ok(value),
            None => Self::from_utf16(hstring),
        }
    }
}

impl TryFrom<HSTRING> for String {
    type Error = alloc::string::FromUtf16Error;

    fn try_from(hstring: HSTRING) -> Result<Self, Self::Error> {
        Self::try_from(&hstring)
    }
}

#[cfg(all(feature = "std", windows))]
impl From<&HSTRING> for std::ffi::OsString {
    fn from(hstring: &HSTRING) -> Self {
        hstring.to_os_string()
    }
}

#[cfg(all(feature = "std", windows))]
impl From<HSTRING> for std::ffi::OsString {
    fn from(hstring: HSTRING) -> Self {
        Self::from(&hstring)
    }
}

/// Returns the length of the ASCII prefix of `bytes`.
fn ascii_len(bytes: &[u8]) -> usize {
    if bytes.is_ascii() {
        return bytes.len();
    }

    const CHUNK: usize = 16;
    let mut len = 0;

    // A non-short-circuiting test vectorizes within each chunk.
    for chunk in bytes.chunks_exact(CHUNK) {
        if chunk.iter().fold(0, |bits, byte| bits | byte) >= 0x80 {
            break;
        }

        len += CHUNK;
    }

    len + bytes[len..]
        .iter()
        .position(|byte| !byte.is_ascii())
        .unwrap_or(bytes.len() - len)
}

/// Returns the part of `value` following its ASCII prefix of length `ascii`.
#[cfg(all(feature = "std", windows))]
fn os_str_tail(value: &std::ffi::OsStr, ascii: usize) -> &std::ffi::OsStr {
    // Splitting immediately after a valid UTF-8 prefix preserves a valid encoding.
    unsafe { std::ffi::OsStr::from_encoded_bytes_unchecked(&value.as_encoded_bytes()[ascii..]) }
}
