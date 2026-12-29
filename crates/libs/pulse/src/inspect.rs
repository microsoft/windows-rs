use crate::bindings::*;
use crate::model::ProcessId;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows_core::{PCWSTR, PWSTR};

pub fn open(pid: u32) -> io::Result<OwnedHandle> {
    open_with(pid, PROCESS_QUERY_LIMITED_INFORMATION)
}

fn open_with(pid: u32, access: i32) -> io::Result<OwnedHandle> {
    let handle = unsafe { OpenProcess(access as u32, false.into(), pid) };
    if handle.is_null() {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }
}

pub fn created(handle: &OwnedHandle) -> io::Result<u64> {
    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    if !unsafe {
        GetProcessTimes(
            handle.as_raw_handle(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    }
    .as_bool()
    {
        return Err(io::Error::last_os_error());
    }
    let ticks =
        |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    if ticks(exited) != 0 {
        return Err(io::Error::other("Process exited"));
    }
    Ok(ticks(created))
}

fn verified(id: ProcessId, access: i32) -> io::Result<OwnedHandle> {
    let expected = id
        .created
        .ok_or_else(|| io::Error::other("Process identity is unavailable"))?;
    let handle = open_with(id.pid, PROCESS_QUERY_LIMITED_INFORMATION | access)?;
    if created(&handle)? != expected {
        return Err(io::Error::other("Process exited or its PID was reused"));
    }
    Ok(handle)
}

/// Request termination on the same handle used to verify the sampled instance.
/// The next sample, not a successful request, establishes that the process exited.
pub fn end_process(id: ProcessId) -> io::Result<()> {
    if id.pid == std::process::id() {
        return Err(io::Error::other("Pulse cannot end itself."));
    }
    let handle = verified(id, PROCESS_TERMINATE)?;
    let mut critical = 0;
    if !unsafe { IsProcessCritical(handle.as_raw_handle(), &mut critical) }.as_bool() {
        return Err(io::Error::last_os_error());
    }
    if critical != 0 {
        return Err(io::Error::other(
            "Windows needs this critical process to keep running.",
        ));
    }
    if !unsafe { TerminateProcess(handle.as_raw_handle(), 1) }.as_bool() {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn command_line(id: ProcessId) -> Option<String> {
    let handle = verified(id, 0).ok()?;
    // The returned UNICODE_STRING and its UTF-16 text share the caller's buffer.
    let mut buffer = vec![0u16; size_of::<UNICODE_STRING>() / 2 + 32768];
    let mut length = 0;
    let status = unsafe {
        NtQueryInformationProcess(
            handle.as_raw_handle(),
            ProcessCommandLineInformation,
            buffer.as_mut_ptr().cast(),
            size_of_val(buffer.as_slice()) as u32,
            &mut length,
        )
    };
    if status.0 < 0 || (length as usize) < size_of::<UNICODE_STRING>() {
        return None;
    }
    let text = unsafe { buffer.as_ptr().cast::<UNICODE_STRING>().read_unaligned() };
    let offset = text.Buffer.0.addr().checked_sub(buffer.as_ptr().addr())?;
    let end = offset.checked_add(usize::from(text.Length))?;
    if offset < size_of::<UNICODE_STRING>()
        || end > length as usize
        || offset % 2 != 0
        || text.Length % 2 != 0
        || text.Length == 0
    {
        return None;
    }
    Some(String::from_utf16_lossy(buffer.get(offset / 2..end / 2)?))
}

pub fn image_path(id: ProcessId) -> io::Result<String> {
    let handle = verified(id, 0)?;
    let mut buffer = vec![0u16; 32_768];
    let mut length = buffer.len() as u32;
    if !unsafe {
        QueryFullProcessImageNameW(
            handle.as_raw_handle(),
            0,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    }
    .as_bool()
    {
        return Err(io::Error::last_os_error());
    }
    Ok(String::from_utf16_lossy(&buffer[..length as usize]))
}

pub fn description(path: &str) -> Option<String> {
    let wide = |value: &str| value.encode_utf16().chain([0]).collect::<Vec<_>>();
    let path = wide(path);
    let size = unsafe { GetFileVersionInfoSizeW(PCWSTR(path.as_ptr()), std::ptr::null_mut()) };
    if size == 0 {
        return None;
    }
    // u64 storage keeps the resource's DWORD-aligned blocks aligned.
    let mut data = vec![0u64; (size as usize).div_ceil(size_of::<u64>())];
    if !unsafe { GetFileVersionInfoW(PCWSTR(path.as_ptr()), 0, size, data.as_mut_ptr().cast()) }
        .as_bool()
    {
        return None;
    }
    let query = |name: &str| {
        let name = wide(name);
        let mut value = std::ptr::null_mut();
        let mut length = 0;
        unsafe {
            VerQueryValueW(
                data.as_ptr().cast(),
                PCWSTR(name.as_ptr()),
                &mut value,
                &mut length,
            )
        }
        .as_bool()
        .then_some((value, length as usize))
    };
    let (language, code_page) = query("\\VarFileInfo\\Translation")
        .filter(|(_, length)| *length >= 4)
        .map_or((0x0409, 0x04b0), |(value, _)| {
            let bytes = unsafe { value.cast::<[u8; 4]>().read() };
            (
                u16::from_le_bytes([bytes[0], bytes[1]]),
                u16::from_le_bytes([bytes[2], bytes[3]]),
            )
        });
    let (value, length) = query(&format!(
        "\\StringFileInfo\\{language:04x}{code_page:04x}\\FileDescription"
    ))?;
    // String lengths are in UTF-16 units and may include the terminator.
    let text = unsafe { std::slice::from_raw_parts(value.cast::<u16>(), length) };
    let text = String::from_utf16_lossy(text);
    let text = text.trim_end_matches('\0').trim();
    (!text.is_empty()).then(|| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspection_verifies_creation_time() {
        let pid = std::process::id();
        let time = created(&open(pid).unwrap()).unwrap();
        let id = ProcessId {
            pid,
            created: Some(time),
            observation: 0,
        };
        assert!(image_path(id).is_ok());
        assert!(
            command_line(id)
                .unwrap()
                .contains(&std::env::args().next().unwrap())
        );
        let reused = ProcessId {
            created: Some(time + 1),
            ..id
        };
        assert!(image_path(reused).is_err());
        assert!(command_line(reused).is_none());
    }

    #[test]
    fn version_resources_are_read() {
        let system = std::env::var("SystemRoot").unwrap();
        assert!(description(&format!("{system}\\System32\\kernel32.dll")).is_some());
    }
}
