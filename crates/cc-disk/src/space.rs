//! How much room trees really take.
//!
//! `du` adds up the blocks of each file, so blocks that two files share are counted twice. We ask the system where on
//! the disk each file is, and count every place once.

use anyhow::Context as _;
use serde::Serialize;
use std::collections::HashSet;
use std::fs::{File, Metadata, OpenOptions};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// A piece of a disk: from the first byte to the one after the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Extent {
    /// Which volume.
    pub device: u64,
    /// Where it begins.
    pub from: u64,
    /// Where it ends.
    pub to: u64,
}

/// What a tree has on the disk.
#[derive(Debug, Clone, Default)]
pub struct Tree {
    /// How many files, each one once whatever names it has.
    pub files: u64,
    /// What `du` says.
    pub du: u64,
    /// Where its files are.
    pub extents: Vec<Extent>,
    /// The room of what the system does not say where it is: folders, small files that are kept with their name, files
    /// that are compressed. It is counted as if nobody shared it.
    pub elsewhere: u64,
    /// The files that we could not look into, and that are counted like that too.
    pub unseen: u64,
    /// What would be free at once if each file were removed on its own, if the system says so.
    pub private: Option<u64>,
}

/// Looks at a tree, or at one file. Links are not followed.
pub fn read(path: &Path) -> anyhow::Result<Tree> {
    let mut tree = Tree { private: cfg!(target_os = "macos").then_some(0), ..Tree::default() };
    let mut seen = HashSet::new();
    let mut waiting = vec![path.to_owned()];
    while let Some(next) = waiting.pop() {
        anyhow::ensure!(!crate::stop::asked(), "looking was stopped");
        let facts = std::fs::symlink_metadata(&next).with_context(|| format!("looking at {}", next.display()))?;
        if !facts.is_dir() && facts.nlink() > 1 && !seen.insert((facts.dev(), facts.ino())) {
            continue;
        }
        let room = facts.blocks() * 512;
        tree.du += room;
        if facts.is_dir() {
            tree.elsewhere += room;
            for entry in std::fs::read_dir(&next).with_context(|| format!("reading {}", next.display()))? {
                waiting.push(entry?.path());
            }
            continue;
        }
        tree.files += 1;
        if !facts.is_file() || room == 0 {
            tree.elsewhere += room;
            continue;
        }
        match extents(&next, &facts) {
            Ok(Some(extents)) => {
                let known: u64 = extents.iter().map(|one| one.to - one.from).sum();
                tree.elsewhere += room.saturating_sub(known);
                tree.extents.extend(extents);
            }
            Ok(None) => tree.elsewhere += room,
            Err(_) => {
                tree.elsewhere += room;
                tree.unseen += 1;
            }
        }
        #[cfg(target_os = "macos")]
        {
            tree.private = tree.private.and_then(|sum| Some(sum + private_size(&next)?));
        }
    }
    Ok(tree)
}

/// How much some trees take, together and each one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shares {
    /// What all of them take together, every place once.
    pub real: u64,
    /// What each one takes: with all that it has, and only with what none of the others has.
    pub each: Vec<Share>,
}

/// How much one of the trees takes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Share {
    /// With all that it has, every place once.
    pub real: u64,
    /// Without what one of the other trees has too.
    pub alone: u64,
}

/// Counts every place of the disk once.
pub fn share(trees: &[Tree]) -> Shares {
    // Where each extent begins and ends, in order, and how many of each tree cover every stretch in between.
    let mut edges = Vec::new();
    for (tree, one) in trees.iter().enumerate() {
        for extent in one.extents.iter().filter(|extent| extent.from < extent.to) {
            edges.push((extent.device, extent.from, true, tree));
            edges.push((extent.device, extent.to, false, tree));
        }
    }
    edges.sort_unstable();
    let mut each: Vec<_> = trees.iter().map(|tree| Share { real: tree.elsewhere, alone: tree.elsewhere }).collect();
    let mut real: u64 = trees.iter().map(|tree| tree.elsewhere).sum();
    let mut covers = vec![0_u32; trees.len()];
    let mut before = (0, 0);
    for (device, at, begins, tree) in edges {
        if before.0 == device {
            let size = at - before.1;
            let mut covering = covers.iter().enumerate().filter(|(_, times)| **times > 0).map(|(tree, _)| tree);
            if let Some(first) = covering.next() {
                real += size;
                each[first].real += size;
                let mut only = true;
                for other in covering {
                    only = false;
                    each[other].real += size;
                }
                if only {
                    each[first].alone += size;
                }
            }
        }
        before = (device, at);
        if begins {
            covers[tree] += 1;
        } else {
            covers[tree] -= 1;
        }
    }
    Shares { real, each }
}

