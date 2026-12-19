//! The start of Riot Client.
//!
//! [`RiotClientStarter`] finds the path of Riot Client in the install list
//! (see [`crate::riot_installs`]) and starts it with the launch arguments.
//!
//! - No shell. The code calls `CreateProcessW` with the path of the program.
//! - The working folder is the folder of the program.
//! - The new process inherits no handle (`bInheritHandles` is false). Thus
//!   it gets none of our files, pipes or console handles. It has no standard
//!   handles, which is the same as `NUL` for all three.
//! - The new process has no console of ours (`DETACHED_PROCESS`) and its own
//!   process group, so a Ctrl+C in our console does not reach it.
//! - The code does not wait for the exit.
//!
//! An error holds only the code of the system.

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use bladesurge_core::riot::launch::{ClientStarter, Game, StartError};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{
    CREATE_NEW_PROCESS_GROUP, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DETACHED_PROCESS,
    PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW,
};
use windows::core::{PCWSTR, PWSTR};

use crate::config;
use crate::riot_installs::{self, InstallsError};

/// Starts Riot Client with the path from the install list.
pub struct RiotClientStarter {
    installs_path: PathBuf,
    exe_name: String,
}

impl RiotClientStarter {
    /// Make a starter. It starts nothing. `exe_name` is the file name that
    /// the start accepts.
    pub fn new(installs_path: PathBuf, exe_name: &str) -> Self {
        Self {
            installs_path,
            exe_name: exe_name.to_owned(),
        }
    }

    /// Make a starter for `%PROGRAMDATA%` and the data of the `config`
    /// module.
    pub fn from_program_data(program_data: &Path) -> Self {
        Self::new(
            riot_installs::installs_path(program_data),
            config::CLIENT_EXE_NAME,
        )
    }

    /// Find the program. This is the first part of a start. It starts
    /// nothing.
    pub fn program(&self) -> Result<PathBuf, InstallsError> {
        riot_installs::read_installs(&self.installs_path)?.client_path(&self.exe_name)
    }
}

/// An error for a start that fails before a call of the system.
const NOT_STARTED: StartError = StartError { os_code: None };

impl ClientStarter for RiotClientStarter {
    fn check(&self) -> Result<(), StartError> {
        self.program().map(|_| ()).map_err(|_| NOT_STARTED)
    }

    fn start_home(&self) -> Result<(), StartError> {
        create_detached(&self.program().map_err(|_| NOT_STARTED)?, &[])
    }

    fn start(&self, game: Game, args: &[String]) -> Result<(), StartError> {
        // The core gives the arguments. The game only selects them there.
        let _ = game;
        let program = self.program().map_err(|_| NOT_STARTED)?;
        create_detached(&program, args)
    }
}

/// Quote one argument for a Windows command line. The rules are the ones of
/// `CommandLineToArgvW`: a quote needs a backslash, and the backslashes
/// before a quote double.
pub fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\u{b}', '"']) {
        return arg.to_owned();
    }
    let mut quoted = String::with_capacity(arg.len() + 2);
    quoted.push('"');
    let mut backslashes = 0_usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                quoted.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                quoted.push('"');
                backslashes = 0;
            }
            other => {
                quoted.extend(std::iter::repeat_n('\\', backslashes));
                quoted.push(other);
                backslashes = 0;
            }
        }
    }
    // The backslashes before the closing quote double.
    quoted.extend(std::iter::repeat_n('\\', backslashes * 2));
    quoted.push('"');
    quoted
}

/// Make the command line: the quoted program, then the quoted arguments.
pub fn command_line(program: &Path, args: &[String]) -> String {
    let mut line = quote_arg(&program.to_string_lossy());
    for arg in args {
        line.push(' ');
        line.push_str(&quote_arg(arg));
    }
    line
}

/// A text as a UTF-16 string with the end zero. A zero in the text is an
/// error, because it would end the string early.
fn wide(text: &std::ffi::OsStr) -> Option<Vec<u16>> {
    let mut units: Vec<u16> = text.encode_wide().collect();
    if units.contains(&0) {
        return None;
    }
    units.push(0);
    Some(units)
}

/// Close a handle. The function ignores a failure.
fn close(handle: HANDLE) {
    // SAFETY: The handle comes from CreateProcessW and the caller closes it
    // one time.
    let _ = unsafe { CloseHandle(handle) };
}

