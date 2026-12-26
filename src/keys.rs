//! The shortcut that opens the side bar. Windows itself says when it is pressed (`RegisterHotKey`): Deskslab never sees
//! any other key that is typed elsewhere, and between two presses nothing runs.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub const ID: usize = 1;
const TRY: i32 = 2; // only to ask whether a shortcut is free

pub struct Key {
    pub name: &'static str,
    with: HOT_KEY_MODIFIERS,
    key: VIRTUAL_KEY,
}

const CTRL_ALT: HOT_KEY_MODIFIERS = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0);

/// To choose from; the first is what a new side bar has. Letters that some keyboards type with AltGr are left out.
pub const KEYS: [Key; 4] = [
    Key { name: "Ctrl+Alt+K", with: CTRL_ALT, key: VK_K },
    Key { name: "Ctrl+Alt+B", with: CTRL_ALT, key: VK_B },
    Key { name: "Alt+`", with: MOD_ALT, key: VK_OEM_3 },
    Key { name: "Ctrl+Alt+Home", with: CTRL_ALT, key: VK_HOME },
];

/// Its name in the settings, `off` for none. Anything unknown is the first.
pub fn by_name(name: &str) -> Option<usize> {
    (name != "off").then(|| KEYS.iter().position(|k| k.name == name).unwrap_or(0))
}

pub fn name(want: Option<usize>) -> &'static str {
    want.and_then(|i| KEYS.get(i)).map_or("off", |k| k.name)
}

pub struct Shortcut {
    hwnd: HWND,
    keys: &'static [Key],
    pub want: Option<usize>,
    /// Windows has given it to the side bar.
    pub held: bool,
}

impl Shortcut {
    pub fn new(hwnd: HWND, keys: &'static [Key], want: Option<usize>) -> Self {
        Self { hwnd, keys, want, held: false }
    }

    /// Ask Windows for it, unless it is held already. Another program may have been first; it may also have ended since.
    pub fn hold(&mut self) {
        if let Some(k) = self.want.filter(|_| !self.held).and_then(|i| self.keys.get(i)) {
            self.held = unsafe { RegisterHotKey(self.hwnd, ID as i32, k.with | MOD_NOREPEAT, k.key.0 as u32) }.is_ok();
        }
    }

    pub fn let_go(&mut self) {
        if std::mem::take(&mut self.held) {
            let _ = unsafe { UnregisterHotKey(self.hwnd, ID as i32) };
        }
    }

    /// Another one, or none at all.
    pub fn choose(&mut self, want: Option<usize>) {
        if want != self.want {
            self.let_go();
            self.want = want;
        }
        self.hold();
    }

    /// Could the side bar have this one?
    pub fn is_free(&self, i: usize) -> bool {
        if self.held && self.want == Some(i) {
            return true;
        }
        let Some(k) = self.keys.get(i) else { return false };
        unsafe {
            RegisterHotKey(self.hwnd, TRY, k.with | MOD_NOREPEAT, k.key.0 as u32).is_ok()
                && UnregisterHotKey(self.hwnd, TRY).is_ok()
        }
    }
}

impl Drop for Shortcut {
    fn drop(&mut self) {
        self.let_go();
    }
}

/// Is this key down, as far as the window that gets the keys knows?
pub fn down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::*;

    // keys that no keyboard here has, so that nothing is taken from anybody while this runs
    const ALL: HOT_KEY_MODIFIERS = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_SHIFT.0);
    const RARE: [Key; 2] = [Key { name: "one", with: ALL, key: VK_F22 }, Key { name: "two", with: ALL, key: VK_F23 }];

    fn window() -> HWND {
        let (class, no) = (w!("STATIC"), w!(""));
        unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, class, no, WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap() }
    }

    #[test]
    fn a_shortcut_belongs_to_one_program_at_a_time() {
        let new = |want| Shortcut::new(window(), &RARE, want);
        let (mut a, mut b) = (new(Some(0)), new(Some(0)));
        a.hold();
        b.hold();
        assert!(a.held && !b.held);
        assert!(a.is_free(0) && !b.is_free(0) && b.is_free(1));
        drop(a);
        b.hold(); // the other has ended: now it works
        assert!(b.held);
        let mut a = new(Some(0));
        a.hold();
        assert!(!a.held);
        a.choose(Some(1));
        assert!(a.held && !b.is_free(1));
        a.choose(None);
        a.hold();
        assert!(!a.held, "off is off");
        assert!(b.is_free(1));
        a.choose(Some(9));
        assert!(!a.held && !a.is_free(9), "there is no ninth");
        for _ in 0..5000 {
            b.let_go();
            b.hold();
        }
        assert!(b.held);
    }

    #[test]
    fn whatever_is_in_the_settings_one_of_the_list_comes_out() {
        for (i, k) in KEYS.iter().enumerate() {
            assert_eq!((by_name(k.name), name(Some(i))), (Some(i), k.name));
        }
        assert_eq!((by_name("off"), name(None), name(Some(99))), (None, "off", "off"));
        for junk in ["", "Off", "Ctrl+Alt+Delete", "one two", "\u{0}\u{FFFD}", &"x".repeat(1 << 20)] {
            assert_eq!(by_name(junk), Some(0));
        }
    }
}
