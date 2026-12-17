//! Windows-only proof for issue 35. Never use these keys in the app.
mod install;
mod package;
#[path = "../../../crates/bladesurge/src/single_instance.rs"]
mod single_instance;

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(c: &mut Command) {
    let status = c.status().expect("start the test command");
    assert!(status.success(), "command failed: {status}");
}

fn fixture(root: &Path, version: &str, out: &str) -> Vec<u8> {
    run(Command::new("rustc")
        .arg("--edition=2024")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("fixture.rs"))
        .env("FIXTURE_VERSION", version)
        .args(["-C", "opt-level=s", "-C", "strip=symbols", "-o"])
        .arg(root.join(out)));
    fs::read(root.join(out)).unwrap()
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let first = args.next().expect("supply the path to makensis.exe");
    if first == "--lock" {
        let name = args.next().unwrap().into_string().unwrap();
        assert!(name.starts_with("Local\\BladesurgeProof-"));
        if single_instance::acquire(&name).is_none() {
            std::process::exit(10)
        }
        return;
    }
    const { assert!(cfg!(target_arch = "x86_64")) };
    let compiler = PathBuf::from(first).canonicalize().unwrap();
    let version = Command::new(&compiler).arg("/VERSION").output().unwrap();
    assert_eq!(String::from_utf8_lossy(&version.stdout).trim(), "v3.13");
    let temp = tempfile::Builder::new()
        .prefix("Bladesurge proof Ω ")
        .tempdir()
        .unwrap();
    let root = temp.path();
    let data = root.join("user data.bin");
    fs::write(&data, b"synthetic data").unwrap();
    let old = fixture(root, "0.1.0", "old.exe");
    let new = fixture(root, "0.1.1", "new.exe");
    assert_ne!(old, new);
    fs::write(root.join("fixture.nsi"), include_bytes!("../fixture.nsi")).unwrap();
    run(Command::new(compiler)
        .current_dir(root)
        .args(["/V2", "fixture.nsi"]));
    run(Command::new(root.join("proof-package.exe"))
        .current_dir(root)
        .arg("/S"));
    let dir = root.join("Installed app");
    install::health(&dir, &old, "0.1.0", "ok").unwrap();
    println!("PASS per-user NSIS install and first launch");
    let link = root.join("junction");
    run(Command::new("powershell.exe").current_dir(root).args(["-NoProfile","-NonInteractive","-Command",
        "$ErrorActionPreference='Stop'; New-Item -ItemType Junction -Path 'junction' -Target (Resolve-Path -LiteralPath 'Installed app').Path | Out-Null"]));
    assert!(package::plain(&link).is_err());
    assert!(install::reject_link(&link, &old, &new));
    fs::remove_dir(link).unwrap();
    println!("PASS reject junction");
    let verified = package::exercise(root, &new);
    install::health(&dir, &old, "0.1.0", "ok").unwrap();
    assert_eq!(fs::read(&data).unwrap(), b"synthetic data");
    let ns = format!("BladesurgeProof-{}", std::process::id());
    install::locks(&ns);
    install::exercise(&dir, &old, &verified, &data, &ns);
    let remove = dir.join("remove.exe");
    run(Command::new(&remove)
        .current_dir(root)
        .arg("/S")
        .raw_arg(format!("_?={}", dir.display())));
    assert!(!dir.join("fixture.exe").try_exists().unwrap());
    assert_eq!(fs::read(data).unwrap(), b"synthetic data");
    println!("PASS uninstall removes the app and preserves separate data");
    temp.close().unwrap();
}
