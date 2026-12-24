//! Ranks with Core ML, on the processor alone or with the Neural Engine allowed.
//!
//! As in <https://developer.apple.com/documentation/coreml/mlmodelasset>: a model that is only in memory, loaded with
//! the devices that it may use (<https://developer.apple.com/documentation/coreml/mlcomputeunits>), and a plan of where
//! each operation would run (<https://developer.apple.com/documentation/coreml/mlcomputeplan-1w21n>).
//!
//! The framework is opened when somebody asks for it, and not when the program starts, because hardly anybody does. So
//! its classes are asked for by their names, and each message has the types of the headers of Apple.

use super::{Plan, spec, whole};
use block2::{DynBlock, RcBlock};
use objc2::rc::{Allocated, Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{Message, msg_send, sel};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSNumber, NSString};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::{CStr, c_void};
use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// What we call the device.
pub(super) const NEURAL_ENGINE: &str = "neural-engine";

/// How long Core ML may take to get a model ready.
const LONGEST: Duration = Duration::from_secs(300);

/// `MLMultiArrayDataTypeFloat16`.
const FLOAT16: isize = 0x10000 | 16;

/// `MLComputeUnitsCPUOnly` and `MLComputeUnitsCPUAndNeuralEngine`.
const CPU_ONLY: isize = 0;
const CPU_AND_NEURAL_ENGINE: isize = 3;

fn class(name: &CStr) -> Result<&'static AnyClass, String> {
    AnyClass::get(name).ok_or_else(|| format!("Core ML of this system has no {}", name.to_string_lossy()))
}

fn said(problem: &NSError) -> String {
    format!("Core ML: {}", problem.localizedDescription())
}

/// Opens the framework, once for the whole program.
fn open() -> Result<(), String> {
    let path = c"/System/Library/Frameworks/CoreML.framework/CoreML";
    // SAFETY: the path ends in a zero. It is a framework of the system, which may be opened from any thread and as often
    // as one wants, and nobody closes it.
    let opened = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
    if opened.is_null() { Err("this system has no Core ML".to_owned()) } else { Ok(()) }
}

/// Which device this is.
fn device(one: &AnyObject) -> &'static str {
    let names = [
        (c"MLNeuralEngineComputeDevice", NEURAL_ENGINE),
        (c"MLGPUComputeDevice", "gpu"),
        (c"MLCPUComputeDevice", "cpu"),
    ];
    for (class, name) in names {
        if let Some(class) = AnyClass::get(class) {
            // SAFETY: a device is an object of NSObject, which has this message with this type.
            let is: bool = unsafe { msg_send![one, isKindOfClass: class] };
            if is {
                return name;
            }
        }
    }
    "another device"
}

/// Starts something that ends in a block, and waits for it.
fn wait<T: Message + 'static>(
    begin: impl FnOnce(&DynBlock<dyn Fn(*mut T, *mut NSError)>),
) -> Result<Retained<T>, String> {
    let (send, receive) = mpsc::channel();
    let block = RcBlock::new(move |found: *mut T, problem: *mut NSError| {
        // SAFETY: Core ML gives a good object or nothing, and here it is kept for whoever waits.
        let found = unsafe { Retained::retain(found) };
        // SAFETY: the same, and it is only read before the block ends.
        let answer = found.ok_or_else(|| unsafe { problem.as_ref() }.map_or("Core ML: no reason".to_owned(), said));
        // If nobody waits any more, it goes away here.
        let _ = send.send(answer);
    });
    begin(&block);
    receive.recv_timeout(LONGEST).map_err(|_| "Core ML took too long to get the model ready".to_owned())?
}

fn numbers(all: &[usize]) -> Retained<NSArray<NSNumber>> {
    let all: Vec<Retained<NSNumber>> = all.iter().map(|one| NSNumber::new_usize(*one)).collect();
    NSArray::from_retained_slice(&all)
}

/// A Neural Engine that Core ML may use.
pub(super) struct Engine {
    cores: i64,
}

