//! An implementation of the pseudo-random number generator used by the Microsoft C runtime.

/// An implementation of the pseudo-random number generator used by the Microsoft C runtime's `rand`.
///
/// This is a linear congruential generator with a modulus of `2^32`,
/// a multiplier of `214013`, and an increment of `2531011`.
/// Each value returned by [`MsvcRand::next_u32`] is 15 bits wide,
/// taken from bits 16 through 30 of the state.
#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub struct MsvcRand {
    state: u32,
}

impl MsvcRand {
    /// The default seed the Microsoft C runtime uses.
    const DEFAULT_SEED: u32 = 1;

    /// The multiplier of the generator.
    const MULTIPLIER: u32 = 214013;

    /// The increment of the generator.
    const INCREMENT: u32 = 2531011;

    /// Create a generator with the default seed.
    pub fn new() -> Self {
        Self {
            state: Self::DEFAULT_SEED,
        }
    }

    /// Create a generator with a seed.
    ///
    /// This matches calling `srand` on the Microsoft C runtime.
    pub fn new_with_seed(seed: u32) -> Self {
        Self { state: seed }
    }

    /// Generate the next value.
    ///
    /// This matches the return value of the Microsoft C runtime's `rand`,
    /// which is always in the range `0..=0x7FFF`.
    pub fn next_u32(&mut self) -> u32 {
        self.state = self
            .state
            .wrapping_mul(Self::MULTIPLIER)
            .wrapping_add(Self::INCREMENT);

        (self.state >> 16) & 0x7FFF
    }
}

impl Default for MsvcRand {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn msvc_rand_sequence() {
        let mut rand = MsvcRand::default();

        // The sequence the Microsoft C runtime produces with the default seed.
        let expected = [
            41, 18467, 6334, 26500, 19169, 15724, 11478, 29358, 26962, 24464, 5705, 28145, 23281,
            16827, 9961, 491,
        ];

        for expected in expected {
            assert_eq!(rand.next_u32(), expected);
        }
    }

    #[test]
    fn msvc_rand_output_range() {
        let mut rand = MsvcRand::new_with_seed(0);

        for _ in 0..1000 {
            assert!(rand.next_u32() <= 0x7FFF);
        }
    }
}
