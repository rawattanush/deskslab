//! The update itself: somebody presses Update, and the rest happens without another question.
//!
//! The new version comes from this project's releases on GitHub. That alone does not make it good, so next to it is a small
//! text, the seal, with its version, size and SHA-256, signed with a key that is not on GitHub. Neither somebody between
//! this PC and GitHub nor somebody who got into the project's account can make one. Only a file that is, to the last
//! byte, what the seal says is ever started; anything else is deleted, and the version that is there stays.
//!
//! The new version then sets itself up (`--renew`), the same way as one that was downloaded by hand.

use super::*;
use crate::setup::{patiently, State, Turn};
use std::fs::{self, File};
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Instant;
use windows::Win32::Security::Cryptography::*;

type Said<T> = std::result::Result<T, String>;

/// What people see while it goes on.
pub const STEPS: [&str; 3] = ["Downloading the new version", "Checking that it is genuine", "Starting it"];

/// The public half of the key that signs releases. The other half is with the maintainer: not on GitHub, not on a server.
#[rustfmt::skip]
const KEY: [u8; 64] = [
    0x2a, 0x31, 0x07, 0x59, 0x01, 0x8a, 0x32, 0xfe, 0x99, 0x1b, 0x88, 0xfd, 0xf6, 0x9f, 0xdc, 0x3e,
    0x70, 0x82, 0xc0, 0xe0, 0xea, 0x46, 0x64, 0x92, 0x51, 0xe5, 0x74, 0xef, 0xdf, 0x7f, 0x87, 0x23,
    0xa5, 0xa4, 0x82, 0x80, 0x71, 0x1f, 0x32, 0xce, 0xaa, 0x03, 0xdf, 0x67, 0x6d, 0xdd, 0xf4, 0x47,
    0x2e, 0x9a, 0xad, 0x9e, 0x2f, 0x12, 0x8a, 0x2a, 0x05, 0xa4, 0x80, 0x0c, 0xd7, 0x45, 0x61, 0x1d,
];

/// Behind it: the version, and one of the two names below.
const FILES: &str = "/rawattanush/deskslab/releases/download/v";
const PROGRAM: &str = "Deskslab.exe";
const SEAL: &str = "Deskslab.exe.sig";
/// GitHub sends downloads on to a server of its own with a name that ends like this.
const STORE: &str = ".githubusercontent.com";
/// No version of Deskslab will ever be larger.
const MOST: u64 = 256 << 20;
/// Enough for a slow line; after that, something is wrong.
const LONGEST: Duration = Duration::from_secs(3600);
const SILENCE: i32 = 20_000;

const NOT_GENUINE: &str = "What arrived is not a genuine Deskslab, so it was deleted.";

// ------------------------------------------------------------------ the seal

#[derive(Clone, Copy, PartialEq, Debug)]
struct Seal {
    version: Version,
    size: u64,
    sha256: [u8; 32],
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex<const N: usize>(s: &str) -> Option<[u8; N]> {
    let mut out = [0; N];
    if s.len() != 2 * N || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

impl Seal {
    /// What is signed. The first line keeps a signature for something else from counting here.
    fn text(&self) -> String {
        format!("deskslab-update 1\nversion={}\nsize={}\nsha256={}\n", self.version, self.size, hex(&self.sha256))
    }

    /// There is one way to write a seal; a single letter more or less, and it is none.
    fn read(file: &[u8], key: &[u8; 64]) -> Option<Self> {
        let file = std::str::from_utf8(file).ok()?;
        let value = |name: &str| file.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix('='));
        let seal = Self {
            version: Version::parse(value("version")?)?,
            size: value("size")?.parse().ok().filter(|n| (1..=MOST).contains(n))?,
            sha256: unhex(value("sha256")?)?,
        };
        let (text, signature) = (seal.text(), unhex::<64>(value("signature")?)?);
        let whole = file == format!("{text}signature={}\n", hex(&signature));
        (whole && signed(text.as_bytes(), &signature, key)).then_some(seal)
    }
}

struct Hash(BCRYPT_HASH_HANDLE);

impl Hash {
    fn new() -> Option<Self> {
        let mut h = BCRYPT_HASH_HANDLE::default();
        unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0) }.is_ok().then_some(Self(h))
    }

    fn add(&mut self, bytes: &[u8]) -> Option<()> {
        unsafe { BCryptHashData(self.0, bytes, 0) }.is_ok().then_some(())
    }

    fn end(self) -> Option<[u8; 32]> {
        let mut out = [0; 32];
        unsafe { BCryptFinishHash(self.0, &mut out, 0) }.is_ok().then_some(out)
    }
}

