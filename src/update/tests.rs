//! What a stranger between this PC and GitHub, or a damaged file, could try.

use super::*;
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::time::Instant;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn answer(s: &str) -> Option<Version> {
    read_answer(&wide(s))
}

#[test]
fn the_addresses_belong_to_this_project() {
    let ours = env!("CARGO_PKG_REPOSITORY");
    assert_eq!(ours, "https://github.com/rawattanush/deskslab");
    assert_eq!(PAGE, format!("{ours}/releases/latest"));
    assert_eq!(RELEASE, format!("{ours}/releases/tag/v"));
    let (host, path) = unsafe { (HOST.to_string().unwrap(), PATH.to_string().unwrap()) };
    assert_eq!(format!("https://{host}{path}"), PAGE);
    assert!(Version::this().is_some(), "the version in Cargo.toml has to be three plain numbers");
}

#[test]
fn only_a_release_of_this_project_counts() {
    assert_eq!(answer("https://github.com/rawattanush/deskslab/releases/tag/v1.2.3"), Some(Version(1, 2, 3)));
    for decoy in [
        "",
        "v9.9.9",
        "/rawattanush/deskslab/releases/tag/v9.9.9",
        "//github.com/rawattanush/deskslab/releases/tag/v9.9.9",
        "http://github.com/rawattanush/deskslab/releases/tag/v9.9.9",
        "HTTPS://GITHUB.COM/rawattanush/deskslab/releases/tag/v9.9.9",
        "https://github.com.evil.example/rawattanush/deskslab/releases/tag/v9.9.9",
        "https://evil.example/https://github.com/rawattanush/deskslab/releases/tag/v9.9.9",
        "https://evil@github.com/rawattanush/deskslab/releases/tag/v9.9.9",
        "https://github.com@evil.example/rawattanush/deskslab/releases/tag/v9.9.9",
        "https://github.com:8443/rawattanush/deskslab/releases/tag/v9.9.9",
        "https://github.com/rawattanush/deskslab2/releases/tag/v9.9.9",
        "https://github.com/rawattanush/deskslab-pro/releases/tag/v9.9.9",
        "https://github.com/rawattanush-deskslab/deskslab/releases/tag/v9.9.9",
        "https://github.com/rawattanussh/deskslab/releases/tag/v9.9.9",
        "https://github.com/r\u{0430}wattanush/deskslab/releases/tag/v9.9.9", // a Cyrillic а
        "https://github.com/Rawattanush/Deskslab/releases/tag/v9.9.9",
        "https://github.com/rawattanush/deskslab/releases/tag/9.9.9",
        "https://github.com/rawattanush/deskslab/releases/tag/v9.9.9/../../../../../evil/x",
        "https://github.com/rawattanush/deskslab/releases/tag/v9.9.9?to=evil",
        "https://github.com/rawattanush/deskslab/releases/tag/v9.9.9#x",
        "https://github.com/rawattanush/deskslab/releases/tag/v9.9.9 ",
        " https://github.com/rawattanush/deskslab/releases/tag/v9.9.9",
        "https://github.com/rawattanush/deskslab/releases/tag/v9.9.9\r\nX: y",
        "https://github.com/rawattanush/deskslab/releases/tag/v9.9.9\0",
        "https://github.com/rawattanush/deskslab/releases/tag/v",
        "https://github.com/rawattanush/deskslab/releases",
        "https://github.com/login?return_to=https://github.com/rawattanush/deskslab/releases/tag/v9.9.9",
        "javascript:alert(1)",
        "file:///C:/Windows/System32/calc.exe",
        "\\\\evil.example\\share\\x.exe",
    ] {
        assert_eq!(answer(decoy), None, "{decoy:?}");
    }
    assert_eq!(read_answer(&[0xD800, 0x41]), None); // half a character
}

#[test]
fn versions_are_three_plain_numbers() {
    for (text, v) in
        [("0.0.0", Version(0, 0, 0)), ("1.10.2", Version(1, 10, 2)), ("9999.9999.9999", Version(9999, 9999, 9999))]
    {
        assert_eq!(Version::parse(text), Some(v));
        assert_eq!(v.to_string(), text);
    }
    for bad in [
        "",
        ".",
        "..",
        "1",
        "1.2",
        "1.2.3.4",
        "1.2.",
        ".2.3",
        "1..3",
        "01.2.3",
        "1.02.3",
        "1.2.00",
        "10000.0.0",
        "1.2.99999",
        "1.2.3-beta",
        "1.2.3+x",
        "+1.2.3",
        "-1.2.3",
        "1.2.-3",
        " 1.2.3",
        "1.2.3 ",
        "1.2.3\n",
        "1,2,3",
        "a.b.c",
        "1.2.3a",
        "0x1.2.3",
        "1e1.2.3",
        "\u{0661}.2.3",
        "\u{FF11}.2.3",
        "1.2.3\u{202E}",
    ] {
        assert_eq!(Version::parse(bad), None, "{bad:?}");
    }
    assert!(Version(1, 10, 0) > Version(1, 9, 9) && Version(2, 0, 0) > Version(1, 9999, 9999));
}

