//! The controller of the machine (SMC), which has the sensors. Anybody may ask it, and Apple does not document it.
//!
//! So nothing is believed until it makes sense: only the sensors of the cores that say a number of the one kind that we
//! know how to read, and only what a processor can have. A Mac that calls them something else has no temperature here,
//! and neither has a virtual one, which has no sensors.

use super::iokit::{Connection, services};
use std::sync::OnceLock;

/// What is asked and what is answered. Where each thing is in it, is what every program that reads it knows.
type Packet = [u8; 80];

const KEY: usize = 0;
const SIZE: usize = 28;
const KIND: usize = 32;
const RESULT: usize = 40;
const COMMAND: usize = 42;
const NUMBER: usize = 44;
const VALUE: usize = 48;

/// The only function of the driver, and what it can be asked for.
const FUNCTION: u32 = 2;
const READ: u8 = 5;
const KEY_BY_NUMBER: u8 = 8;
const ABOUT_KEY: u8 = 9;

/// How many keys there are. The name of a key is four letters, the first one on top.
const COUNT: u32 = u32::from_be_bytes(*b"#KEY");
/// Four bytes, in the order of this processor.
const FLOAT: u32 = u32::from_be_bytes(*b"flt ");
/// Some thousands are what a Mac has.
const MOST_KEYS: u32 = 20_000;

fn packet(command: u8, fields: &[(usize, u32)]) -> Packet {
    let mut packet = [0; 80];
    packet[COMMAND] = command;
    for (at, value) in fields {
        packet[*at..at + 4].copy_from_slice(&value.to_ne_bytes());
    }
    packet
}

fn four(packet: &Packet, at: usize) -> [u8; 4] {
    [packet[at], packet[at + 1], packet[at + 2], packet[at + 3]]
}

fn field(packet: &Packet, at: usize) -> u32 {
    u32::from_ne_bytes(four(packet, at))
}

/// The question that reads a key, and of which kind its value is.
fn reading(ask: &impl Fn(&Packet) -> Option<Packet>, key: u32) -> Option<(Packet, u32)> {
    let about = ask(&packet(ABOUT_KEY, &[(KEY, key)]))?;
    let size = field(&about, SIZE);
    (size == 4).then(|| (packet(READ, &[(KEY, key), (SIZE, size)]), field(&about, KIND)))
}

/// The questions that read the sensors of the cores.
fn sensors(ask: &impl Fn(&Packet) -> Option<Packet>) -> Vec<Packet> {
    let count = reading(ask, COUNT).and_then(|(question, _)| ask(&question)).map(|answer| four(&answer, VALUE));
    // It is the only number that comes with the largest part first, or it was once.
    let count = count.map_or(0, |bytes| u32::from_be_bytes(bytes).min(u32::from_le_bytes(bytes)));
    let keys = (0..count.min(MOST_KEYS)).filter_map(|number| {
        let key = field(&ask(&packet(KEY_BY_NUMBER, &[(NUMBER, number)]))?, KEY);
        matches!(key.to_be_bytes(), [b'T', b'p' | b'e', ..]).then_some(key)
    });
    keys.filter_map(|key| reading(ask, key)).filter(|(_, kind)| *kind == FLOAT).map(|(question, _)| question).collect()
}

/// The highest of them, in degrees Celsius. A core that is off says zero.
fn hottest(ask: &impl Fn(&Packet) -> Option<Packet>, sensors: &[Packet]) -> Option<f64> {
    let all = sensors.iter().filter_map(|question| Some(f32::from_le_bytes(four(&ask(question)?, VALUE))));
    all.map(f64::from).filter(|degrees| (5.0..130.0).contains(degrees)).reduce(f64::max)
}

impl Connection {
    fn asks(&self) -> impl Fn(&Packet) -> Option<Packet> {
        |question| self.call(FUNCTION, question).filter(|answer| answer[RESULT] == 0)
    }
}

/// The temperature of the hottest core. The first time it has to look for the sensors, which takes a moment.
pub(super) fn temperature() -> Option<f64> {
    static FOUND: OnceLock<Option<(Connection, Vec<Packet>)>> = OnceLock::new();
    let found = FOUND.get_or_init(|| {
        // There can be several of the class, and only one that has keys.
        services(c"AppleSMC").iter().filter_map(|service| service.open()).find_map(|connection| {
            let sensors = sensors(&connection.asks());
            (!sensors.is_empty()).then_some((connection, sensors))
        })
    });
    let (connection, sensors) = found.as_ref()?;
    hottest(&connection.asks(), sensors)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A controller with these keys, that answers as the real one.
    fn controller(keys: &[(&'static [u8; 4], &'static [u8; 4], [u8; 4])]) -> impl Fn(&Packet) -> Option<Packet> {
        let count = u32::try_from(keys.len() + 1).unwrap().to_be_bytes();
        let keys: Vec<_> = [(b"#KEY", b"ui32", count)].iter().chain(keys).copied().collect();
        move |question| {
            let named = |key: u32| keys.iter().find(|(name, ..)| u32::from_be_bytes(**name) == key);
            match question[COMMAND] {
                KEY_BY_NUMBER => {
                    let (name, ..) = keys.get(field(question, NUMBER) as usize)?;
                    Some(packet(0, &[(KEY, u32::from_be_bytes(**name))]))
                }
                ABOUT_KEY => {
                    let (_, kind, _) = named(field(question, KEY))?;
                    Some(packet(0, &[(SIZE, 4), (KIND, u32::from_be_bytes(**kind))]))
                }
                READ => {
                    assert_eq!(field(question, SIZE), 4);
                    let (.., value) = named(field(question, KEY))?;
                    Some(packet(0, &[(VALUE, u32::from_ne_bytes(*value))]))
                }
                other => panic!("nobody asks for {other}"),
            }
        }
    }

    #[test]
    fn the_hottest_core_is_found_among_everything_else() {
        let ask = controller(&[
            (b"TB0T", b"flt ", 99.0_f32.to_le_bytes()),
            (b"Tp01", b"flt ", 45.5_f32.to_le_bytes()),
            (b"Te05", b"flt ", 51.25_f32.to_le_bytes()),
            (b"Tp0x", b"sp78", 80.0_f32.to_le_bytes()),
            (b"Tp0f", b"flt ", 0.0_f32.to_le_bytes()),
            (b"Tp0n", b"flt ", 4000.0_f32.to_le_bytes()),
            (b"Tp0b", b"flt ", f32::NAN.to_le_bytes()),
        ]);
        let sensors = sensors(&ask);
        assert_eq!(sensors.len(), 5);
        assert_eq!(hottest(&ask, &sensors), Some(51.25));
    }

    #[test]
    fn who_has_no_sensors_has_no_temperature() {
        let ask = controller(&[(b"PSTR", b"flt ", 9.0_f32.to_le_bytes())]);
        assert!(sensors(&ask).is_empty());
        assert_eq!(hottest(&ask, &[]), None);
        assert!(sensors(&|_: &Packet| None).is_empty());
    }

    #[test]
    fn this_machine_says_one_that_a_processor_can_have_or_none() {
        assert!(temperature().is_none_or(|degrees| (5.0..130.0).contains(&degrees)));
    }
}
