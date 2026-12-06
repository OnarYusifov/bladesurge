//! The check that only one instance of the app runs.

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::HSTRING;

/// Holds the named mutex. The mutex is released when the guard is dropped.
#[derive(Debug)]
pub struct InstanceGuard(HANDLE);

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        // SAFETY: The handle comes from CreateMutexW and nothing else closes it.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Takes the named mutex.
///
/// Returns `None` when another instance holds the mutex, or when the mutex
/// cannot be created. The caller must keep the guard until the program ends.
pub fn acquire(name: &str) -> Option<InstanceGuard> {
    let name = HSTRING::from(name);
    // SAFETY: The name is a valid string that lives during the call.
    // GetLastError reads the error of the call before, on the same thread.
    let (handle, already_exists) = unsafe {
        let handle = CreateMutexW(None, false, &name).ok()?;
        (handle, GetLastError() == ERROR_ALREADY_EXISTS)
    };
    let guard = InstanceGuard(handle);
    // When another instance holds the mutex, the drop of the guard closes our handle.
    (!already_exists).then_some(guard)
}
