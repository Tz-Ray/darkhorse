//! Looks many moves ahead.
//!
//! For my moves the best counts, for theirs the worst, and for a flip the mean over all pieces that can turn up. Lines that cannot change the
//! answer are left out: with captures and steps by the usual alpha and beta, and within the mean of a flip by what the rest of it can add at
//! most (Ballard's *-minimax, 1983). None of that changes the result, which `tests` check against the plain sum over everything.
//!
//! What is looked for, exactly: a step or a capture is one turn of the depth, and a flip is two. In a position with depth left for more, only the
//! `FLIPS` best-looking flips are followed, and the others count as what the network thinks of what they turn up. At the end of the depth stands
//! the network, and in an endgame with few pieces the truth.

use crate::look::{LIMIT, worth};
use crate::net::{Net, Sums};
use banqi::{EMPTY, Move, NOBODY, PIECES, Position, Shape};
use exact::endgame::{End, Tables};

/// So many flips are followed in one position, except in the first one, where all are.
const FLIPS: usize = 2;
/// A turn later, a value counts this much: whoever wins should do so soon.
const LATER: f32 = 0.999;

/// Bits for each piece on each square, for each count of what is face down, and for whose turn it is
fn bits(what: usize) -> u64 {
    let mut z = (what as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn key(p: &Position) -> u64 {
    let mut key = bits(usize::from(p.turn)) ^ bits(8 + usize::from(p.quiet));
    for (s, what) in p.board.iter().enumerate() {
        if *what != EMPTY {
            key ^= bits(256 + 16 * s + usize::from(*what));
        }
    }
    p.left.iter().enumerate().for_each(|(i, n)| key ^= bits(1024 + 8 * i + usize::from(*n)));
    key
}

#[derive(Clone, Copy, PartialEq)]
enum Known {
    Nothing,
    Exact,
    AtLeast,
    AtMost,
}

#[derive(Clone, Copy)]
struct Entry {
    key: u64,
    value: f32,
    best: Move,
    depth: i8,
    known: Known,
}

pub struct Search<'a> {
    net: &'a Net,
    shape: &'a Shape,
    tables: Option<(&'a Tables, u32)>,
    memory: Vec<Entry>,
    /// How many positions the network has judged so far
    pub looked: u64,
    /// Stop after so many
    most: u64,
}

/// The best move, what it is worth, and how deep the search was
#[derive(Clone, Copy, Debug)]
pub struct Found {
    pub best: Move,
    pub worth: f32,
    pub depth: i32,
}

impl<'a> Search<'a> {
    /// `tables`: the solved endgames, and how many pieces there may be to use them
    pub fn new(net: &'a Net, shape: &'a Shape, tables: Option<(&'a Tables, u32)>) -> Search<'a> {
        let nothing = Entry { key: 0, value: 0.0, best: Move::flip(0), depth: 0, known: Known::Nothing };
        Search { net, shape, tables, memory: vec![nothing; 1 << 16], looked: 0, most: u64::MAX }
    }

    /// Looks deeper and deeper until it has seen so many positions, or until `depth`. There must be a move.
    pub fn think(&mut self, p: &Position, most: u64, depth: i32) -> Found {
        let sums = self.net.sums(p);
        let mut moves: Vec<(Move, f32)> = p.moves(self.shape).into_iter().map(|m| (m, 0.0)).collect();
        assert!(!moves.is_empty(), "who cannot move has lost");
        (self.looked, self.most) = (0, u64::MAX);
        let mut found = None;
        for depth in 1..=depth {
            let (mut best, mut alpha) = (moves[0].0, f32::NEG_INFINITY);
            for (m, value) in &mut moves {
                *value = self.follow(p, &sums, *m, depth, alpha, f32::INFINITY);
                if self.looked > self.most {
                    break;
                }
                if *value > alpha {
                    (best, alpha) = (*m, *value);
                }
            }
            if self.looked > self.most {
                break;
            }
            found = Some(Found { best, worth: alpha, depth });
            // The best one first; it makes the bounds for the others narrow.
            moves.sort_by(|a, b| (b.0 == best).cmp(&(a.0 == best)).then(b.1.total_cmp(&a.1)));
            self.most = most;
            if self.looked >= most || moves.len() == 1 {
                break;
            }
        }
        found.expect("the first round has no limit")
    }

    /// What a move is worth, at a certain depth
    pub fn worth(&mut self, p: &Position, m: Move, depth: i32) -> f32 {
        self.most = u64::MAX;
        let sums = self.net.sums(p);
        self.follow(p, &sums, m, depth, f32::NEG_INFINITY, f32::INFINITY)
    }

    /// What a position is worth to the one whose turn it is, at a certain depth
    pub fn stand(&mut self, p: &Position, depth: i32) -> f32 {
        self.most = u64::MAX;
        let sums = self.net.sums(p);
        self.value(p, &sums, depth, f32::NEG_INFINITY, f32::INFINITY)
    }

    /// The value of a move for the one who makes it. Below `alpha` it may be too high, and above `beta` too low, but not on the other side of them.
    fn follow(&mut self, p: &Position, sums: &Sums, m: Move, depth: i32, alpha: f32, beta: f32) -> f32 {
        if !m.is_flip() {
            let mut next = *p;
            next.go(m);
            return -LATER * self.value(&next, &self.net.after(sums, p, m), depth - 1, -beta / LATER, -alpha / LATER);
        }
        let hidden = p.hidden.count_ones() as f32;
        // What is certain so far, and the share of what is still open, which is worth between -1 and 1
        let (mut sum, mut open) = (0.0, 1.0);
        for piece in 0..PIECES as u8 {
            let left = p.left[usize::from(piece)];
            if left == 0 {
                continue;
            }
            let share = f32::from(left) / hidden;
            open -= share;
            let low = (alpha - sum - open) / share;
            let high = (beta - sum + open) / share;
            let mut next = *p;
            next.turn_over(m.from, piece);
            let value = -LATER * self.value(&next, &self.net.turned(sums, p, m.from, piece), depth - 2, -high / LATER, -low / LATER);
            sum += share * value;
            if value <= low {
                return sum + open;
            }
            if value >= high {
                return sum - open;
            }
        }
        sum
    }

    fn value(&mut self, p: &Position, sums: &Sums, depth: i32, mut alpha: f32, beta: f32) -> f32 {
        if self.looked > self.most {
            return 0.0; // Nobody will look at it.
        }
        if let Some(end) = self.end(p) {
            return end;
        }
        if depth <= 0 || p.quiet >= LIMIT {
            self.looked += 1;
            return worth(self.net, self.shape, p, sums);
        }
        let key = key(p);
        let slot = (key >> 48) as usize;
        let entry = self.memory[slot];
        let mut first = None;
        if entry.known != Known::Nothing && entry.key == key {
            if i32::from(entry.depth) == depth {
                match entry.known {
                    Known::Exact => return entry.value,
                    Known::AtLeast if entry.value >= beta => return entry.value,
                    Known::AtMost if entry.value <= alpha => return entry.value,
                    _ => {}
                }
            }
            first = Some(entry.best);
        }

        let mut moves: Vec<(Move, f32)> = Vec::with_capacity(32);
        p.captures(self.shape, |m| moves.push((m, 1.0 + f32::from(p.board[usize::from(m.to)] % 7))));
        p.steps(self.shape, |m| moves.push((m, 0.0)));
        if depth > 1 && moves.len() > 1 {
            self.looked += moves.len() as u64;
            for (m, value) in &mut moves {
                let mut next = *p;
                next.go(*m);
                *value = -worth(self.net, self.shape, &next, &self.net.after(sums, p, *m));
            }
        }
        if let Some((_, value)) = moves.iter_mut().find(|(m, _)| Some(*m) == first) {
            *value = f32::INFINITY;
        }
        moves.sort_by(|a, b| b.1.total_cmp(&a.1));
        let start = alpha;
        let (mut best, mut most) = (Move::flip(0), f32::NEG_INFINITY);
        for (m, _) in moves {
            let value = self.follow(p, sums, m, depth, alpha, beta);
            if value > most {
                (best, most) = (m, value);
                alpha = alpha.max(value);
            }
            if alpha >= beta {
                break;
            }
        }
        if alpha < beta && p.hidden != 0 {
            let mut flips: Vec<(Move, f32)> = Vec::with_capacity(32);
            p.flips(|m| flips.push((m, self.turned(p, sums, m.from))));
            flips.sort_by(|a, b| b.1.total_cmp(&a.1));
            // At a depth of 2 or less, to follow a flip would find the same.
            let deep = if depth > 2 { FLIPS.min(flips.len()) } else { 0 };
            if let Some((m, value)) = flips.get(deep)
                && *value > most
            {
                (best, most) = (*m, *value);
                alpha = alpha.max(*value);
            }
            for (m, _) in &flips[..deep] {
                if alpha >= beta {
                    break;
                }
                let value = self.follow(p, sums, *m, depth, alpha, beta);
                if value > most {
                    (best, most) = (*m, value);
                    alpha = alpha.max(value);
                }
            }
        }
        if most == f32::NEG_INFINITY {
            return -1.0;
        }
        if self.looked <= self.most {
            let known = if most >= beta {
                Known::AtLeast
            } else if most <= start {
                Known::AtMost
            } else {
                Known::Exact
            };
            self.memory[slot] = Entry { key, value: most, best, depth: depth as i8, known };
        }
        most
    }

    /// What a flip is worth to the network, or to the solved endgames if one of them turns up
    fn turned(&mut self, p: &Position, sums: &Sums, square: u8) -> f32 {
        let mut sum = 0.0;
        for piece in 0..PIECES as u8 {
            let left = p.left[usize::from(piece)];
            if left > 0 {
                let mut next = *p;
                next.turn_over(square, piece);
                self.looked += 1;
                let known = self.end(&next);
                sum -= f32::from(left) * known.unwrap_or_else(|| worth(self.net, self.shape, &next, &self.net.turned(sums, p, square, piece)));
            }
        }
        LATER * sum / p.hidden.count_ones() as f32
    }

    fn end(&self, p: &Position) -> Option<f32> {
        let (tables, most) = self.tables?;
        if p.hidden != 0 || p.turn == NOBODY || p.strength(0) + p.strength(1) > most || p.quiet >= LIMIT {
            return None;
        }
        // The tables know no draw after `LIMIT` quiet turns. If a win takes longer than that, it may still work out, for a capture begins anew.
        let sure = |n: u8| if n + p.quiet <= LIMIT { LATER.powi(n.into()) } else { 0.5 * LATER.powi(n.into()) };
        Some(match tables.end(p) {
            End::Win(n) => sure(n),
            End::Loss(n) => -sure(n),
            End::Draw => 0.0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Dice, look};

    /// The same without leaving anything out, straight from the description
    fn plain(s: &Search, p: &Position, depth: i32) -> f32 {
        if let Some(end) = s.end(p) {
            return end;
        }
        let sums = s.net.sums(p);
        if depth <= 0 || p.quiet >= LIMIT || p.moves(s.shape).is_empty() {
            return worth(s.net, s.shape, p, &sums);
        }
        let mean = |square: u8, depth: i32| {
            let mut sum = 0.0;
            for piece in (0..PIECES as u8).filter(|q| p.left[usize::from(*q)] > 0) {
                let mut next = *p;
                next.turn_over(square, piece);
                sum -= LATER * f32::from(p.left[usize::from(piece)]) * plain(s, &next, depth);
            }
            sum / p.hidden.count_ones() as f32
        };
        let mut best = f32::NEG_INFINITY;
        let mut flips = Vec::new();
        for m in p.moves(s.shape) {
            if m.is_flip() {
                flips.push((m.from, mean(m.from, 0)));
            } else {
                let mut next = *p;
                next.go(m);
                best = best.max(-LATER * plain(s, &next, depth - 1));
            }
        }
        flips.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (i, (square, value)) in flips.iter().enumerate() {
            best = best.max(if i < FLIPS { mean(*square, depth - 2) } else { *value });
        }
        best
    }

    #[test]
    fn leaving_out_changes_nothing() {
        let shape = Shape::new(3, 4);
        let mut net = Net::random(12, 4);
        net.parts()[0].iter_mut().for_each(|n| *n *= 6.0);
        let mut left = [0; PIECES];
        [0, 1, 1, 3, 6, 7, 7, 8, 11, 13].into_iter().for_each(|p: usize| left[p] += 1);
        let mut dice = Dice::new(2);
        let mut seen = 0;
        for _ in 0..12 {
            let mut p = Position::new(left);
            for turn in 0..40 {
                let moves = p.moves(&shape);
                if moves.is_empty() {
                    break;
                }
                if turn % 4 == 3 {
                    let mut s = Search::new(&net, &shape, None);
                    for depth in 1..=4 {
                        // The same search again and again, so that it can also use what it remembers
                        let (a, b) = (s.stand(&p, depth), plain(&s, &p, depth));
                        assert!((a - b).abs() < 1e-4, "{a} {b} at depth {depth}: {p:?}");
                    }
                    // With only one move, it does not look any deeper.
                    let depth = if moves.len() == 1 { 1 } else { 3 };
                    let found = s.think(&p, u64::MAX, 3);
                    let best = moves.iter().map(|m| Search::new(&net, &shape, None).worth(&p, *m, depth)).fold(f32::MIN, f32::max);
                    assert!((found.worth - best).abs() < 1e-4 && (s.worth(&p, found.best, depth) - best).abs() < 1e-4);
                    seen += 1;
                }
                let m = moves[dice.below(moves.len())];
                if m.is_flip() {
                    let piece = look::draw(&p, &mut dice);
                    p.turn_over(m.from, piece);
                } else {
                    p.go(m);
                }
            }
        }
        assert!(seen > 80, "{seen}");
    }

    #[test]
    fn endgames_and_the_clock() {
        let shape = Shape::new(3, 3);
        let mut net = Net::random(9, 4);
        net.parts()[0].iter_mut().for_each(|n| *n *= 6.0);
        let tables = Tables::new(shape.clone());
        let start = Position::new(std::array::from_fn(|p| [1, 5, 6, 7, 8, 13].contains(&p).into()));
        let mut dice = Dice::new(3);
        let mut solved = 0;
        for i in 0..3000 {
            let mut p = crate::school::strange(&start, &shape, &mut dice);
            // Half of them with few turns left, or none
            p.quiet = if i % 2 == 0 { 0 } else { LIMIT - 6 + dice.below(7) as u8 };
            for few in [None, Some((&tables, 3))] {
                let mut s = Search::new(&net, &shape, few);
                for depth in 1..=3 {
                    let (a, b) = (s.stand(&p, depth), plain(&s, &p, depth));
                    assert!((a - b).abs() < 1e-4, "{a} {b} at depth {depth}: {p:?}");
                }
            }
            // The plain sum asks the search how an endgame ends. The tables themselves say who wins.
            if p.hidden == 0 && p.quiet == 0 && p.strength(0) + p.strength(1) <= 3 {
                let value = Search::new(&net, &shape, Some((&tables, 3))).stand(&p, 1);
                match tables.end(&p) {
                    End::Win(_) => assert!(value > 0.4, "{value}: {p:?}"),
                    End::Loss(_) => assert!(value < -0.4, "{value}: {p:?}"),
                    End::Draw => assert_eq!(value, 0.0, "{p:?}"),
                }
                solved += 1;
            }
        }
        assert!(solved > 100, "{solved}");
    }

    #[test]
    fn who_is_stuck_after_the_last_turn_has_lost() {
        // On the last quiet turn a red cannon shuts in the black soldier in the corner.
        let shape = Shape::new(3, 3);
        let (net, tables) = (Net::random(9, 4), Tables::new(shape.clone()));
        let mut board = [EMPTY; 32];
        (board[0], board[1], board[6]) = (7, 1, 1);
        let mut p = Position::set_up(board, [0; PIECES], 0);
        p.quiet = LIMIT - 1;
        for depth in 1..=4 {
            for few in [None, Some((&tables, 3))] {
                assert_eq!(Search::new(&net, &shape, few).worth(&p, Move { from: 6, to: 3 }, depth), LATER, "at depth {depth}");
            }
        }
    }
}
