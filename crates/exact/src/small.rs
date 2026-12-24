//! Solves a whole game with chance on a small board.
//!
//! Turning a piece over and capturing can never be taken back; steps can. So the game falls apart into *parts*: all positions with the same
//! squares face down and the same pieces, face up and face down. Within a part there are only steps. Whatever leaves it leads to a part with
//! fewer pieces or fewer of them face down, which has been solved before.
//!
//! **Values are whole numbers.** 1 is a certain win for the one whose turn it is, −1 a certain loss, and a game that never ends is worth 0. The
//! value of a position with h pieces face down is a multiple of 1/h!, because a flip is a fair draw from the h of them. So h! times the value is
//! kept, and nothing is ever rounded.
//!
//! **Within a part** both can go on for ever, so nobody can work from the end. What is known is what each way out is worth. The best way out of
//! all: whoever has it cannot do better, for a better value would have to come from another way out. So that position is solved, and with it
//! something is known of all positions that lead there. Then comes the second-best, and so on. What is left at the end never leaves the part.
//!
//! **To know what a position is worth is not enough to get it.** Whoever is winning could step to and fro for ever, always in positions that are
//! won. So it is also kept after how many steps, at most, the game leaves the part, and the best player always takes a way that gets shorter.

use crate::rank::Ranking;
use banqi::{EMPTY, Move, PIECES, Position, Set, Shape};
use std::cmp::Reverse;
use std::collections::binary_heap::PeekMut;
use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::sync::{Arc, Mutex};

/// Of all positions with the same squares face down and the same pieces
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Part {
    hidden: Set,
    left: [u8; PIECES],
    up: [u8; PIECES],
}

/// The values of all positions of a part: twice the number of the position, plus the colour whose turn it is
struct Solution {
    ranking: Ranking,
    values: Vec<i32>,
    /// After so many steps a capture or a flip brings about that value.
    soon: Vec<u8>,
}

/// A mirror image, as tables: what each byte of a set turns into
struct Way([[Set; 256]; 4]);

impl Way {
    fn new(to: &[u8]) -> Way {
        let bit = |s: usize| to.get(s).map_or(0, |t| 1 << t);
        Way(std::array::from_fn(|byte| std::array::from_fn(|set| (0..8).filter(|i| set >> i & 1 == 1).fold(0, |a: Set, i| a | bit(8 * byte + i)))))
    }

    #[inline]
    fn of(&self, set: Set) -> Set {
        self.0.iter().zip(set.to_le_bytes()).fold(0, |a, (table, byte)| a | table[usize::from(byte)])
    }
}

/// How to look up positions of a part. Of all mirrored parts, also with the colours swapped, only one is solved.
#[derive(Clone)]
struct View {
    solution: Arc<Solution>,
    way: usize,
    swap: bool,
}

impl View {
    #[inline]
    fn value(&self, ways: &[Way], pieces: &[Set; PIECES], turn: u8) -> i32 {
        self.solution.values[self.at(ways, pieces, turn)]
    }

    #[inline]
    fn at(&self, ways: &[Way], pieces: &[Set; PIECES], turn: u8) -> usize {
        let shift = if self.swap { 7 } else { 0 };
        let rank = self.solution.ranking.rank(|i| ways[self.way].of(pieces[(i + shift) % PIECES]));
        2 * rank as usize + usize::from(turn ^ u8::from(self.swap))
    }
}

pub struct Solver {
    pub shape: Shape,
    ways: Vec<Way>,
    solved: HashMap<Part, Arc<Solution>>,
    threads: usize,
    pub positions: u64,
    /// Hears how many positions have been solved, after every part.
    pub report: fn(u64),
}

fn swapped<T: Copy>(pieces: &[T; PIECES]) -> [T; PIECES] {
    std::array::from_fn(|i| pieces[(i + 7) % PIECES])
}

pub fn factorial(n: u32) -> i32 {
    (1..=n as i32).product()
}

const OPEN: i32 = i32::MIN;

impl Solver {
    pub fn new(shape: Shape, threads: usize) -> Solver {
        let ways = shape.symmetries().iter().map(|way| Way::new(way)).collect();
        Solver { shape, ways, solved: HashMap::new(), threads, positions: 0, report: |_| {} }
    }

    pub fn parts(&self) -> usize {
        self.solved.len()
    }