#[test]
fn only_a_newer_version_is_news() {
    let at = |v| Memory { latest: Some(v), ..Default::default() };
    let this = Some(Version(1, 1, 0));
    assert_eq!(at(Version(1, 1, 1)).news(this), Some(Version(1, 1, 1)));
    assert_eq!(at(Version(1, 1, 0)).news(this), None);
    assert_eq!(at(Version(1, 0, 9)).news(this), None); // an old answer played back
    assert_eq!(at(Version(9, 9, 9)).news(None), None);
    assert_eq!(Memory::default().news(this), None);
}

#[test]
fn asks_twice_a_day_whatever_the_clock_does() {
    let now = 1_800_000_000;
    let due = |asked, answered| Memory { asked, answered, latest: None }.due(When::Due, now);
    assert!(due(0, 0));
    assert!(!due(now, 0) && !due(now - HOUR + 1, 0)); // no answer: not before an hour is over
    assert!(due(now - HOUR, 0));
    assert!(!due(now - 11 * HOUR, now - 11 * HOUR));
    assert!(due(now - 12 * HOUR, now - 12 * HOUR));
    assert!(due(now + 99 * HOUR, now + 99 * HOUR)); // the clock was ahead
    assert!(due(u64::MAX, u64::MAX) && !Memory::default().due(When::Due, 0));
}

/// A PC that is on all day, looked at every ten minutes as the side bar does.
#[test]
fn a_whole_day_means_two_questions_and_every_start_one() {
    let mut m = Memory::default();
    let mut asked = 0;
    let day = 1_800_000_000..1_800_000_000 + 24 * HOUR;
    for (i, now) in day.step_by(600).enumerate() {
        if m.due(if i == 0 { When::Start } else { When::Due }, now) {
            (m.asked, m.answered) = (now, now);
            asked += 1;
        }
    }
    assert_eq!(asked, 2);

    // a short visit an hour later asks again; starting ten times in a minute does not
    let now = m.answered + HOUR;
    assert!(!m.due(When::Due, now) && m.due(When::Start, now));
    (m.asked, m.answered) = (now, now);
    assert!((0..10).all(|i| !m.due(When::Start, now + 6 * i)) && m.due(When::Now, now));
    assert!(m.due(When::Start, now + SOON) && m.due(When::Start, now - 1)); // the clock went back
}

#[test]
fn without_a_connection_it_tries_again_soon() {
    let now = 1_800_000_000;
    let mut m = Memory { asked: now, answered: now - 20 * HOUR, latest: None };
    m.not_connected();
    assert!(!m.due(When::Due, now + SOON - 1) && m.due(When::Due, now + SOON));
    let mut never = Memory::default();
    never.not_connected();
    assert_eq!(never.asked, 0);
}

#[test]
fn odd_words_on_the_command_line_do_not_hurry_it() {
    for w in [When::Due, When::Start, When::Now] {
        assert_eq!(When::of(w.word()), w);
    }
    for odd in ["", "NOW", "now ", "--now", "https://evil.example", "9.9.9", "start now"] {
        assert_eq!(When::of(odd), When::Due, "{odd:?}");
    }
}

#[test]
fn a_week_without_an_answer_is_mentioned() {
    let day = 24 * HOUR;
    let m = |asked, answered| Memory { asked, answered, latest: None }.unanswered();
    assert!(!m(0, 0) && !m(100 * day, 99 * day) && !m(100 * day, 93 * day) && !m(5, u64::MAX));
    assert!(m(100 * day, 92 * day) && m(100 * day, 0));
}

#[test]
fn a_damaged_memory_is_harmless() {
    let m = Memory { asked: 5, answered: 7, latest: Some(Version(1, 2, 3)) };
    assert_eq!(Memory::parse(&m.text()), m);
    for text in
        ["", "=", "latest", "latest=calc.exe", "latest=https://evil.example/9.9.9", "asked=-1\nanswered=1e99", "\0\0\0"]
    {
        assert_eq!(Memory::parse(text), Memory::default(), "{text:?}");
    }
}

/// A server on this PC that gives one answer, without the safety of HTTPS, to see what `question` makes of it.
fn served(reply: impl Fn(&mut TcpStream) + Send + 'static) -> (Result<Vec<u16>>, String) {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let heard = std::thread::spawn(move || {
        let (mut c, _) = server.accept().unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut got = Vec::new();
        let mut buf = [0; 1024];
        while !got.ends_with(b"\r\n\r\n") {
            match c.read(&mut buf) {
                Ok(n) if n > 0 => got.extend(&buf[..n]),
                _ => break,
            }
        }
        reply(&mut c);
        drop(c);
        // would it come back, to follow a redirect or to sign in?
        server.set_nonblocking(true).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        assert!(server.accept().is_err(), "asked a second time");
        String::from_utf8_lossy(&got).into_owned()
    });
    let r = question(w!("127.0.0.1"), port, PATH, WINHTTP_OPEN_REQUEST_FLAGS(0));
    (r, heard.join().unwrap())
}

