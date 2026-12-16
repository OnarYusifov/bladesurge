//! The forced stop of one process.
//!
//! [`ProcessKiller`] opens the process one time, with the rights to query and
//! to terminate. It reads the name of the program FROM THAT HANDLE, compares
//! it with the expected name, and ends the process through the same handle.
//! The identifier of a process can pass to a new process after the first one
//! ends. A handle that is open cannot pass, so the new process is never
//! stopped by mistake.
//!
//! The code also refuses each protected name (Vanguard and the games), with
//! the check of the core, before it opens a process and after it read the
//! name. An error holds only the code of the system.

use bladesurge_core::riot::close::{ProcessStopper, StopError, StopResult, is_protected};
use bladesurge_core::riot::config::RiotConfig;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
};
use windows::core::PWSTR;

/// The code of the system for an identifier that no process has.
const ERROR_INVALID_PARAMETER: i32 = 87;
/// The size of the buffer for the path of the program, in UTF-16 units. This
/// is the long path limit of Windows.
const IMAGE_PATH_UNITS: usize = 32_768;
/// The exit code of a process that runs, as `GetExitCodeProcess` tells it.
const STILL_ACTIVE: u32 = 259;
/// The exit code of a process that the app stops.
const STOP_EXIT_CODE: u32 = 1;

/// A process handle. The handle closes on drop, on each path.
struct Process(HANDLE);

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: The handle comes from OpenProcess and this struct is its
        // only owner. Drop runs once, so the handle closes once.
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

fn stop_error(error: &windows::core::Error) -> StopError {
    StopError {
        os_code: Some(os_code(error)),
    }
}

/// The error for a refused stop. It has no code, because no call failed.
const REFUSED: StopError = StopError { os_code: None };

/// Take the last part of a Windows path. Both kinds of slash end a part.
fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Compare two process names. The comparison ignores the case.
fn same_name(left: &str, right: &str) -> bool {
    left.eq_ignore_ascii_case(right)
}

/// The forced stop with the Windows functions.
pub struct ProcessKiller {
    config: RiotConfig,
}

impl ProcessKiller {
    /// Make a stopper. The config gives the names that it never stops.
    pub fn new(config: RiotConfig) -> Self {
        Self { config }
    }

    /// Read the name of the program of an open process.
    fn image_name(process: &Process) -> Result<String, StopError> {
        let mut buffer = vec![0_u16; IMAGE_PATH_UNITS];
        let mut size = buffer.len() as u32;
        // SAFETY: The handle is a valid process handle with the right to
        // query. `buffer` has `size` units and lives longer than the call.
        // The function writes at most `size` units and sets `size` to the
        // length without the end zero.
        unsafe {
            QueryFullProcessImageNameW(
                process.0,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &mut size,
            )
        }
        .map_err(|error| stop_error(&error))?;
        let path = String::from_utf16_lossy(&buffer[..size as usize]);
        Ok(file_name(&path).to_owned())
    }

    /// Tell if the process has ended already (an ended process can have a
    /// handle that is still open somewhere).
    fn has_ended(process: &Process) -> bool {
        let mut code = 0_u32;
        // SAFETY: The handle is a valid process handle with the right to
        // query. `code` is a valid value that lives longer than the call.
        let result = unsafe { GetExitCodeProcess(process.0, &mut code) };
        result.is_ok() && code != STILL_ACTIVE
    }
}

