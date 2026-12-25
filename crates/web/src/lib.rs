//! Plays Banqi for a web page. Each question is a list of numbers, and so is each answer.
//!
//! A position is 48 numbers: what is on each of 32 squares, how many of each of the 14 pieces are face down, whose turn it is, and for how many
//! turns nothing has been captured or turned over.

use banqi::{Move, NOBODY, PIECES, Position, Shape};
use exact::endgame::{End, Tables};
use exact::small::{Solver, factorial};
use mind::net::Net;
use mind::search::Search;

const POSITION: usize = 32 + PIECES + 2;
/// In its thoughts the engine uses the solved endgames with so many pieces, and with one more if the position that it is asked about has so many.
const FEW: u32 = 3;

/// What lasts from one question to the next
pub struct Desk {
    shape: Shape,
    net: Option<Net>,
    tables: Tables,
    solver: Solver,
}

impl Default for Desk {
    fn default() -> Desk {
        Desk::new(Shape::new(4, 8))
    }
}

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "page")]
unsafe extern "C" {
    safe fn progress(positions: f64);
}

/// Tells the page how many positions of a small board have been solved.
fn report(positions: u64) {
    #[cfg(target_arch = "wasm32")]
    progress(positions as f64);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = positions;
}

fn position(numbers: &[f64]) -> Position {
    let board = std::array::from_fn(|i| numbers[i] as u8);
    let mut p = Position::set_up(board, std::array::from_fn(|i| numbers[32 + i] as u8), numbers[32 + PIECES] as u8);
    p.quiet = numbers[33 + PIECES] as u8;
    p
}

fn numbers(p: &Position) -> Vec<f64> {
    p.board.iter().chain(&p.left).chain([&p.turn, &p.quiet]).map(|n| f64::from(*n)).collect()
}

fn a_move(numbers: &[f64]) -> Move {
    Move { from: numbers[0] as u8, to: numbers[1] as u8 }
}

impl Desk {
    fn new(shape: Shape) -> Desk {
        let mut solver = Solver::new(shape.clone(), 1);
        solver.report = report;
        Desk { net: None, tables: Tables::new(shape.clone()), solver, shape }
    }

    /// Begins with another board: rows, columns, and then the bytes of a network, or none
    fn open(&mut self, ask: &[f64]) -> Vec<f64> {
        *self = Desk::new(Shape::new(ask[0] as u8, ask[1] as u8));
        let bytes: Vec<u8> = ask[2..].iter().map(|n| *n as u8).collect();
        self.net = Net::read(&bytes).ok();
        vec![f64::from(u8::from(self.net.is_some()))]
    }

    /// Everything that can be done: from and to of each move
    fn moves(&self, ask: &[f64]) -> Vec<f64> {
        position(ask).moves(&self.shape).iter().flat_map(|m| [f64::from(m.from), f64::from(m.to)]).collect()
    }

    /// The position after a move: position, from, to, and which piece turns up if it is a flip
    fn go(ask: &[f64]) -> Vec<f64> {
        let (mut p, rest) = (position(ask), &ask[POSITION..]);
        let m = a_move(rest);
        if m.is_flip() {
            p.turn_over(m.from, rest[2] as u8)
        } else {
            p.go(m)
        }
        numbers(&p)
    }

