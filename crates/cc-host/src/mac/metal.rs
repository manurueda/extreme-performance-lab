//! Counts matches with Metal.
//!
//! As in <https://developer.apple.com/documentation/metal/performing-calculations-on-a-gpu>: a device, a function that is
//! compiled once, a queue, buffers that both processors see, and one order each time.

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSError, NSString};
use objc2_metal::{
    MTLBuffer, MTLCommandBuffer, MTLCommandBufferStatus, MTLCommandEncoder, MTLCommandQueue, MTLComputeCommandEncoder,
    MTLComputePipelineState, MTLCreateSystemDefaultDevice, MTLDevice, MTLLibrary, MTLResourceOptions, MTLSize,
};
use std::ffi::c_void;
use std::ptr::NonNull;

// A program without windows only gets a device if it has this one too.
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {}

/// Each thread looks at the places of one block, and adds what it found once.
const SOURCE: &str = r"
#include <metal_stdlib>
using namespace metal;

constant uint BLOCK = 256;

struct Sizes { uint places; uint needle; };

kernel void count_matches(device const uchar *text [[buffer(0)]],
                          constant uchar *needle [[buffer(1)]],
                          constant Sizes &sizes [[buffer(2)]],
                          device atomic_uint *total [[buffer(3)]],
                          uint block [[thread_position_in_grid]]) {
    const uint first = block * BLOCK;
    if (first >= sizes.places) return;
    const uint last = min(first + BLOCK, sizes.places);
    uint found = 0;
    for (uint at = first; at < last; at++) {
        uint same = 0;
        while (same < sizes.needle && text[at + same] == needle[same]) same++;
        found += same == sizes.needle ? 1 : 0;
    }
    if (found > 0) atomic_fetch_add_explicit(total, found, memory_order_relaxed);
}
";

/// The same number as in the source.
const BLOCK: usize = 256;

/// `struct Sizes` of the source.
#[repr(C)]
struct Sizes {
    places: u32,
    needle: u32,
}

/// The device, with the function ready.
pub(super) struct Searcher {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    ready: Retained<ProtocolObject<dyn MTLComputePipelineState>>,
}

/// A text where both processors see it.
pub(super) struct Kept {
    buffer: Retained<ProtocolObject<dyn MTLBuffer>>,
    bytes: usize,
}

fn said(problem: &NSError) -> String {
    format!("Metal: {}", problem.localizedDescription())
}

impl Searcher {
    /// Takes the device of the system, and compiles the function for it.
    pub(super) fn new() -> Result<Self, String> {
        let device = MTLCreateSystemDefaultDevice().ok_or("this machine has no Metal device")?;
        let library = device
            .newLibraryWithSource_options_error(&NSString::from_str(SOURCE), None)
            .map_err(|problem| said(&problem))?;
        let function = library
            .newFunctionWithName(&NSString::from_str("count_matches"))
            .ok_or("Metal: the function is not in its own source")?;
        let ready = device.newComputePipelineStateWithFunction_error(&function).map_err(|problem| said(&problem))?;
        let queue = device.newCommandQueue().ok_or("Metal: no queue")?;
        Ok(Self { device, queue, ready })
    }

    /// What the device calls itself.
    pub(super) fn name(&self) -> String {
        self.device.name().to_string()
    }

    /// Copies a text to where both processors see it.
    pub(super) fn keep(&self, text: &[u8]) -> Result<Kept, String> {
        // The places are numbers of 32 bits there, with room for one more block.
        if text.len() > (1 << 31) || text.len() > self.device.maxBufferLength() {
            return Err("Metal: the text is too large".to_owned());
        }
        let buffer = self
            .device
            .newBufferWithLength_options(text.len().max(1), MTLResourceOptions::StorageModeShared)
            .ok_or("Metal: no memory")?;
        // SAFETY: the buffer is new and has room for the text, and nobody else has it yet.
        unsafe {
            std::ptr::copy_nonoverlapping(text.as_ptr(), buffer.contents().cast::<u8>().as_ptr(), text.len());
        }
        Ok(Kept { buffer, bytes: text.len() })
    }

    /// Counts every place where the needle begins.
    pub(super) fn count(&self, text: &Kept, needle: &[u8]) -> Result<u64, String> {
        // More than 4 KiB would need a buffer of its own.
        if needle.is_empty() || needle.len() > 4096 {
            return Err("the needle has between 1 and 4096 bytes".to_owned());
        }
        let Some(places) = (text.bytes + 1).checked_sub(needle.len()).filter(|places| *places > 0) else {
            return Ok(0);
        };
        // What Metal makes for each order goes back at the end of this, and not at the end of the program.
        autoreleasepool(|_| self.order(text, needle, places))
    }

    fn order(&self, text: &Kept, needle: &[u8], places: usize) -> Result<u64, String> {
        let total = self
            .device
            .newBufferWithLength_options(size_of::<u32>(), MTLResourceOptions::StorageModeShared)
            .ok_or("Metal: no memory")?;
        // SAFETY: the buffer is new, has room for this number, and starts at a page.
        unsafe { total.contents().cast::<u32>().write(0) };
        let sizes = Sizes {
            places: u32::try_from(places).map_err(|_| "Metal: the text is too large")?,
            needle: u32::try_from(needle.len()).map_err(|_| "Metal: the needle is too large")?,
        };
        let order = self.queue.commandBuffer().ok_or("Metal: no order")?;
        let encoder = order.computeCommandEncoder().ok_or("Metal: no encoder")?;
        encoder.setComputePipelineState(&self.ready);
        // SAFETY: the four are those of the function, in its order and with its types. The buffers have what `sizes`
        // says, and an order keeps the buffers that it uses until it has ended. The other two are copied here.
        unsafe {
            encoder.setBuffer_offset_atIndex(Some(&text.buffer), 0, 0);
            encoder.setBytes_length_atIndex(NonNull::from(needle).cast::<c_void>(), needle.len(), 1);
            encoder.setBytes_length_atIndex(NonNull::from(&sizes).cast::<c_void>(), size_of::<Sizes>(), 2);
            encoder.setBuffer_offset_atIndex(Some(&total), 0, 3);
        }
        // Whole groups, which every device takes. The threads that are left over find nothing to do.
        let group = self.ready.maxTotalThreadsPerThreadgroup().max(1);
        let groups = places.div_ceil(BLOCK).div_ceil(group);
        encoder.dispatchThreadgroups_threadsPerThreadgroup(
            MTLSize { width: groups, height: 1, depth: 1 },
            MTLSize { width: group, height: 1, depth: 1 },
        );
        encoder.endEncoding();
        order.commit();
        order.waitUntilCompleted();
        if order.status() != MTLCommandBufferStatus::Completed {
            return Err(order.error().map_or_else(|| "Metal: it did not end".to_owned(), |problem| said(&problem)));
        }
        // SAFETY: the order has ended, so nobody writes this number any more.
        Ok(u64::from(unsafe { total.contents().cast::<u32>().read() }))
    }
}
