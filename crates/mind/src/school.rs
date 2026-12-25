//! Games of a network against itself, and what can be learned from them

use crate::Dice;
use crate::look;
use crate::net::Net;
use crate::search::Search;
use banqi::{Move, PIECES, Position, Shape};

/// A position that came up in a game, and what it turned out to be worth to the one whose turn it was
#[derive(Clone, Copy, Debug)]
pub struct Lesson {
    pub position: Position,
    pub worth: f32,
}

/// How games are played to learn from
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    /// How much worse a move may look and still be tried now and then: its chance shrinks by e for each so much
    pub heat: f32,
    /// The share of games that begin in a strange position
    pub strange: f32,
    /// How much the end of the game counts, against what the network thinks a move later: 1 is only the end, 0 only the network
    pub trust: f32,
}

/// A short record of a lesson: two squares in a byte, the counts of what is face down, whose turn it is, how long it has been quiet, and the
/// worth. `train/check.py` reads them too.
pub const RECORD: usize = 16 + PIECES + 2 + 4;

impl Lesson {
    pub fn write(&self, to: &mut Vec<u8>) {
        let p = &self.position;
        to.extend(p.board.chunks(2).map(|two| two[0] | two[1] << 4));
        to.extend(p.left);
        to.extend([p.turn, p.quiet]);
        to.extend(self.worth.to_le_bytes());
    }

    pub fn read(record: &[u8; RECORD]) -> Lesson {
        let board = std::array::from_fn(|s| record[s / 2] >> (4 * (s % 2)) & 15);
        let mut position = Position::set_up(board, std::array::from_fn(|i| record[16 + i]), record[30]);
        position.quiet = record[31];
        Lesson { position, worth: f32::from_le_bytes([record[32], record[33], record[34], record[35]]) }
    }
}

/// Some of the pieces, some of them face up, anywhere, and anyone's turn. From the usual beginning, games between beginners end as draws, and
/// little can be learned from them; here somebody often wins soon.
pub fn strange(start: &Position, shape: &Shape, dice: &mut Dice) -> Position {
    loop {
        let (stay, up) = (dice.share(), dice.share());
        let mut squares: Vec<usize> = (0..shape.squares().into()).collect();
        let (mut board, mut left) = ([banqi::EMPTY; 32], [0; PIECES]);
        for (piece, count) in start.left.iter().enumerate() {
            for _ in 0..*count {
                let square = squares.swap_remove(dice.below(squares.len()));
                if dice.share() >= stay {
                    continue;
                }
                if dice.share() < up {
                    board[square] = piece as u8;
                } else {
                    board[square] = banqi::HIDDEN;
                    left[piece] += 1;
                }
            }
        }
        let p = Position::set_up(board, left, dice.below(2) as u8);
        if p.strength(0) > 0 && p.strength(1) > 0 {
            return p;
        }
    }
}

/// Plays a game to its end, both sides with the same network.
pub fn play(net: &Net, shape: &Shape, start: &Position, plan: &Plan, dice: &mut Dice, lessons: &mut Vec<Lesson>) {
    let mut p = if dice.share() < plan.strange { strange(start, shape, dice) } else { *start };
    let mut sums = net.sums(&p);
    let mut found: Vec<(Move, f32)> = Vec::new();
    let first = lessons.len();
    // What the network thought of each position after having looked one move ahead
    let mut thoughts: Vec<f32> = Vec::new();
    let end = loop {
        if let Some(end) = look::end(shape, &p) {
            break end;
        }
        look::moves(net, shape, &p, &sums, &mut found);
        let best = found.iter().map(|(_, worth)| *worth).max_by(f32::total_cmp).expect("it is not stuck");
        // Before the first flip there is nothing to learn: nobody has a colour.
        if p.turn != banqi::NOBODY {
            lessons.push(Lesson { position: p, worth: 0.0 });
            thoughts.push(best);
        }
        let m = choose(&found, best, plan.heat, dice);
        if m.is_flip() {
            let piece = look::draw(&p, dice);
            sums = net.turned(&sums, &p, m.from, piece);
            p.turn_over(m.from, piece);
        } else {
            sums = net.after(&sums, &p, m);
            p.go(m);
        }
    };
    // From the end to the beginning; what is good for one is bad for the one before.
    let mut after = end;
    for (lesson, thought) in lessons[first..].iter_mut().zip(&thoughts).rev() {
        let truth = -after;
        lesson.worth = truth;
        after = plan.trust * truth + (1.0 - plan.trust) * thought;
    }
}

