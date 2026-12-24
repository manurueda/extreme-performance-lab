//! Which machine this is, without saying whose.

use lab_core::HostId;
use lab_core::private::{Sealer, hex, sha256};

/// A fingerprint of this machine: always the same one here, and another one on any other machine.
///
/// The system has a number for each machine that programs should not show, so this is what comes out of it with a key of
/// ours, and nobody can go back from it. Nothing if the system has none, as in many containers.
pub fn host_id() -> Option<HostId> {
    Some(of(&crate::sys::machine_secret()?))
}

fn of(secret: &[u8]) -> HostId {
    let mut key = [0; 32];
    // What it is for, so that no other program has the same fingerprint for the same machine.
    let purpose = b"extreme-performance-lab host id";
    key[..purpose.len()].copy_from_slice(purpose);
    HostId::new(format!("h-{}", &Sealer::new(key).fingerprint(secret)[..16]))
}

/// This start of the machine. The monotonic clock begins again with each one, so times of two of them do not go
/// together. It is a fingerprint of a number that the system makes up each time.
pub fn boot_id() -> Option<String> {
    let boot = crate::sys::boot()?;
    Some(sha256(hex(boot.as_bytes()).as_bytes())[..16].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_machine_has_the_same_name_and_it_says_nothing() {
        assert_eq!(host_id(), host_id());
        assert_eq!(boot_id().unwrap().len(), 16);
        assert_eq!(boot_id(), boot_id());
        let id = of(b"0123456789");
        assert_eq!(id, of(b"0123456789"));
        assert_ne!(id, of(b"0123456780"));
        assert!(!id.as_str().contains("0123"), "{id}");
        assert_eq!(id.as_str().len(), 18);
    }
}