impl ProcessStopper for ProcessKiller {
    fn stop(&self, pid: u32, expected_name: &str) -> Result<StopResult, StopError> {
        // The guard comes first: no handle for a name that is protected.
        if is_protected(expected_name, &self.config) {
            return Err(REFUSED);
        }
        // SAFETY: The call has only value arguments. It gives a new handle
        // or an error. The handle cannot be inherited.
        let opened = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
                false,
                pid,
            )
        };
        let process = match opened {
            Ok(handle) => Process(handle),
            Err(error) if os_code(&error) == ERROR_INVALID_PARAMETER => {
                return Ok(StopResult::Gone);
            }
            Err(error) => return Err(stop_error(&error)),
        };
        if Self::has_ended(&process) {
            return Ok(StopResult::Gone);
        }
        let actual = Self::image_name(&process)?;
        // The name of the open process decides, not the name of the list.
        if is_protected(&actual, &self.config) {
            return Err(REFUSED);
        }
        if !same_name(&actual, expected_name) {
            return Ok(StopResult::NameChanged);
        }
        // SAFETY: The handle is a valid process handle with the right to
        // terminate. It is the same handle that gave the name above.
        unsafe { TerminateProcess(process.0, STOP_EXIT_CODE) }
            .map_err(|error| stop_error(&error))?;
        Ok(StopResult::Stopped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, Instant};

    /// A harmless program of the system, copied under a test name. The child
    /// pings the own loopback address for about a minute.
    struct TestChild {
        child: Child,
        dir: PathBuf,
    }

    impl TestChild {
        fn start(name: &str) -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "bladesurge-stopper-test-{}-{number}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("temp folder");
            let root = std::env::var_os("SystemRoot").expect("SystemRoot");
            let source = Path::new(&root).join("System32").join("ping.exe");
            let copy = dir.join(name);
            std::fs::copy(source, &copy).expect("copy of ping");
            let child = Command::new(copy)
                .args(["-n", "60", "127.0.0.1"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("spawn");
            Self { child, dir }
        }

        fn pid(&self) -> u32 {
            self.child.id()
        }

        fn is_running(&mut self) -> bool {
            self.child.try_wait().expect("try_wait").is_none()
        }

        /// Wait until the child has ended. Give false after five seconds.
        fn ended_within_seconds(&mut self, seconds: u64) -> bool {
            let limit = Instant::now() + Duration::from_secs(seconds);
            while Instant::now() < limit {
                if !self.is_running() {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            false
        }
    }

    impl Drop for TestChild {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn killer() -> ProcessKiller {
        ProcessKiller::new(RiotConfig::default())
    }

    #[test]
    fn the_right_process_is_stopped() {
        let mut child = TestChild::start("bladesurge-test-target.exe");
        let result = killer().stop(child.pid(), "bladesurge-test-target.exe");
        assert_eq!(result, Ok(StopResult::Stopped));
        assert!(child.ended_within_seconds(5), "the child must end");
    }

    #[test]
    fn the_name_comparison_ignores_the_case() {
        let mut child = TestChild::start("Bladesurge-Test-Case.exe");
        let result = killer().stop(child.pid(), "BLADESURGE-TEST-CASE.EXE");
        assert_eq!(result, Ok(StopResult::Stopped));
        assert!(child.ended_within_seconds(5));
    }

    #[test]
    fn a_wrong_name_is_not_stopped() {
        let mut child = TestChild::start("bladesurge-test-other.exe");
        let result = killer().stop(child.pid(), "RiotClientServices.exe");
        assert_eq!(result, Ok(StopResult::NameChanged));
        std::thread::sleep(Duration::from_millis(200));
        assert!(child.is_running(), "the child must live");
        // A name with a part of the right name is also wrong.
        let result = killer().stop(child.pid(), "bladesurge-test-other");
        assert_eq!(result, Ok(StopResult::NameChanged));
        assert!(child.is_running());
    }

    #[test]
    fn a_pid_that_is_gone_gives_gone() {
        let mut child = TestChild::start("bladesurge-test-gone.exe");
        let pid = child.pid();
        child.child.kill().expect("kill");
        child.child.wait().expect("wait");
        // The handle of the child object is still open. The process has
        // ended.
        assert_eq!(
            killer().stop(pid, "bladesurge-test-gone.exe"),
            Ok(StopResult::Gone)
        );
    }

    #[test]
    fn a_pid_that_no_process_has_gives_gone() {
        let child = TestChild::start("bladesurge-test-nopid.exe");
        let pid = child.pid();
        drop(child);
        // The child object is gone, and its handle is closed. A new process
        // can have the pid, but only after a long time.
        let result = killer().stop(pid, "bladesurge-test-nopid.exe");
        assert!(
            matches!(result, Ok(StopResult::Gone | StopResult::NameChanged)),
            "{result:?}"
        );
        assert_ne!(result, Ok(StopResult::Stopped));
    }

    #[test]
    fn each_protected_name_is_refused_before_the_process_is_opened() {
        // The child has a harmless name. The expected name is protected, so
        // the code refuses at once, and the child lives. No test starts a
        // program with the real name of Vanguard or of a game.
        let mut child = TestChild::start("bladesurge-test-harmless.exe");
        let names = [
            "vgc.exe",
            "vgtray.exe",
            "VGC.EXE",
            "vgc",
            "League of Legends.exe",
            "VALORANT-Win64-Shipping.exe",
        ];
        for name in names {
            assert!(is_protected(name, &RiotConfig::default()), "{name}");
            let result = killer().stop(child.pid(), name);
            assert_eq!(result, Err(REFUSED), "{name}");
        }
        std::thread::sleep(Duration::from_millis(100));
        assert!(child.is_running(), "the child must live");
    }

    #[test]
    fn a_protected_program_is_refused_also_when_the_list_gave_another_name() {
        // The list said "Riot Client.exe", but the process that has the pid
        // now has a protected name (a name of the config here). The code reads
        // the name from the handle and refuses.
        let config = RiotConfig {
            game_processes: vec!["bladesurge-test-game.exe".to_owned()],
            ..RiotConfig::default()
        };
        let mut child = TestChild::start("bladesurge-test-game.exe");
        let killer = ProcessKiller::new(config);
        assert_eq!(killer.stop(child.pid(), "Riot Client.exe"), Err(REFUSED));
        assert_eq!(
            killer.stop(child.pid(), "bladesurge-test-game.exe"),
            Err(REFUSED)
        );
        std::thread::sleep(Duration::from_millis(100));
        assert!(child.is_running(), "the child must live");
    }

    #[test]
    fn the_file_name_is_the_last_part() {
        assert_eq!(
            file_name(r"C:\Riot Games\Riot Client\Riot Client.exe"),
            "Riot Client.exe"
        );
        assert_eq!(file_name("C:/a/b.exe"), "b.exe");
        assert_eq!(file_name("b.exe"), "b.exe");
        assert_eq!(file_name(""), "");
    }
}
