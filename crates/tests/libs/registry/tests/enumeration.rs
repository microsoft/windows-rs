#![cfg(windows)]
use std::ptr::{null, null_mut};
use windows_registry::*;
use windows_sys::Win32::System::Registry::*;

struct Temporary(String);

impl Drop for Temporary {
    fn drop(&mut self) {
        CURRENT_USER.remove_tree(&self.0).unwrap();
    }
}

fn fixture() -> Result<(Temporary, Key)> {
    let path = format!(
        r"Software\windows-rs\tests\{:?}",
        windows::core::GUID::new()?
    );
    let name = HSTRING::from(&path);
    let mut handle = null_mut();
    let mut disposition = 0;
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            name.as_ptr(),
            0,
            null(),
            REG_OPTION_VOLATILE,
            KEY_READ | KEY_WRITE,
            null(),
            &mut handle,
            &mut disposition,
        )
    };
    assert_eq!(status, 0);
    let key = unsafe { Key::from_raw(handle) };
    assert_eq!(disposition, REG_CREATED_NEW_KEY);
    Ok((Temporary(path), key))
}

#[test]
fn subkey_name_grows_during_enumeration() -> Result<()> {
    let (temporary, key) = fixture()?;
    key.options().create().volatile().open("a")?;
    let mut keys = key.keys()?;
    key.rename("a", "longer name")?;
    assert_eq!(keys.next().as_deref(), Some("longer name"));
    let mut deleted = key.keys()?;
    drop(temporary);
    assert!(deleted.try_next().is_err());
    Ok(())
}

#[test]
fn value_grows_during_enumeration() -> Result<()> {
    let (temporary, key) = fixture()?;
    key.set_value("Name", &Value::from([]))?;
    let mut values = key.values()?;
    key.set_string("Name", "longer than the original buffer")?;
    assert_eq!(
        values.try_next()?,
        Some((
            "Name".into(),
            Value::from("longer than the original buffer")
        ))
    );
    let mut deleted = key.values()?;
    drop(temporary);
    assert!(deleted.try_next().is_err());
    Ok(())
}
