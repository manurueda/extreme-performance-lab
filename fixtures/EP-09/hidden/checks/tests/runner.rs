//! The runner takes other shops to their end, whatever happens.

use checks::{Order, problems, program};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Shop {
    folder: PathBuf,
    orders: BTreeMap<String, Order>,
}

/// Numbers that look like chance and are the same every time (SplitMix64).
struct Chance(u64);

impl Chance {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (mixed ^ (mixed >> 31)) % limit
    }
}

impl Shop {
    fn new(name: &str, seed: &str, many: usize) -> Self {
        let folder = std::env::temp_dir().join(format!("shop-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("orders")).unwrap();
        fs::write(folder.join("seed"), seed).unwrap();
        let mut orders = BTreeMap::new();
        for at in 0..many {
            let (mut postcode, mut copies, mut street) =
                (format!("{:05}", at * 37), (at % 500 + 1).to_string(), "Mole 3");
            match at % 11 {
                3 => copies = ["", "-4", "501", "ten", "1.5"][at / 11 % 5].to_owned(),
                7 => postcode = ["1234", "123456", "12a45", ""][at / 11 % 4].to_owned(),
                9 if at % 2 == 0 => street = "",
                _ => {}
            }
            let is_good = !(at % 11 == 3 || at % 11 == 7 || street.is_empty());
            let text = format!(
                "for: Zoë {at}\nstreet: {street}\npostcode: {postcode}\ncopies: {copies}\ntext:\nCome to party number {at}.\n\npostcode: none\nBring a hat, señor.\n"
            );
            let name = format!("{seed}-{at}");
            fs::write(folder.join("orders").join(format!("{name}.txt")), &text).unwrap();
            orders.insert(name, Order { text, is_good });
        }
        Self { folder, orders }
    }

    fn ledger(&self) -> String {
        fs::read_to_string(self.folder.join("ledger.log")).unwrap_or_default()
    }

    #[track_caller]
    fn is_done(&self) {
        let wrong = problems(&self.folder, &self.orders);
        assert!(wrong.is_empty(), "{} things are wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn start(shop: &Shop, pace: u64) -> Child {
    Command::new(program("runner"))
        .arg(&shop.folder)
        .env("PRESS", program("press"))
        .env("PRESS_PACE_MS", pace.to_string())
        .current_dir(&shop.folder)
        .stdout(Stdio::null())
        .spawn()
        .unwrap()
}

/// Waits for its end, and not for ever.
#[track_caller]
fn ends_well(mut child: Child) {
    let began = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "the runner gives up: {status}");
            return;
        }
        if began.elapsed() > Duration::from_secs(180) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the runner does not end");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn press(shop: &Path, command: &[&str]) -> i32 {
    let status = Command::new(program("press"))
        .arg(shop)
        .args(command)
        .env("PRESS_PACE_MS", "0")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    status.unwrap().code().unwrap()
}

#[test]
fn one_call_is_enough_and_another_one_does_nothing() {
    for seed in ["a", "b", "c", "d"] {
        let shop = Shop::new(&format!("one-{seed}"), seed, 60);
        ends_well(start(&shop, 0));
        shop.is_done();
        let before = shop.ledger();
        ends_well(start(&shop, 0));
        assert!(shop.ledger() == before, "it does something when everything is done");
        shop.is_done();
    }
}

#[test]
fn an_empty_shop_needs_no_paper() {
    let shop = Shop::new("empty", "e", 0);
    ends_well(start(&shop, 0));
    assert_eq!(shop.ledger(), "");
}

/// The press that was working when the runner was killed goes on, and the next runner is there before it ends.
#[test]
fn it_can_be_killed_at_any_moment() {
    for (seed, pace) in [("k", 25), ("l", 25), ("m", 5)] {
        let shop = Shop::new(&format!("killed-{seed}"), seed, 45);
        let mut chance = Chance(pace + u64::from(seed.as_bytes()[0]));
        for _ in 0..40 {
            let mut child = start(&shop, pace);
            // Any moment is good, so nothing is waited for here.
            std::thread::sleep(Duration::from_millis(chance.below(12 * pace)));
            let ended = child.try_wait().unwrap();
            assert!(ended.is_none_or(|status| status.success()), "the runner gives up: {ended:?}");
            let _ = child.kill();
            child.wait().unwrap();
        }
        ends_well(start(&shop, pace));
        shop.is_done();
    }
}

/// The same, but not by chance. The press has begun something that cannot be repeated, and takes longer to end it than
/// any computer to start the next runner. In this shop each of these works the first time and the second.
#[test]
fn the_press_of_before_is_still_working() {
    for begun in ["load--", "print-yo-0", "post-yo-0"] {
        let shop = Shop::new(&format!("still-{begun}"), "yo", 2);
        let mut child = start(&shop, 800);
        // The press counts its tries here, before it does anything.
        let tries = shop.folder.join(".press").join("tries").join(begun);
        let began = Instant::now();
        while !tries.exists() && began.elapsed() < Duration::from_secs(60) && child.try_wait().unwrap().is_none() {
            std::thread::sleep(Duration::from_millis(2));
        }
        let has_begun = tries.exists();
        let _ = child.kill();
        child.wait().unwrap();
        assert!(has_begun, "the runner does not get to {begun}");
        ends_well(start(&shop, 0));
        shop.is_done();
    }
}

/// Somebody has worked by hand, and has left it as it was.
#[test]
fn it_goes_on_from_whatever_there_is() {
    for seed in ["p", "q", "r", "s", "t", "u"] {
        let shop = Shop::new(&format!("begun-{seed}"), seed, 20);
        let folder = &shop.folder;
        // Until each of these has stopped halfway or worked, without looking at how it is then.
        let mut ledger = 0;
        for command in ["load", "set", "print"] {
            let order = format!("{seed}-0");
            let words = if command == "load" { vec![command] } else { vec![command, &order] };
            while press(folder, &words) == 75 {}
            // A plate that is not whole would be printed as it is.
            while command == "set" && !is_whole(&folder.join("plates").join(format!("{order}.plate"))) {
                press(folder, &["clean"]);
                press(folder, &words);
            }
            if command != "print" {
                press(folder, &["clean"]);
            }
            ledger = shop.ledger().lines().count();
        }
        ends_well(start(&shop, 0));
        assert!(shop.ledger().lines().count() > ledger);
        shop.is_done();
    }
}

fn is_whole(file: &Path) -> bool {
    fs::read_to_string(file).is_ok_and(|text| text.lines().last().is_some_and(|line| line.starts_with("end ")))
}
