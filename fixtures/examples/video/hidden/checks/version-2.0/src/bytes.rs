// Version 2.0, as it is at the beginning, for the checks.

//! Numbers and texts in the file.

/// Writes a number in groups of seven bits, the lowest first.
pub(crate) fn put(file: &mut Vec<u8>, mut number: u32) {
    while number >= 128 {
        file.push(number as u8 | 128);
        number >>= 7;
    }
    file.push(number as u8);
}

/// Writes a number that can be below zero: 0, -1, 1, -2, 2.
pub(crate) fn put_signed(file: &mut Vec<u8>, number: i32) {
    put(file, ((number << 1) ^ (number >> 31)) as u32);
}

pub(crate) fn put_text(file: &mut Vec<u8>, text: &str) {
    put(file, text.len() as u32);
    file.extend(text.bytes());
}

/// Reads what the others write.
pub(crate) struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn take(&mut self, many: usize) -> Result<&'a [u8], String> {
        let (taken, rest) = self.0.split_at_checked(many).ok_or("the file is cut")?;
        self.0 = rest;
        Ok(taken)
    }

    pub fn number(&mut self) -> Result<u32, String> {
        let mut number = 0;
        for shift in (0..32).step_by(7) {
            let byte = self.take(1)?[0];
            number |= u32::from(byte & 127) << shift;
            if byte < 128 {
                return Ok(number);
            }
        }
        Err("a number is too long".to_owned())
    }

    pub fn signed(&mut self) -> Result<i32, String> {
        let number = self.number()?;
        Ok((number >> 1) as i32 ^ -((number & 1) as i32))
    }

    pub fn text(&mut self) -> Result<String, String> {
        let long = self.number()? as usize;
        String::from_utf8(self.take(long)?.to_vec()).map_err(|_| "a text is not UTF-8".to_owned())
    }
}