impl Drop for Hash {
    fn drop(&mut self) {
        let _ = unsafe { BCryptDestroyHash(self.0) };
    }
}

/// Is this the signature of `text` (ECDSA with P-256 and SHA-256)? Every error counts as no.
fn signed(text: &[u8], signature: &[u8; 64], key: &[u8; 64]) -> bool {
    let Some(hash) = Hash::new().and_then(|mut h| h.add(text).and_then(|_| h.end())) else { return false };
    let mut blob = Vec::with_capacity(72);
    blob.extend(BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes());
    blob.extend(32u32.to_le_bytes());
    blob.extend(key);
    unsafe {
        let (none, mut k) = (BCRYPT_KEY_HANDLE::default(), BCRYPT_KEY_HANDLE::default());
        let kind = BCRYPT_ECCPUBLIC_BLOB;
        if BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, none, kind, &mut k, &blob, 0).0 != 0 {
            return false;
        }
        let r = BCryptVerifySignature(k, None, &hash, signature, BCRYPT_FLAGS(0));
        let _ = BCryptDestroyKey(k);
        r.0 == 0
    }
}

// ------------------------------------------------------------------ downloading

#[derive(Clone, PartialEq, Debug)]
struct Place {
    host: String,
    port: u16,
    path: String,
    flags: WINHTTP_OPEN_REQUEST_FLAGS,
}

impl Place {
    fn github(version: Version, name: &str) -> Self {
        let host = unsafe { HOST.to_string() }.unwrap_or_default();
        let (port, flags) = (INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_FLAG_SECURE);
        Self { host, port, path: format!("{FILES}{version}/{name}"), flags }
    }

    /// Where GitHub sends a download on to: HTTPS, and one of its own servers. Nothing else will do.
    fn store(location: &[u16]) -> Option<Self> {
        let to = String::from_utf16(location).ok()?;
        let (host, path) = to.strip_prefix("https://")?.split_once('/')?;
        let name = host.strip_suffix(STORE)?;
        let plain = !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        let clean = path.bytes().all(|b| b.is_ascii_graphic() && b != b'\\' && b != b'#');
        let (port, flags) = (INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_FLAG_SECURE);
        (plain && clean).then(|| Self { host: host.into(), port, path: format!("/{path}"), flags })
    }
}

fn trouble(e: &Error) -> String {
    if offline(e) {
        return "GitHub did not answer. Is this PC online?".into();
    }
    format!("The connection to GitHub failed (error {}).", e.code().0 & 0xFFFF)
}

