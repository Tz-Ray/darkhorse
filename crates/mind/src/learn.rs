//! Learns from games against itself: a guess should be what the position turned out to be worth.

use crate::Dice;
use crate::net::{Net, seen};
use crate::school::{Lesson, Plan, Player, RECORD, duel, play};
use banqi::{Position, Shape};
use std::collections::VecDeque;
use std::sync::Mutex;

/// Does `count` things on some threads and returns what comes out, in order.
pub fn spread<T: Send>(count: u64, threads: usize, work: impl Fn(u64) -> T + Sync) -> Vec<T> {
    let next = Mutex::new(0..count);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..threads.max(1) {
            s.spawn(|| {
                while let Some(i) = { next.lock().expect("nobody fails").next() } {
                    let result = work(i);
                    done.lock().expect("nobody fails").push((i, result));
                }
            });
        }
    });
    let mut done = done.into_inner().expect("nobody fails");
    done.sort_unstable_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, result)| result).collect()
}

/// Games between two, who begin equally often: 1 where the first one wins, and −1 where the second one does
pub fn duels(one: &Player, two: &Player, shape: &Shape, start: &Position, count: u64, seed: u64, threads: usize) -> Vec<i32> {
    spread(count, threads, |i| {
        let mut dice = Dice::of_game(seed, i);
        if i % 2 == 0 { duel(one, two, shape, start, &mut dice) } else { -duel(two, one, shape, start, &mut dice) }
    })
}

/// How to learn
#[derive(Clone, Copy, Debug)]
pub struct Course {
    pub generations: u64,
    /// In each generation
    pub games: u64,
    /// Learn from so many of the latest generations.
    pub keep: usize,
    /// Look at each position about so many times.
    pub repeat: f32,
    /// Positions between two steps
    pub batch: usize,
    /// The size of a step at first; at the end it is a hundredth of that.
    pub rate: f32,
    /// How much worse a move may look and still be tried, at first and at the end
    pub heat: [f32; 2],
    /// See `Plan`
    pub strange: f32,
    pub trust: f32,
    pub threads: usize,
    pub seed: u64,
}

/// What has happened in a generation
#[derive(Clone, Copy, Debug)]
pub struct Report {
    pub generation: u64,
    pub positions: usize,
    /// The mean square of the error
    pub error: f32,
}

/// Parts of a batch. As many as there are threads would be enough, but then the result would depend on that.
pub const PARTS: usize = 8;

/// Adam: steps that are as large as the slope is steady
struct Steps {
    mean: Net,
    square: Net,
    count: i32,
}

impl Steps {
    fn step(&mut self, net: &mut Net, slope: &mut Net, rate: f32) {
        self.count += 1;
        let (one, two) = (1.0 - 0.9_f32.powi(self.count), 1.0 - 0.999_f32.powi(self.count));
        for (((numbers, slopes), means), squares) in net.parts().into_iter().zip(slope.parts()).zip(self.mean.parts()).zip(self.square.parts()) {
            for (((n, s), mean), square) in numbers.iter_mut().zip(slopes).zip(means).zip(squares) {
                *mean += 0.1 * (*s - *mean);
                *square += 0.001 * (*s * *s - *square);
                *n -= rate * (*mean / one) / ((*square / two).sqrt() + 1e-8);
            }
        }
    }
}

