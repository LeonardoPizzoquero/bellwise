//! Sets of times as bits.

/// A set of up to `64 * W` times.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Mask<const W: usize>([u64; W]);

impl<const W: usize> Mask<W> {
    pub const EMPTY: Self = Self([0; W]);
    pub const FULL: Self = Self([!0; W]);

    pub fn of(times: impl IntoIterator<Item = usize>) -> Self {
        let mut mask = Self::EMPTY;
        for time in times {
            mask.insert(time);
        }
        mask
    }

    #[inline]
    pub fn insert(&mut self, time: usize) {
        self.0[time >> 6] |= 1 << (time & 63);
    }

    #[inline]
    pub fn remove(&mut self, time: usize) {
        self.0[time >> 6] &= !(1 << (time & 63));
    }

    #[inline]
    pub fn has(&self, time: usize) -> bool {
        self.0[time >> 6] >> (time & 63) & 1 == 1
    }

    #[inline]
    pub fn meets(&self, other: &Self) -> bool {
        self.0.iter().zip(&other.0).any(|(a, b)| a & b != 0)
    }

    #[inline]
    pub fn and(&self, other: &Self) -> Self {
        Self(std::array::from_fn(|w| self.0[w] & other.0[w]))
    }

    pub fn or(&self, other: &Self) -> Self {
        Self(std::array::from_fn(|w| self.0[w] | other.0[w]))
    }

    pub fn without(&self, other: &Self) -> Self {
        Self(std::array::from_fn(|w| self.0[w] & !other.0[w]))
    }

    #[inline]
    pub fn len(&self) -> i64 {
        self.0.iter().map(|w| i64::from(w.count_ones())).sum()
    }

    /// The first and the last time.
    #[inline]
    pub fn ends(&self) -> Option<(usize, usize)> {
        let first = (0..W).find(|&w| self.0[w] != 0)?;
        let last = (0..W).rfind(|&w| self.0[w] != 0)?;
        Some((
            first * 64 + self.0[first].trailing_zeros() as usize,
            last * 64 + 63 - self.0[last].leading_zeros() as usize,
        ))
    }

    /// How many of these times are in `first..=last`.
    #[inline]
    pub fn count_between(&self, first: usize, last: usize) -> i64 {
        let mut count = 0;
        for (w, &word) in self.0.iter().enumerate().take((last >> 6) + 1).skip(first >> 6) {
            let mut word = word;
            if w == first >> 6 {
                word &= !0 << (first & 63);
            }
            if w == last >> 6 {
                word &= !0 >> (63 - (last & 63));
            }
            count += i64::from(word.count_ones());
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ends_and_counts_cross_words() {
        let mask = Mask::<4>::of([3, 63, 64, 130]);
        assert_eq!(mask.ends(), Some((3, 130)));
        assert_eq!(mask.len(), 4);
        assert_eq!(mask.count_between(4, 130), 3);
        assert_eq!(mask.count_between(63, 64), 2);
        assert_eq!(Mask::<4>::EMPTY.ends(), None);
    }

    #[test]
    fn set_operations() {
        let (a, b) = (Mask::<1>::of([1, 2, 5]), Mask::<1>::of([2, 9]));
        assert!(a.meets(&b));
        assert_eq!(a.and(&b), Mask::of([2]));
        assert_eq!(a.or(&b), Mask::of([1, 2, 5, 9]));
        assert_eq!(a.without(&b), Mask::of([1, 5]));
    }
}