/// Read one file, piece by piece, and no more than `most` bytes of it.
fn read(from: &Place, most: u64, until: Instant, take: &mut dyn FnMut(&[u8]) -> Said<()>) -> Said<()> {
    let mut from = from.clone();
    for _ in 0..2 {
        let (host, path) = (HSTRING::from(&from.host), HSTRING::from(&from.path));
        let (h, p) = (PCWSTR(host.as_ptr()), PCWSTR(path.as_ptr()));
        let reply = send(w!("GET"), h, from.port, p, from.flags, SILENCE).map_err(|e| trouble(&e))?;
        match reply.status().map_err(|e| trouble(&e))? {
            200 => {
                let (mut buf, mut got) = (vec![0; 64 << 10], 0);
                loop {
                    let n = reply.read(&mut buf).map_err(|e| trouble(&e))?;
                    if n == 0 {
                        return Ok(());
                    }
                    got += n as u64;
                    if got > most {
                        return Err(NOT_GENUINE.into());
                    }
                    if Instant::now() > until {
                        return Err("The download took too long.".into());
                    }
                    take(&buf[..n])?;
                }
            }
            s if is_redirect(s) => {
                let to = reply.location::<4096>().map_err(|e| trouble(&e))?;
                from = Place::store(&to).ok_or("The download was sent on to a place that is not GitHub's.")?;
            }
            404 => return Err("This version can't be installed by itself.".into()),
            s => return Err(format!("GitHub could not send the file (answer {s}).")),
        }
    }
    Err("The download was sent on once too often.".into())
}

/// `%LOCALAPPDATA%\Deskslab\update\1.2.3\Deskslab.exe`. Each version has a folder of its own, because the one before may
/// still be open, and the name stays, because that is how Deskslab knows its own windows.
fn folder() -> PathBuf {
    paths().data.join("update")
}

/// A folder of ours has to be a real one: what leads elsewhere is left alone.
fn is_real(dir: &Path) -> bool {
    fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
}

fn make(dir: &Path) -> std::io::Result<()> {
    match fs::create_dir(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => Err(e),
        _ if is_real(dir) => Ok(()),
        _ => Err(std::io::Error::other(format!("{} is not a folder", dir.display()))),
    }
}

/// Delete what was downloaded, and the folder for downloads when nothing else is in it. Only the one file with our name,
/// never a folder with something else in it.
fn forget(dir: &Path) {
    // from the outside in: seen through a folder that leads elsewhere, everything behind it looks real
    let Some(all) = dir.parent().filter(|d| is_real(d)) else { return };
    if is_real(dir) {
        let _ = fs::remove_file(dir.join(PROGRAM));
        let _ = fs::remove_dir(dir);
    }
    let _ = fs::remove_dir(all);
}

fn my_turn_to_download() -> Option<Turn> {
    Turn::at(w!("Local\\Deskslab.Download"), 0)
}

/// Delete earlier downloads. One that is still open stays until the next time.
pub fn clear() {
    let all = folder();
    if !is_real(&all) {
        return;
    }
    let Some(_turn) = my_turn_to_download() else { return };
    for e in fs::read_dir(&all).into_iter().flatten().flatten() {
        if e.file_name().to_str().is_some_and(|n| Version::parse(n).is_some()) {
            forget(&e.path());
        }
    }
    let _ = fs::remove_dir(&all);
}

/// For removing Deskslab: an error as long as a downloaded version is still open.
pub fn folder_is_gone() -> std::io::Result<()> {
    clear();
    let left = |d: PathBuf| fs::remove_file(d.join(PROGRAM));
    let versions = fs::read_dir(folder()).into_iter().flatten().flatten().map(|e| e.path());
    versions.filter(|d| is_real(&folder()) && is_real(d) && d.join(PROGRAM).exists()).try_for_each(left)
}

fn not_saved(e: std::io::Error) -> String {
    format!("The new version could not be saved: {e}")
}

