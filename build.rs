//! Puts the icon, the application manifest and the version details into the exe.
//!
//! The compiled-resource (`.res`) file is written here directly, so the build needs neither a resource compiler
//! nor an extra crate. Format: <https://learn.microsoft.com/windows/win32/menurc/resource-file-formats>

use std::path::PathBuf;

/// Loaded when they are first used, which is after `main` has limited Windows to System32. Otherwise the libraries that
/// *these* need are looked for next to the exe first, and a fake one in the Downloads folder would get to run.
/// Everything the program uses belongs here; `tests/end-to-end.ps1` finds what is missing.
const LATE: [&str; 22] = [
    "advapi32",
    "api-ms-win-core-winrt-error-l1-1-0",
    "api-ms-win-shcore-scaling-l1-1-1",
    "bcrypt",
    "d2d1",
    "d3d11",
    "d3dcompiler_47",
    "dcomp",
    "dwmapi",
    "dwrite",
    "dxgi",
    "gdi32",
    "ole32",
    "oleaut32",
    "propsys",
    "psapi",
    "shell32",
    "user32",
    "version",
    "winhttp",
    "wtsapi32",
    "combase",
];

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const RT_MANIFEST: u16 = 24;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/deskslab.ico");
    println!("cargo:rerun-if-changed=assets/deskslab.manifest");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let icon = std::fs::read("assets/deskslab.ico").expect("assets/deskslab.ico");
    let manifest = std::fs::read("assets/deskslab.manifest").expect("assets/deskslab.manifest");

    let mut res = Vec::new();
    entry(&mut res, 0, 0, &[]); // every .res file starts with an empty entry
    icons(&mut res, &icon);
    entry(&mut res, RT_VERSION, 1, &version_info());
    entry(&mut res, RT_MANIFEST, 1, &manifest);

    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR")).join("deskslab.res");
    std::fs::write(&out, res).expect("write deskslab.res");
    println!("cargo:rustc-link-arg-bins={}", out.display());
    println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
    LATE.iter().for_each(|dll| println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{dll}.dll"));
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
    println!("cargo:rustc-link-arg-bins=/IGNORE:4199"); // a library in the list that is not used
}

fn u16s(out: &mut Vec<u8>, v: &[u16]) {
    v.iter().for_each(|x| out.extend(x.to_le_bytes()));
}

fn pad4(out: &mut Vec<u8>) {
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn entry(res: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    let blank = kind == 0;
    res.extend((data.len() as u32).to_le_bytes());
    res.extend(32u32.to_le_bytes());
    u16s(res, &[0xFFFF, kind, 0xFFFF, name]);
    res.extend(0u32.to_le_bytes()); // data version
    u16s(res, if blank { &[0, 0] } else { &[0x1030, 0x0409] }); // memory flags, language (en-US)
    res.extend([0u8; 8]); // version, characteristics
    res.extend(data);
    pad4(res);
}

/// Split an .ico file into its pictures and the group that lists them.
fn icons(res: &mut Vec<u8>, ico: &[u8]) {
    let word = |at: usize| u16::from_le_bytes([ico[at], ico[at + 1]]);
    let long = |at: usize| u32::from_le_bytes([ico[at], ico[at + 1], ico[at + 2], ico[at + 3]]) as usize;
    let count = word(4);
    let mut group = Vec::new();
    u16s(&mut group, &[0, 1, count]);
    for i in 0..count {
        let e = 6 + i as usize * 16;
        let (size, offset) = (long(e + 8), long(e + 12));
        group.extend(&ico[e..e + 12]);
        u16s(&mut group, &[i + 1]);
        entry(res, RT_ICON, i + 1, &ico[offset..offset + size]);
    }
    entry(res, RT_GROUP_ICON, 1, &group);
}

/// One node of a VERSIONINFO tree: length, value length, type, key, value, children.
fn node(key: &str, text: bool, value: &[u8], value_len: usize, children: &[Vec<u8>]) -> Vec<u8> {
    let mut n = Vec::new();
    u16s(&mut n, &[0, value_len as u16, text as u16]);
    key.encode_utf16().chain([0]).for_each(|c| n.extend(c.to_le_bytes()));
    pad4(&mut n);
    n.extend(value);
    for c in children {
        pad4(&mut n);
        n.extend(c);
    }
    let len = n.len() as u16;
    n[..2].copy_from_slice(&len.to_le_bytes());
    n
}

fn version_info() -> Vec<u8> {
    let version = env!("CARGO_PKG_VERSION");
    let mut v = version.split('.').map(|p| p.parse::<u16>().unwrap_or(0));
    let (major, minor, patch) = (v.next().unwrap_or(0), v.next().unwrap_or(0), v.next().unwrap_or(0));
    let (hi, lo) = ((major as u32) << 16 | minor as u32, (patch as u32) << 16);
    let mut fixed = Vec::new();
    for d in [0xFEEF_04BD, 0x0001_0000, hi, lo, hi, lo, 0x3F, 0, 0x0004_0004, 1, 0, 0, 0] {
        fixed.extend(u32::to_le_bytes(d));
    }
    let strings: Vec<Vec<u8>> = [
        ("CompanyName", "Deskslab contributors"),
        ("FileDescription", "Deskslab"),
        ("FileVersion", version),
        ("InternalName", "Deskslab"),
        ("LegalCopyright", "MIT licence, Deskslab contributors"),
        ("OriginalFilename", "Deskslab.exe"),
        ("ProductName", "Deskslab"),
        ("ProductVersion", version),
    ]
    .iter()
    .map(|(k, s)| {
        let w: Vec<u16> = s.encode_utf16().chain([0]).collect();
        let mut b = Vec::new();
        u16s(&mut b, &w);
        node(k, true, &b, w.len(), &[])
    })
    .collect();
    let table = node("040904B0", true, &[], 0, &strings);
    let mut lang = Vec::new();
    u16s(&mut lang, &[0x0409, 0x04B0]);
    let var = node("Translation", false, &lang, 4, &[]);
    let children = [node("StringFileInfo", true, &[], 0, &[table]), node("VarFileInfo", true, &[], 0, &[var])];
    node("VS_VERSION_INFO", false, &fixed, fixed.len(), &children)
}