fn open(path: &Path) -> std::io::Result<File> {
    OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path)
}

/// Where on the disk a file is, or nothing if the system does not say.
#[cfg(target_os = "macos")]
fn extents(path: &Path, facts: &Metadata) -> std::io::Result<Option<Vec<Extent>>> {
    use rustix::fs::{SeekFrom, seek};
    use std::os::fd::AsRawFd;
    use std::os::macos::fs::MetadataExt as _;
    /// `SF_DATALESS`: the contents are not here, and looking for them would bring them.
    const DATALESS: u32 = 0x4000_0000;
    if facts.st_flags() & DATALESS != 0 {
        return Ok(None);
    }
    let file = open(path)?;
    let (mut at, end) = (0, facts.len());
    let mut found = Vec::new();
    while at < end {
        // What was never written has no place.
        at = match seek(&file, SeekFrom::Data(at)) {
            Ok(data) => data,
            Err(rustix::io::Errno::NXIO) => break,
            Err(problem) => return Err(problem.into()),
        };
        let hole = seek(&file, SeekFrom::Hole(at)).unwrap_or(end).max(at + 1);
        while at < hole.min(end) {
            let mut ask = libc::log2phys {
                l2p_flags: 0,
                l2p_contigbytes: (hole.min(end) - at) as libc::off_t,
                l2p_devoffset: at as libc::off_t,
            };
            // SAFETY: the file is open, and this command reads and writes one `struct log2phys`, which is what we give.
            if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_LOG2PHYS_EXT, &raw mut ask) } == -1 {
                return Ok(None);
            }
            let (size, place) = (ask.l2p_contigbytes, ask.l2p_devoffset);
            if size <= 0 || place < 0 {
                return Ok(None);
            }
            // The last block is whole on the disk even if the file ends in the middle of it.
            let (size, place) = (size as u64, place as u64);
            found.push(Extent { device: facts.dev(), from: place, to: (place + size).next_multiple_of(4096) });
            at += size;
        }
    }
    Ok(Some(found))
}

/// Where on the disk a file is, or nothing if the system does not say.
#[cfg(not(target_os = "macos"))]
fn extents(path: &Path, facts: &Metadata) -> std::io::Result<Option<Vec<Extent>>> {
    use std::os::fd::AsRawFd;
    /// How many extents we ask for at once.
    const MANY: usize = 64;
    /// `struct fiemap_extent` of `linux/fiemap.h`.
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Piece {
        logical: u64,
        physical: u64,
        length: u64,
        reserved64: [u64; 2],
        flags: u32,
        reserved: [u32; 3],
    }
    /// `struct fiemap` with room for the answer.
    #[repr(C)]
    struct Ask {
        start: u64,
        length: u64,
        flags: u32,
        mapped: u32,
        count: u32,
        reserved: u32,
        pieces: [Piece; MANY],
    }
    /// `_IOWR('f', 11, struct fiemap)`, where the size is the one of the part before the pieces: 32 bytes.
    const FIEMAP: u32 = 0xc020_660b;
    /// Write first what is waiting to be written, so that it has a place.
    const SYNC: u32 = 1;
    const LAST: u32 = 1;
    /// It has no place, or has it inside of something else: UNKNOWN, DELALLOC, DATA_INLINE.
    const NOWHERE: u32 = 2 | 4 | 0x200;

    let file = open(path)?;
    let mut found = Vec::new();
    let mut start = 0;
    loop {
        let mut ask = Ask {
            start,
            length: u64::MAX - start,
            flags: SYNC,
            mapped: 0,
            count: MANY as u32,
            reserved: 0,
            pieces: [Piece::default(); MANY],
        };
        // SAFETY: the file is open. The system reads the first 32 bytes and writes there and in at most `count` pieces,
        // and `Ask` has exactly that many after them, laid out as C does.
        if unsafe { libc::ioctl(file.as_raw_fd(), FIEMAP as _, &raw mut ask) } == -1 {
            return Ok(None);
        }
        let _ = (ask.reserved, ask.flags, ask.count);
        let pieces = &ask.pieces[..(ask.mapped as usize).min(MANY)];
        for piece in pieces.iter().filter(|piece| piece.flags & NOWHERE == 0) {
            let to = piece.physical.saturating_add(piece.length);
            found.push(Extent { device: facts.dev(), from: piece.physical, to });
        }
        match pieces.last() {
            Some(last) if last.flags & LAST == 0 && last.length > 0 => start = last.logical.saturating_add(last.length),
            _ => return Ok(Some(found)),
        }
    }
}

