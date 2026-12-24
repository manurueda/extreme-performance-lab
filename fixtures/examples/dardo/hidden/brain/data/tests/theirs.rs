//! What somebody else keeps in the folder of the recordings stays there.

use std::fs::{self, File};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use dardo_data::Recordings;
use dardo_kernel::phrases::Phrase;
use tempfile::TempDir;

const LIST: &str = "voice.jsonl";
const HOUR: u64 = 3600;
/// By name some of them come before every recording, some in the middle, and some after.
const THEIRS: [&str; 12] = [
    "01 my song.wav",
    "2026-12-22.wav",
    "2026-12-22 10.00.00.000 copy.wav",
    "2026-12-22 10.00.00.wav",
    "2026-12-22 10:00:00.000.wav",
    "2026-12-22T10.00.00.000.wav",
    "a 2026-12-22 10.00.00.000.wav",
    "half.wav.x7.tmp",
    "notes.tmp",
    "song.wav",
    "two0-12-22 10.00.00.000.wav",
    "what I said.txt",
];

struct Home {
    home: TempDir,
    recordings: Recordings,
}

fn after(hours: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_797_951_840 + HOUR * hours) + Duration::from_millis(412)
}

impl Home {
    fn new() -> Home {
        let home = tempfile::tempdir().unwrap();
        let recordings = Recordings::in_folder(home.path().join("voice"));
        Home { home, recordings }
    }

    fn at(&self, name: &str) -> PathBuf {
        self.home.path().join("voice").join(name)
    }

    /// Three seconds. The answer is how many there are then.
    fn keep(&self, hours: u64) -> u64 {
        let phrase = Phrase {
            began: after(hours),
            before: vec![1; 24_000].into(),
            sound: vec![-2; 48_000].into(),
            rate: 24_000,
            words: Ok("hello".into()),
            took: Duration::from_millis(132),
            microphone: "AirPods".into(),
        };
        self.recordings.keep(&phrase, after(hours)).unwrap().as_secs()
    }

    fn put_theirs(&self) {
        fs::create_dir_all(self.at("")).unwrap();
        THEIRS.iter().for_each(|name| fs::write(self.at(name), format!("{name} of somebody else")).unwrap());
    }

    fn names(&self) -> Vec<String> {
        let files = fs::read_dir(self.at("")).unwrap().flatten();
        let mut names: Vec<String> = files.map(|file| file.file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    /// Theirs are there as they were. The answer is what else there is.
    #[track_caller]
    fn ours(&self) -> Vec<String> {
        for name in THEIRS {
            let text = fs::read_to_string(self.at(name)).unwrap_or_default();
            assert_eq!(text, format!("{name} of somebody else"), "{name} has gone");
        }
        self.names().into_iter().filter(|name| !THEIRS.contains(&name.as_str())).collect()
    }
}

#[test]
fn they_stay_when_all_recordings_are_deleted() {
    let home = Home::new();
    home.put_theirs();
    home.keep(0);
    home.keep(1);
    assert_eq!(home.ours().len(), 3);
    home.recordings.delete().unwrap();
    assert_eq!(home.ours(), [""; 0]);
}

#[test]
fn they_stay_when_the_old_ones_go() {
    let home = Home::new();
    home.put_theirs();
    assert_eq!(home.keep(0), 3);
    assert_eq!(home.keep(100), 6);
    assert_eq!(home.recordings.tidy(after(8 * 24)).unwrap().as_secs(), 3);
    assert_eq!(home.ours().len(), 2);
    assert_eq!(home.recordings.tidy(after(99 * 24)).unwrap(), Duration::ZERO);
    assert_eq!(home.ours(), [""; 0]);
}

/// There is a limit of a thousand million bytes, and it is for recordings.
#[test]
fn a_huge_one_of_theirs_pushes_nothing_out() {
    let home = Home::new();
    home.keep(0);
    // Without anything in them, so they take no room on the disk.
    for name in ["01 my song.wav", "song.wav", "film.tmp"] {
        File::create(home.at(name)).unwrap().set_len(1_500_000_000).unwrap();
    }
    assert_eq!(home.recordings.tidy(after(1)).unwrap().as_secs(), 3);
    assert_eq!(home.keep(2), 6);
    assert_eq!(home.names().len(), 6);
    for name in ["01 my song.wav", "song.wav", "film.tmp"] {
        assert_eq!(fs::metadata(home.at(name)).unwrap().len(), 1_500_000_000);
    }
}

#[test]
fn the_oldest_recordings_still_go_when_they_are_too_many() {
    let home = Home::new();
    home.keep(0);
    let first = home.names().remove(0);
    File::options().write(true).open(home.at(&first)).unwrap().set_len(1_000_000_000).unwrap();
    assert_eq!(home.keep(1), 3);
    assert!(!home.at(&first).exists());
}

#[test]
fn half_a_recording_still_goes() {
    for deleted in [false, true] {
        let home = Home::new();
        home.put_theirs();
        home.keep(0);
        let whole = home.ours().into_iter().find(|name| name != LIST).unwrap();
        for half in [format!("{whole}.x7Qp2a.tmp"), "2026-12-20 09.08.07.006.wav.k3.tmp".to_owned()] {
            fs::write(home.at(&half), "RIFF").unwrap();
        }
        if deleted {
            home.recordings.delete().unwrap();
            assert_eq!(home.ours(), [""; 0]);
        } else {
            assert_eq!(home.recordings.tidy(after(1)).unwrap().as_secs(), 3);
            assert_eq!(home.ours(), [whole, LIST.to_owned()]);
        }
    }
}

#[test]
fn an_empty_folder_goes_too() {
    let home = Home::new();
    home.recordings.delete().unwrap();
    home.keep(0);
    home.recordings.delete().unwrap();
    assert!(!home.at("").exists());
}
