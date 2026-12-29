use std::borrow::Cow;
use windows_registry::*;
use windows_sys::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};
use windows_ui::Rope;

pub const HIVES: [&str; 5] = [
    "HKEY_CLASSES_ROOT",
    "HKEY_CURRENT_USER",
    "HKEY_LOCAL_MACHINE",
    "HKEY_USERS",
    "HKEY_CURRENT_CONFIG",
];

pub struct Item {
    pub name: String,
    pub raw: Value,
    pub data: String,
    pub edit: Option<String>,
    pub detail: Detail,
}

pub enum Detail {
    Preview,
    Text(Rope),
    Binary,
}

impl Item {
    pub fn new(name: String, value: Value) -> Self {
        let ty = value.ty();
        let data = preview(&value);
        let mut edit = None;
        let detail = match ty {
            Type::U32 if value.len() == 4 => {
                edit = Some(u32::from_le_bytes(value.as_ref().try_into().unwrap()).to_string());
                Detail::Preview
            }
            Type::U64 if value.len() == 8 => {
                edit = Some(u64::from_le_bytes(value.as_ref().try_into().unwrap()).to_string());
                Detail::Preview
            }
            Type::String | Type::ExpandString | Type::MultiString
                if value.len().is_multiple_of(2) =>
            {
                let wide = value.as_wide();
                if ty == Type::MultiString || wide.len() > 1024 {
                    let text = String::from_utf16_lossy(wide)
                        .trim_end_matches('\0')
                        .replace('\0', "\n");
                    Detail::Text(text.into())
                } else {
                    // Only edit strings that round-trip through a single line.
                    if encode(ty, &data).is_ok_and(|encoded| encoded == value) {
                        edit = Some(data.clone());
                    }
                    Detail::Preview
                }
            }
            _ => Detail::Binary,
        };
        Self {
            name,
            raw: value,
            data,
            edit,
            detail,
        }
    }

    pub fn title(&self) -> Cow<'_, str> {
        if self.name.is_empty() {
            "(Default)".into()
        } else if self.name.eq_ignore_ascii_case("(Default)") || self.name.starts_with('"') {
            format!("{:?}", self.name).into()
        } else {
            self.name.as_str().into()
        }
    }

    pub fn editable(&self, path: &str) -> bool {
        self.edit.is_some() && user_key(path, &self.name).is_some()
    }
}

fn user_key<'a>(path: &'a str, name: &str) -> Option<&'a str> {
    let key = path.strip_prefix("HKEY_CURRENT_USER\\")?;
    // Enumeration replaces unpaired surrogates. Never write through a lossy name.
    (!key.is_empty() && !key.contains(['\0', '\u{fffd}']) && !name.contains(['\0', '\u{fffd}']))
        .then_some(key)
}

fn encode(ty: Type, text: &str) -> std::result::Result<Value, &'static str> {
    match ty {
        Type::U32 => text
            .parse::<u32>()
            .map(Value::from)
            .map_err(|_| "Enter a 32-bit unsigned integer."),
        Type::U64 => text
            .parse::<u64>()
            .map(Value::from)
            .map_err(|_| "Enter a 64-bit unsigned integer."),
        Type::String | Type::ExpandString => {
            if text.contains(['\0', '\r', '\n']) || text.encode_utf16().count() >= 1024 {
                return Err("Enter a single line of at most 1023 UTF-16 units.");
            }
            let mut value = Value::from(text);
            value.set_ty(ty);
            Ok(value)
        }
        _ => Err("Unsupported value type."),
    }
}

pub struct Change {
    pub name: String,
    pub ty: Type,
    pub before: String,
    pub after: String,
}

impl Change {
    pub fn apply(&self, path: &str) -> std::result::Result<Item, String> {
        let subkey = user_key(path, &self.name).ok_or("Not an editable user key.")?;
        let before = encode(self.ty, &self.before)?;
        let after = encode(self.ty, &self.after)?;
        let transaction = Transaction::new().map_err(|e| e.to_string())?;
        let key = CURRENT_USER
            .options()
            .read()
            .write()
            .transaction(&transaction)
            .open(subkey)
            .map_err(|e| e.to_string())?;
        if key.get_value(&self.name).map_err(|e| e.to_string())? != before {
            return Err("Value changed. Refresh before editing.".into());
        }
        key.set_value(&self.name, &after)
            .map_err(|e| e.to_string())?;
        transaction.commit().map_err(|e| e.to_string())?;
        Ok(Item::new(self.name.clone(), after))
    }
}

fn split(path: &str) -> (&'static Key, &str) {
    let (hive, subkey) = path.split_once('\\').unwrap_or((path, ""));
    let root = match hive {
        "HKEY_CLASSES_ROOT" => CLASSES_ROOT,
        "HKEY_CURRENT_USER" => CURRENT_USER,
        "HKEY_LOCAL_MACHINE" => LOCAL_MACHINE,
        "HKEY_USERS" => USERS,
        "HKEY_CURRENT_CONFIG" => CURRENT_CONFIG,
        _ => unreachable!(),
    };
    (root, subkey)
}

