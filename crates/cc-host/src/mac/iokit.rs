//! The registry of devices, which anybody may read.
//!
//! Everything here is owned by a value that gives it back when it goes: an [`Object`] of the registry, or a [`Value`] of
//! Core Foundation.

use super::{Name, c_name};
use std::ffi::{c_char, c_int, c_long, c_void};

type Port = u32;
type Ref = *const c_void;

const UTF8: u32 = 0x0800_0100;
const SINT64: c_long = 4;
/// `kIORegistryIterateRecursively | kIORegistryIterateParents`.
const ABOVE: u32 = 1 | 2;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingServices(main: Port, matching: *mut c_void, all: *mut Port) -> c_int;
    fn IOIteratorNext(all: Port) -> Port;
    fn IOObjectRelease(object: Port) -> c_int;
    fn IORegistryEntryFromPath(main: Port, path: *const c_char) -> Port;
    fn IORegistryEntryGetChildIterator(entry: Port, plane: *const c_char, all: *mut Port) -> c_int;
    fn IORegistryEntryCreateCFProperty(entry: Port, key: Ref, allocator: Ref, options: u32) -> Ref;
    fn IORegistryEntrySearchCFProperty(
        entry: Port,
        plane: *const c_char,
        key: Ref,
        allocator: Ref,
        options: u32,
    ) -> Ref;
    fn IOServiceOpen(service: Port, task: Port, kind: u32, connection: *mut Port) -> c_int;
    fn IOServiceClose(connection: Port) -> c_int;
    fn IOConnectCallStructMethod(
        connection: Port,
        function: u32,
        input: *const c_void,
        input_size: usize,
        output: *mut c_void,
        output_size: *mut usize,
    ) -> c_int;
    fn IOPSCopyPowerSourcesInfo() -> Ref;
    fn IOPSGetProvidingPowerSourceType(snapshot: Ref) -> Ref;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(value: Ref);
    fn CFRetain(value: Ref) -> Ref;
    fn CFGetTypeID(value: Ref) -> usize;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFDataGetTypeID() -> usize;
    fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
    fn CFNumberGetValue(number: Ref, kind: c_long, value: *mut c_void) -> u8;
    fn CFStringCreateWithCString(allocator: Ref, text: *const c_char, encoding: u32) -> Ref;
    fn CFStringGetCString(text: Ref, buffer: *mut c_char, size: c_long, encoding: u32) -> u8;
    fn CFDataGetLength(data: Ref) -> c_long;
    fn CFDataGetBytePtr(data: Ref) -> *const u8;
}

/// Something of the registry.
pub(crate) struct Object(Port);

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: an `Object` is only made of what the registry gave us to give back, once.
        unsafe { IOObjectRelease(self.0) };
    }
}

impl Object {
    fn new(port: Port) -> Option<Self> {
        // Only made if there is something: whatever is made is released, and releasing nothing ends the program.
        (port != 0).then(|| Self(port))
    }

    /// What is at this path.
    pub(crate) fn at(path: Name) -> Option<Self> {
        // SAFETY: the path ends in a zero, and 0 is the port that everybody uses.
        Self::new(unsafe { IORegistryEntryFromPath(0, path.as_ptr()) })
    }

    /// What is right below it.
    pub(crate) fn children(&self, plane: Name) -> Vec<Object> {
        let mut all = 0;
        // SAFETY: we have the object, the name of the plane ends in a zero, and `all` is ours to write.
        let status = unsafe { IORegistryEntryGetChildIterator(self.0, plane.as_ptr(), &mut all) };
        if status == 0 { collect(all) } else { Vec::new() }
    }

    /// One of the things that it says of itself.
    pub(crate) fn property(&self, name: &str) -> Option<Value> {
        let key = Value::name(name)?;
        // SAFETY: we have the object and the key, and what comes back is ours.
        Value::new(unsafe { IORegistryEntryCreateCFProperty(self.0, key.0, std::ptr::null(), 0) })
    }

    /// The same, of itself or of the nearest one above that says it.
    pub(crate) fn property_above(&self, name: &str) -> Option<Value> {
        let key = Value::name(name)?;
        // SAFETY: we have the object and the key, the name of the plane ends in a zero, and what comes back is ours.
        Value::new(unsafe {
            IORegistryEntrySearchCFProperty(self.0, c"IOService".as_ptr(), key.0, std::ptr::null(), ABOVE)
        })
    }
}

/// A conversation with the driver of a device.
pub(crate) struct Connection(Port);

impl Drop for Connection {
    fn drop(&mut self) {
        // SAFETY: a `Connection` is only made of what the driver opened for us, and is closed once.
        unsafe { IOServiceClose(self.0) };
    }
}

impl Object {
    /// Speaks with its driver, if it speaks with anybody.
    pub(crate) fn open(&self) -> Option<Connection> {
        let mut connection = 0;
        // SAFETY: we have the object, the task is this program, and `connection` is ours to write.
        let status = unsafe { IOServiceOpen(self.0, super::mach::this_program(), 0, &mut connection) };
        (status == 0 && connection != 0).then(|| Connection(connection))
    }
}

impl Connection {
    /// Gives some bytes to one of the functions of the driver, and takes as many. Nothing if it says no.
    pub(crate) fn call<const N: usize>(&self, function: u32, input: &[u8; N]) -> Option<[u8; N]> {
        let (mut output, mut size) = ([0; N], N);
        // SAFETY: both are of `N` bytes, which is what we say, and the driver only reads the first one.
        let status = unsafe {
            IOConnectCallStructMethod(self.0, function, input.as_ptr().cast(), N, output.as_mut_ptr().cast(), &mut size)
        };
        (status == 0 && size == N).then_some(output)
    }
}

