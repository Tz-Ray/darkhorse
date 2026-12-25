//! A small network that guesses who will win
//!
//! It looks at a position from both sides: once with red as "mine" and once with black. For each side there is a sum of one row of weights for
//! each thing that is true, such as "my horse is on square 12" or "three of their soldiers are still face down". A move changes only a few of
//! these things, so the sums of the next position are those of this one with a few rows added and taken away. Chess programs call this NNUE.

use banqi::{EMPTY, HIDDEN, PIECES, Position, colour};

/// Numbers for each side
pub const WIDTH: usize = 64;
/// Numbers in the layer after both sums
pub const MIDDLE: usize = 32;
/// More of one piece than this are never face down.
const MOST: usize = 5;
/// Turns without a capture or a flip, in steps of 8. Zero to seven are the usual case and have no row.
const PATIENCE: usize = 5;

/// How many things can be true on a board of so many squares
pub const fn things(squares: usize) -> usize {
    15 * squares + PIECES * MOST + PATIENCE
}

#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    pub squares: usize,
    rows: Vec<[f32; WIDTH]>,
    base: [f32; WIDTH],
    middle: Vec<[f32; 2 * WIDTH]>,
    middle_base: [f32; MIDDLE],
    last: [f32; MIDDLE],
    last_base: f32,
}

/// Red's sum and black's
#[derive(Clone, Copy, Debug)]
pub struct Sums([[f32; WIDTH]; 2]);

/// The numbers of what is true, seen by one colour
struct Seen {
    squares: usize,
    side: u8,
}

impl Seen {
    /// A piece on a square, or something face down there
    fn on(&self, square: usize, what: u8) -> usize {
        let kind = if what == HIDDEN { 14 } else { self.own(what) };
        15 * square + kind
    }

    /// 0 to 6 for my pieces and 7 to 13 for theirs
    fn own(&self, piece: u8) -> usize {
        usize::from(piece % 7) + if colour(piece) == self.side { 0 } else { 7 }
    }

    /// So many of a piece are face down, and at least one
    fn left(&self, piece: u8, count: u8) -> usize {
        15 * self.squares + MOST * self.own(piece) + usize::from(count) - 1
    }

    fn quiet(&self, quiet: u8) -> Option<usize> {
        let step = usize::from(quiet / 8);
        (step > 0).then(|| 15 * self.squares + PIECES * MOST + step.min(PATIENCE) - 1)
    }
}

/// All that is true of a position, seen by a colour
pub fn seen(p: &Position, squares: usize, side: u8, mut f: impl FnMut(usize)) {
    let seen = Seen { squares, side };
    for (square, what) in p.board[..squares].iter().enumerate() {
        if *what != EMPTY {
            f(seen.on(square, *what));
        }
    }
    for (piece, count) in p.left.iter().enumerate() {
        if *count > 0 {
            f(seen.left(piece as u8, *count));
        }
    }
    if let Some(row) = seen.quiet(p.quiet) {
        f(row);
    }
}

impl Net {
    /// Numbers of 4 bytes, layer after layer
    pub fn read(bytes: &[u8]) -> Result<Net, String> {
        let mut numbers = bytes.as_chunks().0.iter().map(|b| f32::from_le_bytes(*b));
        let fixed = WIDTH + 2 * WIDTH * MIDDLE + MIDDLE + MIDDLE + 1;
        let rows = (bytes.len() / 4).checked_sub(fixed).map(|n| n / WIDTH).unwrap_or(0);
        let squares = (1..=32).find(|n| things(*n) == rows && bytes.len() == 4 * (fixed + rows * WIDTH));
        let squares = squares.ok_or_else(|| format!("{} bytes are not a network", bytes.len()))?;
        let mut next = || numbers.next().expect("the length was checked");
        Ok(Net {
            squares,
            rows: (0..rows).map(|_| std::array::from_fn(|_| next())).collect(),
            base: std::array::from_fn(|_| next()),
            middle: (0..MIDDLE).map(|_| std::array::from_fn(|_| next())).collect(),
            middle_base: std::array::from_fn(|_| next()),
            last: std::array::from_fn(|_| next()),
            last_base: next(),
        })
    }

    pub fn write(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.clone().parts().into_iter().flatten().for_each(|n| bytes.extend(n.to_le_bytes()));
        bytes
    }

    /// All its numbers, in the order of the file
    pub fn parts(&mut self) -> [&mut [f32]; 6] {
        [
            self.rows.as_flattened_mut(),
            &mut self.base,
            self.middle.as_flattened_mut(),
            &mut self.middle_base,
            &mut self.last,
            std::slice::from_mut(&mut self.last_base),
        ]
    }