/// Download one version and check it. What comes back is the file, held so that nobody can change it.
fn load(
    from: impl Fn(&str) -> Place,
    version: Version,
    key: &[u8; 64],
    dir: &Path,
    tell: &mut dyn FnMut(usize, State),
) -> Said<File> {
    let until = Instant::now() + LONGEST;
    let mut seal = vec![];
    read(&from(SEAL), 1024, until, &mut |b| {
        seal.extend(b);
        Ok(())
    })?;
    // an old seal played back, or that of another version, is no good either
    let seal = Seal::read(&seal, key).filter(|s| s.version == version).ok_or(NOT_GENUINE)?;

    dir.parent().map_or(Ok(()), make).and_then(|_| make(dir)).map_err(not_saved)?;
    let to = dir.join(PROGRAM);
    let _ = fs::remove_file(&to);
    let mut file = File::options().write(true).create_new(true).share_mode(0).open(&to).map_err(not_saved)?;
    file.set_len(seal.size).map_err(not_saved)?; // a full disk shows now, not after ten minutes
    let (mut got, mut shown) = (0u64, u64::MAX);
    read(&from(PROGRAM), seal.size, until, &mut |b| {
        got += b.len() as u64;
        if got >> 20 != shown {
            shown = got >> 20;
            tell(0, State::Megabytes(shown as usize, (seal.size >> 20) as usize));
        }
        file.write_all(b).map_err(not_saved)
    })?;
    if got != seal.size {
        return Err("The download stopped before the end.".into());
    }
    file.sync_all().map_err(not_saved)?;
    drop(file);
    tell(0, State::Done);

    tell(1, State::Working(0, 0));
    // read again from the disk: this is what will be started. Others may read it meanwhile, not change or delete it
    let file = patiently(|| File::options().read(true).share_mode(1).open(&to)).map_err(not_saved)?;
    if !is_what_was_sealed(&file, &seal) {
        return Err(NOT_GENUINE.into());
    }
    tell(1, State::Done);
    Ok(file)
}

fn is_what_was_sealed(mut file: &File, seal: &Seal) -> bool {
    let Some(mut hash) = Hash::new() else { return false };
    let (mut buf, mut size) = (vec![0; 1 << 20], 0);
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) if hash.add(&buf[..n]).is_some() => size += n as u64,
            _ => return false,
        }
    }
    size == seal.size && hash.end() == Some(seal.sha256)
}

// ------------------------------------------------------------------ the whole way

/// Start the new version and wait until its window is there. From then on it does the rest, and closes this one.
fn start(exe: &Path) -> Said<()> {
    let run = || std::process::Command::new(exe).arg("--renew").current_dir(&paths().install).spawn();
    let mut new = patiently(run).map_err(|e| format!("Windows did not start the new version: {e}"))?;
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(60) {
        if setup::has_window(new.id()) {
            return Ok(());
        }
        if let Ok(Some(code)) = new.try_wait() {
            return Err(format!("The new version ended at once ({code})."));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // it has not begun to change anything: its window comes first
    let _ = new.kill();
    let _ = new.wait();
    Err("The new version did not open.".into())
}

/// Get the latest version and hand over to it. `tell`: which of the `STEPS`, and how far it is.
/// `false`: this is the latest version already. After an error everything is as it was.
pub fn get(tell: &mut dyn FnMut(usize, State)) -> Said<bool> {
    if setup::elevated() {
        return Err(
            "Deskslab was opened with administrator rights. Close it, open it from the Start menu, and try again."
                .into(),
        );
    }
    if !wanted() {
        return Err("The update notice is switched off, so Deskslab does not go online.".into());
    }
    let _turn = my_turn_to_download().ok_or("Another window of Deskslab is updating already.")?;
    tell(0, State::Working(0, 0));
    // what was latest this morning may not be any more
    if !ask_now() {
        let why = "GitHub did not answer. Is this PC online?";
        log::note(&format!("did not update: {why}"));
        return Err(why.into());
    }
    let Some(version) = news() else { return Ok(false) };
    log::note(&format!("getting version {version}"));
    let dir = folder().join(version.to_string());
    let r = load(|name| Place::github(version, name), version, &KEY, &dir, tell).and_then(|held| {
        tell(2, State::Working(0, 0));
        let r = start(&dir.join(PROGRAM));
        drop(held); // until here, nobody could put another file in its place
        r
    });
    if let Err(e) = &r {
        forget(&dir);
        log::note(&format!("did not update: {e}"));
    }
    r.map(|_| true)
}

#[cfg(test)]
mod tests;