    /// Solves a part, and all that it leads to, if that has not been done.
    fn view(&mut self, part: &Part) -> View {
        let image = |i: usize| {
            let hidden = self.ways[i / 2].of(part.hidden);
            let same = if i.is_multiple_of(2) { Part { hidden, ..*part } } else { Part { hidden, left: swapped(&part.left), up: swapped(&part.up) } };
            (same, i / 2, i % 2 == 1)
        };
        let (part, way, swap) = (0..2 * self.ways.len()).map(image).min().expect("a board has a symmetry");
        let solution = match self.solved.get(&part) {
            Some(s) => s.clone(),
            None => {
                let s = Arc::new(self.solve(&part));
                self.positions += s.values.len() as u64;
                (self.report)(self.positions);
                self.solved.insert(part, s.clone());
                s
            }
        };
        View { solution, way, swap }
    }

    /// The value of a position for the one whose turn it is, times h!
    pub fn value(&mut self, p: &Position) -> i32 {
        self.look(p).0
    }

    /// The value, and after how many steps, at most, a capture or a flip brings it about
    pub fn look(&mut self, p: &Position) -> (i32, u8) {
        let view = self.view(&Part { hidden: p.hidden, left: p.left, up: p.pieces.map(|s| s.count_ones() as u8) });
        let at = view.at(&self.ways, &p.pieces, p.turn);
        (view.solution.values[at], view.solution.soon[at])
    }

    /// All moves and what they are worth, times h!, and the one that a perfect player takes. There must be a move.
    pub fn moves(&mut self, p: &Position) -> (Vec<(Move, i32)>, Move) {
        let mut found = Vec::new();
        for m in p.moves(&self.shape) {
            let (value, soon) = if m.is_flip() {
                (self.flip(p, m.from), 0)
            } else {
                let mut next = *p;
                next.go(m);
                let (value, soon) = self.look(&next);
                (-value, if p.board[usize::from(m.to)] == EMPTY { soon + 1 } else { 0 })
            };
            found.push((m, value, soon));
        }
        // Whoever is winning takes the shortest way, and whoever is losing the longest.
        let (best, ..) = found
            .iter()
            .max_by_key(|(_, value, soon)| (*value, if *value > 0 { -i32::from(*soon) } else { i32::from(*soon) }))
            .expect("there is a move");
        (found.iter().map(|(m, value, _)| (*m, *value)).collect(), *best)
    }

    /// What turning over a piece is worth on average, for the one who does it, times h!
    pub fn flip(&mut self, p: &Position, square: u8) -> i32 {
        let mut sum = 0;
        for piece in 0..PIECES as u8 {
            let left = i32::from(p.left[usize::from(piece)]);
            if left > 0 {
                let mut next = *p;
                next.turn_over(square, piece);
                // Before the first flip, the one who turns a piece over gets its colour, and the other one is next, as ever.
                sum -= left * self.value(&next);
            }
        }
        sum
    }

