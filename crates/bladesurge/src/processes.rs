//! The process list of Windows.
//!
//! The code only reads the list. It opens no process and stops no process.

use bladesurge_core::riot::process::{ProcessError, ProcessInfo, ProcessSource};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};

/// The code of the system when the list has no more entries.
const ERROR_NO_MORE_FILES: i32 = 18;

/// The process list from the Toolhelp functions.
pub struct ToolhelpProcesses;

/// A snapshot handle. The handle closes on drop, on each path.
struct Snapshot(HANDLE);

impl Drop for Snapshot {
    fn drop(&mut self) {
        // SAFETY: The handle comes from CreateToolhelp32Snapshot and this
        // struct is its only owner. Drop runs once, so the handle closes once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Make the code of a Windows error. A Win32 error comes as an HRESULT with
/// the facility 7. The function gives the plain code in that case.
fn os_code(error: &windows::core::Error) -> i32 {
    let code = error.code().0;
    if (code as u32) >> 16 == 0x8007 {
        code & 0xFFFF
    } else {
        code
    }
}

fn process_error(error: &windows::core::Error) -> ProcessError {
    ProcessError {
        os_code: Some(os_code(error)),
    }
}

/// Make the name of a process from the buffer of the entry. The name ends at
/// the first zero.
fn exe_name(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

fn info(entry: &PROCESSENTRY32W) -> ProcessInfo {
    ProcessInfo {
        pid: entry.th32ProcessID,
        name: exe_name(&entry.szExeFile),
    }
}

impl ProcessSource for ToolhelpProcesses {
    fn list(&self) -> Result<Vec<ProcessInfo>, ProcessError> {
        // SAFETY: The call has only value arguments. It gives a new handle
        // or an error. It reads the process list and changes nothing.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
            .map(Snapshot)
            .map_err(|error| process_error(&error))?;

        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut list = Vec::new();
        // SAFETY: The handle is a valid snapshot handle that this function
        // owns. `entry` is a valid value with `dwSize` set, as the function
        // needs. It lives longer than the call.
        let mut next = unsafe { Process32FirstW(snapshot.0, &mut entry) };
        loop {
            match next {
                Ok(()) => list.push(info(&entry)),
                Err(error) if os_code(&error) == ERROR_NO_MORE_FILES => break,
                Err(error) => return Err(process_error(&error)),
            }
            // SAFETY: The same conditions as for Process32FirstW.
            next = unsafe { Process32NextW(snapshot.0, &mut entry) };
        }
        Ok(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_holds_the_test_process() {
        let list = ToolhelpProcesses.list().expect("process list");
        let own = std::process::id();
        let found = list.iter().find(|process| process.pid == own);
        let found = found.expect("the test process is in the list");
        assert!(found.name.to_ascii_lowercase().ends_with(".exe"));
    }

    #[test]
    fn the_name_ends_at_the_first_zero() {
        let mut buffer = [0_u16; 8];
        for (slot, unit) in buffer.iter_mut().zip("ab.exe".encode_utf16()) {
            *slot = unit;
        }
        buffer[6] = 0;
        buffer[7] = u16::from(b'x');
        assert_eq!(exe_name(&buffer), "ab.exe");
        assert_eq!(exe_name(&[u16::from(b'a'); 3]), "aaa");
    }

    #[test]
    fn a_win32_hresult_gives_the_plain_code() {
        let error =
            windows::core::Error::from_hresult(windows::core::HRESULT(0x8007_0012_u32 as i32));
        assert_eq!(os_code(&error), 18);
    }
}
