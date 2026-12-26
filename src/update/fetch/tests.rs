//! What somebody could do to a download, and what must not come of it.

use super::*;
use std::net::{TcpListener, TcpStream};

const NEW: Version = Version(9, 8, 7);

/// A key made up for the test. (public half, a way to sign)
fn made_up_key() -> ([u8; 64], impl Fn(&[u8]) -> [u8; 64]) {
    let mut k = BCRYPT_KEY_HANDLE::default();
    let (mut blob, mut n) = ([0; 72], 0);
    unsafe {
        BCryptGenerateKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, &mut k, 256, 0).ok().unwrap();
        BCryptFinalizeKeyPair(k, 0).ok().unwrap();
        let none = BCRYPT_KEY_HANDLE::default();
        BCryptExportKey(k, none, BCRYPT_ECCPUBLIC_BLOB, Some(&mut blob), &mut n, 0).ok().unwrap();
    }
    let sign = move |text: &[u8]| {
        let hash = sha256(text);
        let (mut out, mut n) = ([0; 64], 0);
        unsafe { BCryptSignHash(k, None, &hash, Some(&mut out), &mut n, BCRYPT_FLAGS(0)) }.ok().unwrap();
        out
    };
    (blob[8..].try_into().unwrap(), sign)
}

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = Hash::new().unwrap();
    h.add(data).unwrap();
    h.end().unwrap()
}

fn sealed(version: Version, program: &[u8], sign: impl Fn(&[u8]) -> [u8; 64]) -> String {
    let text = Seal { version, size: program.len() as u64, sha256: sha256(program) }.text();
    format!("{text}signature={}\n", hex(&sign(text.as_bytes())))
}

/// A server on this PC, without the safety of HTTPS. `reply` gets the path that was asked for.
fn serve(reply: impl Fn(&str, &mut TcpStream) + Send + 'static) -> impl Fn(&str) -> Place {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for c in server.incoming() {
            let mut c = c.unwrap();
            let (mut got, mut buf) = (vec![], [0; 1024]);
            while !got.ends_with(b"\r\n\r\n") {
                match c.read(&mut buf) {
                    Ok(n) if n > 0 => got.extend(&buf[..n]),
                    _ => break,
                }
            }
            let got = String::from_utf8_lossy(&got).into_owned();
            reply(got.split(' ').nth(1).unwrap_or(""), &mut c);
        }
    });
    move |name| Place { host: "127.0.0.1".into(), port, path: format!("/{name}"), flags: WINHTTP_OPEN_REQUEST_FLAGS(0) }
}

fn whole(c: &mut TcpStream, body: &[u8]) {
    let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
    let _ = c.write_all(body);
}

/// Both files, as they are.
fn files(seal: Vec<u8>, program: Vec<u8>) -> impl Fn(&str) -> Place {
    serve(move |path, c| whole(c, if path.ends_with(".sig") { &seal } else { &program }))
}

