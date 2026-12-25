//! Endgames: few pieces, all face up, and no more chance. Every position is won, lost or drawn, and in how many turns is known too.
//!
//! **Many endgames are the same.** What matters is who can capture whom, and who is a cannon. A general and an advisor against a horse are the
//! same as two elephants against a soldier. So of all sets of pieces with the same relations, one is solved, and the others are read from it.
//!
//! **From the end to the beginning.** Who cannot move has lost: that is a loss in 0 turns. Whoever can move to a loss in n turns wins in n + 1;
//! who can only move to wins loses, one turn after the longest of them. What is left can go on for ever, and is a draw.

use crate::rank::Ranking;
use banqi::{ARMY, EMPTY, Kind, PIECES, Position, Set, Shape, beats, kind};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// How a position ends if nobody makes a mistake
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum End {
    /// The one whose turn it is loses, after so many turns of both. Always an even number.
    Loss(u8),
    Draw,
    /// Always an odd number
    Win(u8),
}

/// Kept in a byte: 0 is a draw, and n + 1 is the end after n turns.
fn end(byte: u8) -> End {
    match byte {
        0 => End::Draw,
        n if n % 2 == 1 => End::Loss(n - 1),
        n => End::Win(n - 1),
    }
}

/// Which pieces there are, of both colours
pub type Pieces = [u8; PIECES];

/// Who can capture whom, in the smallest of all orders of the pieces: how many there are on both sides, and a bit for each relation
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Class {
    sides: [u8; 2],
    relations: u64,
}

/// A class, and which piece of a set is at each place of its order. `swap`: black is the first side.
struct Order {
    class: Class,
    places: Vec<u8>,
    swap: bool,
}

fn orders(mut pieces: Vec<u8>) -> Vec<Vec<u8>> {
    // All different orders of a list, each one after the one before
    pieces.sort_unstable();
    let mut all = vec![pieces.clone()];
    while let Some(i) = (1..pieces.len()).rev().find(|i| pieces[i - 1] < pieces[*i]) {
        let j = (i..pieces.len()).rev().find(|j| pieces[*j] > pieces[i - 1]).expect("the one at i is greater");
        pieces.swap(i - 1, j);
        pieces[i..].reverse();
        all.push(pieces.clone());
    }
    all
}

impl Order {
    fn of(pieces: &Pieces) -> Order {
        let side = |c: usize| orders((0..7).flat_map(|k| vec![(c * 7 + k) as u8; pieces[c * 7 + k].into()]).collect());
        let sides = [side(0), side(1)];
        let mut best: Option<Order> = None;
        for swap in [false, true] {
            let (first, second) = if swap { (&sides[1], &sides[0]) } else { (&sides[0], &sides[1]) };
            for a in first {
                for b in second {
                    let mut relations = 0;
                    let mut bit = |yes: bool| relations = relations << 1 | u64::from(yes);
                    a.iter().chain(b).for_each(|p| bit(kind(*p) == Kind::Cannon));
                    for (p, q) in a.iter().flat_map(|p| b.iter().map(move |q| (kind(*p), kind(*q)))) {
                        bit(beats(p, q));
                        bit(beats(q, p));
                    }
                    let class = Class { sides: [a.len() as u8, b.len() as u8], relations };
                    if best.as_ref().is_none_or(|o| class < o.class) {
                        best = Some(Order { class, places: a.iter().chain(b).copied().collect(), swap });
                    }
                }
            }
        }
        best.expect("there is an order")
    }
}

/// A class, solved for one of its sets of pieces
pub struct Table {
    pub pieces: Pieces,
    order: Order,
    ranking: Ranking,
    ends: Vec<u8>,
}

impl Table {
    pub fn positions(&self) -> usize {
        self.ends.len()
    }

    pub fn end(&self, at: usize) -> End {
        end(self.ends[at])
    }

    pub fn position(&self, at: usize) -> Position {
        self.ranking.position(at as u64 / 2, 0, &[0; PIECES], (at % 2) as u8)
    }
}

pub struct Tables {
    pub shape: Shape,
    solved: Mutex<HashMap<Class, Arc<Table>>>,
}

fn count(sets: &[Set; PIECES]) -> Pieces {
    sets.map(|s| s.count_ones() as u8)
}

/// How to look up positions with certain pieces in the table of their class
struct View {
    table: Arc<Table>,
    /// Which piece of the table each piece stands for
    to: [u8; PIECES],
    swap: bool,
}

