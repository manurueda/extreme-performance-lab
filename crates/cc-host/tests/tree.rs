//! A real tree of processes, against what the system says at its end.

use cc_host::TreeSampler;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Shells that work one after another, two at a time, and one that nobody waits for.
const WORK: &str = r#"
burn() { i=0; while [ $i -lt "$1" ]; do i=$((i+1)); done; }
for n in 1 2 3; do
  sh -c 'i=0; while [ $i -lt 60000 ]; do i=$((i+1)); done' &
  (burn 60000)
  wait
done
burn 30000
"#;

/// What the system says that a child of ours and those that it waited for have used, in milliseconds. It waits for it.
fn wait(pid: u32) -> f64 {
    let mut status = 0;
    // SAFETY: it is made of numbers, and all of them can be zero.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: both are ours to write, and it is our child.
    let waited = unsafe { libc::wait4(pid as i32, &mut status, 0, &mut usage) };
    assert_eq!((waited, status), (pid as i32, 0));
    let ms = |time: libc::timeval| time.tv_sec as f64 * 1e3 + time.tv_usec as f64 / 1e3;
    ms(usage.ru_utime) + ms(usage.ru_stime)
}

#[test]
#[allow(clippy::zombie_processes, reason = "`wait` waits for it, and asks what it cost")]
fn nothing_is_lost_and_nothing_is_counted_twice() {
    let child = Command::new("sh").args(["-c", WORK]).stdin(Stdio::null()).spawn().unwrap();
    let mut tree = TreeSampler::new("shells", child.id());
    let limit = Instant::now() + Duration::from_secs(60);
    let (mut most, mut last) = (0, 0.0);
    // Until it has ended. Nobody has waited for it, so its numbers are still there.
    let sample = loop {
        let sample = tree.sample();
        most = most.max(sample.processes);
        let cpu = sample.cpu_ms.unwrap();
        assert!(cpu >= last, "{cpu} after {last}");
        last = cpu;
        if sample.processes == 0 {
            break sample;
        }
        assert!(Instant::now() < limit, "{sample:?}");
        std::thread::sleep(Duration::from_millis(3));
    };
    assert!(most >= 2, "{most}");
    assert_eq!((sample.label.as_str(), sample.pid), ("shells", child.id()));
    let expected = wait(child.id());
    // A tick of Linux is 10 ms, and each process can lose one.
    assert!((last - expected).abs() <= expected * 0.1 + 80.0, "{last} and the system says {expected}");
    // Shared out by program it is the same, and nothing was given to two of them.
    let shared: f64 = sample.programs.iter().filter_map(|one| one.cpu_ms).sum();
    assert!((shared - last).abs() < 0.001, "{shared} and {last}: {:?}", sample.programs);
    // It is still what it was when there is nobody.
    assert_eq!(tree.sample().cpu_ms, Some(last));
}

#[test]
fn an_orphan_is_still_of_the_program() {
    // The one in the middle ends, and its child gets another parent.
    let mut child = Command::new("sh")
        .args(["-c", "sh -c 'sleep 60 & echo ready; read x' ; echo gone; read x"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = std::io::BufRead::lines(std::io::BufReader::new(child.stdout.take().unwrap()));
    let mut input = child.stdin.take().unwrap();
    assert_eq!(said.next().unwrap().unwrap(), "ready");
    let mut tree = TreeSampler::new("shells", child.id());
    assert_eq!(tree.sample().processes, 3);
    let before = tree.pids();
    std::io::Write::write_all(&mut input, b"\n").unwrap();
    assert_eq!(said.next().unwrap().unwrap(), "gone");
    assert_eq!(tree.sample().processes, 2);
    std::io::Write::write_all(&mut input, b"\n").unwrap();
    child.wait().unwrap();
    assert_eq!(tree.sample().processes, 1);
    let orphan = tree.pids()[0];
    assert!(before.contains(&orphan) && orphan != child.id());
    // SAFETY: it takes two numbers, and it is the `sleep` that we started.
    unsafe { libc::kill(orphan as i32, libc::SIGKILL) };
}

#[test]
fn each_program_has_its_name_and_says_where_it_comes_from() {
    // By its path: on a Mac `sh` is a small program that becomes another one.
    let mut child = Command::new("/bin/bash")
        .args(["-c", "sleep 60 & /bin/bash -c 'sleep 60 & read x; kill $!' ; kill $!; wait"])
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut tree = TreeSampler::new("shells", child.id());
    let limit = Instant::now() + Duration::from_secs(60);
    let mut known = std::collections::BTreeMap::new();
    // Until both have become what they are going to be. Only what is new is said, so we keep the last of each.
    loop {
        for one in tree.sample().programs {
            known.insert((one.name.clone(), one.own, one.branch.clone()), one.processes);
        }
        if known.iter().filter(|((name, ..), _)| name.as_deref() == Some("sleep")).map(|(_, count)| count).sum::<u32>()
            == 2
        {
            break;
        }
        assert!(Instant::now() < limit, "{known:?}");
        std::thread::sleep(Duration::from_millis(3));
    }
    // The shells run the same file, so both are the program itself, and it has started both of the others.
    let is = |name: &str, own, branch: Option<&str>| (Some(name.to_owned()), own, branch.map(str::to_owned));
    let own: u32 = known.iter().filter(|((_, own, _), _)| *own).map(|(_, count)| count).sum();
    assert_eq!((own, known[&is("sleep", false, Some("sleep"))]), (2, 2), "{known:?}");
    drop(child.stdin.take());
    child.wait().unwrap();
}