/// What would be free at once if this file were removed (`ATTR_CMNEXT_PRIVATESIZE`).
#[cfg(target_os = "macos")]
fn private_size(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    #[repr(C, packed(4))]
    struct Answer {
        length: u32,
        returned: libc::attribute_set_t,
        size: libc::off_t,
    }
    const RETURNED: u32 = 0x8000_0000;
    const PRIVATE_SIZE: u32 = 8;
    /// `FSOPT_ATTR_CMN_EXTENDED` and `FSOPT_NOFOLLOW`.
    const OPTIONS: u32 = 0x20 | 1;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: both are only numbers, and zero is a good value for each of them.
    let (mut ask, mut answer): (libc::attrlist, Answer) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
    ask.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    ask.commonattr = RETURNED;
    ask.forkattr = PRIVATE_SIZE;
    // SAFETY: the path ends in zero, `ask` is what the call wants, and it writes at most the size of `answer`.
    let result = unsafe {
        libc::getattrlist(
            path.as_ptr(),
            (&raw mut ask).cast(),
            (&raw mut answer).cast(),
            size_of::<Answer>(),
            OPTIONS as _,
        )
    };
    let returned = answer.returned;
    let length = answer.length as usize;
    (result == 0 && length >= size_of::<Answer>() && returned.forkattr & PRIVATE_SIZE != 0)
        .then(|| answer.size.max(0) as u64)
}

/// What `cc-disk space` says of one tree.
#[derive(Debug, Clone, Serialize)]
pub struct Line {
    /// Which one. Nothing for all of them together.
    pub path: Option<PathBuf>,
    /// How many files.
    pub files: u64,
    /// What `du` says.
    pub du_bytes: u64,
    /// What it really takes.
    pub real_bytes: u64,
    /// Without what one of the others has too. Nothing for all of them together.
    pub alone_bytes: Option<u64>,
    /// What would be free at once if each file were removed on its own. The rest is in a snapshot or in another file.
    pub private_bytes: Option<u64>,
    /// Files that could not be looked into, and are counted as if nobody shared them.
    pub unseen_files: u64,
}

