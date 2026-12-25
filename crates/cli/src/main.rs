//! Solves small games of Banqi, and plays the big one.

mod endings;
mod judge;

use banqi::{PIECES, Position, Shape};
use exact::small::{Solver, factorial};
use mind::Dice;
use mind::learn::{Course, PARTS, duels, learn, spread};
use mind::net::Net;
use mind::school::{Lesson, Plan, Player, play};
use std::io::Write;

const HELP: &str = "darkhorse solve
    what each first flip is worth on a small board, exactly
darkhorse learn FOLDER [--generations N] [--games N] [--keep N] [--repeat X] [--batch N] [--rate X] [--heat X] [--cold X] [--strange X] [--trust X] [--from NET]
    teaches a network by letting it play against itself
darkhorse games NET --out FILE [--count N] [--heat X] [--strange X] [--trust X]
    plays against itself and writes down what can be learned from it
darkhorse duel NET NET [--count N]
    both begin equally often. --look N and --look2 N: how many positions the first and the second one look at for a move (0: one move ahead)
darkhorse judge NET [--count N]
    compares the moves of a network with what they are really worth, on a small board
darkhorse endgames [--most N]
    who wins with N pieces or fewer, all face up, and in how many turns

All take --board ROWSxCOLUMNS, --pieces LETTERS, --seed N and --threads N. NET is a file, or `random:N` for one that knows nothing.
Pieces: K general, G advisor, M elephant, R chariot, N horse, C cannon, P soldier. Capitals are red, small letters black.
With one colour only, the other one has the same.";

/// In the order of `banqi::Kind`, first red, then black
const LETTERS: &str = "PCNRMGKpcnrmgk";

type Problem = Box<dyn std::error::Error>;

struct Options {
    words: Vec<String>,
    named: Vec<(String, String)>,
}

impl Options {
    fn read() -> Result<Options, Problem> {
        let mut options = Options { words: Vec::new(), named: Vec::new() };
        let mut args = std::env::args().skip(1);
        while let Some(word) = args.next() {
            match word.strip_prefix("--") {
                Some(name) => options.named.push((name.into(), args.next().ok_or(HELP)?)),
                None => options.words.push(word),
            }
        }
        let command = options.words.first().ok_or(HELP)?;
        for (name, _) in &options.named {
            if !takes(command, name) {
                return Err(format!("--{name}: `{command}` has no such option").into());
            }
        }
        Ok(options)
    }

    fn get<T: std::str::FromStr>(&self, name: &str, otherwise: T) -> Result<T, Problem> {
        match self.named.iter().find(|(n, _)| n == name) {
            Some((_, value)) => value.parse().map_err(|_| format!("--{name} {value}: that is not possible").into()),
            None => Ok(otherwise),
        }
    }

    /// The same for a number that makes no sense below `least`
    fn at_least<T: std::str::FromStr + PartialOrd + std::fmt::Display>(&self, least: T, name: &str, otherwise: T) -> Result<T, Problem> {
        let value = self.get(name, otherwise)?;
        if value < least { Err(format!("--{name} {value}: it has to be at least {least}").into()) } else { Ok(value) }
    }

    fn shape(&self) -> Result<Shape, Problem> {
        let text = self.get("board", "4x8".to_string())?;
        let numbers = text.split_once('x').and_then(|(r, c)| Some((r.parse::<u8>().ok()?, c.parse::<u8>().ok()?)));
        match numbers {
            Some((r, c)) if r > 0 && c > 0 && u32::from(r) * u32::from(c) <= 32 => Ok(Shape::new(r, c)),
            _ => Err(format!("--board {text}: a board has 1 to 32 squares, for example 2x4").into()),
        }
    }

