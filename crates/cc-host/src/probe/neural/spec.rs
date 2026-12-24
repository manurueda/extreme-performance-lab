//! The smallest model that ranks, written at run time: no file comes with the lab and nothing is downloaded.
//!
//! It is an ML Program with one matrix, which has the pieces, and one operation, `linear`, which multiplies it by the
//! question. The messages and their numbers are those that Apple publishes, in `Model.proto`, `FeatureTypes.proto` and
//! `MIL.proto` of <https://github.com/apple/coremltools/tree/main/mlmodel/format>, and what goes into each one is what
//! its converter writes. They are few, so they are written here by hand.

/// What the question is called.
pub(super) const QUESTION: &str = "question";

/// How many pieces one operation has at most. Nobody says how large an operation may be for the Neural Engine, so a
/// large index is several of a size that is not extreme.
pub(super) const PART: usize = 8192;

/// The version of the format of macOS 13, the first one whose inputs can have 16 bits, and the operations of it.
const VERSION: u64 = 7;
const OPERATIONS: &str = "CoreML6";

/// Types of `MIL.proto`, and the one of `FeatureTypes.proto` for numbers of 16 bits.
const STRING: u64 = 2;
const FLOAT16: u64 = 10;
const ARRAY_OF_FLOAT16: u64 = 0x10000 | 16;

/// What the scores of one part are called.
pub(super) fn scores(part: usize) -> String {
    format!("scores_{part}")
}

/// How many pieces each part has.
pub(super) fn parts(pieces: usize) -> Vec<usize> {
    (0..pieces).step_by(PART).map(|from| PART.min(pieces - from)).collect()
}

/// A message of Protocol Buffers on its way.
#[derive(Default)]
struct Message(Vec<u8>);

impl Message {
    fn varint(&mut self, mut value: u64) {
        while value >= 0x80 {
            self.0.push(value as u8 | 0x80);
            value >>= 7;
        }
        self.0.push(value as u8);
    }

    fn number(mut self, field: u64, value: u64) -> Self {
        self.varint(field << 3);
        self.varint(value);
        self
    }

    fn bytes(mut self, field: u64, value: &[u8]) -> Self {
        self.varint(field << 3 | 2);
        self.varint(value.len() as u64);
        self.0.extend_from_slice(value);
        self
    }

    fn text(self, field: u64, value: &str) -> Self {
        self.bytes(field, value.as_bytes())
    }

    fn message(self, field: u64, value: &Self) -> Self {
        self.bytes(field, &value.0)
    }

    /// One entry of a map whose keys are texts.
    fn entry(self, field: u64, key: &str, value: &Self) -> Self {
        self.message(field, &new().text(1, key).message(2, value))
    }
}

fn new() -> Message {
    Message::default()
}

/// `ValueType` with a `TensorType`. Without a shape it is one value.
fn tensor(kind: u64, shape: &[usize]) -> Message {
    let start = new().number(1, kind).number(2, shape.len() as u64);
    let whole = shape.iter().fold(start, |all, size| {
        let constant = new().number(1, *size as u64);
        all.message(3, &new().message(1, &constant))
    });
    new().message(1, &whole)
}

/// `NamedValueType`.
fn named(name: &str, kind: &Message) -> Message {
    new().text(1, name).message(2, kind)
}

/// `Value`, with what it is right there.
fn value(kind: &Message, content: &Message) -> Message {
    new().message(2, kind).message(3, &new().message(1, content))
}

fn word(text: &str) -> Message {
    value(&tensor(STRING, &[]), &new().message(4, &new().text(1, text)))
}

/// An operation that is only a matrix or a row of numbers of 16 bits.
fn constant(name: &str, shape: &[usize], numbers: &[u8]) -> Message {
    let kind = tensor(FLOAT16, shape);
    let content = new().message(7, &new().bytes(1, numbers));
    new().text(1, "const").message(3, &named(name, &kind)).entry(5, "name", &word(name)).entry(
        5,
        "val",
        &value(&kind, &content),
    )
}

