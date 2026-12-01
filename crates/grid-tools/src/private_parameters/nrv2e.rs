//! Decode the NRV2E stream used by the hash-verified GOG release. UPX's PE
//! restoration (imports, relocations and instruction filtering) isn't needed
//! to read the mapped data ranges used by the parameter recipes.

struct Stream<'a> {
    input: &'a [u8],
    flags: u32,
    remaining: u32,
}

impl<'a> Stream<'a> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (bytes, rest) = self.input.split_first_chunk::<N>()?;
        self.input = rest;
        Some(*bytes)
    }

    fn bit(&mut self) -> Option<u32> {
        if self.remaining == 0 {
            self.flags = u32::from_le_bytes(self.take()?);
            self.remaining = 32;
        }
        self.remaining -= 1;
        Some(self.flags >> self.remaining & 1)
    }

    // The offset prefix alternates a payload bit with a stop bit. A
    // continuation also encodes a second payload bit from the lower subtree.
    fn offset_prefix(&mut self) -> Option<u32> {
        let mut prefix = 1;
        loop {
            prefix = 2 * prefix + self.bit()?;
            if prefix > 0x0100_0002 {
                return None;
            }
            if self.bit()? == 1 {
                return Some(prefix);
            }
            prefix = 2 * (prefix - 1) + self.bit()?;
        }
    }

    fn length(&mut self, short: bool, limit: usize) -> Option<usize> {
        if short {
            return Some(2 + self.bit()? as usize);
        }
        if self.bit()? == 1 {
            return Some(4 + self.bit()? as usize);
        }
        let mut length = 1;
        loop {
            length = 2 * length + self.bit()? as usize;
            if length > limit {
                return None;
            }
            if self.bit()? == 1 {
                return Some(length + 4);
            }
        }
    }
}

pub(super) fn decode(input: &[u8], expected_size: usize) -> Option<Vec<u8>> {
    let mut stream = Stream {
        input,
        flags: 0,
        remaining: 0,
    };
    let mut out = Vec::with_capacity(expected_size);
    let mut distance = 1;
    loop {
        if stream.bit()? == 1 {
            if out.len() == expected_size {
                return None;
            }
            out.push(stream.take::<1>()?[0]);
            continue;
        }

        let prefix = stream.offset_prefix()?;
        let short = if prefix == 2 {
            stream.bit()? == 1
        } else {
            let code = (prefix - 3) * 256 + u32::from(stream.take::<1>()?[0]);
            if code == u32::MAX {
                return (out.len() == expected_size && stream.input.is_empty()).then_some(out);
            }
            distance = (code >> 1) as usize + 1;
            code & 1 == 0
        };
        let space = expected_size - out.len();
        let length = stream.length(short, space)? + usize::from(distance > 0x500);
        let start = out.len().checked_sub(distance)?;
        if length > space {
            return None;
        }
        // A match can extend into the bytes it is producing.
        for i in start..start + length {
            out.push(out[i]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn literal_and_overlapping_match() {
        // Literal 'a', 3-byte match at distance 1, then end of stream.
        let encoded = [0x49, 0x92, 0x24, 0x9c, b'a', 0x00, 0x00, 0xa8, 0x24, 0xff];
        assert_eq!(decode(&encoded, 4).as_deref(), Some(&b"aaaa"[..]));
        assert_eq!(decode(&encoded, 3), None);
        assert_eq!(decode(&encoded, 5), None);
        assert_eq!(decode(&encoded[..9], 4), None);
    }
}