    fn search(&mut self, p: &Position) -> Option<Search<'_>> {
        let pieces = p.strength(0) + p.strength(1);
        // It does not matter what is face down: a flip and the position after it have to be judged in the same way.
        let few = if pieces == FEW + 1 { pieces } else { FEW };
        Some(Search::new(self.net.as_ref()?, &self.shape, Some((&self.tables, few))))
    }

    /// Looks for the best move: position, how many positions to look at. Returns from, to, what it is worth, and how deep the search was.
    fn think(&mut self, ask: &[f64]) -> Vec<f64> {
        let p = position(ask);
        let most = ask[POSITION] as u64;
        // Before the first flip, all squares are nearly the same, and a deep look would take long.
        let depth = if p.turn == NOBODY { 1 } else { 60 };
        let Some(mut search) = self.search(&p) else { return vec![] };
        let found = search.think(&p, most, depth);
        vec![f64::from(found.best.from), f64::from(found.best.to), f64::from(found.worth), f64::from(found.depth), search.looked as f64]
    }

    /// What a move is worth at a depth: position, from, to, depth
    fn worth(&mut self, ask: &[f64]) -> Vec<f64> {
        let (p, rest) = (position(ask), &ask[POSITION..]);
        let Some(mut search) = self.search(&p) else { return vec![] };
        vec![f64::from(search.worth(&p, a_move(rest), rest[2] as i32))]
    }

    /// What a position is worth at a depth: position, depth
    fn stand(&mut self, ask: &[f64]) -> Vec<f64> {
        let p = position(ask);
        let Some(mut search) = self.search(&p) else { return vec![] };
        vec![f64::from(search.stand(&p, ask[POSITION] as i32))]
    }

    /// What every move is really worth, on a small board: the number by which all have to be divided, from and to of the move that a perfect player
    /// takes, and then from, to and worth of each
    fn truth(&mut self, ask: &[f64]) -> Vec<f64> {
        let p = position(ask);
        let whole = f64::from(factorial(p.hidden.count_ones()));
        if p.stuck(&self.shape) {
            return vec![whole];
        }
        let (moves, best) = self.solver.moves(&p);
        let mut answer = vec![whole, best.from.into(), best.to.into()];
        moves.iter().for_each(|(m, value)| answer.extend([m.from.into(), m.to.into(), f64::from(*value)]));
        answer
    }

    /// How an endgame ends if nobody makes a mistake: 1, 0 or -1 for the one whose turn it is, and after how many turns. Nothing if it is not solved.
    fn end(&self, ask: &[f64]) -> Vec<f64> {
        let p = position(ask);
        if p.hidden != 0 || p.strength(0) + p.strength(1) > FEW + 1 {
            return vec![];
        }
        match self.tables.end(&p) {
            End::Win(n) => vec![1.0, n.into()],
            End::Loss(n) => vec![-1.0, n.into()],
            End::Draw => vec![0.0, 0.0],
        }
    }

    pub fn answer(&mut self, what: u32, ask: &[f64]) -> Vec<f64> {
        match what {
            0 => self.open(ask),
            1 => self.moves(ask),
            2 => Desk::go(ask),
            3 => self.think(ask),
            4 => self.worth(ask),
            5 => self.stand(ask),
            6 => self.truth(ask),
            7 => self.end(ask),
            _ => vec![],
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod page {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static DESK: RefCell<(Desk, Vec<f64>, Vec<f64>)> = RefCell::default();
    }

    /// Where the page may write a question of so many numbers
    #[unsafe(no_mangle)]
    extern "C" fn room(length: usize) -> *mut f64 {
        DESK.with_borrow_mut(|(_, ask, _)| {
            ask.clear();
            ask.resize(length, 0.0);
            ask.as_mut_ptr()
        })
    }

    /// Answers the question that was written there. Returns how many numbers the answer has.
    #[unsafe(no_mangle)]
    extern "C" fn ask(what: u32) -> usize {
        DESK.with_borrow_mut(|(desk, ask, answer)| {
            *answer = desk.answer(what, ask);
            answer.len()
        })
    }

    #[unsafe(no_mangle)]
    extern "C" fn answer() -> *const f64 {
        DESK.with_borrow(|(_, _, answer)| answer.as_ptr())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(mut p: Vec<f64>, more: &[f64]) -> Vec<f64> {
        p.extend(more);
        p
    }

    /// A game on the small board with exact values: what the result is worth at first, plus all luck, minus all mistakes, is the result.
    #[test]
    fn luck_and_mistakes_add_up() {
        let mut desk = Desk::default();
        desk.answer(0, &[2.0, 3.0]);
        let mut left = [0; PIECES];
        [0, 1, 6, 7, 8, 13].into_iter().for_each(|p: usize| left[p] = 1);
        for seed in 0..200 {
            let mut dice = mind::Dice::new(seed);
            let mut p = numbers(&Position::new(left));
            // From the side of whoever begins; times 6! so that every number is whole
            let (mut sum, mut mover, mut first) = (0.0, 1.0, None);
            let result = loop {
                let truth = desk.answer(6, &p);
                let (whole, moves) = (truth[0], truth[3.min(truth.len())..].as_chunks::<3>().0);
                if moves.is_empty() {
                    break -720.0 * mover;
                }
                if p[47] >= 30.0 {
                    // Nobody has won so far, and what is left is what it is worth now.
                    let best = moves.iter().map(|m| m[2]).fold(f64::MIN, f64::max);
                    break best * 720.0 / whole * mover;
                }
                let best = moves.iter().map(|m| m[2]).fold(f64::MIN, f64::max) * 720.0 / whole;
                first.get_or_insert(best);
                let m = moves[dice.below(moves.len())];
                let worth = m[2] * 720.0 / whole;
                sum -= mover * (best - worth);
                let mut piece = 0.0;
                if m[0] == m[1] {
                    piece = f64::from(mind::look::draw(&position(&p), &mut dice));
                }
                p = desk.answer(2, &with(p, &[m[0], m[1], piece]));
                let truth = desk.answer(6, &p);
                let after = truth[3.min(truth.len())..].as_chunks::<3>().0.iter().map(|m| m[2]).fold(f64::MIN, f64::max);
                let after = if after == f64::MIN { 720.0 } else { -after * 720.0 / truth[0] };
                if m[0] == m[1] {
                    sum += mover * (after - worth);
                } else {
                    assert_eq!(after, worth, "a step or a capture has no luck in it");
                }
                mover = -mover;
            };
            assert_eq!(first.unwrap_or(0.0) + sum, result, "game {seed}");
        }
    }

    #[test]
    fn plays_the_big_board() {
        let mut desk = Desk::default();
        let bytes: Vec<f64> = Net::random(32, 1).write().iter().map(|b| f64::from(*b)).collect();
        assert_eq!(desk.answer(0, &with(vec![4.0, 8.0], &bytes)), [1.0]);
        let mut dice = mind::Dice::new(4);
        let mut p = numbers(&Position::full());
        for _ in 0..30 {
            let moves = desk.answer(1, &p);
            let found = desk.answer(3, &with(p.clone(), &[2000.0]));
            assert!(moves.as_chunks::<2>().0.contains(&[found[0], found[1]]) && found[2].abs() <= 1.0 && found[3] >= 1.0);
            let again = desk.answer(4, &with(p.clone(), &[found[0], found[1], found[3]]));
            assert!((again[0] - found[2]).abs() < 1e-4);
            let piece = if found[0] == found[1] { f64::from(mind::look::draw(&position(&p), &mut dice)) } else { 0.0 };
            p = desk.answer(2, &with(p, &[found[0], found[1], piece]));
        }
    }

    #[test]
    fn knows_endgames() {
        let mut desk = Desk::default();
        // Red's general and black's in two corners of the big board: whose turn it is decides everything.
        let mut p = vec![14.0; 32];
        (p[0], p[31]) = (6.0, 13.0);
        p.extend([0.0; 16]);
        let red = desk.answer(7, &p);
        p[46] = 1.0;
        assert_eq!(red, desk.answer(7, &p), "both sides are the same, turned around");
        assert_eq!(red[0].abs(), 1.0);
    }
}