/// A folder of its own for each test, gone afterwards.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        Self(crate::paths::empty("fetch"))
    }

    fn to(&self) -> PathBuf {
        self.0.join("update").join("9.8.7")
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A program large enough to come in many pieces.
fn program() -> Vec<u8> {
    let mut x = 7u32;
    let mut next = || {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (x >> 24) as u8
    };
    (0..3_300_000).map(|_| next()).collect()
}

fn try_it(from: impl Fn(&str) -> Place, key: &[u8; 64], d: &Dir) -> Said<File> {
    load(from, NEW, key, &d.to(), &mut |_, _| {})
}

#[test]
fn the_addresses_of_the_files_belong_to_this_project() {
    assert_eq!(FILES, "/rawattanush/deskslab/releases/download/v");
    let p = Place::github(Version(1, 3, 0), PROGRAM);
    assert_eq!((&*p.host, p.port, p.flags), ("github.com", 443, WINHTTP_FLAG_SECURE));
    assert_eq!(p.path, "/rawattanush/deskslab/releases/download/v1.3.0/Deskslab.exe");
}

/// Made with the maintainer's real key and tool, for a version that can never count as newer.
#[test]
fn the_real_key_and_the_tool_that_signs_fit_together() {
    let sample = include_bytes!("sample.sig");
    let seal = Seal::read(sample, &KEY).expect("the key in the program is not the one that signs");
    assert_eq!((seal.version, seal.size), (Version(0, 0, 1), 13));
    assert_eq!(seal.sha256, sha256(b"only a sample"));
    let (other, _) = made_up_key();
    assert_eq!(Seal::read(sample, &other), None);
    assert_eq!(Seal::read(sample, &[0; 64]), None);
}

#[test]
fn a_genuine_version_arrives_and_cannot_be_swapped() {
    let (key, sign) = made_up_key();
    let (d, p) = (Dir::new(), program());
    let mut told = vec![];
    let from = files(sealed(NEW, &p, sign).into(), p.clone());
    let held = load(from, NEW, &key, &d.to(), &mut |i, s| told.push((i, s))).unwrap();
    let exe = d.to().join(PROGRAM);
    assert!(fs::read(&exe).unwrap() == p);
    assert!(told.contains(&(0, State::Megabytes(1, 3))) && told.ends_with(&[(1, State::Done)]), "{told:?}");
    // between the check and the start, nobody can change it, delete it or put something else in its place
    assert!(fs::write(&exe, "evil").is_err() && fs::remove_file(&exe).is_err());
    assert!(fs::rename(&exe, d.0.join("x.exe")).is_err() && fs::rename(d.to(), d.0.join("y")).is_err());
    assert!(fs::read(&exe).unwrap() == p);
    drop(held);
    forget(&d.to());
    assert!(!d.to().exists());
}

#[test]
fn only_the_exact_seal_counts() {
    let (key, sign) = made_up_key();
    let good = sealed(NEW, b"program", &sign);
    assert!(Seal::read(good.as_bytes(), &key).is_some());
    // each single letter matters
    for i in 0..good.len() {
        let mut bad = good.clone().into_bytes();
        bad[i] ^= 1;
        assert_eq!(Seal::read(&bad, &key), None, "letter {i}");
        assert_eq!(Seal::read(&good.as_bytes()[..i], &key), None, "cut after {i}");
    }
    let resign = |text: &str| format!("{text}signature={}\n", hex(&sign(text.as_bytes())));
    let sum = hex(&sha256(b"program"));
    for bad in [
        good.replace('\n', "\r\n"),
        good.to_uppercase(),
        format!("{good}\n"),
        format!(" {good}"),
        format!("\u{FEFF}{good}"),
        format!("{good}{good}"),
        good.replace("signature=", "signature=00"),
        // signed with the right key, but not something that this program would write
        resign(&format!("version=9.8.7\nsize=7\nsha256={sum}\n")),
        resign(&format!("deskslab-update 2\nversion=9.8.7\nsize=7\nsha256={sum}\n")),
        resign(&format!("deskslab-update 1\nversion=9.8.7\nsize=07\nsha256={sum}\n")),
        resign(&format!("deskslab-update 1\nversion=9.8.7\nsize=0\nsha256={sum}\n")),
        resign(&format!("deskslab-update 1\nversion=9.8.7\nsize=99999999999\nsha256={sum}\n")),
        resign(&format!("deskslab-update 1\nversion=9.8.7\nsize=-7\nsha256={sum}\n")),
        resign(&format!("deskslab-update 1\nversion=9.8.7-x\nsize=7\nsha256={sum}\n")),
        resign(&format!("deskslab-update 1\nversion=1.0.0\nversion=9.8.7\nsize=7\nsha256={sum}\n")),
        String::new(),
        "\0".repeat(300),
    ] {
        assert_eq!(Seal::read(bad.as_bytes(), &key), None, "{bad:?}");
    }
    assert_eq!(Seal::read(&[0xFF; 200], &key), None);
}

#[test]
fn signatures_of_strangers_do_not_count() {
    let ((key, _), (_, stranger)) = (made_up_key(), made_up_key());
    let (d, p) = (Dir::new(), program());
    let e = try_it(files(sealed(NEW, &p, stranger).into(), p), &key, &d).unwrap_err();
    assert_eq!(e, NOT_GENUINE);
    assert!(!d.to().join(PROGRAM).exists(), "downloaded without a seal");
    // the numbers that some careless checks take for a signature
    let text = Seal { version: NEW, size: 1, sha256: [0; 32] }.text();
    for s in [[0; 64], [0xFF; 64], [1; 64]] {
        assert!(!signed(text.as_bytes(), &s, &key) && !signed(text.as_bytes(), &s, &[0; 64]));
    }
}

#[test]
fn an_older_version_cannot_be_passed_off_as_new() {
    let (key, sign) = made_up_key();
    let (d, p) = (Dir::new(), program());
    for v in [Version(1, 2, 0), Version(9, 8, 6), Version(9, 8, 8)] {
        let e = try_it(files(sealed(v, &p, &sign).into(), p.clone()), &key, &d).unwrap_err();
        assert_eq!(e, NOT_GENUINE);
    }
}

#[test]
fn a_changed_program_is_refused() {
    let (key, sign) = made_up_key();
    let (d, p) = (Dir::new(), program());
    let seal = sealed(NEW, &p, sign);
    let with = |f: &dyn Fn(&mut Vec<u8>)| {
        let mut bad = p.clone();
        f(&mut bad);
        try_it(files(seal.clone().into(), bad), &key, &d).unwrap_err()
    };
    assert_eq!(with(&|b| b[0] ^= 1), NOT_GENUINE);
    assert_eq!(with(&|b| *b.last_mut().unwrap() ^= 0x80), NOT_GENUINE);
    assert_eq!(with(&|b| b.push(0)), NOT_GENUINE);
    assert_eq!(with(&|b| b.resize(9_000_000, 0)), NOT_GENUINE);
    assert!(with(&|b| b.truncate(1_000_000)).contains("stopped before the end"));
    assert!(with(&|b| b.clear()).contains("stopped before the end"));
}

#[test]
fn a_line_that_breaks_off_is_noticed() {
    let (key, sign) = made_up_key();
    let (d, p) = (Dir::new(), program());
    let seal = sealed(NEW, &p, sign);
    let from = serve(move |path, c| {
        if path.ends_with(".sig") {
            return whole(c, seal.as_bytes());
        }
        let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", p.len());
        let _ = c.write_all(&p[..1_500_000]);
    });
    assert!(try_it(from, &key, &d).is_err());
}

#[test]
fn it_reads_no_more_than_it_has_to() {
    // a server that never stops
    let from = serve(|_, c| {
        let _ = c.write_all(b"HTTP/1.1 200 OK\r\n\r\n");
        while c.write_all(&[b'x'; 4096]).is_ok() {}
    });
    let (d, t) = (Dir::new(), Instant::now());
    assert_eq!(try_it(&from, &[0; 64], &d).unwrap_err(), NOT_GENUINE);
    // one that sends a letter now and then
    let slow = serve(|_, c| {
        let _ = c.write_all(b"HTTP/1.1 200 OK\r\n\r\n");
        while c.write_all(b"x").is_ok() {
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let until = Instant::now() + Duration::from_millis(300);
    let e = read(&slow("x"), MOST, until, &mut |_| Ok(())).unwrap_err();
    assert!(e.contains("too long") && t.elapsed() < Duration::from_secs(5), "{e} {:?}", t.elapsed());
}

#[test]
fn a_download_is_sent_on_to_githubs_own_servers_only() {
    let store = |s: &str| Place::store(&s.encode_utf16().collect::<Vec<_>>());
    let p = store("https://release-assets.githubusercontent.com/a/b?sp=r&sig=x%2B").unwrap();
    assert_eq!((&*p.host, p.port, p.flags), ("release-assets.githubusercontent.com", 443, WINHTTP_FLAG_SECURE));
    assert_eq!(p.path, "/a/b?sp=r&sig=x%2B");
    for decoy in [
        "",
        "http://release-assets.githubusercontent.com/a",
        "https://githubusercontent.com/a",
        "https://.githubusercontent.com/a",
        "https://release-assets.githubusercontent.com",
        "https://release-assets.githubusercontent.com:444/a",
        "https://release-assets.githubusercontent.com.evil.example/a",
        "https://evil.example/release-assets.githubusercontent.com/a",
        "https://evil.example?.githubusercontent.com/a",
        "https://evil.example#.githubusercontent.com/a",
        "https://evil.example\\.githubusercontent.com/a",
        "https://x@evil.githubusercontent.com/a",
        "https://evilgithubusercontent.com/a",
        "https://a.b.githubusercontent.com/a",
        "https://REL.githubusercontent.com/a",
        "https://r\u{0435}l.githubusercontent.com/a",
        "https://rel.githubusercontent.com/a b",
        "https://rel.githubusercontent.com/a\r\nX: y",
        "https://rel.githubusercontent.com/\u{00E9}",
        "file:///C:/Windows/System32/calc.exe",
        "\\\\evil.example\\share\\x.exe",
        "//rel.githubusercontent.com/a",
        "/a",
    ] {
        assert_eq!(store(decoy), None, "{decoy:?}");
    }
    // and in earnest: it does not go there
    let d = Dir::new();
    for to in ["http://127.0.0.1:1/evil", "https://127.0.0.1/evil", "/elsewhere"] {
        let from = serve(move |_, c| {
            let _ = write!(c, "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\n\r\n");
        });
        assert!(try_it(from, &[0; 64], &d).unwrap_err().contains("not GitHub's"), "{to}");
    }
}

#[test]
fn odd_answers_are_errors_that_people_can_read() {
    let d = Dir::new();
    for (answer, said) in [
        ("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n", "can't be installed by itself"),
        ("HTTP/1.1 503 Busy\r\nContent-Length: 0\r\n\r\n", "answer 503"),
        ("HTTP/1.1 401 No\r\nWWW-Authenticate: NTLM\r\nContent-Length: 0\r\n\r\n", "answer 401"),
        ("HTTP/1.1 302 Found\r\nContent-Length: 0\r\n\r\n", "failed"),
        ("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n", "not a genuine"),
        ("SSH-2.0-OpenSSH_9.9\r\n", ""),
        ("", ""),
    ] {
        let from = serve(move |_, c| drop(c.write_all(answer.as_bytes())));
        let e = try_it(from, &KEY, &d).unwrap_err();
        assert!(e.contains(said) && e.ends_with('.'), "{answer:?}: {e}");
    }
    // nobody there at all
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let flags = WINHTTP_OPEN_REQUEST_FLAGS(0);
    let gone = |_: &str| Place { host: "127.0.0.1".into(), port, path: "/".into(), flags };
    assert!(try_it(gone, &KEY, &d).unwrap_err().contains("Is this PC online?"));
}

#[test]
fn folders_that_lead_elsewhere_are_left_alone() {
    let (key, sign) = made_up_key();
    let (d, p) = (Dir::new(), program());
    let theirs = d.0.join("theirs");
    fs::create_dir_all(theirs.join("9.8.7")).unwrap();
    fs::write(theirs.join("9.8.7").join(PROGRAM), "somebody's").unwrap();
    let link = d.0.join("update");
    crate::paths::link(&link, &theirs);
    let e = try_it(files(sealed(NEW, &p, &sign).into(), p.clone()), &key, &d).unwrap_err();
    assert!(e.contains("is not a folder"), "{e}");
    forget(&d.to()); // what `get` does after every error
    assert_eq!(fs::read(theirs.join("9.8.7").join(PROGRAM)).unwrap(), b"somebody's");
    assert!(fs::symlink_metadata(&link).is_ok(), "the link is not ours either");
    fs::remove_dir(&link).unwrap();
    // the folder of one version leads elsewhere
    fs::create_dir(&link).unwrap();
    crate::paths::link(&d.to(), &theirs.join("9.8.7"));
    forget(&d.to());
    assert!(try_it(files(sealed(NEW, &p, &sign).into(), p), &key, &d).is_err());
    assert_eq!(fs::read(theirs.join("9.8.7").join(PROGRAM)).unwrap(), b"somebody's");
    fs::remove_dir(d.to()).unwrap();
}

#[test]
fn what_is_not_ours_is_not_deleted() {
    let d = Dir::new();
    fs::create_dir_all(d.to()).unwrap();
    fs::write(d.to().join(PROGRAM), "old download").unwrap();
    fs::write(d.to().join("notes.txt"), "somebody's").unwrap();
    forget(&d.to());
    assert!(!d.to().join(PROGRAM).exists() && d.to().join("notes.txt").exists());
    fs::remove_file(d.to().join("notes.txt")).unwrap();
    forget(&d.to());
    assert!(!d.0.join("update").exists() && d.0.exists(), "nothing of ours stays behind");
}

#[test]
fn a_place_where_it_cannot_be_saved_is_said() {
    let (key, sign) = made_up_key();
    let (d, p) = (Dir::new(), program());
    fs::create_dir_all(d.to().join(PROGRAM)).unwrap(); // a folder with the name of the file
    let e = try_it(files(sealed(NEW, &p, sign).into(), p), &key, &d).unwrap_err();
    assert!(e.contains("could not be saved"), "{e}");
}
