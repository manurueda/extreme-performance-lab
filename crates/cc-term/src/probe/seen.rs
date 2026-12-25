//! Whether somebody could see the windows that we opened, and how they are hidden.
//!
//! On a Mac the whole application is hidden, as with Command-H, with `NSRunningApplication`. Its `hide` needs no
//! permission of a person, and its `isHidden` only changes when the run loop of the main thread turns:
//! <https://developer.apple.com/documentation/appkit/nsrunningapplication>. Under X11 the windows are unmapped with
//! `xdotool`, which is not the same: no program is told that it is hidden.
//!
//! Whoever calls this gives the processes that we started, and nobody else's window is touched.

use crate::signals;
use rustix::process::Pid;
use std::fmt;
use std::io;
use std::str::FromStr;
use std::time::{Duration, Instant};

/// How long windows can take to be on the screen, and then to go from it.
const LIMIT: Duration = Duration::from_secs(10);

/// How often we look until then.
const EVERY: Duration = Duration::from_millis(20);

/// Who can see a window while it is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    /// It is where the system puts a new window: in front.
    Front,
    /// Nobody: its application is hidden on a Mac, and its window is unmapped under X11.
    Hidden,
}

impl Seen {
    /// How it is said.
    pub fn name(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Hidden => "hidden",
        }
    }

    /// What whoever reads the numbers has to know.
    pub(crate) fn note(self) -> Option<&'static str> {
        match self {
            Self::Front => None,
            Self::Hidden if cfg!(target_os = "macos") => {
                Some("What counts was measured with its application hidden, that still was at the end.")
            }
            Self::Hidden => Some(
                "What counts was measured with its windows unmapped, that still were at the end. An application that \
                 is hidden on a Mac is something else.",
            ),
        }
    }
}

impl fmt::Display for Seen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.name())
    }
}

impl FromStr for Seen {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        [Self::Front, Self::Hidden].into_iter().find(|seen| seen.name() == text).ok_or("it can be front, hidden".into())
    }
}

/// Why no window can be hidden here, if that is so.
pub(crate) fn cannot_hide() -> Option<String> {
    system::cannot_hide()
}

/// What the system says of the windows of some processes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Look {
    /// How many are on the screen, also if others cover them. Nothing: nobody says.
    on_screen: Option<usize>,
    /// Whether the system says that all of them are hidden.
    hidden: bool,
    /// Whether one of these processes is the one that has the keyboard. Nothing: nobody says.
    active: Option<bool>,
}

/// Processes of ours with windows.
trait Windows {
    fn look(&self) -> io::Result<Look>;
    /// Only asks for it.
    fn hide(&self) -> io::Result<()>;
}

/// Windows that are as somebody wanted them, until it is over.
pub(crate) struct Watched {
    seen: Seen,
    windows: Box<dyn Windows>,
    was_active: bool,
}

impl Watched {
    /// Waits until these processes have so many windows on the screen, and hides them if they have to be.
    pub(crate) fn begin(seen: Seen, count: usize, pids: &[Pid]) -> io::Result<Self> {
        Self::with(seen, count, Box::new(system::Those::new(pids)?), LIMIT)
    }

    fn with(seen: Seen, count: usize, windows: Box<dyn Windows>, limit: Duration) -> io::Result<Self> {
        let mut last = None;
        let there = until(limit, || {
            let look = windows.look()?;
            last = Some(look);
            Ok(!look.hidden && look.on_screen.is_none_or(|there| there >= count))
        })?;
        if !there {
            let there = last.and_then(|look| look.on_screen).unwrap_or(0);
            return Err(late(limit, &format!("only {there} of {count} windows were on the screen")));
        }
        if seen == Seen::Hidden {
            let hidden = until(limit, || {
                // Whoever was still starting may not have listened.
                windows.hide()?;
                Ok(is_gone(windows.look()?))
            })?;
            if !hidden {
                return Err(late(limit, "it was asked to hide, and did not"));
            }
        }
        let was_active = last.is_none_or(|look| look.active != Some(false));
        Ok(Self { seen, windows, was_active })
    }