fn says(text: &'static str) -> Result<Vec<u16>> {
    served(move |c| c.write_all(text.as_bytes()).unwrap()).0
}

#[test]
fn the_question_gives_nothing_away() {
    let (r, heard) = served(|c| {
        c.write_all(b"HTTP/1.1 302 Found\r\nLocation: https://github.com/rawattanush/deskslab/releases/tag/v1.2.3\r\nSet-Cookie: id=1\r\nContent-Length: 0\r\n\r\n").unwrap()
    });
    assert_eq!(read_answer(&r.unwrap()), Some(Version(1, 2, 3)));
    let mut lines: Vec<&str> = heard.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.remove(0), "HEAD /rawattanush/deskslab/releases/latest HTTP/1.1");
    for l in lines {
        let fine = l.starts_with("Host: ") || l == "User-Agent: Deskslab" || l == "Connection: Close";
        assert!(fine, "this was sent too: {l}");
    }
}

#[test]
fn redirects_are_read_and_not_followed() {
    // `served` fails if there is a second connection
    let r = says("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/evil\r\nContent-Length: 0\r\n\r\n");
    assert_eq!(read_answer(&r.unwrap()), None);
}

#[test]
fn a_request_to_sign_in_is_refused() {
    for scheme in ["Negotiate", "NTLM", "Basic realm=\"x\""] {
        let (r, heard) = served(move |c| {
            let text = format!("HTTP/1.1 401 No\r\nWWW-Authenticate: {scheme}\r\nContent-Length: 0\r\n\r\n");
            c.write_all(text.as_bytes()).unwrap()
        });
        assert!(r.is_err() && !heard.contains("Authorization"), "{scheme}");
    }
}

#[test]
fn odd_answers_are_errors_not_versions() {
    for text in [
        "",
        "\r\n\r\n",
        "SSH-2.0-OpenSSH_9.9\r\n",
        "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello",
        "HTTP/1.1 200 OK\r\nLocation: https://github.com/rawattanush/deskslab/releases/tag/v9.9.9\r\nContent-Length: 0\r\n\r\n",
        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n",
        "HTTP/1.1 302 Found\r\nContent-Length: 0\r\n\r\n",
        "HTTP/1.1 99999999999 Found\r\nLocation: x\r\n\r\n",
        "HTTP/9.9 302\r\nLocation\r\n\r\n",
    ] {
        assert!(says(text).ok().and_then(|a| read_answer(&a)).is_none(), "{text:?}");
    }
}

#[test]
fn huge_and_binary_answers_are_dropped() {
    let long = |n: usize| {
        served(move |c| {
            let _ = write!(
                c,
                "HTTP/1.1 302 Found\r\nLocation: https://github.com/rawattanush/deskslab/releases/tag/v9.9.{}\r\n\r\n",
                "9".repeat(n)
            );
        })
        .0
    };
    for n in [100, 180, 200, 210, 5_000, 60_000, 3_000_000] {
        assert!(long(n).ok().and_then(|a| read_answer(&a)).is_none(), "{n}");
    }
    // headers without an end
    let (r, _) = served(|c| {
        let line = format!("X: {}\r\n", "y".repeat(8000));
        let _ = c.write_all(b"HTTP/1.1 302 Found\r\n");
        while c.write_all(line.as_bytes()).is_ok() {}
    });
    assert!(r.is_err());
    // noise
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    for _ in 0..40 {
        let mut noise = b"HTTP/1.1 302 Found\r\nLocation: ".to_vec();
        for _ in 0..600 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            noise.push(x as u8);
        }
        noise.extend(b"\r\n\r\n");
        let (r, _) = served(move |c| drop(c.write_all(&noise)));
        assert!(r.ok().and_then(|a| read_answer(&a)).is_none());
    }
}

#[test]
fn a_silent_server_does_not_hold_it_up() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let t = Instant::now();
    let e = question(w!("127.0.0.1"), port, PATH, WINHTTP_OPEN_REQUEST_FLAGS(0)).unwrap_err();
    let took = t.elapsed();
    assert!(offline(&e), "{:x}", e.code().0);
    assert!(took < Duration::from_secs(20), "{took:?}");
}

#[test]
fn one_letter_at_a_time_does_not_hold_it_up_either() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut c, _) = server.accept().unwrap();
        let _ = c.read(&mut [0; 1024]); // Windows hangs up on a server that speaks before it is asked
        let _ = c.write_all(b"HTTP/1.1 302 Found\r\nX: ");
        while c.write_all(b"y").is_ok() {
            std::thread::sleep(Duration::from_millis(50));
        }
    });
    let t = Instant::now();
    let question = move || question(w!("127.0.0.1"), port, PATH, WINHTTP_OPEN_REQUEST_FLAGS(0));
    let r = within(Duration::from_secs(2), question).map(|r| r.map_err(|e| e.code()));
    assert_eq!((r, offline(&silence())), (None, true));
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
}
