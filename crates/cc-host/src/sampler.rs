//! How the whole machine is, one moment after another.

use crate::sys;
use lab_core::event::{HostSample, Pressure};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// What a processor has done since the machine started, in ticks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Ticks {
    pub busy: [u64; 3],
    pub idle: u64,
}

/// The kind of a core.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Performance,
    Efficiency,
    Unknown,
}

/// How many cores there are.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Cores {
    pub performance: Option<u32>,
    pub efficiency: Option<u32>,
}

/// The memory of the machine, in bytes.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Memory {
    pub total: Option<u64>,
    pub used: Option<u64>,
    pub available: Option<u64>,
    pub compressed: Option<u64>,
    pub swap_used: Option<u64>,
    pub pressure: Option<Pressure>,
}

/// What went to and came from the disks since the machine started, in bytes, and how much was waited for them.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Disks {
    pub read: Option<u64>,
    pub written: Option<u64>,
    /// What the system says itself: see [`HostSample::disk_waiting`].
    pub waiting: Option<f64>,
    /// If it does not: what all the operations took since the machine started, one added to the other, in nanoseconds.
    pub took_ns: Option<u64>,
}

/// Looks at the machine. How busy the processors are is about the time since the last look, so it remembers it.
#[derive(Debug)]
pub struct Sampler {
    disk: PathBuf,
    kinds: Vec<Kind>,
    cores: Option<Vec<Ticks>>,
    energy: Option<(Instant, u64)>,
    /// What the operations of the disks had taken, at each look of the last ten seconds and at the one before.
    took: VecDeque<(Instant, u64)>,
}

impl Sampler {
    /// Begins now. The free space will be that of the disk that has this path.
    pub fn new(disk: impl Into<PathBuf>) -> Self {
        // A Mac has to look for its sensors the first time, and that is not for when somebody is measuring.
        let _ = sys::temperature();
        Self { disk: disk.into(), kinds: sys::kinds(), cores: sys::cores(), energy: energy(), took: VecDeque::new() }
    }

    /// How the machine is now, and how busy it has been since the last time that somebody asked. If hardly any time has
    /// gone by, nobody can tell how busy, and it is not there.
    pub fn sample(&mut self) -> HostSample {
        let memory = sys::memory();
        let disks = sys::disks();
        let waiting = disks.waiting.or_else(|| waited(&mut self.took, (Instant::now(), disks.took_ns?)));
        let busy = self.busy();
        HostSample {
            cpu: busy.all,
            cpu_performance: busy.performance,
            cpu_efficiency: busy.efficiency,
            load_1m: load_1m(),
            gpu: sys::gpu(),
            memory_used_bytes: memory.used,
            memory_available_bytes: memory.available,
            memory_compressed_bytes: memory.compressed,
            memory_pressure: memory.pressure,
            swap_used_bytes: memory.swap_used,
            disk_read_bytes: disks.read,
            disk_written_bytes: disks.written,
            disk_waiting: waiting,
            disk_free_bytes: free_space(&self.disk),
            thermal: sys::thermal(),
            temperature_c: sys::temperature(),
            power_w: self.power(),
            on_battery: sys::on_battery(),
        }
    }

    fn busy(&mut self) -> Busy {
        let Some(now) = sys::cores() else { return Busy::default() };
        let busy = match &self.cores {
            Some(before) if before.len() == now.len() => Busy::between(before, &now, &self.kinds),
            _ => Busy::default(),
        };
        // If no tick went by, the next one still counts from the last time.
        if busy.all.is_some() || self.cores.as_ref().is_none_or(|before| before.len() != now.len()) {
            self.cores = Some(now);
        }
        busy
    }

    fn power(&mut self) -> Option<f64> {
        let Some(now) = energy() else { return sys::power_w() };
        let before = self.energy;
        self.energy = Some(now);
        let (began, then) = before?;
        let seconds = now.0.duration_since(began).as_secs_f64();
        // The counter goes around now and then. That time there is no answer.
        let used = now.1.checked_sub(then)? as f64 / 1e6;
        (seconds > 0.0).then_some(used / seconds)
    }
}