impl Engine {
    /// Whether there is one, asking Core ML.
    pub(super) fn find() -> Result<Self, String> {
        open()?;
        autoreleasepool(|_| {
            let model = class(c"MLModel")?;
            // SAFETY: every class has this message.
            let can: bool = unsafe { msg_send![model, respondsToSelector: sel!(availableComputeDevices)] };
            if !can {
                return Err("this system does not say which devices Core ML has: it takes macOS 14".to_owned());
            }
            // SAFETY: a property of the class since macOS 14, that is an array of devices.
            let all: Retained<NSArray<AnyObject>> = unsafe { msg_send![model, availableComputeDevices] };
            let one = all.iter().find(|one| device(one) == NEURAL_ENGINE);
            let one = one.ok_or("this machine has no Neural Engine that Core ML can use")?;
            // SAFETY: a property of `MLNeuralEngineComputeDevice`, which this one is.
            let cores: isize = unsafe { msg_send![&*one, totalCoreCount] };
            Ok(Self { cores: cores as i64 })
        })
    }

    /// How many cores it says that it has.
    pub(super) fn cores(&self) -> i64 {
        self.cores
    }

    /// Gets this model ready for the processor alone, or with the Neural Engine allowed too.
    pub(super) fn load(&self, model: &[u8], neural: bool, pieces: usize) -> Result<Ranker, String> {
        autoreleasepool(|_| {
            let began = Instant::now();
            let data = NSData::with_bytes(model);
            // SAFETY: the class has this message since macOS 13, with these types, and says what is wrong as an error.
            let asset: Result<Retained<AnyObject>, Retained<NSError>> =
                unsafe { msg_send![class(c"MLModelAsset")?, modelAssetWithSpecificationData: &*data, error: _] };
            let asset = asset.map_err(|problem| said(&problem))?;
            // SAFETY: every object is made like this, and this one needs nothing else.
            let settings: Retained<AnyObject> = unsafe { msg_send![class(c"MLModelConfiguration")?, new] };
            let units = if neural { CPU_AND_NEURAL_ENGINE } else { CPU_ONLY };
            // SAFETY: the property is an NSInteger, and these are two of its values since macOS 13.
            unsafe {
                let () = msg_send![&*settings, setComputeUnits: units];
            }
            let models = class(c"MLModel")?;
            let ready: Retained<AnyObject> = wait(|block| {
                // SAFETY: the class has this message since macOS 13. It copies the block, and keeps the others.
                unsafe {
                    let () = msg_send![
                        models, loadModelAsset: &*asset, configuration: &*settings, completionHandler: block
                    ];
                }
            })?;
            let took = began.elapsed();
            Ok(Ranker { model: ready, took, plan: plan(&asset, &settings), pieces })
        })
    }
}

/// Where Core ML would run each operation of this model.
fn plan(asset: &AnyObject, settings: &AnyObject) -> Plan {
    let plans = class(c"MLComputePlan")?;
    let plan: Retained<AnyObject> = wait(|block| {
        // SAFETY: the class is there, so it is macOS 14.4 or newer, and it has this message with these types.
        unsafe {
            let () = msg_send![plans, loadModelAsset: asset, configuration: settings, completionHandler: block];
        }
    })?;
    // SAFETY: the properties of `MLComputePlan`, `MLModelStructure`, `MLModelStructureProgram`,
    // `MLModelStructureProgramFunction` and `MLModelStructureProgramBlock`, one after another, with their types. Those
    // that can be nothing are options.
    let operations: Retained<NSArray<AnyObject>> = unsafe {
        let structure: Retained<AnyObject> = msg_send![&*plan, modelStructure];
        let program: Option<Retained<AnyObject>> = msg_send![&*structure, program];
        let program = program.ok_or("Core ML does not say what is in the model")?;
        let functions: Retained<NSDictionary<NSString, AnyObject>> = msg_send![&*program, functions];
        let main = functions.objectForKey(&NSString::from_str("main")).ok_or("Core ML does not find the function")?;
        let block: Retained<AnyObject> = msg_send![&*main, block];
        msg_send![&*block, operations]
    };
    let mut devices = BTreeMap::new();
    for operation in &operations {
        // SAFETY: a property of `MLModelStructureProgramOperation`, which is a text.
        let name: Retained<NSString> = unsafe { msg_send![&*operation, operatorName] };
        // A matrix that is only there does not run anywhere.
        if name.to_string().ends_with("const") {
            continue;
        }
        // SAFETY: the message of `MLComputePlan` for an operation of its own structure. It can be nothing.
        let usage: Option<Retained<AnyObject>> =
            unsafe { msg_send![&*plan, computeDeviceUsageForMLProgramOperation: &*operation] };
        let device = match usage {
            Some(usage) => {
                // SAFETY: a property of `MLComputePlanDeviceUsage`, which is a device.
                let preferred: Retained<AnyObject> = unsafe { msg_send![&*usage, preferredComputeDevice] };
                device(&preferred)
            }
            None => "unknown",
        };
        *devices.entry(device).or_insert(0) += 1;
    }
    Ok(devices)
}

