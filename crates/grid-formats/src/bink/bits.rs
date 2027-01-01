//! Bits of a packet, the lowest bit of each byte first. Past the end they are zero.

pub(super) struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Bits<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    /// Bits not read yet; below zero after a read past the end.
    pub(super) fn left(&self) -> isize {
        self.data.len() as isize * 8 - self.at as isize
    }

    /// The next bits without reading them: at least 25 are valid.
    #[inline]
    pub(super) fn peek(&self) -> u32 {
        let byte = self.at >> 3;
        let word = match self.data.get(byte..byte + 4) {
            Some(b) => u32::from_le_bytes(b.try_into().unwrap()),
            None => (self.data.iter().skip(byte).enumerate()).fold(0, |word, (i, &b)| word | u32::from(b) << (8 * i)),
        };
        word >> (self.at & 7)
    }

    #[inline]
    pub(super) fn skip(&mut self, n: u32) {
        self.at += n as usize;
    }

    /// Up to 25 bits.
    #[inline]
    pub(super) fn get(&mut self, n: u32) -> u32 {
        debug_assert!(n <= 25);
        let value = self.peek() & ((1 << n) - 1);
        self.skip(n);
        value
    }

    #[inline]
    pub(super) fn bit(&mut self) -> bool {
        self.get(1) != 0
    }

    /// `value`, negative when the next bit is set; a zero has no sign.
    #[inline]
    pub(super) fn signed(&mut self, value: i32) -> i32 {
        if value != 0 && self.bit() { -value } else { value }
    }

    /// To the next multiple of 32 bits.
    pub(super) fn align(&mut self) {
        self.at = self.at.next_multiple_of(32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_bits_come_first_and_the_end_reads_zero() {
        let mut bits = Bits::new(&[0b1010_0110, 0xff, 0x01, 0, 0xf0]);
        assert_eq!((bits.get(1), bits.get(3), bits.get(6)), (0, 3, 0b11_1010));
        assert_eq!((bits.signed(5), bits.signed(0)), (-5, 0));
        bits.align();
        assert_eq!((bits.left(), bits.get(8), bits.get(20)), (8, 0xf0, 0));
        assert_eq!(bits.left(), -20);
    }
}
