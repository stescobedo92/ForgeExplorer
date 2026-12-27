//! UTF-8 positions for WarpUI's text and selection interfaces.
//! One character means a Unicode scalar value, independent of grapheme shaping.

use std::fmt;
use std::ops::{AddAssign, Range, SubAssign};

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct ByteOffset(usize);

impl ByteOffset {
    pub const fn zero() -> Self {
        Self(0)
    }

    pub const fn as_usize(self) -> usize {
        self.0
    }
}

impl From<usize> for ByteOffset {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct CharOffset(usize);

impl CharOffset {
    pub const fn as_usize(self) -> usize {
        self.0
    }
}

impl From<usize> for CharOffset {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl fmt::Display for CharOffset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

impl AddAssign<usize> for CharOffset {
    fn add_assign(&mut self, amount: usize) {
        self.0 = self.0.saturating_add(amount);
    }
}

impl SubAssign<usize> for CharOffset {
    fn sub_assign(&mut self, amount: usize) {
        self.0 = self.0.saturating_sub(amount);
    }
}

/// Half-open ranges into the same text, in the units used by the two WarpUI renderers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StringRange {
    pub byte_range: Range<usize>,
    pub char_range: Range<usize>,
}

/// A cursor for repeated conversions within one immutable string.
pub struct CharCounter<'a> {
    text: &'a str,
    byte: usize,
    scalar: usize,
}

impl<'a> CharCounter<'a> {
    pub const fn new(text: &'a str) -> Self {
        Self {
            text,
            byte: 0,
            scalar: 0,
        }
    }

    /// O(bytes traversed) time and O(1) space. Invalid positions leave the cursor intact.
    pub fn char_offset(&mut self, offset: ByteOffset) -> Option<CharOffset> {
        let next = offset.as_usize();
        // Both counts stay within the length of the immutable buffer, even in reverse.
        self.scalar = if next >= self.byte {
            self.scalar + self.text.get(self.byte..next)?.chars().count()
        } else {
            self.scalar - self.text.get(next..self.byte)?.chars().count()
        };
        self.byte = next;
        Some(CharOffset(self.scalar))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_handles_all_boundaries_and_reversals() {
        for text in ["", "plain", "café", "e\u{301}🌿\u{200d}❄️漢字", "مرحبا"] {
            let mut cursor = CharCounter::new(text);
            let offsets = 0..=text.len() + 1;
            for byte in offsets.clone().chain(offsets.rev()) {
                let expected = text
                    .get(..byte)
                    .map(|prefix| CharOffset::from(prefix.chars().count()));
                assert_eq!(cursor.char_offset(byte.into()), expected);
            }
            assert_eq!(cursor.char_offset(usize::MAX.into()), None);
            assert_eq!(cursor.char_offset(ByteOffset::zero()), Some(0.into()));
        }
    }

    #[test]
    fn word_navigation_never_wraps() {
        let mut position = CharOffset::from(2);
        position -= 3;
        assert_eq!(position.as_usize(), 0);
        position += usize::MAX;
        position += 1;
        assert_eq!(position.as_usize(), usize::MAX);
        position -= usize::MAX - 7;
        assert_eq!(position.to_string(), "7");
    }
}
