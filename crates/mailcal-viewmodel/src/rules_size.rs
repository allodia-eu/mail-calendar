//! The unit of a size condition (`docs/mail-rules.md`, rule 14): what it is in bytes, and which
//! unit shows a size read from the server.

/// The unit a size condition's number is in, which the core converts to bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuleSizeUnit {
    /// Kilobytes of 1024 bytes.
    Kb,
    /// Megabytes of 1024 kilobytes.
    Mb,
}

impl RuleSizeUnit {
    /// Every unit, smallest first: the order a picker draws them in.
    pub const ALL: [Self; 2] = [Self::Kb, Self::Mb];

    /// Bytes in one of the unit.
    #[must_use]
    pub fn bytes(self) -> u64 {
        match self {
            Self::Kb => 1024,
            Self::Mb => 1024 * 1024,
        }
    }

    /// `amount` of the unit in bytes; `None` for zero, or where it does not fit in a `u64`.
    #[must_use]
    pub fn to_bytes(self, amount: u64) -> Option<u64> {
        if amount == 0 {
            return None;
        }
        amount.checked_mul(self.bytes())
    }

    /// `bytes` as a whole number of the largest unit that holds it whole: 5,242,880 bytes is 5 MB,
    /// 1,536,000 bytes is 1,500 KB. `None` where it is not a whole number of KB, or is zero.
    #[must_use]
    pub fn largest_whole(bytes: u64) -> Option<(u64, Self)> {
        if bytes == 0 || !bytes.is_multiple_of(Self::Kb.bytes()) {
            return None;
        }
        let unit = if bytes.is_multiple_of(Self::Mb.bytes()) {
            Self::Mb
        } else {
            Self::Kb
        };
        Some((bytes / unit.bytes(), unit))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        RuleSizeUnit::{Kb, Mb},
        *,
    };

    #[test]
    fn a_unit_is_written_as_its_bytes() {
        assert_eq!(Kb.to_bytes(512), Some(512 * 1024));
        assert_eq!(Mb.to_bytes(5), Some(5_242_880));
    }

    #[test]
    fn zero_and_an_overflow_are_no_size() {
        assert_eq!(Kb.to_bytes(0), None);
        assert_eq!(Mb.to_bytes(u64::MAX / 1024), None);
        assert_eq!(Mb.to_bytes(u64::MAX), None);
    }

    #[test]
    fn a_size_is_shown_in_the_largest_unit_that_holds_it_whole() {
        assert_eq!(RuleSizeUnit::largest_whole(5_242_880), Some((5, Mb)));
        assert_eq!(RuleSizeUnit::largest_whole(1_500 * 1024), Some((1_500, Kb)));
        assert_eq!(RuleSizeUnit::largest_whole(1024), Some((1, Kb)));
        assert_eq!(RuleSizeUnit::largest_whole(1_048_576), Some((1, Mb)));
    }

    #[test]
    fn a_size_that_is_not_whole_kilobytes_has_no_unit() {
        assert_eq!(RuleSizeUnit::largest_whole(0), None);
        assert_eq!(RuleSizeUnit::largest_whole(1500), None);
    }
}