    pub fn zero(squares: usize) -> Net {
        Net {
            squares,
            rows: vec![[0.0; WIDTH]; things(squares)],
            base: [0.0; WIDTH],
            middle: vec![[0.0; 2 * WIDTH]; MIDDLE],
            middle_base: [0.0; MIDDLE],
            last: [0.0; MIDDLE],
            last_base: 0.0,
        }
    }

    /// One that knows nothing: small random numbers, with every sum near the middle of where it matters
    pub fn random(squares: usize, seed: u64) -> Net {
        let mut dice = crate::Dice::new(seed);
        let mut net = Net::zero(squares);
        let [rows, base, middle, middle_base, last, _] = net.parts();
        for (part, size) in [(rows, 0.1), (middle, 0.15), (last, 0.3)] {
            part.iter_mut().for_each(|n| *n = (2.0 * dice.share() - 1.0) * size);
        }
        base.fill(0.5);
        middle_base.fill(0.5);
        net
    }

    /// Adds to `slope` how the square of the error changes with each number of the network, for one position that is worth `worth`.
    /// `mine` and `theirs` are what is true, seen by the one whose turn it is and by the other one. Returns the square of the error.
    pub fn learn(&self, mine: &[usize], theirs: &[usize], worth: f32, slope: &mut Net) -> f32 {
        let mut sums = [self.base; 2];
        for (sum, rows) in sums.iter_mut().zip([mine, theirs]) {
            rows.iter().for_each(|row| add(sum, &self.rows[*row]));
        }
        let mut both = [0.0; 2 * WIDTH];
        let (a, b) = both.split_at_mut(WIDTH);
        squeeze(a, &sums[0]);
        squeeze(b, &sums[1]);
        let middle: [f32; MIDDLE] = std::array::from_fn(|i| self.middle_base[i] + dot(&self.middle[i], &both));
        let guess = middle.iter().zip(&self.last).fold(self.last_base, |sum, (m, last)| sum + m.clamp(0.0, 1.0) * last).tanh();

        // And back again, from the end to the beginning
        let end = 2.0 * (guess - worth) * (1.0 - guess * guess);
        slope.last_base += end;
        let mut back = [0.0; 2 * WIDTH];
        for (i, m) in middle.iter().enumerate() {
            slope.last[i] += end * m.clamp(0.0, 1.0);
            if *m > 0.0 && *m < 1.0 {
                let here = end * self.last[i];
                slope.middle_base[i] += here;
                for j in 0..2 * WIDTH {
                    slope.middle[i][j] += here * both[j];
                    back[j] += here * self.middle[i][j];
                }
            }
        }
        for ((sum, rows), back) in sums.iter().zip([mine, theirs]).zip(back.as_chunks_mut::<WIDTH>().0) {
            back.iter_mut().zip(sum).for_each(|(b, s)| *b *= f32::from(*s > 0.0 && *s < 1.0));
            add(&mut slope.base, back);
            rows.iter().for_each(|row| add(&mut slope.rows[*row], back));
        }
        (guess - worth) * (guess - worth)
    }

    pub fn sums(&self, p: &Position) -> Sums {
        let mut sums = Sums([self.base; 2]);
        for (side, sum) in sums.0.iter_mut().enumerate() {
            seen(p, self.squares, side as u8, |row| add(sum, &self.rows[row]));
        }
        sums
    }

    /// The sums after a step or capture of `p`
    pub fn after(&self, sums: &Sums, p: &Position, m: banqi::Move) -> Sums {
        let mut sums = *sums;
        let (from, to) = (usize::from(m.from), usize::from(m.to));
        let there = p.board[to];
        for (side, sum) in sums.0.iter_mut().enumerate() {
            let seen = Seen { squares: self.squares, side: side as u8 };
            change(sum, &self.rows[seen.on(to, p.board[from])], &self.rows[seen.on(from, p.board[from])]);
            if there != EMPTY {
                take(sum, &self.rows[seen.on(to, there)]);
            }
            self.wait(sum, &seen, p.quiet, if there == EMPTY { p.quiet.saturating_add(1) } else { 0 });
        }
        sums
    }

    /// The sums after a piece has been turned over
    pub fn turned(&self, sums: &Sums, p: &Position, square: u8, piece: u8) -> Sums {
        let mut sums = *sums;
        let left = p.left[usize::from(piece)];
        for (side, sum) in sums.0.iter_mut().enumerate() {
            let seen = Seen { squares: self.squares, side: side as u8 };
            change(sum, &self.rows[seen.on(square.into(), piece)], &self.rows[seen.on(square.into(), HIDDEN)]);
            take(sum, &self.rows[seen.left(piece, left)]);
            if left > 1 {
                add(sum, &self.rows[seen.left(piece, left - 1)]);
            }
            self.wait(sum, &seen, p.quiet, 0);
        }
        sums
    }