fn energy() -> Option<(Instant, u64)> {
    sys::chip_energy_uj().map(|energy| (Instant::now(), energy))
}

/// How much of what the operations took was waiting behind others, since the look that was ten seconds ago or the first
/// one. How many were there at once, on average, is what they took by what went by. Nothing until a second has.
fn waited(looks: &mut VecDeque<(Instant, u64)>, now: (Instant, u64)) -> Option<f64> {
    looks.push_back(now);
    let old = |look: &(Instant, u64)| now.0.duration_since(look.0) >= Duration::from_secs(10);
    // A disk that somebody took out takes its count with it, and then it begins again.
    while looks.get(1).is_some_and(old) || looks.front()?.1 > now.1 {
        looks.pop_front();
    }
    let (began, before) = *looks.front()?;
    let went_by = now.0.duration_since(began);
    let at_once = (now.1 - before) as f64 / went_by.as_nanos().max(1) as f64;
    (went_by >= Duration::from_secs(1)).then(|| if at_once > 1.0 { 1.0 - 1.0 / at_once } else { 0.0 })
}

/// How busy the processors were, from 0 to 1.
#[derive(Debug, Default, PartialEq)]
struct Busy {
    all: Option<f64>,
    performance: Option<f64>,
    efficiency: Option<f64>,
}

impl Busy {
    fn between(before: &[Ticks], now: &[Ticks], kinds: &[Kind]) -> Self {
        let share = |of: Option<Kind>| {
            let (mut busy, mut all) = (0, 0);
            for (at, (before, now)) in before.iter().zip(now).enumerate() {
                if of.is_some_and(|kind| kinds.get(at) != Some(&kind)) {
                    continue;
                }
                let worked: u64 = before.busy.iter().zip(now.busy).map(|(before, now)| sys::since(now, *before)).sum();
                busy += worked;
                all += worked + sys::since(now.idle, before.idle);
            }
            (all > 0).then(|| busy as f64 / all as f64)
        };
        Self {
            all: share(None),
            performance: share(Some(Kind::Performance)),
            efficiency: share(Some(Kind::Efficiency)),
        }
    }
}

/// How many programs want a processor, on average over the last minute.
pub(crate) fn load_1m() -> Option<f64> {
    let mut load = [0.0; 3];
    // SAFETY: it writes three numbers at most, which is what `load` has.
    (unsafe { libc::getloadavg(load.as_mut_ptr(), 3) } >= 1).then_some(load[0])
}