pub fn open(path: &str) -> Result<Key> {
    let (root, subkey) = split(path);
    assert!(!subkey.is_empty());
    root.open(subkey)
}

fn read<T>(path: &str, f: impl FnOnce(&Key) -> Result<T>) -> Result<T> {
    let (root, subkey) = split(path);
    if subkey.is_empty() {
        f(root)
    } else {
        f(&root.open(subkey)?)
    }
}

pub fn same_path(left: &str, right: &str) -> bool {
    if left.is_ascii() && right.is_ascii() {
        return left.eq_ignore_ascii_case(right);
    }
    let left: Vec<_> = left.encode_utf16().collect();
    let right: Vec<_> = right.encode_utf16().collect();
    unsafe {
        CompareStringOrdinal(
            left.as_ptr(),
            left.len().try_into().unwrap(),
            right.as_ptr(),
            right.len().try_into().unwrap(),
            1,
        ) == CSTR_EQUAL
    }
}

pub fn children(path: &str) -> Result<Vec<String>> {
    read(path, |key| {
        let mut keys = key.keys()?;
        let mut names = Vec::new();
        while let Some(name) = keys.try_next()? {
            names.push(name);
        }
        names.sort_by_cached_key(|name| name.to_lowercase());
        Ok(names)
    })
}

pub fn values(path: &str) -> Result<Vec<Item>> {
    read(path, enumerate)
}

pub fn enumerate(key: &Key) -> Result<Vec<Item>> {
    let mut items = Vec::new();
    let mut values = key.values()?;
    while let Some((name, value)) = values.try_next()? {
        items.push(Item::new(name, value));
    }
    items.sort_by_cached_key(|item| item.name.to_lowercase());
    Ok(items)
}

pub fn kind(ty: Type) -> String {
    match ty {
        Type::String => "REG_SZ",
        Type::ExpandString => "REG_EXPAND_SZ",
        Type::MultiString => "REG_MULTI_SZ",
        Type::U32 => "REG_DWORD",
        Type::U64 => "REG_QWORD",
        Type::Bytes => "REG_BINARY",
        Type::Other(0) => "REG_NONE",
        Type::Other(5) => "REG_DWORD_BIG_ENDIAN",
        Type::Other(6) => "REG_LINK",
        Type::Other(n) => return format!("Type {n}"),
    }
    .into()
}

fn preview(value: &Value) -> String {
    match value.ty() {
        Type::U32 if let Ok(bytes) = value.as_ref().try_into() => {
            let n = u32::from_le_bytes(bytes);
            format!("0x{n:08x} ({n})")
        }
        Type::U64 if let Ok(bytes) = value.as_ref().try_into() => {
            let n = u64::from_le_bytes(bytes);
            format!("0x{n:016x} ({n})")
        }
        Type::String | Type::ExpandString | Type::MultiString if value.len().is_multiple_of(2) => {
            let wide = value.as_wide();
            let mut text = String::from_utf16_lossy(&wide[..wide.len().min(1024)])
                .trim_end_matches('\0')
                .replace('\0', " | ");
            if wide.len() > 1024 {
                text.push_str("...");
            }
            text
        }
        _ => {
            use std::fmt::Write;
            let mut text = String::new();
            for byte in value.iter().take(32) {
                write!(text, "{byte:02X} ").unwrap();
            }
            if value.len() > 32 {
                write!(text, "... ({} bytes)", value.len()).unwrap();
            } else {
                text.pop();
            }
            text
        }
    }
}

#[test]
fn editing_preserves_expand_strings_and_rejects_lossy_data() {
    let user = r"HKEY_CURRENT_USER\Software";
    let value = encode(Type::ExpandString, "%TEMP%").unwrap();
    let item = Item::new(String::new(), value);
    assert_eq!(item.raw.ty(), Type::ExpandString);
    assert_eq!(item.edit.as_deref(), Some("%TEMP%"));
    assert!(item.editable(user));
    assert!(!item.editable("HKEY_CURRENT_USER"));
    assert!(!item.editable(r"HKEY_LOCAL_MACHINE\Software"));
    assert!(!item.editable("HKEY_CURRENT_USER\\\u{fffd}"));
    for value in [
        Value::from("a\0b"),
        Value::from("a\nb"),
        Value::from("x".repeat(1024).as_str()),
    ] {
        assert!(!Item::new(String::new(), value).editable(user));
    }
}

#[test]
fn previews_keep_unexpanded_text_and_show_malformed_numbers_as_bytes() {
    let mut text = Value::from("%TEMP%");
    text.set_ty(Type::ExpandString);
    assert_eq!(preview(&text), "%TEMP%");
    assert_eq!(preview(&Value::from(42u32)), "0x0000002a (42)");
    let mut short = Value::from([0xAB, 0xCD]);
    short.set_ty(Type::U32);
    assert_eq!(preview(&short), "AB CD");
    assert!(preview(&Value::from([0; 33])).ends_with("... (33 bytes)"));
}
