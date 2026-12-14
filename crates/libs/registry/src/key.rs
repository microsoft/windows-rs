use super::*;

/// A registry key.
#[repr(transparent)]
#[derive(Debug)]
pub struct Key(pub(crate) HKEY);

// HKEY is a kernel handle and is safe to move between threads.
unsafe impl Send for Key {}

impl Key {
    /// Creates a registry key. If the key already exists, the function opens it.
    pub fn create<T: AsRef<str>>(&self, path: T) -> Result<Self> {
        self.options().read().write().create().open(path)
    }

    /// Opens a registry key.
    pub fn open<T: AsRef<str>>(&self, path: T) -> Result<Self> {
        self.options().read().open(path)
    }

    /// Creates an `OpenOptions` object for the registry key.
    pub fn options(&self) -> OpenOptions<'_> {
        OpenOptions::new(self)
    }

    /// Constructs a registry key from an existing handle.
    ///
    /// # Safety
    ///
    /// This function takes ownership of the handle.
    /// The handle must be owned by the caller and safe to free with `RegCloseKey`.
    pub unsafe fn from_raw(handle: *mut core::ffi::c_void) -> Self {
        Self(handle.cast())
    }

    /// Returns the underlying registry key handle.
    pub fn as_raw(&self) -> *mut core::ffi::c_void {
        self.0.cast()
    }

    /// Changes the name of the specified registry key.
    pub fn rename<F: AsRef<str>, T: AsRef<str>>(&self, from: F, to: T) -> Result<()> {
        let result = unsafe { RegRenameKey(self.0, pcwstr(from).as_ptr(), pcwstr(to).as_ptr()) };
        win32_error(result)
    }

    /// Removes the registry keys and values of the specified key recursively.
    pub fn remove_tree<T: AsRef<str>>(&self, path: T) -> Result<()> {
        let result = unsafe { RegDeleteTreeW(self.0, pcwstr(path).as_ptr()) };
        win32_error(result)
    }

    /// Removes the registry value.
    pub fn remove_value<T: AsRef<str>>(&self, name: T) -> Result<()> {
        let result = unsafe { RegDeleteValueW(self.0, pcwstr(name).as_ptr()) };
        win32_error(result)
    }

    /// Creates an iterator of registry key names.
    pub fn keys(&self) -> Result<KeyIterator<'_>> {
        KeyIterator::new(self)
    }

    /// Creates an iterator of registry values.
    pub fn values(&self) -> Result<ValueIterator<'_>> {
        ValueIterator::new(self)
    }

    /// Sets a 32-bit unsigned integer value (`REG_DWORD`).
    pub fn set_u32<T: AsRef<str>>(&self, name: T, value: u32) -> Result<()> {
        self.set_bytes(name, Type::U32, &value.to_le_bytes())
    }

    /// Sets a 64-bit unsigned integer value (`REG_QWORD`).
    pub fn set_u64<T: AsRef<str>>(&self, name: T, value: u64) -> Result<()> {
        self.set_bytes(name, Type::U64, &value.to_le_bytes())
    }

    /// Sets a string value (`REG_SZ`).
    pub fn set_string<T: AsRef<str>, U: AsRef<str>>(&self, name: T, value: U) -> Result<()> {
        self.set_bytes(name, Type::String, pcwstr(value).as_bytes())
    }

    /// Sets a string value (`REG_SZ`) from an `HSTRING`.
    pub fn set_hstring<T: AsRef<str>>(&self, name: T, value: &HSTRING) -> Result<()> {
        self.set_bytes(name, Type::String, as_bytes(value))
    }

    /// Sets an expandable string value (`REG_EXPAND_SZ`).
    pub fn set_expand_string<T: AsRef<str>, U: AsRef<str>>(&self, name: T, value: U) -> Result<()> {
        self.set_bytes(name, Type::ExpandString, pcwstr(value).as_bytes())
    }

    /// Sets an expandable string value (`REG_EXPAND_SZ`) from an `HSTRING`.
    pub fn set_expand_hstring<T: AsRef<str>>(&self, name: T, value: &HSTRING) -> Result<()> {
        self.set_bytes(name, Type::ExpandString, as_bytes(value))
    }

    /// Sets a multi-string value (`REG_MULTI_SZ`).
    pub fn set_multi_string<T: AsRef<str>>(&self, name: T, value: &[T]) -> Result<()> {
        let value = multi_pcwstr(value);
        self.set_bytes(name, Type::MultiString, value.as_bytes())
    }

    /// Sets the name and value in the registry key.
    pub fn set_value<T: AsRef<str>>(&self, name: T, value: &Value) -> Result<()> {
        self.set_bytes(name, value.ty(), value)
    }

    /// Sets a raw byte sequence for the given name and type.
    pub fn set_bytes<T: AsRef<str>>(&self, name: T, ty: Type, value: &[u8]) -> Result<()> {
        unsafe { self.raw_set_bytes(pcwstr(name).as_raw(), ty, value) }
    }

    /// Gets the type for the name in the registry key.
    pub fn get_type<T: AsRef<str>>(&self, name: T) -> Result<Type> {
        let (ty, _) = unsafe { self.raw_get_info(pcwstr(name).as_raw())? };
        Ok(ty)
    }

    /// Gets the value for the name in the registry key.
    pub fn get_value<T: AsRef<str>>(&self, name: T) -> Result<Value> {
        let (ty, mut data, len) = self.read::<_, Data>(name)?;
        data.truncate(len);
        Ok(Value { data, ty })
    }

    // Most values fit on the stack and need a single query. Larger values, or values that grow
    // between queries, are read directly into a buffer of the reported size.
    fn read<T: AsRef<str>, B: Buffer>(&self, name: T) -> Result<(Type, B, usize)> {
        let name = pcwstr(name);
        let mut stack = [0; 512];
        let (mut result, mut ty, mut len) = self.query(&name, &mut stack);

        if result != ERROR_MORE_DATA {
            win32_error(result)?;
            let mut buffer = B::with_len(len);
            buffer.bytes()[..len].copy_from_slice(&stack[..len]);
            return Ok((ty.into(), buffer, len));
        }

        loop {
            let mut buffer = B::with_len(len);
            (result, ty, len) = self.query(&name, buffer.bytes());

            if result != ERROR_MORE_DATA {
                win32_error(result)?;
                return Ok((ty.into(), buffer, len));
            }
        }
    }

    fn query(&self, name: &OwnedPcwstr, buffer: &mut [u8]) -> (i32, u32, usize) {
        let mut ty = 0;
        let mut len = buffer.len().try_into().unwrap();

        let result = unsafe {
            RegQueryValueExW(
                self.0,
                name.as_ptr(),
                null_mut(),
                &mut ty,
                buffer.as_mut_ptr(),
                &mut len,
            )
        };

        (result, ty, len as usize)
    }

    /// Gets an unsigned integer value as `u32`. Accepts `REG_DWORD` and `REG_QWORD`
    /// (the latter must fit in `u32` or an out-of-range error is returned).
    pub fn get_u32<T: AsRef<str>>(&self, name: T) -> Result<u32> {
        Ok(self.get_u64(name)?.try_into()?)
    }

    /// Gets an unsigned integer value as `u64`. Accepts `REG_DWORD` (widened to `u64`) and
    /// `REG_QWORD`.
    pub fn get_u64<T: AsRef<str>>(&self, name: T) -> Result<u64> {
        let value = &mut [0; 8];
        let (ty, value) = unsafe { self.raw_get_bytes(pcwstr(name).as_raw(), value)? };
        from_le_bytes(ty, value)
    }

    /// Gets a string value.
    pub fn get_string<T: AsRef<str>>(&self, name: T) -> Result<String> {
        self.get_value(name)?.try_into()
    }

    /// Gets a string value as an `HSTRING`.
    pub fn get_hstring<T: AsRef<str>>(&self, name: T) -> Result<HSTRING> {
        let (ty, mut value, _) = self.read::<_, HStringBuilder>(name)?;

        if !matches!(ty, Type::String | Type::ExpandString) {
            return Err(invalid_data());
        }

        // Trims the terminator and any space left by a value that shrank between queries.
        value.trim_end();
        Ok(value.into())
    }

    /// Gets a multi-string value as a `Vec<String>`.
    pub fn get_multi_string<T: AsRef<str>>(&self, name: T) -> Result<Vec<String>> {
        self.get_value(name)?.try_into()
    }

    /// Gets the `REG_BINARY` value for the name in the registry key.
    pub fn get_bytes<T: AsRef<str>>(&self, name: T) -> Result<Vec<u8>> {
        let (ty, mut value, len) = self.read::<_, Vec<u8>>(name)?;
        match ty {
            Type::Bytes => {
                value.truncate(len);
                Ok(value)
            }
            _ => Err(invalid_data()),
        }
    }

    /// Sets a raw byte sequence for the given name and type, without any allocations.
    ///
    /// # Safety
    ///
    /// The `PCWSTR` pointer needs to be valid for reads up until and including the next `\0`.
    #[track_caller]
    pub unsafe fn raw_set_bytes<N: AsRef<PCWSTR>>(
        &self,
        name: N,
        ty: Type,
        value: &[u8],
    ) -> Result<()> {
        if cfg!(debug_assertions) {
            // `RegSetValueExW` expects string data to be null terminated.
            if matches!(ty, Type::String | Type::ExpandString | Type::MultiString) {
                debug_assert!(
                    value.len() >= 2 && value.get(value.len() - 2) == Some(&0),
                    "`value` isn't null-terminated"
                );
                debug_assert!(value.last() == Some(&0), "`value` isn't null-terminated");
            }
        }

        let result = unsafe {
            RegSetValueExW(
                self.0,
                name.as_ref().as_ptr(),
                0,
                ty.into(),
                value.as_ptr(),
                value.len().try_into()?,
            )
        };

        win32_error(result)
    }

    /// Gets the type and length for the name in the registry key, without any allocations.
    ///
    /// # Safety
    ///
    /// The `PCWSTR` pointer needs to be valid for reads up until and including the next `\0`.
    pub unsafe fn raw_get_info<N: AsRef<PCWSTR>>(&self, name: N) -> Result<(Type, usize)> {
        let mut ty = 0;
        let mut len = 0;

        let result = unsafe {
            RegQueryValueExW(
                self.0,
                name.as_ref().as_ptr(),
                null_mut(),
                &mut ty,
                null_mut(),
                &mut len,
            )
        };

        win32_error(result)?;
        Ok((ty.into(), len as usize))
    }

    /// Gets the value for the name in the registry key, without any allocations.
    ///
    /// # Safety
    ///
    /// The `PCWSTR` pointer needs to be valid for reads up until and including the next `\0`.
    pub unsafe fn raw_get_bytes<'a, N: AsRef<PCWSTR>>(
        &self,
        name: N,
        value: &'a mut [u8],
    ) -> Result<(Type, &'a [u8])> {
        let mut ty = 0;
        let mut len = value.len().try_into()?;

        let result = unsafe {
            RegQueryValueExW(
                self.0,
                name.as_ref().as_ptr(),
                null_mut(),
                &mut ty,
                value.as_mut_ptr(),
                &mut len,
            )
        };

        win32_error(result)?;
        Ok((ty.into(), value.get(0..len as usize).unwrap()))
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

// A buffer that a registry value is read into.
trait Buffer {
    fn with_len(len: usize) -> Self;
    fn bytes(&mut self) -> &mut [u8];
}

impl Buffer for Data {
    fn with_len(len: usize) -> Self {
        Self::new(len)
    }

    fn bytes(&mut self) -> &mut [u8] {
        self
    }
}

impl Buffer for Vec<u8> {
    fn with_len(len: usize) -> Self {
        vec![0; len]
    }

    fn bytes(&mut self) -> &mut [u8] {
        self
    }
}

impl Buffer for HStringBuilder {
    fn with_len(len: usize) -> Self {
        Self::new(len.div_ceil(2))
    }

    fn bytes(&mut self) -> &mut [u8] {
        self.as_bytes_mut()
    }
}
