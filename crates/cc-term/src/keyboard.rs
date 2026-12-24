//! A key that the system gives to one program, as if somebody had pressed it there.
//!
//! Only on a Mac, and only if somebody has allowed it in the settings of the system: we ask whether it is allowed, and
//! never open the dialog that asks for it. The key is F13, that hardly any keyboard has and that does nothing in nearly
//! every program. A terminal gives its program some bytes for it, and [`heard`] knows them.

use rustix::process::Pid;
use std::io;

/// Whether we may post a key. If not, the error says why and what somebody can do about it.
pub fn allowed() -> io::Result<()> {
    system::allowed()
}

/// Posts F13 to this program, down and up, and gives the moment just before, by the monotonic clock.
pub fn press(pid: Pid) -> io::Result<u64> {
    system::press(pid)
}

/// How many usual windows this program has on the screen. Nothing: the system does not say.
pub fn windows(pid: Pid) -> Option<usize> {
    system::windows(pid)
}

/// What came from the terminal while we waited for the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// The key.
    Key,
    /// It can be the beginning of the key.
    Part,
    /// Something else.
    Other,
}

/// Looks for F13 in what a terminal wrote. Terminals say it in four ways: `CSI 25 ~`, as F1 with Shift, `SS3 2 P`, or
/// `CSI 57376 u` if they know the [protocol of Kitty](https://sw.kovidgoyal.net/kitty/keyboard-protocol/).
pub fn heard(bytes: &[u8]) -> Heard {
    match bytes {
        [] | [0x1b] | [0x1b, b'[' | b'O'] => return Heard::Part,
        [0x1b, b'O', rest @ ..] => {
            return match rest {
                b"2" => Heard::Part,
                b"2P" => Heard::Key,
                _ => Heard::Other,
            };
        }
        _ => {}
    }
    let Some(rest) = bytes.strip_prefix(b"\x1b[") else { return Heard::Other };
    let inside = rest.iter().take_while(|byte| matches!(byte, b'0'..=b'?')).count();
    let first = rest[..inside].split(|byte| matches!(byte, b';' | b':')).next().unwrap_or_default();
    match (first, &rest[inside..]) {
        // No answer to F13 is this long.
        (_, []) if inside < 24 => Heard::Part,
        (b"25", b"~") | (b"57376", b"u") => Heard::Key,
        (b"1", b"P") if &rest[..inside] == b"1;2" => Heard::Key,
        _ => Heard::Other,
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;
    use crate::gate::now_ns;
    use std::ffi::{c_long, c_void};

    type Ref = *const c_void;

    /// Where a person allows it.
    const HOW: &str = "this program may not post a key. A person allows it in System Settings > Privacy & Security > \
                       Accessibility, for the application where it was started, such as the terminal";

    /// `kVK_F13`, of `Carbon/HIToolbox/Events.h`.
    const F13: u16 = 0x69;
    /// `kCFNumberSInt64Type`.
    const SINT64: c_long = 4;
    /// `kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements`.
    const ON_SCREEN: u32 = 1 | 16;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGPreflightPostEventAccess() -> bool;
        fn CGEventCreateKeyboardEvent(source: Ref, key: u16, down: bool) -> Ref;
        fn CGEventPostToPid(pid: libc::pid_t, event: Ref);
        fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> Ref;
        #[allow(non_upper_case_globals)]
        static kCGWindowOwnerPID: Ref;
        #[allow(non_upper_case_globals)]
        static kCGWindowLayer: Ref;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(value: Ref);
        fn CFArrayGetCount(array: Ref) -> c_long;
        fn CFArrayGetValueAtIndex(array: Ref, at: c_long) -> Ref;
        fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
        fn CFNumberGetValue(number: Ref, kind: c_long, value: *mut c_void) -> u8;
    }

    /// Something that the system made for us, and that we give back.
    struct Owned(Ref);

    impl Owned {
        fn new(value: Ref) -> Option<Self> {
            // Only made if there is something: releasing nothing ends the program.
            (!value.is_null()).then(|| Self(value))
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: an `Owned` is only made of what is ours to give back, once.
            unsafe { CFRelease(self.0) };
        }
    }

    pub fn allowed() -> io::Result<()> {
        // SAFETY: it takes nothing and only answers. The one that opens a dialog is `CGRequestPostEventAccess`.
        if unsafe { CGPreflightPostEventAccess() } {
            Ok(())
        } else {
            Err(io::Error::new(io::ErrorKind::PermissionDenied, HOW))
        }
    }

    pub fn press(pid: Pid) -> io::Result<u64> {
        // SAFETY: without a source the event has none, which is allowed, and what comes back is ours.
        let event = |down| Owned::new(unsafe { CGEventCreateKeyboardEvent(std::ptr::null(), F13, down) });
        let (Some(down), Some(up)) = (event(true), event(false)) else {
            return Err(io::Error::other("the system did not make the key"));
        };
        let pid = pid.as_raw_nonzero().get();
        let posted = now_ns();
        // SAFETY: we have both events until the end of this function, and the system copies what it posts.
        unsafe {
            CGEventPostToPid(pid, down.0);
            CGEventPostToPid(pid, up.0);
        }
        Ok(posted)
    }

    pub fn windows(pid: Pid) -> Option<usize> {
        // SAFETY: it takes two numbers, and what comes back is ours: an array of dictionaries, or nothing.
        let all = Owned::new(unsafe { CGWindowListCopyWindowInfo(ON_SCREEN, 0) })?;
        // SAFETY: both are texts of the system that are there as long as the program is.
        let (owner, layer) = unsafe { (kCGWindowOwnerPID, kCGWindowLayer) };
        // SAFETY: it is an array, and we have it.
        let count = unsafe { CFArrayGetCount(all.0) };
        let ours = (0..count).filter(|at| {
            // SAFETY: the place is inside of the array, which holds what it gives while we have it.
            let window = unsafe { CFArrayGetValueAtIndex(all.0, *at) };
            number(window, owner) == Some(pid.as_raw_nonzero().get().into()) && number(window, layer) == Some(0)
        });
        Some(ours.count())
    }

    /// A number that a window says of itself. `window` is one of the dictionaries of the list, which is still there.
    fn number(window: Ref, name: Ref) -> Option<i64> {
        if window.is_null() {
            return None;
        }
        // SAFETY: it is a dictionary with texts as keys, and `name` is a text. What it gives belongs to the dictionary.
        let value = unsafe { CFDictionaryGetValue(window, name) };
        if value.is_null() {
            return None;
        }
        let mut number = 0_i64;
        // SAFETY: the header says that both of the values that we ask for are numbers, and `number` has the 8 bytes of
        // the kind that we ask for.
        let exact = unsafe { CFNumberGetValue(value, SINT64, (&raw mut number).cast()) };
        (exact != 0).then_some(number)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn we_have_no_window_and_asking_is_not_a_crash() {
            assert!(windows(rustix::process::getpid()).is_none_or(|count| count == 0));
            if let Err(problem) = allowed() {
                assert!(problem.to_string().contains("Accessibility"));
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    use super::*;

    fn nobody<T>() -> io::Result<T> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "only macOS posts a key to one program"))
    }

    pub fn allowed() -> io::Result<()> {
        nobody()
    }

    pub fn press(_: Pid) -> io::Result<u64> {
        nobody()
    }

    pub fn windows(_: Pid) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_known_in_every_way_that_terminals_say_it() {
        for key in
            ["\x1b[25~", "\x1b[25;1~", "\x1b[1;2P", "\x1bO2P", "\x1b[57376u", "\x1b[57376;65u", "\x1b[57376;1:1u"]
        {
            assert_eq!(heard(key.as_bytes()), Heard::Key, "{key:?}");
            // It can come in pieces, cut anywhere.
            for cut in 0..key.len() {
                assert_eq!(heard(&key.as_bytes()[..cut]), Heard::Part, "{key:?} until {cut}");
            }
        }
    }

    #[test]
    fn nothing_else_is_taken_for_it() {
        let long = format!("\x1b[{}", "5".repeat(1000));
        for other in
            ["a", "q\x1b[25~", "\x1b[A", "\x1b[24~", "\x1b[125~", "\x1b[1;5P", "\x1bOP", "\x1b[0n", "\x1b\x1b", &long]
        {
            assert_eq!(heard(other.as_bytes()), Heard::Other, "{other:?}");
        }
    }
}