    fn solve(&mut self, part: &Part) -> Solution {
        // Where a flip leads to, by square and piece, and a capture, by the piece that is captured
        let mut flips = Vec::new();
        let mut captures = [const { None }; PIECES];
        for piece in 0..PIECES {
            if part.left[piece] > 0 {
                let mut next = *part;
                next.left[piece] -= 1;
                next.up[piece] += 1;
                banqi::each(part.hidden, |square| {
                    let view = self.view(&Part { hidden: part.hidden & !(1 << square), ..next });
                    flips.push((square, piece, i32::from(part.left[piece]), view));
                });
            }
            if part.up[piece] > 0 {
                let mut next = *part;
                next.up[piece] -= 1;
                captures[piece] = Some(self.view(&next));
            }
        }
        flips.sort_unstable_by_key(|(square, piece, ..)| (*square, *piece));

        let down = part.hidden.count_ones();
        let ranking = Ranking::new(self.shape.all & !part.hidden, &part.up);
        let count = 2 * ranking.count() as usize;
        // The best that is known so far, and how many steps lead to positions that are not solved
        let mut best = vec![OPEN; count];
        let mut steps = vec![0_u8; count];
        let (shape, ways) = (&self.shape, &self.ways);
        let look = |first: usize, best: &mut [i32], steps: &mut [u8]| {
            for (i, (best, steps)) in best.iter_mut().zip(steps).enumerate() {
                let at = first + i;
                let p = ranking.position(at as u64 / 2, part.hidden, &part.left, (at % 2) as u8);
                for group in flips.chunk_by(|a, b| a.0 == b.0) {
                    let sum = group.iter().map(|(square, piece, left, view)| {
                        let mut pieces = p.pieces;
                        pieces[*piece] |= 1 << square;
                        left * -view.value(ways, &pieces, 1 - p.turn)
                    });
                    *best = (*best).max(sum.sum());
                }
                p.captures(shape, |m| {
                    let mut next = p;
                    next.go(m);
                    let view = captures[usize::from(p.board[usize::from(m.to)])].as_ref().expect("the piece is there");
                    *best = (*best).max(-view.value(ways, &next.pieces, next.turn));
                });
                p.steps(shape, |_| *steps += 1);
                if *best == OPEN && *steps == 0 {
                    *best = -factorial(down); // stuck, and lost
                }
            }
        };
        let size = if count < 50_000 || self.threads < 2 { count } else { count.div_ceil(4 * self.threads) };
        let jobs = Mutex::new(best.chunks_mut(size).zip(steps.chunks_mut(size)).enumerate());
        let work = || {
            while let Some((i, (best, steps))) = { jobs.lock().expect("nobody fails").next() } {
                look(i * size, best, steps);
            }
        };
        if size == count {
            work();
        } else {
            std::thread::scope(|s| (0..self.threads).for_each(|_| _ = s.spawn(work)));
        }
        let (values, soon) = self.spread(part, &ranking, best, steps);
        Solution { ranking, values, soon }
    }

