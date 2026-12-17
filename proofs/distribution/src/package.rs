//! Sign two fixed ZIP entries. Extract to memory only after verification.
use std::fs::{self, File};
use std::io::{self, Cursor, Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};
use zipsign_api::{SigningKey, sign::copy_and_sign_zip};

const ARCHIVE: &str = "fixture-0.1.1-windows-x64.zip";
const MANIFEST: &str = "distribution-proof\n0.1.1\nwindows-x64\nvault=1..1\nprefs=1..1\n";
const EXE: &str = "fixture.exe";
const LIMIT: u64 = 4 * 1024 * 1024;
const REPARSE: u32 = 0x400;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn plain(path: &Path) -> io::Result<()> {
    if path.symlink_metadata()?.file_attributes() & REPARSE != 0 {
        return Err(io::Error::other("reparse point"));
    }
    Ok(())
}

pub fn read_lease(path: &Path) -> io::Result<File> {
    plain(path)?;
    File::options().read(true).share_mode(1).open(path)
}

fn make(
    manifest: &str,
    name: &str,
    payload: &[u8],
    extra: bool,
    key: Option<&SigningKey>,
) -> Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let opt = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file("identity", opt)?;
    zip.write_all(manifest.as_bytes())?;
    zip.start_file(name, opt)?;
    zip.write_all(payload)?;
    if extra {
        zip.start_file("unexpected.dll", opt)?;
    }
    let mut raw = zip.finish()?;
    let Some(key) = key else {
        return Ok(raw.into_inner());
    };
    raw.set_position(0);
    let mut out = Cursor::new(Vec::new());
    copy_and_sign_zip(
        &mut raw,
        &mut out,
        std::slice::from_ref(key),
        Some(ARCHIVE.as_bytes()),
    )?;
    Ok(out.into_inner())
}

fn part(zip: &mut ZipArchive<File>, idx: usize, name: &str, max: u64) -> Result<Vec<u8>> {
    let entry = zip.by_index(idx)?;
    if entry.name_raw() != name.as_bytes()
        || !entry.is_file()
        || entry.is_symlink()
        || entry.encrypted()
        || entry.compression() != CompressionMethod::Stored
        || entry.size() > max
    {
        return Err("unexpected entry".into());
    }
    let size = entry.size();
    let mut bytes = Vec::new();
    entry.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != size {
        return Err("length mismatch".into());
    }
    Ok(bytes)
}

fn open(
    path: &Path,
    keys: &[self_update::VerifyingKey],
    current: (u16, u16, u16),
) -> Result<Vec<u8>> {
    if keys.is_empty()
        || current >= (0, 1, 1)
        || path.file_name().and_then(|n| n.to_str()) != Some(ARCHIVE)
    {
        return Err("missing trust or wrong request".into());
    }
    plain(path.parent().ok_or("no parent")?)?;
    let file = read_lease(path)?;
    if file.metadata()?.len() > LIMIT {
        return Err("archive too large".into());
    }
    self_update::update::verify_signature(path, keys)?;
    let mut zip = ZipArchive::new(file)?;
    if zip.len() != 2 || part(&mut zip, 0, "identity", 256)? != MANIFEST.as_bytes() {
        return Err("wrong package".into());
    }
    part(&mut zip, 1, EXE, LIMIT - 4096)
}

// The test seeds are public. The proof never accepts an external package or key.
pub fn exercise(dir: &Path, payload: &[u8]) -> Vec<u8> {
    let key = SigningKey::from_bytes(&[7; 32]);
    let other = SigningKey::from_bytes(&[9; 32]);
    let keys = [key.verifying_key().to_bytes()];
    let path = dir.join(ARCHIVE);
    let valid = make(MANIFEST, EXE, payload, false, Some(&key)).unwrap();
    let reject = |label: &str, bytes: &[u8]| {
        fs::write(&path, bytes).unwrap();
        assert!(open(&path, &keys, (0, 1, 0)).is_err(), "{label}");
        println!("PASS reject {label}");
    };
    reject(
        "unsigned",
        &make(MANIFEST, EXE, payload, false, None).unwrap(),
    );
    assert!(self_update::update::verify_signature(&path, &[]).is_ok());
    assert!(open(&path, &[], (0, 1, 0)).is_err());
    println!("PASS reject empty key list");
    reject(
        "wrong key",
        &make(MANIFEST, EXE, payload, false, Some(&other)).unwrap(),
    );
    let mut changed = valid.clone();
    changed[valid.len() / 2] ^= 1;
    reject("changed bytes", &changed);
    reject("interrupted download", &valid[..valid.len() / 2]);
    reject("oversized download", &vec![0; LIMIT as usize + 1]);
    reject(
        "oversized entry",
        &make(
            MANIFEST,
            EXE,
            &vec![0; LIMIT as usize - 4000],
            false,
            Some(&key),
        )
        .unwrap(),
    );
    for (field, wrong) in [
        ("distribution-proof", "other"),
        ("0.1.1", "0.0.1"),
        ("windows-x64", "windows-arm64"),
        ("vault=1..1", "vault=2..3"),
        ("prefs=1..1", "prefs=2..3"),
    ] {
        reject(
            wrong,
            &make(
                &MANIFEST.replace(field, wrong),
                EXE,
                payload,
                false,
                Some(&key),
            )
            .unwrap(),
        );
    }
    for name in [
        "../escape.exe",
        "C:/other.exe",
        "fixture.exe:other",
        "folder\\bad.exe",
    ] {
        reject(
            name,
            &make(MANIFEST, name, payload, false, Some(&key)).unwrap(),
        );
    }
    reject(
        "extra file",
        &make(MANIFEST, EXE, payload, true, Some(&key)).unwrap(),
    );
    fs::write(&path, valid).unwrap();
    assert!(open(&path, &keys, (0, 1, 1)).is_err());
    assert!(open(&path, &keys, (0, 1, 2)).is_err());
    let data = open(&path, &keys, (0, 1, 0)).unwrap();
    assert_eq!(data.as_slice(), payload, "signed payload");
    println!("PASS signed upgrade, replay and downgrade checks");
    data
}