impl View {
    fn byte(&self, sets: &[Set; PIECES], turn: u8) -> u8 {
        let mut pieces = [0; PIECES];
        for (set, to) in sets.iter().zip(self.to) {
            pieces[usize::from(to)] |= set;
        }
        self.table.ends[2 * self.table.ranking.rank(|i| pieces[i]) as usize + usize::from(turn ^ u8::from(self.swap))]
    }
}

impl Tables {
    pub fn new(shape: Shape) -> Tables {
        Tables { shape, solved: Mutex::default() }
    }

    fn view(&self, pieces: &Pieces) -> View {
        let order = Order::of(pieces);
        let known = self.solved.lock().expect("nobody fails").get(&order.class).cloned();
        let table = known.unwrap_or_else(|| {
            let table = Arc::new(self.solve(merged(pieces)));
            self.solved.lock().expect("nobody fails").entry(order.class).or_insert(table).clone()
        });
        // Pieces at the same place of the order have the same relations. In the table there is only one kind with these relations.
        let mut to = [0; PIECES];
        for (ours, theirs) in order.places.iter().zip(&table.order.places) {
            to[usize::from(*ours)] = *theirs;
        }
        let swap = order.swap != table.order.swap;
        View { table, to, swap }
    }

    /// How a position with all pieces face up ends
    pub fn end(&self, p: &Position) -> End {
        assert_eq!(p.hidden, 0, "in an endgame, everything is face up");
        end(self.view(&count(&p.pieces)).byte(&p.pieces, p.turn))
    }

    /// The table for some pieces, or for others that have the same relations
    pub fn table(&self, pieces: &Pieces) -> Arc<Table> {
        self.view(pieces).table
    }

    fn solve(&self, pieces: Pieces) -> Table {
        const NEVER: u8 = u8::MAX;
        let after: Vec<Option<View>> = (0..PIECES)
            .map(|i| {
                let mut rest = pieces;
                (pieces[i] > 0).then(|| {
                    rest[i] -= 1;
                    self.view(&rest)
                })
            })
            .collect();
        let ranking = Ranking::new(self.shape.all, &pieces);
        let count = 2 * ranking.count() as usize;
        let mut ends = vec![0; count];
        // The quickest win and the slowest loss that are known so far (`NEVER`: no win, or a draw is possible), and the steps that are not solved
        let (mut win, mut loss, mut steps) = (vec![NEVER; count], vec![0; count], vec![0_u8; count]);
        // Who is solved after how many turns
        let mut ready: Vec<Vec<u32>> = vec![Vec::new(); 256];
        for at in 0..count {
            let p = ranking.position(at as u64 / 2, 0, &[0; PIECES], (at % 2) as u8);
            p.captures(&self.shape, |m| {
                let view = after[usize::from(p.board[usize::from(m.to)])].as_ref().expect("the piece is there");
                let mut next = p;
                next.go(m);
                match end(view.byte(&next.pieces, next.turn)) {
                    End::Loss(n) => win[at] = win[at].min(n + 1),
                    End::Draw => loss[at] = NEVER,
                    End::Win(n) => loss[at] = loss[at].max(n + 1),
                }
            });
            p.steps(&self.shape, |_| steps[at] += 1);
            if win[at] != NEVER {
                ready[usize::from(win[at])].push(at as u32);
            } else if steps[at] == 0 && loss[at] != NEVER {
                ready[usize::from(loss[at])].push(at as u32);
            }
        }
        for n in 0..usize::from(NEVER) - 1 {
            for at in std::mem::take(&mut ready[n]) {
                let at = at as usize;
                if ends[at] != 0 {
                    continue;
                }
                ends[at] = n as u8 + 1;
                // Steps go both ways, so the positions before this one are those that the other colour can step back to.
                let p = ranking.position(at as u64 / 2, 0, &[0; PIECES], 1 - (at % 2) as u8);
                p.steps(&self.shape, |m| {
                    let mover = usize::from(p.board[usize::from(m.from)]);
                    debug_assert_eq!(p.board[usize::from(m.to)], EMPTY);
                    let rank = ranking.rank(|i| if i == mover { p.pieces[i] ^ (1 << m.from | 1 << m.to) } else { p.pieces[i] });
                    let before = 2 * rank as usize + usize::from(p.turn);
                    steps[before] -= 1;
                    if ends[before] != 0 {
                        return;
                    }
                    let next = n as u8 + 1;
                    if n % 2 == 0 {
                        if next < win[before] {
                            win[before] = next;
                            ready[usize::from(next)].push(before as u32);
                        }
                        return;
                    }
                    loss[before] = loss[before].max(next);
                    if steps[before] == 0 && loss[before] != NEVER && win[before] == NEVER {
                        ready[usize::from(loss[before])].push(before as u32);
                    }
                });
            }
        }
        assert!(ready.iter().all(Vec::is_empty), "an end is more than 253 turns away");
        Table { pieces, order: Order::of(&pieces), ranking, ends }
    }

