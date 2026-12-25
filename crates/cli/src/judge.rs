//! Compares what a network does on a small board with the truth.

use crate::{Options, Problem};
use banqi::{NOBODY, Position};
use exact::small::{Solver, factorial};
use mind::Dice;
use mind::look;

pub fn judge(o: &Options) -> Result<(), Problem> {
    let shape = o.shape()?;
    let (start, net) = (o.start(&shape)?, o.net(1, &shape)?);
    let (count, seed): (u64, u64) = (o.get("count", 1000)?, o.get("seed", 1)?);
    let mut solver = Solver::new(shape.clone(), o.get("threads", 4)?);
    let (mut turns, mut wrong, mut given, mut off, mut results) = (0_u32, 0_u32, 0.0, 0.0, 0.0);
    let mut first = None;
    for i in 0..count {
        let mut dice = Dice::of_game(seed, i);
        let mut p = start;
        let mut found = Vec::new();
        let mut mover = 1.0;
        loop {
            if let Some(end) = look::end(&shape, &p) {
                results += mover * f64::from(end);
                break;
            }
            let sums = net.sums(&p);
            look::moves(&net, &shape, &p, &sums, &mut found);
            let (m, thought) = found.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1)).expect("it is not stuck");
            let whole = f64::from(factorial(p.hidden.count_ones()));
            let mut truth = |p: &Position, m: banqi::Move| {
                if m.is_flip() {
                    return f64::from(solver.flip(p, m.from)) / whole;
                }
                let mut next = *p;
                next.go(m);
                -f64::from(solver.value(&next)) / whole
            };
            let best = found.iter().map(|(m, _)| truth(&p, *m)).fold(f64::MIN, f64::max);
            let taken = truth(&p, m);
            if p.turn == NOBODY {
                first.get_or_insert(best);
            }
            turns += 1;
            wrong += u32::from(taken < best);
            given += best - taken;
            off += (f64::from(thought) - taken).abs();
            if m.is_flip() {
                let piece = look::draw(&p, &mut dice);
                p.turn_over(m.from, piece);
            } else {
                p.go(m);
            }
            mover = -mover;
        }
    }
    let (games, turns) = (count as f64, f64::from(turns));
    println!("{turns} moves in {count} games against itself");
    println!("{:.2} % of its moves are not the best ones", 100.0 * f64::from(wrong) / turns);
    println!("it gives away {:.4} a move and {:.4} a game, both sides together", given / turns, given / games);
    println!("what it thinks of its move is off by {:.4} on average", off / turns);
    println!("whoever begins gets {:+.4} ± {:.4} a game, and with perfect play {:+.4}", results / games, 1.0 / games.sqrt(), first.unwrap_or(0.0));
    Ok(())
}