/// `FeatureDescription` of rows of numbers of 16 bits.
fn feature(name: &str, shape: &[usize]) -> Message {
    let mut sizes = new();
    for size in shape {
        sizes.varint(*size as u64);
    }
    let array = new().bytes(1, &sizes.0).number(2, ARRAY_OF_FLOAT16);
    new().text(1, name).message(3, &new().message(5, &array))
}

/// The model for these pieces, one after another, each with so many numbers of 16 bits.
pub(super) fn model(pieces: &[u16], dimensions: usize) -> Vec<u8> {
    let mut description = new().message(1, &feature(QUESTION, &[1, dimensions]));
    let mut block = new();
    for part in 0..parts(pieces.len() / dimensions).len() {
        block = block.text(2, &scores(part));
    }
    for (part, numbers) in pieces.chunks(PART * dimensions).enumerate() {
        let count = numbers.len() / dimensions;
        let (matrix, zeros, score) = (format!("pieces_{part}"), format!("zeros_{part}"), scores(part));
        let bytes: Vec<u8> = numbers.iter().flat_map(|one| one.to_le_bytes()).collect();
        let input = |name: &str| new().message(1, &new().text(1, name));
        let linear = new()
            .text(1, "linear")
            .entry(2, "x", &input(QUESTION))
            .entry(2, "weight", &input(&matrix))
            .entry(2, "bias", &input(&zeros))
            .message(3, &named(&score, &tensor(FLOAT16, &[1, count])))
            .entry(5, "name", &word(&format!("linear_{part}")));
        block = block
            .message(3, &constant(&matrix, &[count, dimensions], &bytes))
            .message(3, &constant(&zeros, &[count], &vec![0; count * 2]))
            .message(3, &linear);
        description = description.message(10, &feature(&score, &[1, count]));
    }
    let function = new()
        .message(1, &named(QUESTION, &tensor(FLOAT16, &[1, dimensions])))
        .text(2, OPERATIONS)
        .entry(3, OPERATIONS, &block);
    let program = new().number(1, 1).entry(2, "main", &function);
    new().number(1, VERSION).message(2, &description).message(502, &program).0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is in a message, read by somebody who only knows the format and not our messages.
    #[derive(Debug, Clone, PartialEq)]
    enum Field {
        Number(u64),
        Bytes(Vec<u8>),
    }

    fn varint(bytes: &mut &[u8]) -> u64 {
        let mut value = 0;
        for place in 0..10 {
            let (first, rest) = bytes.split_first().unwrap();
            *bytes = rest;
            value |= u64::from(first & 0x7f) << (7 * place);
            if first & 0x80 == 0 {
                return value;
            }
        }
        panic!("a number has 10 bytes at most");
    }

    fn read(mut bytes: &[u8]) -> Vec<(u64, Field)> {
        let mut all = Vec::new();
        while !bytes.is_empty() {
            let key = varint(&mut bytes);
            let field = match key & 7 {
                0 => Field::Number(varint(&mut bytes)),
                2 => {
                    let size = varint(&mut bytes) as usize;
                    let (inside, rest) = bytes.split_at(size);
                    bytes = rest;
                    Field::Bytes(inside.to_vec())
                }
                other => panic!("nothing of ours has the type {other}"),
            };
            all.push((key >> 3, field));
        }
        all
    }

    /// Everything that is at this path of fields.
    fn at(bytes: &[u8], path: &[u64]) -> Vec<Field> {
        let (first, rest) = path.split_first().unwrap();
        let here = read(bytes).into_iter().filter(|(field, _)| field == first).map(|(_, field)| field);
        if rest.is_empty() {
            return here.collect();
        }
        here.flat_map(|field| match field {
            Field::Bytes(inside) => at(&inside, rest),
            Field::Number(_) => panic!("{first} has nothing inside"),
        })
        .collect()
    }

    fn texts(bytes: &[u8], path: &[u64]) -> Vec<String> {
        let text = |field| match field {
            Field::Bytes(inside) => String::from_utf8(inside).unwrap(),
            Field::Number(number) => number.to_string(),
        };
        at(bytes, path).into_iter().map(text).collect()
    }

    #[test]
    fn a_number_takes_the_bytes_that_it_needs() {
        // The examples of the documentation of Protocol Buffers.
        assert_eq!(new().number(1, 150).0, [0x08, 0x96, 0x01]);
        assert_eq!(new().text(2, "testing").0, [0x12, 7, b't', b'e', b's', b't', b'i', b'n', b'g']);
        assert_eq!(read(&new().number(502, u64::MAX).0), [(502, Field::Number(u64::MAX))]);
    }

    #[test]
    fn the_model_says_what_apple_asks_for() {
        let (pieces, dimensions) = (PART + 3, 2);
        let numbers: Vec<u16> = (0..pieces * dimensions).map(|n| n as u16).collect();
        let model = model(&numbers, dimensions);
        assert_eq!(at(&model, &[1]), [Field::Number(7)]);
        assert_eq!(texts(&model, &[2, 1, 1]), [QUESTION]);
        assert_eq!(texts(&model, &[2, 10, 1]), ["scores_0", "scores_1"]);
        assert_eq!(at(&model, &[2, 1, 3, 5, 1]), [Field::Bytes(vec![1, 2])]);
        assert_eq!(at(&model, &[2, 10, 3, 5, 2]), [Field::Number(65552), Field::Number(65552)]);

        assert_eq!(texts(&model, &[502, 2, 1]), ["main"]);
        let function = [502, 2, 2];
        let path = |rest: &[u64]| [&function[..], rest].concat();
        assert_eq!(texts(&model, &path(&[1, 1])), [QUESTION]);
        assert_eq!(texts(&model, &path(&[2])), texts(&model, &path(&[3, 1])), "the block is of those operations");
        let block = path(&[3, 2]);
        let path = |rest: &[u64]| [&block[..], rest].concat();
        assert_eq!(texts(&model, &path(&[2])), ["scores_0", "scores_1"]);
        assert_eq!(texts(&model, &path(&[3, 1])), ["const", "const", "linear", "const", "const", "linear"]);
        let made = texts(&model, &path(&[3, 3, 1]));
        assert_eq!(made, ["pieces_0", "zeros_0", "scores_0", "pieces_1", "zeros_1", "scores_1"]);
        assert_eq!(texts(&model, &path(&[3, 2, 1])), ["x", "weight", "bias", "x", "weight", "bias"]);
        let used = texts(&model, &path(&[3, 2, 2, 1, 1]));
        assert_eq!(used, [QUESTION, "pieces_0", "zeros_0", QUESTION, "pieces_1", "zeros_1"]);
        assert!(used.iter().all(|name| name == QUESTION || made.contains(name)));

        // Every number is there once, in its order, and each matrix has the bytes that its shape says.
        let kept: Vec<Vec<u8>> = at(&model, &path(&[3, 5, 2, 3, 1, 7, 1]))
            .into_iter()
            .map(|field| match field {
                Field::Bytes(bytes) => bytes,
                Field::Number(_) => panic!("bytes"),
            })
            .collect();
        let sizes: Vec<usize> = kept.iter().map(Vec::len).collect();
        assert_eq!(sizes, [PART * 4, PART * 2, 3 * 4, 3 * 2]);
        let all: Vec<u8> = numbers.iter().flat_map(|one| one.to_le_bytes()).collect();
        assert_eq!([&kept[0][..], &kept[2][..]].concat(), all);
        assert!(kept[1].iter().chain(&kept[3]).all(|byte| *byte == 0));
    }

    #[test]
    fn no_piece_is_in_two_parts() {
        for pieces in [1, PART - 1, PART, PART + 1, 5 * PART] {
            let parts = parts(pieces);
            assert_eq!(parts.iter().sum::<usize>(), pieces);
            assert!(parts.iter().all(|part| (1..=PART).contains(part)));
        }
    }
}
