//! The update notice, and the update: at each start and every twelve hours, ask GitHub for the number of this project's
//! latest version. When there is a newer one and somebody presses Update, get it and start it (`fetch.rs`).
//!
//! This is the only part of Deskslab that goes online. All that can come out of a question is three small numbers. These
//! rules keep it harmless even if somebody gets between this PC and GitHub:
//!
//! * The addresses are fixed when the program is built. None is read from a file, the registry or the command line.
//! * HTTPS with Windows' own certificate check, TLS 1.2 or later. Redirects are read, never followed blindly.
//! * Nothing about the person or the PC is sent: no cookies, no sign-in, no version, no id.
//! * The answer has to be the address of a release of this very project, letter for letter, with a plain version number.
//!   Everything else is dropped.
//! * The question runs in a process of its own (`--check`) that ends within half a minute.
//! * Nothing is downloaded before somebody presses Update, nothing is started unless it carries the project's signature,
//!   and none of it happens with administrator rights or while the switch is off.

mod fetch;

pub use fetch::{clear, folder_is_gone, get, STEPS};

use crate::paths::{self, paths};
use crate::settings::Settings;
use crate::{log, setup};
use std::ffi::c_void;
use std::fmt;
use std::io::Read;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::core::*;
use windows::Win32::Foundation::{WAIT_ABANDONED, WAIT_OBJECT_0, WIN32_ERROR};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};

/// What is new, and the way to update by hand. Always this page, whatever GitHub answered.
pub const PAGE: &str = "https://github.com/rawattanush/deskslab/releases/latest";
const HOST: PCWSTR = w!("github.com");
const PATH: PCWSTR = w!("/rawattanush/deskslab/releases/latest");
/// GitHub answers with a redirect to the latest release. It has to begin like this and end with the version.
const RELEASE: &str = "https://github.com/rawattanush/deskslab/releases/tag/v";

const HOUR: u64 = 3600;
/// Starting over and over does not mean asking over and over.
const SOON: u64 = HOUR / 6;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum When {
    /// Deskslab is running: twice a day is enough.
    Due,
    /// Deskslab, or its window, has just started. Many people use their PC only now and then.
    Start,
    /// Somebody has clicked and waits for the answer.
    Now,
}

impl When {
    fn word(self) -> &'static str {
        match self {
            When::Due => "due",
            When::Start => "start",
            When::Now => "now",
        }
    }

    /// Anything else on the command line counts as the most patient one.
    fn of(word: &str) -> Self {
        [When::Start, When::Now].into_iter().find(|w| w.word() == word).unwrap_or(When::Due)
    }
}

// ------------------------------------------------------------------ versions

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version(u16, u16, u16);

impl Version {
    pub const fn new(a: u16, b: u16, c: u16) -> Self {
        Self(a, b, c)
    }