/// Every device of a class, or of one that comes from it.
pub(crate) fn services(class: Name) -> Vec<Object> {
    let mut all = 0;
    // SAFETY: the name ends in a zero. `IOServiceGetMatchingServices` keeps what `IOServiceMatching` makes, whatever
    // happens, and takes nothing for an error.
    let status = unsafe {
        let matching = IOServiceMatching(class.as_ptr());
        if matching.is_null() { -1 } else { IOServiceGetMatchingServices(0, matching, &mut all) }
    };
    if status == 0 { collect(all) } else { Vec::new() }
}

/// Everything that an iterator gives, up to a limit that no computer reaches.
fn collect(all: Port) -> Vec<Object> {
    let Some(all) = Object::new(all) else { return Vec::new() };
    // SAFETY: we have the iterator, and what it gives is ours.
    std::iter::from_fn(|| Object::new(unsafe { IOIteratorNext(all.0) })).take(4096).collect()
}

/// A value of Core Foundation.
pub(crate) struct Value(Ref);

impl Drop for Value {
    fn drop(&mut self) {
        // SAFETY: a `Value` is only made of what is ours to give back, once.
        unsafe { CFRelease(self.0) };
    }
}

impl Value {
    fn new(value: Ref) -> Option<Self> {
        // Only made if there is something: whatever is made is released, and releasing nothing ends the program.
        (!value.is_null()).then(|| Self(value))
    }

    fn name(text: &str) -> Option<Self> {
        let text = c_name(text)?;
        // SAFETY: the text ends in a zero and is UTF-8, and what comes back is ours.
        Self::new(unsafe { CFStringCreateWithCString(std::ptr::null(), text.as_ptr(), UTF8) })
    }

    fn is(&self, kind: usize) -> bool {
        // SAFETY: we have the value.
        (unsafe { CFGetTypeID(self.0) }) == kind
    }

    /// What a dictionary has under this name.
    pub(crate) fn get(&self, name: &str) -> Option<Value> {
        let key = Self::name(name)?;
        // SAFETY: it takes nothing.
        if !self.is(unsafe { CFDictionaryGetTypeID() }) {
            return None;
        }
        // SAFETY: it is a dictionary, and we have it and the key.
        let value = unsafe { CFDictionaryGetValue(self.0, key.0) };
        // SAFETY: the dictionary has it, and we have the dictionary, so it is there to be kept.
        (!value.is_null()).then(|| Self(unsafe { CFRetain(value) }))
    }

    pub(crate) fn number(&self) -> Option<i64> {
        // SAFETY: it takes nothing.
        if !self.is(unsafe { CFNumberGetTypeID() }) {
            return None;
        }
        let mut number = 0_i64;
        // SAFETY: it is a number, and `number` has the 8 bytes of the kind that we ask for.
        let exact = unsafe { CFNumberGetValue(self.0, SINT64, (&raw mut number).cast()) };
        (exact != 0).then_some(number)
    }

    /// A text of up to 255 bytes.
    pub(crate) fn text(&self) -> Option<String> {
        // SAFETY: it takes nothing.
        if !self.is(unsafe { CFStringGetTypeID() }) {
            return None;
        }
        let mut buffer = [0 as c_char; 256];
        // SAFETY: it is a text, and it writes as many bytes as we say at most, with the zero at the end.
        let fits = unsafe { CFStringGetCString(self.0, buffer.as_mut_ptr(), buffer.len() as c_long, UTF8) };
        (fits != 0).then(|| super::c_text(&buffer))
    }

    pub(crate) fn bytes(&self) -> Option<Vec<u8>> {
        // SAFETY: it takes nothing.
        if !self.is(unsafe { CFDataGetTypeID() }) {
            return None;
        }
        // SAFETY: it is data, and we have it. It does not change, so its bytes are there while we copy them.
        unsafe {
            let (start, length) = (CFDataGetBytePtr(self.0), CFDataGetLength(self.0));
            let length = usize::try_from(length).ok()?;
            (!start.is_null()).then(|| std::slice::from_raw_parts(start, length).to_vec())
        }
    }
}

/// Where the power comes from: `AC Power`, `Battery Power` or `UPS Power`.
pub(crate) fn power_source() -> Option<String> {
    // SAFETY: it takes nothing, and what comes back is ours.
    let snapshot = Value::new(unsafe { IOPSCopyPowerSourcesInfo() })?;
    // SAFETY: we have the snapshot.
    let kind = unsafe { IOPSGetProvidingPowerSourceType(snapshot.0) };
    // SAFETY: what comes back is not ours, so we keep it before it becomes a `Value`, while the snapshot is still here.
    (!kind.is_null()).then(|| Value(unsafe { CFRetain(kind) }))?.text()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registry_answers() {
        let machine = services(c"IOPlatformExpertDevice");
        assert_eq!(machine.len(), 1);
        assert!(!machine[0].property("model").unwrap().bytes().unwrap().is_empty());
        assert!(machine[0].property("IOPlatformUUID").unwrap().text().is_some());
        // Asking a value for what it is not is no answer, and not a crash.
        assert!(machine[0].property("model").unwrap().number().is_none());
        assert!(machine[0].property("model").unwrap().get("x").is_none());
        assert!(machine[0].property("no such thing").is_none());
        assert!(services(c"NoSuchClass").is_empty());
    }
}