pub fn learn(net: &mut Net, shape: &Shape, start: &Position, course: &Course, mut report: impl FnMut(&Net, Report)) {
    let ways = shape.symmetries();
    let mut steps = Steps { mean: Net::zero(net.squares), square: Net::zero(net.squares), count: 0 };
    let mut kept: VecDeque<Vec<[u8; RECORD]>> = VecDeque::new();
    let mut dice = Dice::new(course.seed ^ 0xdead_beef);
    for generation in 0..course.generations {
        let part = generation as f32 / course.generations.max(2).saturating_sub(1) as f32;
        let plan = Plan { heat: course.heat[0] + (course.heat[1] - course.heat[0]) * part, strange: course.strange, trust: course.trust };
        let first = course.seed * 1_000_000_000 + generation * course.games;
        let new = spread(course.games, course.threads, |i| {
            let mut lessons = Vec::new();
            play(net, shape, start, &plan, &mut Dice::new(first + i), &mut lessons);
            let mut bytes = Vec::with_capacity(lessons.len() * RECORD);
            lessons.iter().for_each(|lesson| lesson.write(&mut bytes));
            bytes.as_chunks().0.to_vec()
        });
        let new = new.concat();
        let positions = new.len();
        kept.push_back(new);
        if kept.len() > course.keep {
            kept.pop_front();
        }
        let total: usize = kept.iter().map(Vec::len).sum();
        let batches = (positions as f32 * course.repeat / course.batch as f32) as usize;
        let mut error = 0.0;
        for _ in 0..batches {
            let seeds: [u64; PARTS] = std::array::from_fn(|_| dice.bits());
            let slopes = spread(PARTS as u64, course.threads.min(PARTS), |i| {
                let mut dice = Dice::new(seeds[i as usize]);
                let mut slope = Net::zero(net.squares);
                let (mut error, mut mine, mut theirs) = (0.0, Vec::new(), Vec::new());
                for _ in 0..course.batch / PARTS {
                    let mut at = dice.below(total);
                    let part = kept.iter().find(|part| {
                        let here = at < part.len();
                        if !here {
                            at -= part.len();
                        }
                        here
                    });
                    let lesson = Lesson::read(&part.expect("it is in one of them")[at]);
                    let way = &ways[dice.below(ways.len())];
                    let mut p = lesson.position;
                    way.iter().zip(&lesson.position.board).for_each(|(to, what)| p.board[usize::from(*to)] = *what);
                    mine.clear();
                    theirs.clear();
                    seen(&p, net.squares, p.turn, |row| mine.push(row));
                    seen(&p, net.squares, 1 - p.turn, |row| theirs.push(row));
                    error += net.learn(&mine, &theirs, lesson.worth, &mut slope);
                }
                (slope, error)
            });
            let mut all = slopes.into_iter();
            let (mut slope, mut sum) = all.next().expect("there are parts");
            for (mut other, e) in all {
                sum += e;
                slope.parts().into_iter().zip(other.parts()).for_each(|(a, b)| a.iter_mut().zip(b).for_each(|(a, b)| *a += *b));
            }
            let size = (course.batch / PARTS * PARTS) as f32;
            slope.parts().into_iter().flatten().for_each(|s| *s /= size);
            steps.step(net, &mut slope, course.rate * 0.01_f32.powf(part));
            error += sum / size;
        }
        report(net, Report { generation: generation + 1, positions, error: error / batches.max(1) as f32 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a board of 2 by 3, a few seconds are enough to beat a network that knows nothing.
    #[test]
    fn it_learns() {
        let shape = Shape::new(2, 3);
        let mut left = [0; banqi::PIECES];
        for p in [0, 3, 6, 7, 10, 13] {
            left[p] = 1;
        }
        let start = Position::new(left);
        let course = Course {
            generations: 12,
            games: 300,
            keep: 5,
            repeat: 4.0,
            batch: 512,
            rate: 3e-3,
            heat: [0.1, 0.05],
            strange: 0.5,
            trust: 0.8,
            threads: 2,
            seed: 1,
        };
        let mut net = Net::random(6, 1);
        let before = net.clone();
        let mut errors = Vec::new();
        learn(&mut net, &shape, &start, &course, |_, r| errors.push(r.error));
        let [now, old] = [&net, &before].map(|net| Player { net, look: 0 });
        let won: i32 = duels(&now, &old, &shape, &start, 1000, 0, 2).iter().sum();
        assert!(won > 200, "{won} of 1000, {errors:?}");

        // Both begin equally often, and matches with other seeds have no game in common.
        let results = duels(&now, &old, &shape, &start, 40, 1, 1);
        for i in 0..40 {
            let mut dice = Dice::of_game(1, i);
            let result = if i % 2 == 0 { duel(&now, &old, &shape, &start, &mut dice) } else { -duel(&old, &now, &shape, &start, &mut dice) };
            assert_eq!(results[i as usize], result, "game {i}");
        }
    }

    #[test]
    fn seeds_share_no_game() {
        let first = |seed, game| Dice::of_game(seed, game).bits();
        let mut seen = std::collections::HashSet::new();
        assert!((0..5).all(|seed| (0..1000).all(|game| seen.insert(first(seed, game)))));
        assert_eq!(first(1, 7), Dice::new(8).bits(), "the results in README.md were played with these");
    }
}
