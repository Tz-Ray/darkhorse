//! Looks one move ahead: what is each move worth, if the network is right about the positions after it?

use crate::Dice;
use crate::net::{Net, Sums};
use banqi::{Move, Position, Shape};

/// After so many turns without a capture or a flip, the game is a draw, unless the next one cannot move.
pub const LIMIT: u8 = 40;

/// How the game has ended for the one whose turn it is, if it has. Who cannot move has lost, even if the turns are over as well.
pub fn end(shape: &Shape, p: &Position) -> Option<f32> {
    if p.stuck(shape) { Some(-1.0) } else { (p.quiet >= LIMIT).then_some(0.0) }
}

/// A piece as chance would turn it over
pub fn draw(p: &Position, dice: &mut Dice) -> u8 {
    let mut n = dice.below(p.hidden.count_ones() as usize) as u8;
    for (piece, left) in p.left.iter().enumerate() {
        if n < *left {
            return piece as u8;
        }
        n -= left;
    }
    unreachable!("as many pieces are left as squares are hidden")
}

/// What a position is worth to the one whose turn it is
pub fn worth(net: &Net, shape: &Shape, p: &Position, sums: &Sums) -> f32 {
    end(shape, p).unwrap_or_else(|| net.guess(sums, p.turn))
}

/// Every move and what it is worth to the one who makes it. For a flip, that is the mean over all pieces that can turn up.
pub fn moves(net: &Net, shape: &Shape, p: &Position, sums: &Sums, found: &mut Vec<(Move, f32)>) {
    found.clear();
    let mut go = |m: Move| {
        let mut next = *p;
        next.go(m);
        found.push((m, -worth(net, shape, &next, &net.after(sums, p, m))));
    };
    p.captures(shape, &mut go);
    p.steps(shape, &mut go);
    let hidden = p.hidden.count_ones() as f32;
    p.flips(|m| {
        let mut sum = 0.0;
        for piece in 0..banqi::PIECES as u8 {
            let left = p.left[usize::from(piece)];
            if left > 0 {
                let mut next = *p;
                next.turn_over(m.from, piece);
                sum -= f32::from(left) * worth(net, shape, &next, &net.turned(sums, p, m.from, piece));
            }
        }
        found.push((m, sum / hidden));
    });
}