    /// All pieces face down
    fn start(&self, shape: &Shape) -> Result<Position, Problem> {
        let text = self.get("pieces", "KGGMMRRNNCCPPPPP".to_string())?;
        let mut left = [0; PIECES];
        for letter in text.chars() {
            left[LETTERS.find(letter).ok_or(HELP)?] += 1;
        }
        if left[7..].iter().all(|n| *n == 0) {
            left.copy_within(..7, 7);
        } else if left[..7].iter().all(|n| *n == 0) {
            left.copy_within(7.., 0);
        }
        let count: u8 = left.iter().sum();
        if count == 0 || count > shape.squares() || left.iter().any(|n| *n > 5) {
            return Err(format!("{text}: that is {count} pieces for {} squares, and there may be 5 of each at most", shape.squares()).into());
        }
        Ok(Position::new(left))
    }

    /// A board and pieces that can be solved in a reasonable time
    fn small(&self) -> Result<(Shape, Position), Problem> {
        let shape = self.shape()?;
        let start = self.start(&shape)?;
        if start.hidden.count_ones() > 11 {
            return Err("more than 11 pieces are too many to solve".into());
        }
        Ok((shape, start))
    }

    fn net(&self, name: &str, shape: &Shape) -> Result<Net, Problem> {
        let net = match name.strip_prefix("random:") {
            Some(seed) => Net::random(shape.squares().into(), seed.parse()?),
            None => Net::read(&std::fs::read(name).map_err(|e| format!("{name}: {e}"))?)?,
        };
        if net.squares != usize::from(shape.squares()) {
            return Err(format!("{name} is for a board of {} squares", net.squares).into());
        }
        Ok(net)
    }
}

/// Whether the help text names an option, for this command or for all of them. If it does not know the command, there is more to say than that.
fn takes(command: &str, option: &str) -> bool {
    let (commands, all) = HELP.split_once("\n\n").expect("there are two parts");
    let own = commands.split("darkhorse ").find(|text| text.split_whitespace().next() == Some(command));
    let names = |text: &str| text.split(|c: char| c != '-' && !c.is_alphanumeric()).any(|word| word.strip_prefix("--") == Some(option));
    own.is_none_or(names) || names(all)
}

/// As a fraction in lowest terms
fn fraction(above: i32, below: i32) -> String {
    let (mut a, mut b) = (above.unsigned_abs(), below.unsigned_abs());
    while b > 0 {
        (a, b) = (b, a % b);
    }
    let below = below / a as i32;
    if below == 1 { format!("{}", above / a as i32) } else { format!("{}/{below}", above / a as i32) }
}

fn solve(o: &Options) -> Result<(), Problem> {
    let (shape, start) = o.small()?;
    let count = start.hidden.count_ones();
    let columns = shape.columns.into();
    let mut solver = Solver::new(shape, o.get("threads", 4)?);
    let whole = factorial(count);
    let values: Vec<i32> = (0..count).map(|s| solver.flip(&start, s as u8)).collect();
    let best = values.iter().max().expect("there is a piece");
    println!("The game is worth {} = {:+.6} to whoever begins.", fraction(*best, whole), f64::from(*best) / f64::from(whole));
    println!("By the first flip:");
    for row in values.chunks(columns) {
        println!("{}", row.iter().map(|v| format!("{:>20}", fraction(*v, whole))).collect::<String>());
    }
    println!("{} positions in {} parts", solver.positions, solver.parts());
    Ok(())
}

fn games(o: &Options) -> Result<(), Problem> {
    let shape = o.shape()?;
    let (start, net) = (o.start(&shape)?, o.net(&o.words[1], &shape)?);
    let plan = Plan { heat: o.get("heat", 0.05)?, strange: o.get("strange", 0.0)?, trust: o.get("trust", 0.8)? };
    let (count, seed, threads) = (o.at_least(1, "count", 1000)?, o.get("seed", 1)?, o.get("threads", 4)?);
    let out: String = o.get("out", String::new())?;
    let all = spread(count, threads, |i| {
        let mut lessons: Vec<Lesson> = Vec::new();
        play(&net, &shape, &start, &plan, &mut Dice::of_game(seed, i), &mut lessons);
        let mut bytes = Vec::new();
        lessons.iter().for_each(|lesson| lesson.write(&mut bytes));
        bytes
    });
    let mut file = std::io::BufWriter::new(std::fs::File::create(&out).map_err(|e| format!("--out {out}: {e}"))?);
    all.iter().try_for_each(|bytes| file.write_all(bytes))?;
    file.flush()?;
    Ok(())
}

