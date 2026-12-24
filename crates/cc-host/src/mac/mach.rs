//! What the kernel says through Mach: processors, memory and its unit of time.

use crate::sampler::Ticks;
use std::ffi::{c_int, c_uint};
use std::sync::OnceLock;

type Port = c_uint;

const PROCESSOR_CPU_LOAD_INFO: c_int = 2;
const HOST_VM_INFO64: c_int = 4;

unsafe extern "C" {
    static mach_task_self_: Port;
    fn mach_host_self() -> Port;
    fn mach_timebase_info(info: *mut Timebase) -> c_int;
    fn host_processor_info(
        host: Port,
        flavor: c_int,
        count: *mut c_uint,
        info: *mut *mut c_int,
        size: *mut c_uint,
    ) -> c_int;
    fn host_statistics64(host: Port, flavor: c_int, info: *mut c_int, size: *mut c_uint) -> c_int;
    fn vm_deallocate(task: Port, address: usize, size: usize) -> c_int;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Timebase {
    numer: u32,
    denom: u32,
}

/// The name of this machine for the kernel. Each time that somebody asks for it counts, so we ask once.
fn host() -> Port {
    static HOST: OnceLock<Port> = OnceLock::new();
    // SAFETY: it takes nothing and gives a number.
    *HOST.get_or_init(|| unsafe { mach_host_self() })
}

/// What this program is called by the kernel.
pub(crate) fn this_program() -> Port {
    // SAFETY: it is written once, before `main`, and only read afterwards.
    unsafe { mach_task_self_ }
}

/// From ticks of Mach to nanoseconds. On Apple silicon a tick is 125/3 of them.
pub(crate) fn nanos(ticks: u64) -> u64 {
    static BASE: OnceLock<Timebase> = OnceLock::new();
    let base = BASE.get_or_init(|| {
        let mut base = Timebase::default();
        // SAFETY: `base` has the two numbers that it writes.
        let status = unsafe { mach_timebase_info(&mut base) };
        if status == 0 && base.denom != 0 { base } else { Timebase { numer: 1, denom: 1 } }
    });
    u64::try_from(u128::from(ticks) * u128::from(base.numer) / u128::from(base.denom)).unwrap_or(u64::MAX)
}

/// What each processor has done since the machine started.
pub(crate) fn processors() -> Option<Vec<Ticks>> {
    let (mut count, mut size) = (0, 0);
    let mut info: *mut c_int = std::ptr::null_mut();
    // SAFETY: the three are ours to write. The kernel makes the list, and leaves in `size` how many numbers it has.
    let status = unsafe { host_processor_info(host(), PROCESSOR_CPU_LOAD_INFO, &mut count, &mut info, &mut size) };
    if status != 0 || info.is_null() {
        return None;
    }
    // SAFETY: the kernel has just put `size` numbers there, and nobody else has them.
    let numbers = unsafe { std::slice::from_raw_parts(info, size as usize) };
    let tick = |n: c_int| u64::from(n as u32);
    // User, system, idle and nice, in this order, which is not the one of Linux.
    let all = numbers
        .as_chunks::<4>()
        .0
        .iter()
        .map(|one| Ticks { busy: [tick(one[0]), tick(one[1]), tick(one[3])], idle: tick(one[2]) })
        .collect();
    // SAFETY: it is the list that the kernel made for us, with its size, and nobody looks at it any more.
    unsafe { vm_deallocate(mach_task_self_, info as usize, size as usize * size_of::<c_int>()) };
    Some(all)
}

/// How many pages of memory there are of each kind.
pub(crate) fn memory() -> Option<libc::vm_statistics64> {
    // SAFETY: it is made of numbers, and all of them can be zero.
    let mut pages: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
    let mut size = (size_of_val(&pages) / size_of::<c_int>()) as c_uint;
    // SAFETY: the kernel writes `size` numbers at most, which is what `pages` has. A newer kernel knows more of them,
    // and an older one fewer: those that we use have been the first ones since the beginning.
    let status = unsafe { host_statistics64(host(), HOST_VM_INFO64, (&raw mut pages).cast(), &mut size) };
    let needed = std::mem::offset_of!(libc::vm_statistics64, internal_page_count) + size_of::<u32>();
    (status == 0 && size as usize * size_of::<c_int>() >= needed).then_some(pages)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_tick_is_the_unit_of_the_monotonic_clock_that_stops_in_sleep() {
        // SAFETY: it takes nothing and gives a number.
        #[allow(deprecated)]
        let ticks = || super::nanos(unsafe { libc::mach_absolute_time() });
        let (began, before) = (std::time::Instant::now(), ticks());
        std::thread::sleep(std::time::Duration::from_millis(30));
        let (ours, theirs) = (began.elapsed().as_nanos() as u64, ticks() - before);
        assert!(theirs.abs_diff(ours) < ours / 5, "{ours} {theirs}");
    }

    #[test]
    fn there_is_memory_in_use() {
        let pages = super::memory().unwrap();
        assert!(pages.wire_count > 0 && pages.internal_page_count > 0);
    }
}