/// What somebody who is not root can still write on the disk that has this path, or the nearest folder above it that
/// is there.
pub fn free_space(path: &std::path::Path) -> Option<u64> {
    let there = path.ancestors().find(|path| path.exists()).unwrap_or(std::path::Path::new("."));
    let disk = rustix::fs::statvfs(there).ok()?;
    Some(disk.f_bavail.saturating_mul(disk.f_frsize))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticks(busy: u64, idle: u64) -> Ticks {
        Ticks { busy: [busy, 0, 0], idle }
    }

    #[test]
    fn each_kind_of_core_on_its_own() {
        let before = [ticks(100, 100), ticks(0, 0), ticks(0, 50)];
        let now = [ticks(190, 110), ticks(10, 90), ticks(0, 150)];
        let kinds = [Kind::Performance, Kind::Performance, Kind::Efficiency];
        let busy = Busy::between(&before, &now, &kinds);
        assert_eq!(busy, Busy { all: Some(100.0 / 300.0), performance: Some(0.5), efficiency: Some(0.0) });
        assert_eq!(Busy::between(&before, &now, &[]).efficiency, None);
        assert_eq!(Busy::between(&now, &now, &kinds), Busy::default());
    }

    #[test]
    fn disks_with_many_things_to_do_make_each_one_wait() {
        let began = Instant::now();
        let mut looks = VecDeque::new();
        let mut look =
            |second: u64, took_s: f64| waited(&mut looks, (began + Duration::from_secs(second), (took_s * 1e9) as u64));
        assert_eq!(look(0, 100.0), None);
        // One at a time, or less, waits for nobody.
        assert_eq!(look(2, 101.0), Some(0.0));
        // What the operations of ten seconds took is 40 s: four at once on average, and three of them waited.
        assert_eq!(look(5, 101.0), Some(0.0));
        assert_eq!(look(10, 140.0), Some(0.75));
        assert_eq!(look(15, 151.0), Some(0.8));
        // After a long while without a look it counts from the last one.
        assert_eq!(look(115, 151.0), Some(0.0));
        // A disk went away, and nothing can be said until there are two looks again.
        assert_eq!(look(120, 3.0), None);
        assert_eq!(look(121, 3.5), Some(0.0));
    }

    /// Linux says it itself. On a Mac it is worked out of what the drivers count.
    #[cfg(target_os = "macos")]
    #[test]
    fn whoever_writes_next_to_many_others_waits_for_the_disk() {
        use std::io::{Seek, Write};
        use std::sync::atomic::{AtomicBool, Ordering};

        let (folder, is_enough) = (tempfile::tempdir().unwrap(), AtomicBool::new(false));
        let writer = |number: usize| {
            let mut file = std::fs::File::create(folder.path().join(number.to_string())).unwrap();
            // Past the memory of the system, or the disk would hear of it when it suits the system.
            rustix::fs::fcntl_nocache(&file, true).unwrap();
            while !is_enough.load(Ordering::Relaxed) {
                file.rewind().unwrap();
                file.write_all(&vec![number as u8; 4 << 20]).unwrap();
            }
        };
        let most = std::thread::scope(|scope| {
            for number in 0..16 {
                scope.spawn(move || writer(number));
            }
            let (mut sampler, mut most) = (Sampler::new(folder.path()), 0.0_f64);
            let limit = Instant::now() + Duration::from_secs(60);
            while most < 0.5 && Instant::now() < limit {
                std::thread::sleep(Duration::from_millis(250));
                most = most.max(sampler.sample().disk_waiting.unwrap_or(0.0));
            }
            is_enough.store(true, Ordering::Relaxed);
            most
        });
        assert!(most >= 0.5, "with 16 who write at once only {most} of what they took was waiting");
    }

    #[test]
    fn the_machine_says_what_every_machine_says() {
        let mut sampler = Sampler::new(".");
        // Until there has been a tick there is no answer, and then there is.
        let limit = Instant::now() + std::time::Duration::from_secs(10);
        let sample = loop {
            let sample = sampler.sample();
            if sample.cpu.is_some() || Instant::now() > limit {
                break sample;
            }
            std::thread::yield_now();
        };
        // The disks too: a Linux without /proc/pressure/io, or a Mac before a second has gone by, says nothing.
        let disks = sample.disk_waiting;
        for share in
            [sample.cpu, sample.cpu_performance, sample.cpu_efficiency, sample.gpu, disks].into_iter().flatten()
        {
            assert!((0.0..=1.0).contains(&share), "{sample:?}");
        }
        assert!(sample.cpu.is_some() && sample.load_1m.is_some(), "{sample:?}");
        assert!(sample.memory_used_bytes.unwrap() > 1 << 20, "{sample:?}");
        assert!(sample.memory_available_bytes.unwrap() > 1 << 20, "{sample:?}");
        assert!(sample.disk_free_bytes.unwrap() > 0, "{sample:?}");
    }

    #[test]
    fn a_folder_that_is_not_there_yet_is_on_the_disk_of_the_one_above() {
        let folder = tempfile::tempdir().unwrap();
        assert!(free_space(&folder.path().join("not/yet")).unwrap() > 0);
    }
}