    /// Solves all endgames with so many pieces that can come up with a full army on each side, on some threads. Returns one table for each class,
    /// and how many sets of pieces it stands for (a set and the same one with the colours swapped count once).
    pub fn all(&self, pieces: u8, threads: usize) -> Vec<(Arc<Table>, usize)> {
        let mut classes: HashMap<Class, (Pieces, usize)> = HashMap::new();
        for set in sets(pieces) {
            classes.entry(Order::of(&set).class).or_insert((set, 0)).1 += 1;
        }
        let mut classes: Vec<_> = classes.into_iter().collect();
        classes.sort_unstable();
        let next = Mutex::new(classes.iter());
        std::thread::scope(|s| {
            for _ in 0..threads.max(1) {
                s.spawn(|| {
                    while let Some((_, (set, _))) = { next.lock().expect("nobody fails").next() } {
                        self.view(set);
                    }
                });
            }
        });
        classes.iter().map(|(_, (set, count))| (self.table(set), *count)).collect()
    }
}

/// All sets of so many pieces with at least one of each colour. Of two that are the same with the colours swapped, only one is there.
pub fn sets(pieces: u8) -> Vec<Pieces> {
    let mut found = Vec::new();
    let mut set = [0; PIECES];
    fn fill(set: &mut Pieces, at: usize, left: u8, found: &mut Vec<Pieces>) {
        if at == PIECES {
            let (red, black) = set.split_at(7);
            if left == 0 && red >= black && black.iter().any(|n| *n > 0) {
                found.push(*set);
            }
            return;
        }
        for n in 0..=left.min(ARMY[at % 7]) {
            set[at] = n;
            fill(set, at + 1, left - n, found);
        }
        set[at] = 0;
    }
    fill(&mut set, 0, pieces, &mut found);
    found
}

