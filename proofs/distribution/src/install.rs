//! Faults affect only a temporary installation of the synthetic app.
use crate::{
    package::{plain, read_lease},
    single_instance,
};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const START_LIMIT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(20);
const APP: &str = "fixture.exe";
const BACKUP: &str = "previous.exe";
const STAGE: &str = "stage.exe";

fn check(path: &Path, expected: &[u8]) -> io::Result<File> {
    let mut lease = read_lease(path)?;
    let mut read = Vec::new();
    (&mut lease)
        .take(expected.len() as u64 + 1)
        .read_to_end(&mut read)?;
    if read != expected {
        return Err(io::Error::other("unexpected staged bytes"));
    }
    Ok(lease)
}

pub fn health(dir: &Path, bytes: &[u8], version: &str, mode: &str) -> io::Result<()> {
    let exe = dir.join(APP);
    let _lease = check(&exe, bytes)?;
    let mut child = Command::new(exe).arg(mode).stdout(Stdio::piped()).spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            let mut out = String::new();
            child.stdout.take().unwrap().read_to_string(&mut out)?;
            if status.success() && out.trim() == version {
                return Ok(());
            }
            return Err(io::Error::other("startup failed"));
        }
        if start.elapsed() >= START_LIMIT {
            let _ = child.kill();
            child.wait()?;
            return Err(io::Error::new(io::ErrorKind::TimedOut, "startup timeout"));
        }
        thread::sleep(POLL);
    }
}

fn write_new(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut f = File::create_new(path)?;
    f.write_all(data)?;
    f.sync_all()
}

// A retained backup marks a transaction that has not committed.
// This test keeps both trusted fixture images in memory for comparison.
fn recover(dir: &Path, old: &[u8]) -> io::Result<()> {
    plain(dir)?;
    let backup = dir.join(BACKUP);
    if backup.try_exists()? {
        drop(check(&backup, old)?);
        fs::rename(backup, dir.join(APP))?;
    }
    let stage = dir.join(STAGE);
    if stage.try_exists()? {
        plain(&stage)?;
        fs::remove_file(stage)?
    }
    health(dir, old, "0.1.0", "ok")
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Fault {
    Locked,
    Denied,
    NoSpace,
    Partial,
    Changed,
    ChangedAfterCheck,
    BeforeReplace,
    AfterReplace,
    BadStart,
    Timeout,
    Success,
}

fn update(dir: &Path, old: &[u8], new: &[u8], fault: Fault) -> io::Result<()> {
    plain(dir)?;
    let live = dir.join(APP);
    let backup = dir.join(BACKUP);
    let stage = dir.join(STAGE);
    let old_guard = check(&live, old)?;
    let available = if fault == Fault::NoSpace { 0 } else { u64::MAX };
    if available < (old.len() + new.len()) as u64 {
        return Err(io::Error::from(io::ErrorKind::StorageFull));
    }
    if fault == Fault::Denied {
        // A real Windows deny-write handle on the staging file.
        write_new(&stage, b"")?;
        let _blocked = read_lease(&stage)?;
        File::options().write(true).open(&stage)?;
        panic!("Windows allowed the write");
    }
    if fault == Fault::Partial {
        write_new(&stage, &new[..new.len() / 2])?;
        return Err(io::ErrorKind::Interrupted.into());
    }
    write_new(&stage, new)?;
    if fault == Fault::Changed {
        fs::write(&stage, b"changed")?
    }
    drop(check(&stage, new)?);
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(old)?;
    tmp.as_file().sync_all()?;
    drop(tmp.persist_noclobber(&backup)?);
    if fault == Fault::BeforeReplace {
        return Err(io::ErrorKind::Interrupted.into());
    }
    if fault == Fault::ChangedAfterCheck {
        fs::write(&stage, b"wrong bytes after the first check")?;
    }
    drop(check(&stage, new)?);
    drop(old_guard);
    fs::rename(&stage, &live)?;
    if fault == Fault::AfterReplace {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let mode = match fault {
        Fault::BadStart => "fail",
        Fault::Timeout => "hang",
        _ => "ok",
    };
    health(dir, new, "0.1.1", mode)?;
    fs::remove_file(backup)?;
    Ok(())
}

pub fn reject_link(dir: &Path, old: &[u8], new: &[u8]) -> bool {
    update(dir, old, new, Fault::Success).is_err_and(|e| e.to_string() == "reparse point")
}

pub fn locks(ns: &str) {
    // Use the app's guard with private test names. A second process checks both.
    let names = [
        format!("Local\\{ns}.Instance"),
        format!("Local\\{ns}.Change"),
    ];
    let child = |name: &str| {
        Command::new(std::env::current_exe().unwrap())
            .args(["--lock", name])
            .status()
            .unwrap()
    };
    let guards = names
        .each_ref()
        .map(|name| single_instance::acquire(name).unwrap());
    for name in &names {
        assert_eq!(child(name).code(), Some(10))
    }
    drop(guards);
    for name in &names {
        assert!(child(name).success())
    }
    println!("PASS instance and account mutex contention");
}

pub fn exercise(dir: &Path, old: &[u8], new: &[u8], data: &Path, ns: &str) {
    let _one = single_instance::acquire(&format!("Local\\{ns}.Instance")).unwrap();
    let _change = single_instance::acquire(&format!("Local\\{ns}.Change")).unwrap();
    for fault in [
        Fault::Locked,
        Fault::Denied,
        Fault::NoSpace,
        Fault::Partial,
        Fault::Changed,
        Fault::ChangedAfterCheck,
        Fault::BeforeReplace,
        Fault::AfterReplace,
        Fault::BadStart,
        Fault::Timeout,
    ] {
        let lock = (fault == Fault::Locked).then(|| read_lease(&dir.join(APP)).unwrap());
        let err = update(dir, old, new, fault).expect_err("fault should block commit");
        drop(lock);
        match fault {
            Fault::Locked | Fault::Denied => {
                assert!(matches!(err.raw_os_error(), Some(5 | 32)), "{err}")
            }
            Fault::NoSpace => assert_eq!(err.kind(), io::ErrorKind::StorageFull),
            Fault::Timeout => assert_eq!(err.kind(), io::ErrorKind::TimedOut),
            Fault::BadStart => assert_eq!(err.to_string(), "startup failed"),
            Fault::Changed | Fault::ChangedAfterCheck => {
                assert_eq!(err.to_string(), "unexpected staged bytes")
            }
            _ => assert_eq!(err.kind(), io::ErrorKind::Interrupted),
        }
        recover(dir, old).unwrap();
        assert_eq!(fs::read(data).unwrap(), b"synthetic data");
        println!("PASS {fault:?}: old app runs and data is intact");
    }
    update(dir, old, new, Fault::Success).unwrap();
    health(dir, new, "0.1.1", "ok").unwrap();
    assert_eq!(fs::read(data).unwrap(), b"synthetic data");
    println!("PASS committed version 0.1.1 and second start");
}