/// Looks at these trees, and says what each one takes and what all of them do.
pub fn report(paths: &[PathBuf]) -> anyhow::Result<Vec<Line>> {
    let trees = paths.iter().map(|path| read(path)).collect::<anyhow::Result<Vec<_>>>()?;
    let shares = share(&trees);
    let mut lines: Vec<_> = paths
        .iter()
        .zip(&trees)
        .zip(&shares.each)
        .map(|((path, tree), share)| Line {
            path: Some(path.clone()),
            files: tree.files,
            du_bytes: tree.du,
            real_bytes: share.real,
            alone_bytes: Some(share.alone),
            private_bytes: tree.private,
            unseen_files: tree.unseen,
        })
        .collect();
    if paths.len() > 1 {
        lines.push(Line {
            path: None,
            files: trees.iter().map(|tree| tree.files).sum(),
            du_bytes: trees.iter().map(|tree| tree.du).sum(),
            real_bytes: shares.real,
            alone_bytes: None,
            private_bytes: None,
            unseen_files: trees.iter().map(|tree| tree.unseen).sum(),
        });
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn tree(device: u64, extents: &[(u64, u64)], elsewhere: u64) -> Tree {
        let extents = extents.iter().map(|(from, to)| Extent { device, from: *from, to: *to }).collect();
        Tree { extents, elsewhere, ..Tree::default() }
    }

    #[test]
    fn what_two_trees_share_is_counted_once() {
        let shares = share(&[tree(1, &[(0, 100), (200, 300)], 7), tree(1, &[(50, 250)], 0), tree(2, &[(0, 100)], 0)]);
        assert_eq!(shares.real, 300 + 7 + 100);
        assert_eq!(shares.each[0], Share { real: 207, alone: 107 });
        assert_eq!(shares.each[1], Share { real: 200, alone: 100 });
        assert_eq!(shares.each[2], Share { real: 100, alone: 100 });
    }

    proptest! {
        #[test]
        fn it_is_what_a_map_of_the_disk_says(
            all in proptest::collection::vec(proptest::collection::vec((0_u64..60, 1_u64..20, 1_u64..3), 0..8), 1..4)
        ) {
            let trees: Vec<_> = all.iter().map(|tree| Tree {
                extents: tree.iter().map(|(from, size, device)| Extent { device: *device, from: *from, to: from + size }).collect(),
                ..Tree::default()
            }).collect();
            let has = |tree: &[(u64, u64, u64)], device, at| {
                tree.iter().any(|(from, size, on)| *on == device && (*from..from + size).contains(&at))
            };
            let mut expected = Shares { real: 0, each: vec![Share::default(); all.len()] };
            for device in 1..3 {
                for at in 0..80 {
                    let who: Vec<_> = (0..all.len()).filter(|tree| has(&all[*tree], device, at)).collect();
                    expected.real += u64::from(!who.is_empty());
                    for tree in &who {
                        expected.each[*tree].real += 1;
                        expected.each[*tree].alone += u64::from(who.len() == 1);
                    }
                }
            }
            prop_assert_eq!(share(&trees), expected);
        }
    }

    fn noise(size: usize, seed: u64) -> Vec<u8> {
        let mut dice = crate::units::Dice::new(seed);
        (0..size / 8).flat_map(|_| dice.throw().to_ne_bytes()).collect()
    }

    fn write(path: &Path, bytes: &[u8]) {
        use std::io::Write;
        let mut file = File::create(path).unwrap();
        file.write_all(bytes).unwrap();
        file.sync_all().unwrap();
    }

    #[test]
    fn copies_take_twice_and_names_take_nothing() {
        let root = tempfile::tempdir().unwrap();
        let (one, two) = (root.path().join("one"), root.path().join("two"));
        std::fs::create_dir_all(&one).unwrap();
        std::fs::create_dir_all(&two).unwrap();
        write(&one.join("a"), &noise(1 << 20, 1));
        std::fs::hard_link(one.join("a"), one.join("b")).unwrap();
        write(&two.join("a"), &noise(1 << 20, 1));
        let lines = report(&[one, two]).unwrap();
        assert_eq!((lines.len(), lines[0].files, lines[0].unseen_files), (3, 1, 0));
        for line in &lines[..2] {
            assert!((1_048_576..1_310_720).contains(&line.real_bytes), "{line:?}");
            assert_eq!(line.real_bytes, line.alone_bytes.unwrap());
        }
        assert_eq!(lines[2].real_bytes, lines[0].real_bytes + lines[1].real_bytes);
    }

    #[test]
    fn clones_share_until_somebody_writes() {
        let root = tempfile::tempdir().unwrap();
        if !crate::volume::can_clone(root.path()).unwrap() {
            if cfg!(target_os = "macos") {
                panic!("every disk of a Mac can clone");
            }
            eprintln!("skipped: this volume cannot share blocks");
            return;
        }
        let size = 4 << 20;
        let (one, two) = (root.path().join("one"), root.path().join("two"));
        write(&one, &noise(size, 2));
        crate::volume::clone_file(&one, &two).unwrap();
        let both = [one.clone(), two.clone()];
        let lines = report(&both).unwrap();
        assert_eq!(lines[2].du_bytes, 2 * size as u64);
        assert_eq!(lines[2].real_bytes, size as u64, "{lines:?}");
        assert_eq!(lines[1].alone_bytes, Some(0));

        use std::os::unix::fs::FileExt;
        let file = OpenOptions::new().write(true).open(&two).unwrap();
        file.write_all_at(&noise(4096, 3), 1 << 20).unwrap();
        file.sync_all().unwrap();
        let alone = report(&both).unwrap()[1].alone_bytes.unwrap();
        assert!((4096..=256 << 10).contains(&alone), "{alone}");
    }
}