fn lessons(o: &Options) -> Result<(), Problem> {
    let shape = o.shape()?;
    let start = o.start(&shape)?;
    let course = Course {
        generations: o.get("generations", 400)?,
        games: o.get("games", 2000)?,
        keep: o.at_least(1, "keep", 20)?,
        repeat: o.get("repeat", 4.0)?,
        batch: o.at_least(PARTS, "batch", 4096)?,
        rate: o.get("rate", 2e-3)?,
        heat: [o.get("heat", 0.1)?, o.get("cold", 0.03)?],
        strange: o.get("strange", 0.5)?,
        trust: o.get("trust", 0.8)?,
        threads: o.get("threads", 4)?,
        seed: o.get("seed", 1)?,
    };
    let mut net = o.net(&o.get("from", format!("random:{}", course.seed))?, &shape)?;
    let folder = std::path::Path::new(&o.words[1]);
    std::fs::create_dir_all(folder)?;
    let mut log = std::fs::File::create(folder.join("log.txt"))?;
    writeln!(log, "{course:?}\ngeneration positions  error   against the one before")?;
    let mut before = net.clone();
    let every = course.generations.div_ceil(20);
    let mut problem = None;
    learn(&mut net, &shape, &start, &course, |net, r| {
        let mut note = String::new();
        if r.generation % every == 0 || r.generation == course.generations {
            let [now, old] = [net, &before].map(|net| Player { net, look: 0 });
            let sum: i32 = duels(&now, &old, &shape, &start, 1000, 0, course.threads).iter().sum();
            note = format!("{:+.3}", f64::from(sum) / 1000.0);
            before = net.clone();
            let done = std::fs::write(folder.join(format!("{}.net", r.generation)), net.write());
            problem = problem.take().or(done.err());
        }
        let done = writeln!(log, "{:>10} {:>9} {:.5}   {note}", r.generation, r.positions, r.error);
        problem = problem.take().or(done.err());
    });
    problem.map_or(Ok(()), |p| Err(p.into()))
}

fn match_up(o: &Options) -> Result<(), Problem> {
    let shape = o.shape()?;
    let (start, one, two) = (o.start(&shape)?, o.net(&o.words[1], &shape)?, o.net(&o.words[2], &shape)?);
    let (count, seed, threads) = (o.at_least(1, "count", 1000)?, o.get("seed", 1)?, o.get("threads", 4)?);
    let one = Player { net: &one, look: o.get("look", 0)? };
    let two = Player { net: &two, look: o.get("look2", 0)? };
    let results = duels(&one, &two, &shape, &start, count, seed, threads);
    let of = |r: i32| results.iter().filter(|x| **x == r).count();
    let (won, drawn, lost) = (of(1), of(0), of(-1));
    let mean = f64::from(results.iter().sum::<i32>()) / count as f64;
    let error = ((won + lost) as f64 / count as f64 - mean * mean).max(0.0).sqrt() / (count as f64).sqrt();
    println!("won {won}, drawn {drawn}, lost {lost}: {mean:+.4} ± {error:.4} a game");
    Ok(())
}

fn run() -> Result<(), Problem> {
    let o = Options::read()?;
    match o.words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["solve"] => solve(&o),
        ["learn", _] => lessons(&o),
        ["games", _] => games(&o),
        ["duel", _, _] => match_up(&o),
        ["judge", _] => judge::judge(&o),
        ["endgames"] => endings::endings(&o),
        _ => Err(HELP.into()),
    }
}

fn main() {
    if let Err(problem) = run() {
        eprintln!("{problem}");
        std::process::exit(1);
    }
}
