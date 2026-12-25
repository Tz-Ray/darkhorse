//! Plays Banqi: a network that guesses who will win, a look ahead, and games against itself to learn from

pub mod learn;
pub mod look;
pub mod net;
pub mod school;
pub mod search;

/// Random numbers that are the same everywhere (splitmix64)
#[derive(Clone, Debug)]
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x1234_5678_9abc_def1)
    }

    /// For one game of a match. With another seed all games are others: each seed has a billion of its own, and those of seed 1 begin at 1.
    pub fn of_game(seed: u64, game: u64) -> Dice {
        Dice::new(seed.wrapping_sub(1).wrapping_mul(1_000_000_000).wrapping_add(1 + game))
    }

    pub fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Below 1
    pub fn share(&mut self) -> f32 {
        (self.bits() >> 40) as f32 / (1 << 24) as f32
    }

    pub fn below(&mut self, n: usize) -> usize {
        (((self.bits() >> 32) * n as u64) >> 32) as usize
    }
}