fn choose(found: &[(Move, f32)], best: f32, heat: f32, dice: &mut Dice) -> Move {
    let chance = |worth: f32| if heat > 0.0 { ((worth - best) / heat).exp() } else { f32::from(worth == best) };
    let mut left = dice.share() * found.iter().map(|(_, worth)| chance(*worth)).sum::<f32>();
    for (m, worth) in found {
        left -= chance(*worth);
        if left < 0.0 {
            return *m;
        }
    }
    found.iter().find(|(_, worth)| *worth == best).expect("the best is among them").0
}

/// Somebody who plays: a network, and how many positions it looks at for each move. 0: only one move ahead.
#[derive(Clone, Copy, Debug)]
pub struct Player<'a> {
    pub net: &'a Net,
    pub look: u64,
}

/// A game between two: 1 if the first one wins, −1 if the second one does. Both do what looks best to them.
pub fn duel(first: &Player, second: &Player, shape: &Shape, start: &Position, dice: &mut Dice) -> i32 {
    let mut p = *start;
    let mut found = Vec::new();
    let players = [first, second];
    let mut minds = players.map(|player| (player.look > 0).then(|| Search::new(player.net, shape, None)));
    for turn in 0.. {
        let me = turn % 2;
        if let Some(end) = look::end(shape, &p) {
            return if me == 0 { end as i32 } else { -end as i32 };
        }
        // At the very beginning, all squares are nearly the same.
        let m = match &mut minds[me] {
            Some(search) if p.turn != banqi::NOBODY => search.think(&p, players[me].look, 60).best,
            _ => {
                look::moves(players[me].net, shape, &p, &players[me].net.sums(&p), &mut found);
                found.iter().max_by(|a, b| a.1.total_cmp(&b.1)).expect("it is not stuck").0
            }
        };
        if m.is_flip() {
            let piece = look::draw(&p, dice);
            p.turn_over(m.from, piece);
        } else {
            p.go(m);
        }
    }
    unreachable!("a game ends after {} quiet turns", look::LIMIT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_end_and_their_worth_follows_from_the_end() {
        let shape = Shape::new(4, 8);
        let net = Net::random(32, 5);
        let mut lessons = Vec::new();
        let mut dice = Dice::new(7);
        play(&net, &shape, &Position::full(), &Plan { heat: 0.1, strange: 0.0, trust: 1.0 }, &mut dice, &mut lessons);
        assert!(lessons.len() > 40);
        for pair in lessons.windows(2) {
            assert_eq!(pair[0].worth, -pair[1].worth, "with full trust in the end, each lesson is the end");
        }
        let mut bytes = Vec::new();
        lessons[0].write(&mut bytes);
        assert_eq!(bytes.len(), RECORD);

        // With less trust, a lesson is also what the network thought a turn later, seen from the other side.
        lessons.clear();
        play(&net, &shape, &Position::full(), &Plan { heat: 0.1, strange: 0.0, trust: 0.8 }, &mut dice, &mut lessons);
        assert!(lessons.len() > 40);
        let mut found = Vec::new();
        for pair in lessons.windows(2) {
            let next = &pair[1].position;
            look::moves(&net, &shape, next, &net.sums(next), &mut found);
            let thought = found.iter().map(|(_, worth)| *worth).fold(f32::MIN, f32::max);
            assert!((pair[0].worth + 0.8 * pair[1].worth + 0.2 * thought).abs() < 1e-4);
        }
    }

    #[test]
    fn who_is_stuck_after_the_last_turn_has_lost() {
        // Three squares in a row. All that the red advisor can do is step next to the black soldier, which then cannot move.
        let (shape, net) = (Shape::new(1, 3), Net::random(3, 1));
        let mut board = [banqi::EMPTY; 32];
        (board[0], board[2]) = (7, 5);
        let mut p = Position::set_up(board, [0; PIECES], 0);
        p.quiet = look::LIMIT - 1;
        let (player, mut dice, mut lessons) = (Player { net: &net, look: 0 }, Dice::new(1), Vec::new());
        assert_eq!(duel(&player, &player, &shape, &p, &mut dice), 1);
        play(&net, &shape, &p, &Plan { heat: 0.0, strange: 0.0, trust: 1.0 }, &mut dice, &mut lessons);
        assert_eq!(lessons.iter().map(|lesson| lesson.worth).collect::<Vec<_>>(), [1.0]);
        // With one more turn gone the game is over before that step.
        p.quiet += 1;
        assert_eq!(duel(&player, &player, &shape, &p, &mut dice), 0);
    }

    #[test]
    fn strange_positions_are_possible() {
        let shape = Shape::new(4, 8);
        let mut dice = Dice::new(1);
        for _ in 0..1000 {
            let p = strange(&Position::full(), &shape, &mut dice);
            for i in 0..PIECES {
                assert!(p.pieces[i].count_ones() + u32::from(p.left[i]) <= banqi::ARMY[i % 7].into());
            }
        }
    }
}