    /// From the ways out to all positions of a part
    fn spread(&self, part: &Part, ranking: &Ranking, mut best: Vec<i32>, mut steps: Vec<u8>) -> (Vec<i32>, Vec<u8>) {
        let mut values = vec![OPEN; best.len()];
        let mut after = vec![0; best.len()];
        // The ways out: how good or bad, which position, and whether it is good for the one whose turn it is; the greatest at the end
        let ready = |(at, (best, steps)): (usize, (&i32, &u8))| {
            (*best > 0 || *best < 0 && *best != OPEN && *steps == 0).then_some((best.abs(), at as u32, *best > 0))
        };
        let mut out: Vec<(i32, u32, bool)> = best.iter().zip(&steps).enumerate().filter_map(ready).collect();
        out.sort_unstable();
        // What follows from a solved position is worth as much or less. As much: it waits here, after those that need fewer steps.
        let mut same: VecDeque<(usize, u8, bool)> = VecDeque::new();
        let mut less: BinaryHeap<(i32, Reverse<u8>, usize, bool)> = BinaryHeap::new();
        let mut now = i32::MAX;
        loop {
            // Of those with the greatest value, the ones that need the fewest steps
            let first = |size: i32| size == now;
            let (at, soon, good) = if let Some((_, at, good)) = out.pop_if(|(size, ..)| first(*size)) {
                (at as usize, 0, good)
            } else if let Some(top) = less.peek_mut().filter(|top| first(top.0) && same.front().is_none_or(|s| top.1.0 <= s.1)) {
                let (_, Reverse(soon), at, good) = PeekMut::pop(top);
                (at, soon, good)
            } else if let Some(next) = same.pop_front() {
                next
            } else {
                match out.last().map(|o| o.0).max(less.peek().map(|l| l.0)) {
                    Some(size) => now = size,
                    None => break,
                }
                continue;
            };
            let size = now;
            if values[at] != OPEN {
                continue;
            }
            let value = if good { size } else { -size };
            values[at] = value;
            after[at] = soon;
            let next = soon.checked_add(1).expect("no way is that long");
            // Who has just moved? Steps go both ways, so the positions before this one are those that the other colour can step back to.
            let p = ranking.position(at as u64 / 2, part.hidden, &part.left, 1 - (at % 2) as u8);
            p.steps(&self.shape, |m| {
                let mover = usize::from(p.board[usize::from(m.from)]);
                debug_assert_eq!(p.board[usize::from(m.to)], EMPTY);
                let before = ranking.rank(|i| if i == mover { p.pieces[i] ^ (1 << m.from | 1 << m.to) } else { p.pieces[i] });
                let from = 2 * before as usize + usize::from(p.turn);
                steps[from] -= 1;
                if values[from] != OPEN {
                    return;
                }
                best[from] = best[from].max(-value);
                if best[from] > 0 && best[from] == -value {
                    same.push_back((from, next, true));
                } else if best[from] < 0 && steps[from] == 0 {
                    if -best[from] == size {
                        same.push_back((from, next, false));
                    } else {
                        less.push((-best[from], Reverse(next), from, false));
                    }
                }
            });
        }
        values.iter_mut().filter(|v| **v == OPEN).for_each(|v| *v = 0);
        (values, after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use banqi::{HIDDEN, Kind, piece};

    fn count(pieces: &[u8]) -> [u8; PIECES] {
        std::array::from_fn(|p| pieces.iter().filter(|q| usize::from(**q) == p).count() as u8)
    }

    #[test]
    fn two_soldiers_and_two_squares() {
        // Whoever turns over the first soldier has its colour. The other one turns over the second one, and then the first one captures it.
        let mut solver = Solver::new(Shape::new(1, 2), 1);
        let p = Position::new(count(&[0, 7]));
        assert_eq!(solver.flip(&p, 0), 2);
    }

    /// The perfect player wins what is won, against somebody who does anything, and never takes longer than it should.
    #[test]
    fn what_is_won_gets_won() {
        let shape = Shape::new(2, 4);
        let mut solver = Solver::new(shape.clone(), 2);
        let mut dice = 1_u64;
        let mut below = |n: usize| {
            dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (dice >> 33) as usize % n
        };
        let (mut won, mut longest) = (0, 0);
        for _ in 0..400 {
            let mut p = Position::new(count(&[0, 1, 6, 7, 8, 13]));
            let mut winner = None;
            loop {
                let moves = p.moves(&shape);
                if moves.is_empty() {
                    if let Some(winner) = winner {
                        assert_eq!(p.turn, 1 - winner);
                        won += 1;
                    }
                    break;
                }
                let whole = factorial(p.hidden.count_ones());
                let (value, soon) = if p.turn < 2 { solver.look(&p) } else { (0, 0) };
                if winner.is_none() && value == whole {
                    winner = Some(p.turn);
                }
                let m = if winner == Some(p.turn) {
                    assert_eq!(value, whole);
                    longest = longest.max(soon);
                    solver.moves(&p).1
                } else {
                    moves[below(moves.len())]
                };
                if m.is_flip() {
                    let bag: Vec<u8> = (0..14).flat_map(|q| vec![q; p.left[usize::from(q)].into()]).collect();
                    p.turn_over(m.from, bag[below(bag.len())]);
                } else {
                    p.go(m);
                }
                assert!(p.quiet < 100, "nobody gets anywhere");
                if winner.is_some_and(|w| w != p.turn) && p.quiet > 0 {
                    assert!(solver.look(&p).1 < soon.max(1), "the way gets shorter");
                }
            }
        }
        assert!(won > 200 && longest > 3, "{won} {longest}");
    }

    #[test]
    fn a_general_runs_from_a_soldier() {
        // On a board of 2 by 2 with one empty corner next to it, a lone general is never caught by one soldier.
        let (general, soldier) = (piece(0, Kind::General), piece(1, Kind::Soldier));
        let mut board = [EMPTY; 32];
        (board[0], board[3]) = (general, soldier);
        let mut solver = Solver::new(Shape::new(2, 2), 1);
        // To step next to it is a mistake for the general, and there is nothing else to do.
        assert_eq!(solver.value(&Position::set_up(board, [0; PIECES], 0)), -1);
        // The soldier may step next to the general, which must step away, so nobody wins.
        assert_eq!(solver.value(&Position::set_up(board, [0; PIECES], 1)), 0);
    }

    #[test]
    fn the_last_hidden_piece_is_known() {
        // A soldier next to a face-down general of the other colour: whose turn it is turns it over, and the other one decides.
        let mut board = [EMPTY; 32];
        (board[0], board[1]) = (piece(0, Kind::Soldier), HIDDEN);
        let mut solver = Solver::new(Shape::new(1, 2), 1);
        let left = count(&[piece(1, Kind::General)]);
        assert_eq!(solver.value(&Position::set_up(board, left, 0)), 1, "red turns over a general, which cannot capture a soldier and is stuck");
        assert_eq!(solver.value(&Position::set_up(board, left, 1)), -1, "black turns over its general, and the soldier captures it");
    }
}
