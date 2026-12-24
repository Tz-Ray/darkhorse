//! Numbers all ways to put some pieces on some squares, without gaps, and finds the number of each.

use banqi::{EMPTY, HIDDEN, PIECES, Position, Set};

/// `CHOOSE[n][k]`: how many ways there are to choose k of n
const CHOOSE: [[u64; 9]; 33] = {
    let mut table = [[0; 9]; 33];
    let mut n = 0;
    while n < 33 {
        table[n][0] = 1;
        let mut k = 1;
        while k < 9 && n > 0 {
            table[n][k] = table[n - 1][k - 1] + table[n - 1][k];
            k += 1;
        }
        n += 1;
    }
    table
};

/// These pieces face up on these squares
#[derive(Clone, Debug)]
pub struct Ranking {
    squares: Set,
    /// Which pieces there are, how many of each, and in how many ways the ones after it can be placed
    groups: Vec<(u8, u8, u64)>,
    count: u64,
}

impl Ranking {
    pub fn new(squares: Set, up: &[u8; PIECES]) -> Ranking {
        let mut free = squares.count_ones() as usize;
        let mut groups = Vec::new();
        let mut ways = Vec::new();
        for (piece, count) in up.iter().enumerate().filter(|(_, count)| **count > 0) {
            assert!(usize::from(*count) <= free.min(8), "there is no room for the pieces");
            groups.push((piece as u8, *count, 0));
            ways.push(CHOOSE[free][usize::from(*count)]);
            free -= usize::from(*count);
        }
        let mut count = 1;
        for (group, ways) in groups.iter_mut().zip(ways).rev() {
            group.2 = count;
            count *= ways;
        }
        Ranking { squares, groups, count }
    }

    /// In how many ways the pieces can be placed
    pub fn count(&self) -> u64 {
        self.count
    }

    /// The number of a way to place them
    #[inline]
    pub fn rank(&self, pieces: impl Fn(usize) -> Set) -> u64 {
        let mut free = self.squares;
        let mut rank = 0;
        for (piece, _, after) in &self.groups {
            let mut at = pieces(usize::from(*piece));
            debug_assert_eq!(at & !free, 0);
            let mut own = 0;
            let mut k = 1;
            let all = at;
            while at != 0 {
                let below = at.isolate_lowest_one() - 1;
                own += CHOOSE[(free & below).count_ones() as usize][k];
                k += 1;
                at &= at - 1;
            }
            rank += own * after;
            free &= !all;
        }
        rank
    }

    /// The position with a number, with some squares hidden
    pub fn position(&self, rank: u64, hidden: Set, left: &[u8; PIECES], turn: u8) -> Position {
        let mut p = Position { board: [EMPTY; 32], pieces: [0; PIECES], hidden, left: *left, turn, quiet: 0 };
        banqi::each(hidden, |s| p.board[usize::from(s)] = HIDDEN);
        let (mut free, mut rank) = (self.squares, rank);
        for (piece, count, after) in &self.groups {
            let mut own = rank / after;
            rank %= after;
            let mut n = free.count_ones() as usize;
            let mut set = 0;
            for k in (1..=usize::from(*count)).rev() {
                // The greatest n for which that many ways come before
                n = if k == 1 { own as usize } else { (0..n).rev().find(|n| CHOOSE[*n][k] <= own).expect("there is no way before the first one") };
                own -= CHOOSE[n][k];
                // The square with n free ones below it. What is taken now is above all that follow, so their numbers stay.
                let mut above = free;
                (0..n).for_each(|_| above &= above - 1);
                set |= above.isolate_lowest_one();
            }
            free &= !set;
            p.pieces[usize::from(*piece)] = set;
            banqi::each(set, |s| p.board[usize::from(s)] = *piece);
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_has_its_number() {
        let mut up = [0; PIECES];
        (up[0], up[3], up[7], up[13]) = (2, 1, 3, 1);
        let ranking = Ranking::new(0b10_1101_1111_1011, &up);
        assert_eq!(ranking.count(), 11 * 10 / 2 * 9 * (8 * 7 * 6 / 6) * 5);
        let mut seen = std::collections::HashSet::new();
        for rank in 0..ranking.count() {
            let p = ranking.position(rank, 0b100, &std::array::from_fn(|i| u8::from(i == 5)), 0);
            assert_eq!(ranking.rank(|i| p.pieces[i]), rank);
            assert!((0..PIECES).all(|i| p.pieces[i].count_ones() == u32::from(up[i])));
            assert!(seen.insert(p.board));
        }
    }
}