/// A model that is ready.
pub(super) struct Ranker {
    model: Retained<AnyObject>,
    took: Duration,
    plan: Plan,
    pieces: usize,
}

impl Ranker {
    /// Where Core ML said that it would run.
    pub(super) fn plan(&self) -> &Plan {
        &self.plan
    }

    /// How long it took to get ready, without asking for the plan.
    pub(super) fn ready(&self) -> Duration {
        self.took
    }

    /// The score of every piece for this question.
    pub(super) fn scores(&self, question: &[u16]) -> Result<Vec<f32>, String> {
        // What Core ML makes for each answer goes back at the end of this, and not at the end of the program.
        autoreleasepool(|_| {
            let input = features(question)?;
            // SAFETY: the message of `MLModel`, with something that has the protocol `MLFeatureProvider`. What does not
            // fit the model is an error.
            let output: Result<Retained<AnyObject>, Retained<NSError>> =
                unsafe { msg_send![&*self.model, predictionFromFeatures: &*input, error: _] };
            let output = output.map_err(|problem| said(&problem))?;
            let mut scores = Vec::with_capacity(self.pieces);
            for (part, count) in spec::parts(self.pieces).into_iter().enumerate() {
                let name = NSString::from_str(&spec::scores(part));
                // SAFETY: the message of the protocol `MLFeatureProvider`, and then a property of `MLFeatureValue`. Both
                // can be nothing.
                let array: Option<Retained<AnyObject>> = unsafe {
                    let value: Option<Retained<AnyObject>> = msg_send![&*output, featureValueForName: &*name];
                    value.and_then(|value| msg_send![&*value, multiArrayValue])
                };
                read(&*array.ok_or("Core ML: a part of the answer is missing")?, count, &mut scores)?;
            }
            Ok(scores)
        })
    }
}

/// What writes into an array: it gets where the bytes are, how many, and the distances between numbers.
type Write<'a> = dyn Fn(NonNull<c_void>, isize, NonNull<NSArray<NSNumber>>) + 'a;