/// Start a program with no inherited handle, no console and no shell. The
/// working folder is the folder of the program.
pub fn create_detached(program: &Path, args: &[String]) -> Result<(), StartError> {
    let folder = program.parent().ok_or(NOT_STARTED)?;
    let program_wide = wide(program.as_os_str()).ok_or(NOT_STARTED)?;
    let folder_wide = wide(folder.as_os_str()).ok_or(NOT_STARTED)?;
    let mut line = wide(std::ffi::OsStr::new(&command_line(program, args))).ok_or(NOT_STARTED)?;

    let startup = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut info = PROCESS_INFORMATION::default();
    let flags: PROCESS_CREATION_FLAGS =
        DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_UNICODE_ENVIRONMENT;
    // SAFETY: `program_wide`, `folder_wide` and `line` are strings with an
    // end zero. They live longer than the call. `line` is a buffer that the
    // function can change, as the function needs. `startup` has `cb` set.
    // `info` is a valid value that the function fills. The security
    // attributes and the environment are null. `bInheritHandles` is false.
    let result = unsafe {
        CreateProcessW(
            PCWSTR(program_wide.as_ptr()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            flags,
            None,
            PCWSTR(folder_wide.as_ptr()),
            &startup,
            &mut info,
        )
    };
    match result {
        Ok(()) => {
            close(info.hThread);
            close(info.hProcess);
            Ok(())
        }
        Err(error) => {
            let code = error.code().0;
            let os_code = if (code as u32) >> 16 == 0x8007 {
                code & 0xFFFF
            } else {
                code
            };
            Err(StartError {
                os_code: Some(os_code),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, Instant};

    #[test]
    fn a_plain_argument_has_no_quotes() {
        assert_eq!(
            quote_arg("--launch-product=valorant"),
            "--launch-product=valorant"
        );
        assert_eq!(quote_arg("a"), "a");
    }

    #[test]
    fn an_empty_argument_and_a_space_get_quotes() {
        assert_eq!(quote_arg(""), "\"\"");
        assert_eq!(quote_arg("a b"), "\"a b\"");
        assert_eq!(quote_arg("a\tb"), "\"a\tb\"");
    }

    #[test]
    fn a_quote_and_backslashes_follow_the_windows_rules() {
        assert_eq!(quote_arg("a\"b"), "\"a\\\"b\"");
        assert_eq!(quote_arg("a b\\"), "\"a b\\\\\"");
        assert_eq!(quote_arg("a\\\"b"), "\"a\\\\\\\"b\"");
        // A backslash that no quote follows stays.
        assert_eq!(quote_arg("a\\b c"), "\"a\\b c\"");
    }

    #[test]
    fn the_command_line_quotes_the_program_with_spaces() {
        let line = command_line(
            Path::new(r"C:\Riot Games\Riot Client\RiotClientServices.exe"),
            &[
                "--launch-product=league_of_legends".to_owned(),
                "--launch-patchline=live".to_owned(),
            ],
        );
        assert_eq!(
            line,
            "\"C:\\Riot Games\\Riot Client\\RiotClientServices.exe\" --launch-product=league_of_legends --launch-patchline=live"
        );
    }

    #[test]
    fn a_zero_in_a_text_is_refused() {
        assert!(wide(std::ffi::OsStr::new("a\0b")).is_none());
        assert_eq!(
            wide(std::ffi::OsStr::new("ab")).expect("wide"),
            vec![u16::from(b'a'), u16::from(b'b'), 0]
        );
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "bladesurge-start-test-{}-{number}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("temp folder");
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            // The new process can still use its program for a short time.
            for _ in 0..50 {
                if fs::remove_dir_all(&self.0).is_ok() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }

    /// A harmless program: the copy of `cmd.exe` under a test name. It
    /// writes the arguments and the working folder into a file, then ends.
    fn copy_of_cmd(dir: &TempDir, name: &str) -> PathBuf {
        let root = std::env::var_os("SystemRoot").expect("SystemRoot");
        let source = Path::new(&root).join("System32").join("cmd.exe");
        let copy = dir.0.join("bin").join(name);
        fs::create_dir_all(copy.parent().expect("parent")).expect("folder");
        fs::copy(source, &copy).expect("copy of cmd");
        copy
    }

    fn wait_for_file(path: &Path) -> Option<String> {
        let limit = Instant::now() + Duration::from_secs(10);
        while Instant::now() < limit {
            // The file is complete when the line end is there.
            if let Ok(text) = fs::read_to_string(path)
                && text.contains("BS_DONE")
            {
                return Some(text);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    }

    /// The arguments for the copy of `cmd`: write the working folder and a
    /// marker into `out.txt`. The file name is relative, so it is in the
    /// working folder of the new process.
    fn cmd_args() -> Vec<String> {
        vec![
            "/c".to_owned(),
            "cd > out.txt & echo BS_DONE >> out.txt".to_owned(),
        ]
    }

    #[test]
    fn the_program_starts_with_its_folder_as_the_working_folder() {
        let dir = TempDir::new();
        let program = copy_of_cmd(&dir, "bladesurge-test-start.exe");
        let folder = program.parent().expect("parent");
        create_detached(&program, &cmd_args()).expect("start");
        let text = wait_for_file(&folder.join("out.txt")).expect("the program ran");
        // The file is in the folder of the program, and the first line is
        // this folder: the working folder is the folder of the program.
        let first = text.lines().next().expect("line").to_lowercase();
        assert_eq!(first, folder.to_string_lossy().to_lowercase(), "{text}");
    }

    #[test]
    fn the_new_process_runs_without_a_console_and_to_the_end() {
        let dir = TempDir::new();
        let program = copy_of_cmd(&dir, "bladesurge-test-handles.exe");
        create_detached(&program, &cmd_args()).expect("start");
        let out = program.parent().expect("parent").join("out.txt");
        assert!(wait_for_file(&out).is_some());
    }

    #[test]
    fn a_program_that_does_not_exist_gives_an_error_with_a_code() {
        let dir = TempDir::new();
        let error = create_detached(&dir.0.join("none.exe"), &[]).unwrap_err();
        assert_eq!(error.os_code, Some(2));
    }

    #[test]
    fn the_starter_refuses_a_wrong_file_name_and_a_missing_list() {
        let dir = TempDir::new();
        let starter = RiotClientStarter::new(dir.0.join("none.json"), "x.exe");
        assert_eq!(starter.program().unwrap_err(), InstallsError::Missing);
        let args = vec!["--a".to_owned()];
        assert_eq!(starter.start(Game::Lol, &args), Err(NOT_STARTED));
        // A list with a program of another name.
        let other = copy_of_cmd(&dir, "Other.exe");
        let list = dir.0.join("list.json");
        fs::write(
            &list,
            serde_json::json!({ "rc_live": other.to_string_lossy().replace('\\', "/") })
                .to_string(),
        )
        .expect("write");
        let starter = RiotClientStarter::new(list, "bladesurge-test-name.exe");
        assert_eq!(
            starter.program().unwrap_err(),
            InstallsError::WrongClientName
        );
        assert_eq!(starter.start(Game::Valorant, &args), Err(NOT_STARTED));
    }

    #[test]
    fn the_check_finds_the_program_and_starts_nothing() {
        let dir = TempDir::new();
        let program = copy_of_cmd(&dir, "bladesurge-test-check.exe");
        let list = dir.0.join("list.json");
        // No list: the check fails.
        let starter = RiotClientStarter::new(list.clone(), "bladesurge-test-check.exe");
        assert_eq!(starter.check(), Err(NOT_STARTED));
        fs::write(
            &list,
            serde_json::json!({ "rc_live": program.to_string_lossy().replace('\\', "/") })
                .to_string(),
        )
        .expect("write");
        assert_eq!(starter.check(), Ok(()));
        // A wrong name fails.
        let starter = RiotClientStarter::new(list, "other-name.exe");
        assert_eq!(starter.check(), Err(NOT_STARTED));
        // The check started nothing: the program has not written its file.
        std::thread::sleep(Duration::from_millis(300));
        assert!(!program.parent().expect("parent").join("out.txt").exists());
    }

    #[test]
    fn the_starter_starts_the_program_of_the_list() {
        let dir = TempDir::new();
        let program = copy_of_cmd(&dir, "bladesurge-test-listed.exe");
        let list = dir.0.join("list.json");
        fs::write(
            &list,
            serde_json::json!({
                "rc_live": dir.0.join("missing.exe").to_string_lossy().replace('\\', "/"),
                "rc_default": program.to_string_lossy().replace('\\', "/"),
            })
            .to_string(),
        )
        .expect("write");
        let starter = RiotClientStarter::new(list, "bladesurge-test-listed.exe");
        assert_eq!(
            starter.program().expect("program"),
            PathBuf::from(program.to_string_lossy().replace('\\', "/"))
        );
        starter.start(Game::Lol, &cmd_args()).expect("start");
        let out = program.parent().expect("parent").join("out.txt");
        assert!(wait_for_file(&out).is_some());
    }

    #[test]
    fn the_real_name_comes_from_the_config() {
        let starter = RiotClientStarter::from_program_data(Path::new("C:\\synthetic"));
        assert_eq!(starter.exe_name, config::CLIENT_EXE_NAME);
        assert!(starter.installs_path.ends_with(config::INSTALLS_PATH));
    }
}
