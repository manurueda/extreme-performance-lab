//! The volume where something is.

use anyhow::Context as _;
use lab_core::measure::Measure;
use std::fs::File;
use std::path::Path;

/// What we never use of a volume: this much, or one part in fifty if that is more.
const LEAVE: u64 = 512 << 20;

/// What the system says of a volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    /// How it is organised, such as `apfs` or `ext4`.
    pub filesystem: String,
    /// How much it holds.
    pub size: u64,
    /// How much of it a user can still take.
    pub free: u64,
}

impl Volume {
    /// The one of this path.
    pub fn of(path: &Path) -> anyhow::Result<Self> {
        let failed = || format!("asking about the volume of {}", path.display());
        let numbers = rustix::fs::statvfs(path).with_context(failed)?;
        Ok(Self {
            filesystem: filesystem(path).with_context(failed)?,
            size: numbers.f_blocks.saturating_mul(numbers.f_frsize),
            free: numbers.f_bavail.saturating_mul(numbers.f_frsize),
        })
    }

    /// Whether there is room for this much, and for whoever else is working.
    pub fn check_room(&self, bytes: u64) -> anyhow::Result<()> {
        let leave = LEAVE.max(self.size / 50);
        let after = self.free.checked_sub(bytes);
        anyhow::ensure!(
            after.is_some_and(|after| after >= leave),
            "this would take {} and there are {} free, of which {} have to stay free",
            crate::units::human(bytes),
            crate::units::human(self.free),
            crate::units::human(leave)
        );
        Ok(())
    }

    /// A measure that says on which kind of volume it was.
    pub fn measure(&self, probe: &str, name: Option<&str>) -> Measure {
        let measure = Measure::new(probe).label("filesystem", self.filesystem.as_str());
        match name {
            Some(name) => measure.label("volume", name),
            None => measure,
        }
    }
}

/// Where the volume of this path begins.
#[cfg(target_os = "macos")]
pub fn beginning(path: &Path) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let name = rustix::fs::statfs(path).ok()?.f_mntonname;
    let bytes = name.iter().map(|byte| *byte as u8).take_while(|byte| *byte != 0).collect();
    Some(std::ffi::OsString::from_vec(bytes).into())
}

#[cfg(target_os = "macos")]
fn filesystem(path: &Path) -> rustix::io::Result<String> {
    let name = rustix::fs::statfs(path)?.f_fstypename;
    Ok(name.iter().take_while(|byte| **byte != 0).map(|byte| char::from(*byte as u8)).collect())
}

#[cfg(not(target_os = "macos"))]
fn filesystem(path: &Path) -> rustix::io::Result<String> {
    // From `linux/magic.h`, and the others from the sources of each.
    Ok(match rustix::fs::statfs(path)?.f_type as u64 & 0xffff_ffff {
        0xef53 => "ext4".to_owned(),
        0x9123_683e => "btrfs".to_owned(),
        0x5846_5342 => "xfs".to_owned(),
        0x0102_1994 => "tmpfs".to_owned(),
        0x794c_7630 => "overlay".to_owned(),
        0x2fc1_2fc1 => "zfs".to_owned(),
        0xf2f5_2010 => "f2fs".to_owned(),
        0xca45_1a4e => "bcachefs".to_owned(),
        0x6969 => "nfs".to_owned(),
        other => format!("{other:#x}"),
    })
}

/// Makes a file share the blocks of another one. The new one must not be there.
pub fn clone_file(from: &Path, to: &Path) -> rustix::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        const NOFOLLOW: u32 = 1;
        let text = |path: &Path| CString::new(path.as_os_str().as_bytes()).map_err(|_| rustix::io::Errno::INVAL);
        let (from, to) = (text(from)?, text(to)?);
        // SAFETY: both are strings that end in zero and live until the call returns, and it only reads them.
        if unsafe { libc::clonefile(from.as_ptr(), to.as_ptr(), NOFOLLOW) } == 0 {
            return Ok(());
        }
        let problem = std::io::Error::last_os_error();
        Err(rustix::io::Errno::from_io_error(&problem).unwrap_or(rustix::io::Errno::IO))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let as_errno =
            |problem: std::io::Error| rustix::io::Errno::from_io_error(&problem).unwrap_or(rustix::io::Errno::IO);
        let source = File::open(from).map_err(as_errno)?;
        let target = File::create_new(to).map_err(as_errno)?;
        let cloned = rustix::fs::ioctl_ficlone(&target, &source);
        if cloned.is_err() {
            let _ = std::fs::remove_file(to);
        }
        cloned
    }
}

/// Whether the system said that these two files cannot share blocks, and not that something else is wrong.
pub fn cannot_clone(problem: rustix::io::Errno) -> bool {
    use rustix::io::Errno;
    // The last three are how a Linux says it for a volume that never heard of it.
    problem == Errno::XDEV
        || problem == Errno::NOTSUP
        || problem == Errno::OPNOTSUPP
        || (cfg!(not(target_os = "macos")) && [Errno::INVAL, Errno::BADF, Errno::NOTTY].contains(&problem))
}

/// Whether files in this folder can share blocks. It tries with one, because a list of file systems would be wrong.
pub fn can_clone(folder: &Path) -> std::io::Result<bool> {
    use std::io::Write as _;
    let (one, two) = (folder.join("clone-from"), folder.join("clone-to"));
    let mut file = File::create_new(&one)?;
    file.write_all(&[7; 8192])?;
    file.sync_all()?;
    let result = clone_file(&one, &two);
    std::fs::remove_file(&one)?;
    match result {
        Ok(()) => std::fs::remove_file(&two).map(|()| true),
        Err(problem) if cannot_clone(problem) => Ok(false),
        Err(problem) => Err(problem.into()),
    }
}