    /// Looks again when it is over. If it is not as it was, the numbers are of something else, and that is an error.
    /// What it gives is something to know about them.
    pub(crate) fn end(self) -> io::Result<Option<&'static str>> {
        let look = self.windows.look()?;
        match self.seen {
            Seen::Hidden if !is_gone(look) => Err(io::Error::other("it was hidden, and came back before it was over")),
            Seen::Front if look.hidden || look.on_screen == Some(0) => {
                Err(io::Error::other("its window was not on the screen any more when it was over"))
            }
            Seen::Front if !self.was_active || look.active == Some(false) => {
                Ok(Some("Another application was in front at the beginning or at the end, and may have covered it."))
            }
            Seen::Front if look.on_screen.is_none() => {
                Ok(Some("Nobody here says whether its window was on the screen."))
            }
            _ => Ok(None),
        }
    }
}

fn is_gone(look: Look) -> bool {
    look.hidden && look.on_screen.is_none_or(|there| there == 0)
}

fn late(limit: Duration, what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, format!("{what} in {} s", limit.as_secs()))
}

/// Looks until it is so, or the time is over.
fn until(limit: Duration, mut is_so: impl FnMut() -> io::Result<bool>) -> io::Result<bool> {
    let end = Instant::now() + limit;
    loop {
        if is_so()? {
            return Ok(true);
        }
        if Instant::now() >= end {
            return Ok(false);
        }
        if !signals::pause(EVERY) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "somebody asked us to end"));
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;
    use crate::keyboard;
    use std::ffi::{CStr, c_char, c_void};

    type Object = *mut c_void;

    /// How long the run loop turns before each look. What has come until then is heard.
    const TURN_S: f64 = 0.05;

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> Object;
        fn sel_registerName(name: *const c_char) -> Object;
        fn objc_msgSend();
        fn objc_retain(object: Object) -> Object;
        fn objc_release(object: Object);
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_one: u8) -> i32;
        #[allow(non_upper_case_globals)]
        static kCFRunLoopDefaultMode: *const c_void;
    }

    pub fn cannot_hide() -> Option<String> {
        None
    }

    /// Does this with a pool for what the system makes on the way.
    fn with_pool<T>(work: impl FnOnce() -> T) -> T {
        // SAFETY: it takes nothing, and what it gives goes back below, in this thread. A panic in between only keeps
        // what is in it for longer.
        let pool = unsafe { objc_autoreleasePoolPush() };
        let done = work();
        // SAFETY: it is the last pool that was made here.
        unsafe { objc_autoreleasePoolPop(pool) };
        done
    }

    /// An `NSRunningApplication`. It stays the same one if its number is given to another process.
    struct Application {
        object: Object,
        pid: Pid,
    }

    impl Application {
        /// Nothing: this process is no application for the system.
        fn find(pid: Pid) -> Option<Self> {
            with_pool(|| {
                // SAFETY: both names end in a zero. The class has this method since macOS 10.6: it takes a number of 32
                // bits and gives an object or nothing, and with this type the message is sent as its header says.
                let object = unsafe {
                    let class = objc_getClass(c"NSRunningApplication".as_ptr());
                    if class.is_null() {
                        return None;
                    }
                    let send: unsafe extern "C" fn(Object, Object, libc::pid_t) -> Object =
                        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                    let name = sel_registerName(c"runningApplicationWithProcessIdentifier:".as_ptr());
                    send(class, name, pid.as_raw_nonzero().get())
                };
                if object.is_null() {
                    return None;
                }
                // SAFETY: it is an object that the pool still has, and we give it back once, when this is let go of.
                Some(Self { object: unsafe { objc_retain(object) }, pid })
            })
        }

        /// Sends one of `hide`, `isHidden` and `isActive`.
        fn says(&self, name: &CStr) -> bool {
            with_pool(|| {
                // SAFETY: we have the object, and each of the three takes nothing and gives a BOOL, of one byte on
                // every Mac.
                unsafe {
                    let send: unsafe extern "C" fn(Object, Object) -> u8 =
                        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                    send(self.object, sel_registerName(name.as_ptr())) != 0
                }
            })
        }
    }

    impl Drop for Application {
        fn drop(&mut self) {
            // SAFETY: it was kept once in `find`.
            unsafe { objc_release(self.object) };
        }
    }

    pub struct Those(Vec<Application>);

    impl Those {
        pub fn new(pids: &[Pid]) -> io::Result<Self> {
            // SAFETY: it takes nothing and gives a number.
            if unsafe { libc::pthread_main_np() } == 0 {
                return Err(io::Error::other("only the main thread hears whether an application is hidden"));
            }
            // Opened now and not when the program starts: it is large, and would be in the numbers of all the others.
            let path = c"/System/Library/Frameworks/AppKit.framework/AppKit";
            // SAFETY: the path ends in a zero. It is a framework of the system, which may be opened as often as one
            // wants, and nobody closes it.
            if unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) }.is_null() {
                return Err(io::Error::other("this system has no AppKit"));
            }
            turn();
            // A terminal can have processes without windows, that are no applications.
            let all: Vec<Application> = pids.iter().filter_map(|pid| Application::find(*pid)).collect();
            if all.is_empty() {
                return Err(io::Error::other("the system does not know its process as an application"));
            }
            Ok(Self(all))
        }
    }

    /// Lets the main run loop hear what has changed.
    fn turn() {
        // SAFETY: we are in the main thread, whoever calls this has seen to it, and the mode is a text of the system.
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, TURN_S, 0) };
    }

    impl Windows for Those {
        fn look(&self) -> io::Result<Look> {
            turn();
            Ok(Look {
                on_screen: self.0.iter().map(|one| keyboard::windows(one.pid)).sum(),
                hidden: self.0.iter().all(|one| one.says(c"isHidden")),
                active: Some(self.0.iter().any(|one| one.says(c"isActive"))),
            })
        }

        fn hide(&self) -> io::Result<()> {
            // Whether it was sent is not whether it was done: whoever asks looks afterwards.
            self.0.iter().filter(|one| !one.says(c"isHidden")).for_each(|one| _ = one.says(c"hide"));
            Ok(())
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    use super::*;
    use crate::probe::installed;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    pub fn cannot_hide() -> Option<String> {
        let is_there = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
        if is_there("WAYLAND_DISPLAY") {
            return Some("under Wayland no program can hide the window of another one".into());
        }
        installed("xdotool").is_none().then(|| "xdotool is not installed, and it is what hides a window here".into())
    }

    pub struct Those {
        pids: Vec<Pid>,
        /// Nothing: nobody can say whether a window is there.
        xdotool: Option<PathBuf>,
    }

    impl Those {
        pub fn new(pids: &[Pid]) -> io::Result<Self> {
            let xdotool = installed("xdotool").filter(|_| cannot_hide().is_none());
            Ok(Self { pids: pids.to_vec(), xdotool })
        }

        /// The numbers of the windows of our processes that are on the screen.
        fn there(&self, xdotool: &PathBuf) -> io::Result<Vec<String>> {
            let mut all = Vec::new();
            for pid in &self.pids {
                let mut command = Command::new(xdotool);
                command.args(["search", "--onlyvisible", "--pid", &pid.as_raw_nonzero().to_string()]);
                let output = command.stdin(Stdio::null()).output()?;
                let said = String::from_utf8_lossy(&output.stderr);
                // It ends with an error too if there is none, but then it says nothing.
                if !output.status.success() && !said.trim().is_empty() {
                    let said = lab_core::private::scrub(said.lines().next().unwrap_or_default());
                    return Err(io::Error::other(format!("xdotool: {said}")));
                }
                all.extend(String::from_utf8_lossy(&output.stdout).split_whitespace().map(str::to_owned));
            }
            Ok(all)
        }
    }

    impl Windows for Those {
        fn look(&self) -> io::Result<Look> {
            let on_screen = self.xdotool.as_ref().map(|xdotool| self.there(xdotool)).transpose()?.map(|all| all.len());
            Ok(Look { on_screen, hidden: on_screen == Some(0), active: None })
        }

        fn hide(&self) -> io::Result<()> {
            let Some(xdotool) = &self.xdotool else { return Ok(()) };
            for window in self.there(xdotool)? {
                let mut command = Command::new(xdotool);
                command.args(["windowunmap", &window]).stdin(Stdio::null()).stdout(Stdio::null());
                command.stderr(Stdio::null()).status()?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    const SOON: Duration = Duration::from_millis(50);

    /// Gives these looks one after another, and then the last one for ever.
    struct Told {
        looks: RefCell<Vec<Look>>,
        asked: Rc<Cell<u32>>,
    }

    impl Windows for Told {
        fn look(&self) -> io::Result<Look> {
            let mut looks = self.looks.borrow_mut();
            Ok(if looks.len() > 1 { looks.remove(0) } else { looks[0] })
        }

        fn hide(&self) -> io::Result<()> {
            self.asked.set(self.asked.get() + 1);
            Ok(())
        }
    }

    fn told(looks: &[(usize, bool, bool)]) -> (Box<dyn Windows>, Rc<Cell<u32>>) {
        let look = |(there, hidden, active): &(usize, bool, bool)| Look {
            on_screen: Some(*there),
            hidden: *hidden,
            active: Some(*active),
        };
        let asked = Rc::new(Cell::new(0));
        (Box::new(Told { looks: RefCell::new(looks.iter().map(look).collect()), asked: asked.clone() }), asked)
    }

    #[test]
    fn it_is_hidden_when_the_system_says_so_and_not_when_it_was_asked() {
        // No window yet, one, and then it takes two looks. In one of them only one of both says that it is gone.
        let looks = [(0, false, true), (1, false, true), (1, false, true), (1, true, false), (0, true, false)];
        let (windows, asked) = told(&looks);
        let watched = Watched::with(Seen::Hidden, 1, windows, LIMIT).unwrap();
        assert_eq!(asked.get(), 3);
        assert_eq!(watched.end().unwrap(), None);
    }

    #[test]
    fn what_never_hides_or_comes_back_is_an_error_with_its_reason() {
        let why = |looks: &[(usize, bool, bool)], count| {
            let watched = Watched::with(Seen::Hidden, count, told(looks).0, SOON);
            watched.and_then(Watched::end).unwrap_err().to_string()
        };
        assert!(why(&[(1, false, true)], 1).contains("did not"));
        assert!(why(&[(1, false, true)], 2).contains("only 1 of 2 windows"));
        assert!(why(&[(1, false, true), (0, true, false), (1, false, true)], 1).contains("came back"));
    }

    #[test]
    fn a_window_in_front_is_never_asked_to_hide_and_somebody_sees_whether_it_stayed() {
        let end = |looks: &[(usize, bool, bool)]| {
            let (windows, asked) = told(looks);
            let end = Watched::with(Seen::Front, 1, windows, SOON).unwrap().end();
            assert_eq!(asked.get(), 0);
            end
        };
        assert_eq!(end(&[(1, false, true)]).unwrap(), None);
        assert!(end(&[(1, false, false), (1, false, true)]).unwrap().unwrap().contains("Another application"));
        assert!(end(&[(1, false, true), (0, true, false)]).unwrap_err().to_string().contains("not on the screen"));
    }
}