/// The same relations with as few kinds as possible: all pieces of a side with the same relations become the first one of them.
fn merged(pieces: &Pieces) -> Pieces {
    let relations = |p: usize| {
        let enemy = if p < 7 { 7..14 } else { 0..7 };
        let me = kind(p as u8);
        let to: Vec<_> = enemy.filter(|q| pieces[*q] > 0).map(|q| (beats(me, kind(q as u8)), beats(kind(q as u8), me))).collect();
        (p < 7, me == Kind::Cannon, to)
    };
    let mut merged = [0; PIECES];
    for p in (0..PIECES).filter(|p| pieces[*p] > 0) {
        let first = (0..=p).find(|q| pieces[*q] > 0 && relations(*q) == relations(p)).expect("it is like itself");
        merged[first] += pieces[p];
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::small::Solver;
    use banqi::{KINDS, Piece, piece};

    fn all_positions(shape: &Shape, set: &Pieces, mut f: impl FnMut(&Position)) {
        let ranking = Ranking::new(shape.all, set);
        for at in 0..2 * ranking.count() {
            f(&ranking.position(at / 2, 0, &[0; PIECES], (at % 2) as u8));
        }
    }

    /// The solver for small boards knows who wins, but not when.
    #[test]
    fn both_solvers_agree() {
        let shape = Shape::new(2, 4);
        let tables = Tables::new(shape.clone());
        let mut solver = Solver::new(shape.clone(), 1);
        let mut seen = [0; 3];
        for (i, set) in (2..=4).flat_map(sets).enumerate().filter(|(i, _)| i % 11 == 3) {
            all_positions(&shape, &set, |p| {
                let end = tables.end(p);
                let value = match end {
                    End::Loss(_) => -1,
                    End::Draw => 0,
                    End::Win(_) => 1,
                };
                assert_eq!(solver.value(p), value, "{i}: {p:?}");
                seen[(value + 1) as usize] += 1;
            });
        }
        assert!(seen.iter().all(|n| *n > 10_000), "{seen:?}");
    }

    /// Whoever wins in n turns can move to a loss in n - 1, and nowhere quicker; whoever loses cannot make it longer.
    #[test]
    fn every_end_follows_from_the_next_ones() {
        let shape = Shape::new(3, 4);
        let tables = Tables::new(shape.clone());
        let mut longest = 0;
        for set in (2..=4).flat_map(sets).step_by(37) {
            all_positions(&shape, &set, |p| {
                let next = |m| {
                    let mut next = *p;
                    next.go(m);
                    tables.end(&next)
                };
                let ends: Vec<End> = p.moves(&shape).into_iter().map(next).collect();
                let quickest = ends.iter().filter_map(|e| if let End::Loss(n) = e { Some(n + 1) } else { None }).min();
                let slowest = ends.iter().map(|e| if let End::Win(n) = e { Some(n + 1) } else { None }).collect::<Option<Vec<_>>>();
                let right = match (quickest, slowest) {
                    (Some(n), _) => End::Win(n),
                    (None, Some(all)) => End::Loss(all.into_iter().max().unwrap_or(0)),
                    (None, None) => End::Draw,
                };
                assert_eq!(tables.end(p), right, "{p:?}");
                if let End::Win(n) = right {
                    longest = longest.max(n);
                }
            });
        }
        assert!(longest > 10, "{longest}");
    }

    /// What README.md says about endgames on the big board. To count them takes no solving.
    #[test]
    fn the_big_board_is_as_the_readme_says() {
        let shape = Shape::new(4, 8);
        let mut classes = HashMap::new();
        for set in sets(4) {
            classes.insert(Order::of(&set).class, 2 * Ranking::new(shape.all, &merged(&set)).count());
        }
        let positions = classes.values().sum::<u64>();
        let [millions, thousands, ones] = [positions / 1_000_000, positions / 1000 % 1000, positions % 1000];
        let text =
            format!("{millions},{thousands:03},{ones:03} positions, in {} tables that stand for {} sets of pieces", classes.len(), sets(4).len());
        assert!(include_str!("../../../README.md").contains(&text), "{text}");

        let tables = Tables::new(shape.clone());
        let with = |pieces: &[Piece]| std::array::from_fn(|p| pieces.iter().filter(|q| usize::from(**q) == p).count() as u8);
        for (hunter, prey) in KINDS.iter().flat_map(|hunter| KINDS.map(|prey| (*hunter, prey))).filter(|(hunter, prey)| beats(*hunter, *prey)) {
            all_positions(&shape, &with(&[piece(0, hunter), piece(1, prey)]), |p| {
                let [a, b] = [0, 1].map(|colour| p.army(colour).trailing_zeros());
                let steps = (a / 8).abs_diff(b / 8) + (a % 8).abs_diff(b % 8);
                let gets_it = (steps % 2 == 1) == (p.turn == 0);
                let winner = match tables.end(p) {
                    End::Win(_) => Some(p.turn),
                    End::Loss(_) => Some(1 - p.turn),
                    End::Draw => None,
                };
                assert_eq!(winner, if gets_it { Some(0) } else { (hunter == prey).then_some(1) }, "{p:?}");
            });
        }
        let cannons = tables.table(&with(&[piece(0, Kind::Cannon), piece(1, Kind::Cannon)]));
        assert!((0..cannons.positions()).all(|at| cannons.end(at) == End::Draw));

        let set = with(&[piece(0, Kind::General), piece(0, Kind::Cannon), piece(1, Kind::Advisor), piece(1, Kind::Cannon)]);
        let table = tables.table(&set);
        assert_eq!(table.pieces, set);
        let mut longest = [0; 2];
        for at in 0..table.positions() {
            if let End::Win(n) = table.end(at) {
                longest[at % 2] = n.max(longest[at % 2]);
            }
        }
        assert_eq!(longest, [121, 23], "for the general's side and for the advisor's");
    }

    #[test]
    fn merging_keeps_the_class() {
        let mut classes = std::collections::HashSet::new();
        for set in (2..=5).flat_map(sets) {
            let class = Order::of(&set).class;
            assert_eq!(class, Order::of(&merged(&set)).class);
            classes.insert(class);
        }
        assert!(classes.len() > 50);
    }
}