/// The question as Core ML wants it: an array under its name.
fn features(question: &[u16]) -> Result<Retained<AnyObject>, String> {
    // SAFETY: the usual way to make an object, with the message of `MLMultiArray` and its types. `FLOAT16` is one of the
    // types of macOS 12.
    let array: Result<Retained<AnyObject>, Retained<NSError>> = unsafe {
        let new: Allocated<AnyObject> = msg_send![class(c"MLMultiArray")?, alloc];
        msg_send![new, initWithShape: &*numbers(&[1, question.len()]), dataType: FLOAT16, error: _]
    };
    let array = array.map_err(|problem| said(&problem))?;
    let done = Cell::new(false);
    let write = |bytes: NonNull<c_void>, size: isize, strides: NonNull<NSArray<NSNumber>>| {
        // SAFETY: Core ML gives an array that is good until the block ends.
        let step = step(unsafe { strides.as_ref() });
        let Some(places) = places(question.len(), step, size) else { return };
        for (place, one) in places.zip(question) {
            // SAFETY: `places` has only those that are inside of the `size` bytes that Core ML lets us write, which are
            // numbers of 16 bits.
            unsafe { bytes.cast::<u16>().add(place).write_unaligned(*one) };
        }
        done.set(true);
    };
    let block = RcBlock::new(write);
    let block: &DynBlock<Write<'_>> = &block;
    // SAFETY: the message of `MLMultiArray` since macOS 12.3. The block does not outlive it, as the header says.
    unsafe {
        let () = msg_send![&*array, getMutableBytesWithHandler: block];
    }
    if !done.get() {
        return Err("Core ML: the array for the question is not as it should be".to_owned());
    }
    // SAFETY: `MLFeatureValue` makes a value of an array. The dictionary has a text and that value, which is what
    // `MLDictionaryFeatureProvider` wants.
    let input: Result<Retained<AnyObject>, Retained<NSError>> = unsafe {
        let value: Retained<AnyObject> = msg_send![class(c"MLFeatureValue")?, featureValueWithMultiArray: &*array];
        let all = NSDictionary::from_retained_objects(&[&*NSString::from_str(spec::QUESTION)], &[value]);
        let new: Allocated<AnyObject> = msg_send![class(c"MLDictionaryFeatureProvider")?, alloc];
        msg_send![new, initWithDictionary: &*all, error: _]
    };
    input.map_err(|problem| said(&problem))
}

/// From one number of a row to the next one.
fn step(strides: &NSArray<NSNumber>) -> usize {
    strides.lastObject().map_or(0, |step| step.as_usize())
}

/// Where the numbers of a row of 16 bits are, if all of them are inside of so many bytes.
fn places(count: usize, step: usize, size: isize) -> Option<impl Iterator<Item = usize>> {
    let last = count.checked_sub(1)?.checked_mul(step)?;
    let end = last.checked_add(1)?.checked_mul(2)?;
    (step > 0 && end <= usize::try_from(size).ok()?).then(|| (0..count).map(move |n| n * step))
}

/// Adds the scores of one part, which is one row.
fn read(array: &AnyObject, count: usize, scores: &mut Vec<f32>) -> Result<(), String> {
    // SAFETY: three properties of `MLMultiArray`, with their types.
    let (kind, has, strides): (isize, isize, Retained<NSArray<NSNumber>>) =
        unsafe { (msg_send![array, dataType], msg_send![array, count], msg_send![array, strides]) };
    if kind != FLOAT16 || usize::try_from(has) != Ok(count) {
        return Err(format!("Core ML: {has} scores of the type {kind}, and not {count} of 16 bits"));
    }
    let step = step(&strides);
    let found = RefCell::new(None);
    let look = |bytes: NonNull<c_void>, size: isize| {
        let row = places(count, step, size).map(|places| {
            // SAFETY: `places` has only those that are inside of the `size` bytes that Core ML lets us read, which are
            // numbers of 16 bits.
            places.map(|place| whole(unsafe { bytes.cast::<u16>().add(place).read_unaligned() })).collect::<Vec<f32>>()
        });
        found.replace(row);
    };
    let block = RcBlock::new(look);
    let block: &DynBlock<dyn Fn(NonNull<c_void>, isize)> = &block;
    // SAFETY: the message of `MLMultiArray` since macOS 12.3. The block does not outlive it, as the header says.
    unsafe {
        let () = msg_send![array, getBytesWithHandler: block];
    }
    scores.extend(found.take().ok_or("Core ML: the array of the answer is not as it should be")?);
    Ok(())
}

/// The energy that the system has counted for this process.
pub(super) fn energy_nj() -> Option<u64> {
    crate::sys::process::counters(std::process::id()).map(|all| all.energy_nj).filter(|nj| *nj > 0)
}

/// The memory that the system counts for this process and the Neural Engine. Zero is also what a system says that does
/// not count it.
pub(super) fn neural_bytes() -> Option<u64> {
    crate::sys::process::neural_bytes(std::process::id()).filter(|bytes| *bytes > 0)
}
