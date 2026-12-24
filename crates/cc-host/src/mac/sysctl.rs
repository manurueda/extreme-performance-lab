//! Numbers and texts of the kernel, by their name.

use super::c_name;
use std::ffi::c_void;

/// The bytes that the kernel has under this name, 4 KiB at most.
fn read(name: &str) -> Option<Vec<u8>> {
    let name = c_name(name)?;
    let mut bytes = vec![0_u8; 4096];
    let mut size = bytes.len();
    // SAFETY: the name ends in a zero. The kernel writes `size` bytes at most, which is what `bytes` has, and leaves in
    // `size` how many it wrote. Nothing is set.
    let status = unsafe {
        libc::sysctlbyname(name.as_ptr(), bytes.as_mut_ptr().cast::<c_void>(), &mut size, std::ptr::null_mut(), 0)
    };
    bytes.truncate(size);
    (status == 0).then_some(bytes)
}

/// A number of 4 or 8 bytes.
pub(crate) fn number(name: &str) -> Option<u64> {
    let bytes = read(name)?;
    if let Ok(bytes) = <[u8; 8]>::try_from(bytes.as_slice()) {
        return Some(u64::from_ne_bytes(bytes));
    }
    <[u8; 4]>::try_from(bytes.as_slice()).ok().map(|bytes| u64::from(u32::from_ne_bytes(bytes)))
}

/// A text, without the zero at its end.
pub(crate) fn text(name: &str) -> Option<String> {
    let bytes = read(name)?;
    let end = bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len());
    let text = String::from_utf8_lossy(&bytes[..end]).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// How much swap is in use. It is the third number of `struct xsw_usage`.
pub(crate) fn swap_used() -> Option<u64> {
    let bytes = read("vm.swapusage")?;
    Some(u64::from_ne_bytes(bytes.get(16..24)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_every_mac_says() {
        assert!(super::number("hw.memsize").unwrap() > 1 << 30);
        assert!(super::number("hw.pagesize").unwrap().is_power_of_two());
        assert!(super::text("kern.osproductversion").unwrap().contains('.'));
        assert!(super::swap_used().is_some());
        assert_eq!(super::number("no.such.name"), None);
        assert_eq!(super::text("with\0zero"), None);
    }
}