    /// Three numbers of one to four digits with dots between them, and nothing else.
    fn parse(s: &str) -> Option<Self> {
        let number = |p: &str| {
            let plain = (1..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
            (plain && (p == "0" || !p.starts_with('0'))).then(|| p.parse().ok()).flatten()
        };
        let mut parts = s.split('.');
        let v = Self(number(parts.next()?)?, number(parts.next()?)?, number(parts.next()?)?);
        parts.next().is_none().then_some(v)
    }

    /// For the tests of the side bar.
    #[cfg(test)]
    pub fn long() -> Self {
        Self(1234, 5678, 9999)
    }

    pub fn this() -> Option<Self> {
        Self::parse(env!("CARGO_PKG_VERSION"))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// The version in GitHub's answer, if it is a release of this project.
fn read_answer(location: &[u16]) -> Option<Version> {
    Version::parse(String::from_utf16(location).ok()?.strip_prefix(RELEASE)?)
}

// ------------------------------------------------------------------ what is remembered between questions

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Memory {
    /// When GitHub was last asked, and when it last answered. Seconds since 1970.
    asked: u64,
    answered: u64,
    latest: Option<Version>,
}

/// The date of this file tells the side bar that there is news.
pub fn file() -> PathBuf {
    paths().data.join("update.ini")
}

fn seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Memory {
    fn load() -> Self {
        let mut text = String::new();
        let read = std::fs::File::open(file()).and_then(|f| f.take(1024).read_to_string(&mut text));
        read.map(|_| Self::parse(&text)).unwrap_or_default()
    }

    fn parse(text: &str) -> Self {
        let mut m = Self::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            match k {
                "asked" => m.asked = v.parse().unwrap_or(0),
                "answered" => m.answered = v.parse().unwrap_or(0),
                "latest" => m.latest = Version::parse(v),
                _ => {}
            }
        }
        m
    }

    fn text(&self) -> String {
        let latest = self.latest.map(|v| format!("latest={v}\r\n")).unwrap_or_default();
        format!("asked={}\r\nanswered={}\r\n{latest}", self.asked, self.answered)
    }

    /// Does not make the folder: when it is gone, Deskslab has just been removed.
    fn save(&self) -> std::io::Result<()> {
        let new = file().with_extension(format!("new{}", std::process::id()));
        std::fs::write(&new, self.text())?;
        paths::replace(&new, &file()).inspect_err(|_| {
            let _ = std::fs::remove_file(&new);
        })
    }

    /// Twelve hours after an answer, or an hour after a question that got none; at a start sooner. A time in the future
    /// means that the clock was wrong, now or then.
    fn due(&self, when: When, now: u64) -> bool {
        let ago = |t: u64| now.checked_sub(t).unwrap_or(u64::MAX);
        match when {
            When::Due => ago(self.asked) >= HOUR && ago(self.answered) >= 12 * HOUR,
            When::Start => ago(self.asked) >= SOON,
            When::Now => true,
        }
    }

    /// The question never left this PC, perhaps because Wi-Fi was not ready yet: ten minutes until the next one, not an
    /// hour.
    fn not_connected(&mut self) {
        self.asked = self.asked.saturating_sub(HOUR - SOON);
    }

    /// Questions have gone without an answer for a week, or from the start: a proxy, or somebody who would rather have
    /// people keep an old version.
    fn unanswered(&self) -> bool {
        self.asked > self.answered.saturating_add(7 * 24 * HOUR)
    }

    fn news(&self, this: Option<Version>) -> Option<Version> {
        self.latest.filter(|v| this.is_some_and(|t| *v > t))
    }
}

/// The newer version there is, as far as is known. Reads one small file; never goes online.
pub fn news() -> Option<Version> {
    Settings::load().wants_updates().then(Memory::load)?.news(Version::this())
}

/// For the window to say, because a notice that never comes looks the same as no news.
pub fn unanswered() -> bool {
    Settings::load().wants_updates() && Memory::load().unanswered()
}

// ------------------------------------------------------------------ asking

fn process(when: When) -> std::process::Command {
    let mut c = std::process::Command::new(paths().installed_exe());
    c.args(["--check", when.word()]).current_dir(&paths().install);
    c
}

/// Start the process that asks, if the switch is on and it is time.
pub fn ask(when: When) {
    clear();
    if wanted() && Memory::load().due(when, seconds()) {
        if let Err(e) = process(when).spawn() {
            log::note(&format!("could not look for a new version: {e}"));
        }
    }
}

/// Ask now, and wait for it. `false`: there was no answer.
pub fn ask_now() -> bool {
    process(When::Now).status().is_ok_and(|s| s.success())
}

fn wanted() -> bool {
    paths().is_installed() && Settings::load().wants_updates()
}

/// One process at a time asks; this one keeps its turn until it ends.
fn my_turn(wait: u32) -> bool {
    unsafe {
        let one = CreateMutexW(None, false, w!("Local\\Deskslab.Update"));
        one.is_ok_and(|h| matches!(WaitForSingleObject(h, wait), WAIT_OBJECT_0 | WAIT_ABANDONED))
    }
}

/// `--check`, with the word of a `When` behind it.
pub fn main(word: &str) -> std::result::Result<(), String> {
    let when = When::of(word);
    let clicked = when == When::Now;
    let begun = seconds();
    if !my_turn(if clicked { 35_000 } else { 0 }) || !wanted() || setup::elevated() {
        return if clicked { Err("did not look for a new version: not possible at the moment".into()) } else { Ok(()) };
    }
    let mut m = Memory::load();
    // while a click waited for its turn, somebody else may have got the answer
    if !m.due(when, seconds()) || clicked && m.answered >= begun && m.answered <= seconds() {
        return Ok(());
    }
    // written down first: whatever happens next, the following question is an hour away
    m.asked = seconds();
    m.save().map_err(|e| format!("did not look for a new version, because that could not be noted: {e}"))?;
    let question = || question(HOST, INTERNET_DEFAULT_HTTPS_PORT, PATH, WINHTTP_FLAG_SECURE);
    let answer = match within(Duration::from_secs(30), question).unwrap_or_else(|| Err(silence())) {
        Ok(a) => a,
        Err(e) if offline(&e) && !clicked => {
            if e.code() != silence().code() {
                m.not_connected();
                let _ = m.save();
            }
            return Ok(());
        }
        // 12175, for example: the certificate is not GitHub's
        Err(e) => {
            return Err(format!("GitHub could not be asked for the latest version (error {})", e.code().0 & 0xFFFF))
        }
    };
    let latest = read_answer(&answer).ok_or("an answer about the latest version was not from this project; ignored")?;
    // the switch may have been turned off, or Deskslab removed, in the meantime
    if wanted() {
        (m.answered, m.latest) = (seconds(), Some(latest));
        m.save().map_err(|e| format!("the latest version could not be noted: {e}"))?;
    }
    Ok(())
}

/// Give up on something that takes too long: a server that sends one letter at a time never runs into the time limits
/// of Windows. What is left of it ends with this process.
fn within<T: Send + 'static>(limit: Duration, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (to, from) = std::sync::mpsc::channel();
    std::thread::spawn(move || to.send(f()));
    from.recv_timeout(limit).ok()
}

fn silence() -> Error {
    WIN32_ERROR(ERROR_WINHTTP_TIMEOUT).to_hresult().into()
}

/// No connection at the moment: nothing to write in the log.
fn offline(e: &Error) -> bool {
    let codes = [ERROR_WINHTTP_NAME_NOT_RESOLVED, ERROR_WINHTTP_CANNOT_CONNECT, ERROR_WINHTTP_TIMEOUT];
    codes.iter().any(|c| WIN32_ERROR(*c).to_hresult() == e.code())
}

struct Handle(*mut c_void);

impl Handle {
    fn new(h: *mut c_void) -> Result<Self> {
        if h.is_null() {
            return Err(Error::from_win32());
        }
        Ok(Self(h))
    }