    fn wait(&self, sum: &mut [f32; WIDTH], seen: &Seen, before: u8, after: u8) {
        let (before, after) = (seen.quiet(before), seen.quiet(after));
        if before != after {
            before.iter().for_each(|row| take(sum, &self.rows[*row]));
            after.iter().for_each(|row| add(sum, &self.rows[*row]));
        }
    }

    /// The guess for the colour whose turn it is: 1 a certain win, −1 a certain loss
    pub fn guess(&self, sums: &Sums, turn: u8) -> f32 {
        let mut both = [0.0; 2 * WIDTH];
        let (mine, theirs) = both.split_at_mut(WIDTH);
        squeeze(mine, &sums.0[usize::from(turn)]);
        squeeze(theirs, &sums.0[usize::from(1 - turn)]);
        let mut sum = self.last_base;
        for ((row, base), last) in self.middle.iter().zip(&self.middle_base).zip(&self.last) {
            sum += last * (base + dot(row, &both)).clamp(0.0, 1.0);
        }
        sum.tanh()
    }
}

fn add(sum: &mut [f32; WIDTH], row: &[f32; WIDTH]) {
    sum.iter_mut().zip(row).for_each(|(s, r)| *s += r);
}

fn take(sum: &mut [f32; WIDTH], row: &[f32; WIDTH]) {
    sum.iter_mut().zip(row).for_each(|(s, r)| *s -= r);
}

fn change(sum: &mut [f32; WIDTH], new: &[f32; WIDTH], old: &[f32; WIDTH]) {
    sum.iter_mut().zip(new).zip(old).for_each(|((s, n), o)| *s += n - o);
}

fn squeeze(to: &mut [f32], sum: &[f32; WIDTH]) {
    to.iter_mut().zip(sum).for_each(|(t, s)| *t = s.clamp(0.0, 1.0));
}

/// In eight lanes, which compilers turn into vector instructions. A plain sum has to be added up in order, and they may not change that.
fn dot(a: &[f32; 2 * WIDTH], b: &[f32; 2 * WIDTH]) -> f32 {
    let mut lanes = [0.0; 8];
    for (a, b) in a.as_chunks::<8>().0.iter().zip(b.as_chunks::<8>().0) {
        lanes.iter_mut().zip(a).zip(b).for_each(|((l, a), b)| *l += a * b);
    }
    lanes.iter().sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Dice, look};
    use banqi::Shape;

    /// Sums that are kept up to date through whole games are the same as fresh ones.
    #[test]
    fn sums_can_be_kept() {
        let shape = Shape::new(4, 8);
        let net = Net::random(32, 1);
        let mut dice = Dice::new(3);
        let mut turns = 0;
        for _ in 0..50 {
            let mut p = Position::full();
            let mut sums = net.sums(&p);
            while p.quiet < 60 {
                let moves = p.moves(&shape);
                if moves.is_empty() {
                    break;
                }
                let m = moves[dice.below(moves.len())];
                if m.is_flip() {
                    let piece = look::draw(&p, &mut dice);
                    sums = net.turned(&sums, &p, m.from, piece);
                    p.turn_over(m.from, piece);
                } else {
                    sums = net.after(&sums, &p, m);
                    p.go(m);
                }
                let fresh = net.sums(&p);
                for (a, b) in sums.0.iter().flatten().zip(fresh.0.iter().flatten()) {
                    assert!((a - b).abs() < 1e-3, "{a} {b}");
                }
                turns += 1;
            }
        }
        assert!(turns > 5000, "{turns}");
    }

    #[test]
    fn swapping_the_colours_changes_nothing() {
        let net = Net::random(32, 2);
        let mut dice = Dice::new(9);
        let mut p = Position::full();
        for square in 0..20 {
            let piece = look::draw(&p, &mut dice);
            p.turn_over(square, piece);
        }
        let swap = |what: u8| if what < 14 { (what + 7) % 14 } else { what };
        let q = Position::set_up(p.board.map(swap), std::array::from_fn(|i| p.left[(i + 7) % 14]), 1 - p.turn);
        let (a, b) = (net.guess(&net.sums(&p), p.turn), net.guess(&net.sums(&q), q.turn));
        assert!((a - b).abs() < 1e-6 && a.abs() < 1.0);
    }
}
