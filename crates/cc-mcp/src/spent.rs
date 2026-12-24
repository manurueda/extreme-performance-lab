//! How much time of a processor a server has used: its program, and whatever that one has started and has the same group,
//! because `npx` and others start the real server as a child.

/// In milliseconds. Nothing if this system does not say it.
#[cfg(target_os = "linux")]
pub async fn group_ms(group: u32) -> Option<f64> {
    let tick = 1000.0 / rustix::param::clock_ticks_per_second() as f64;
    let mut ticks = None;
    for one in std::fs::read_dir("/proc").ok()?.flatten() {
        if one.file_name().to_string_lossy().bytes().all(|byte| byte.is_ascii_digit())
            // It can have ended meanwhile.
            && let Ok(stat) = std::fs::read_to_string(one.path().join("stat"))
            && let Some((_, more)) = from_stat(&stat).filter(|(its, _)| *its == group)
        {
            ticks = Some(ticks.unwrap_or(0) + more);
        }
    }
    ticks.map(|ticks| ticks as f64 * tick)
}

/// In milliseconds. Nothing if this system does not say it.
#[cfg(not(target_os = "linux"))]
pub async fn group_ms(group: u32) -> Option<f64> {
    let mut ps = tokio::process::Command::new("ps");
    ps.args(["-A", "-o", "pgid=,time="]).env("LC_ALL", "C").stdin(std::process::Stdio::null()).kill_on_drop(true);
    let said = tokio::time::timeout(std::time::Duration::from_secs(5), ps.output()).await.ok()?.ok()?;
    from_ps(&String::from_utf8_lossy(&said.stdout), group)
}

/// The group in a `/proc/PID/stat`, and the ticks of that process and of its children that have ended. The second field is
/// a name that can have anything in it.
#[cfg(target_os = "linux")]
fn from_stat(stat: &str) -> Option<(u32, u64)> {
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    let ticks = fields.get(11..15)?.iter().map(|ticks| ticks.parse::<u64>().ok()).sum::<Option<u64>>()?;
    Some((fields.get(2)?.parse().ok()?, ticks))
}

/// All of a group, from lines with a group and a time such as `1-02:03:04.05`.
#[cfg(any(test, not(target_os = "linux")))]
fn from_ps(text: &str, group: u32) -> Option<f64> {
    let time = |text: &str| -> Option<f64> {
        let (days, rest) = text.split_once('-').unwrap_or(("0", text));
        let seconds = rest.split(':').try_fold(0.0, |all, part| Some(all * 60.0 + part.parse::<f64>().ok()?))?;
        Some((days.parse::<f64>().ok()? * 86_400.0 + seconds) * 1000.0)
    };
    let mut all = None;
    for line in text.lines() {
        let mut words = line.split_whitespace();
        if words.next().and_then(|word| word.parse().ok()) == Some(group) {
            all = Some(all.unwrap_or(0.0) + time(words.next()?)?);
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_times_of_ps() {
        let text = "    1   3:21.50\n  700   0:01.25\n  700 1-01:00:00.00\n   70   9:00.00\n";
        assert_eq!(from_ps(text, 700), Some(90_001_250.0));
        assert_eq!(from_ps(text, 2), None);
        assert_eq!(from_ps("700 what\n", 700), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_times_of_proc() {
        let stat = "42 (a) b (c)) S 1 700 700 0 -1 4194560 100 0 0 0 5 6 7 8 20 0 1 0 100 0 0";
        assert_eq!(from_stat(stat), Some((700, 26)));
        assert_eq!(from_stat("42 (a) S 1 700"), None);
    }

    #[tokio::test]
    async fn a_group_that_works_uses_time() {
        use std::os::unix::process::CommandExt;
        let mut child =
            std::process::Command::new("sh").args(["-c", "while :; do :; done"]).process_group(0).spawn().unwrap();
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let mut spent = 0.0;
        while spent < 50.0 && std::time::Instant::now() < limit {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            spent = group_ms(child.id()).await.unwrap_or_default();
        }
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(spent >= 50.0, "{spent}");
    }
}