    fn set(&self, option: u32, value: u32) -> Result<()> {
        unsafe { WinHttpSetOption(Some(self.0), option, Some(&value.to_ne_bytes())) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// GitHub's answer to one request. The parts are closed in this order.
struct Reply {
    request: Handle,
    _connection: Handle,
    _session: Handle,
}

fn odd(what: &str) -> Error {
    Error::new(windows::Win32::Foundation::E_UNEXPECTED, what)
}

impl Reply {
    fn status(&self) -> Result<u32> {
        let (mut status, mut size) = (0u32, 4u32);
        let number = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        let to = Some(&mut status as *mut u32 as *mut c_void);
        unsafe { WinHttpQueryHeaders(self.request.0, number, PCWSTR::null(), to, &mut size, std::ptr::null_mut())? };
        Ok(status)
    }

    /// Where it redirects to. More than `N` letters are an error.
    fn location<const N: usize>(&self) -> Result<Vec<u16>> {
        let mut text = [0u16; N];
        let mut size = size_of_val(&text) as u32;
        let to = Some(text.as_mut_ptr() as *mut c_void);
        let (what, none) = (WINHTTP_QUERY_LOCATION, PCWSTR::null());
        unsafe { WinHttpQueryHeaders(self.request.0, what, none, to, &mut size, std::ptr::null_mut())? };
        Ok(text.get(..size as usize / 2).ok_or_else(|| odd("the answer was too long"))?.to_vec())
    }

    /// The next piece of the page or file; nothing at its end.
    fn read(&self, to: &mut [u8]) -> Result<usize> {
        // asked for more than has arrived, Windows waits until all of it is there: from a server that sends one letter now
        // and then, for ever
        let (mut there, mut n) = (0, 0);
        unsafe {
            WinHttpQueryDataAvailable(self.request.0, &mut there)?;
            let most = there.min(to.len() as u32);
            if most > 0 {
                WinHttpReadData(self.request.0, to.as_mut_ptr() as *mut c_void, most, &mut n)?;
            }
        }
        Ok(n as usize)
    }
}

fn is_redirect(status: u32) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

/// Send one request, with nothing in it but the address. `patience`: how long the other side may be silent (ms).
fn send(
    verb: PCWSTR,
    host: PCWSTR,
    port: u16,
    path: PCWSTR,
    flags: WINHTTP_OPEN_REQUEST_FLAGS,
    patience: i32,
) -> Result<Reply> {
    unsafe {
        // no proxy: the connection goes to the host above or nowhere
        let none = PCWSTR::null();
        let session = Handle::new(WinHttpOpen(w!("Deskslab"), WINHTTP_ACCESS_TYPE_NO_PROXY, none, none, 0))?;
        WinHttpSetTimeouts(session.0, 5000, 5000, 5000, patience)?;
        let tls12 = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2;
        // Windows versions without TLS 1.3 refuse the pair
        session
            .set(WINHTTP_OPTION_SECURE_PROTOCOLS, tls12 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3)
            .or_else(|_| session.set(WINHTTP_OPTION_SECURE_PROTOCOLS, tls12))?;
        let connection = Handle::new(WinHttpConnect(session.0, host, port, 0))?;
        let request = WinHttpOpenRequest(connection.0, verb, path, none, none, std::ptr::null(), flags);
        let request = Handle::new(request)?;
        request.set(WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_NEVER)?;
        let off = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
        request.set(WINHTTP_OPTION_DISABLE_FEATURE, off | WINHTTP_DISABLE_KEEP_ALIVE)?;
        // never hand Windows' own sign-in to a server that asks for it
        request.set(WINHTTP_OPTION_AUTOLOGON_POLICY, WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH)?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        Ok(Reply { request, _connection: connection, _session: session })
    }
}

/// Ask for the headers of one page and return where it redirects to, without going there. `main` calls this with the
/// fixed address above; the tests call it with servers that misbehave.
fn question(host: PCWSTR, port: u16, path: PCWSTR, flags: WINHTTP_OPEN_REQUEST_FLAGS) -> Result<Vec<u16>> {
    let reply = send(w!("HEAD"), host, port, path, flags, 8000)?;
    if !is_redirect(reply.status()?) {
        return Err(odd("the answer was not a redirect"));
    }
    reply.location::<256>() // far more than the right answer needs
}

#[cfg(test)]
mod tests;
