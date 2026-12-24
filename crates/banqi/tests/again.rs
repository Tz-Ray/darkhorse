//! The rules once more, written as a person would explain them, without sets of bits. Random games have to look the same to both.

use banqi::{EMPTY, HIDDEN, Move, NOBODY, Position, Shape};

/// Rows of letters: capitals are red, small letters are black, '.' is empty and '?' is face down.
struct Plain {
    rows: Vec<Vec<char>>,
    turn: Option<bool>, // red?
}

const LETTERS: &str = "PCNRMGKpcnrmgk";

/// The pawn is 1 and the king 7; a cannon is weaker than a horse and stronger than a pawn.
fn rank(letter: char) -> usize {
    "PCNRMGK".find(letter.to_ascii_uppercase()).unwrap() + 1
}

impl Plain {
    fn at(&self, row: i32, column: i32) -> Option<char> {
        self.rows.get(usize::try_from(row).ok()?)?.get(usize::try_from(column).ok()?).copied()
    }

    fn moves(&self) -> Vec<(i32, i32, i32, i32)> {
        let mut found = Vec::new();
        for row in 0..self.rows.len() as i32 {
            for column in 0..self.rows[0].len() as i32 {
                let what = self.at(row, column).unwrap();
                if what == '?' {
                    found.push((row, column, row, column));
                    continue;
                }
                if what == '.' || Some(what.is_ascii_uppercase()) != self.turn {
                    continue;
                }
                let enemy = |c: char| c.is_ascii_alphabetic() && c.is_ascii_uppercase() != what.is_ascii_uppercase();
                for (down, right) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
                    let Some(next) = self.at(row + down, column + right) else { continue };
                    let (me, you) = (rank(what), if enemy(next) { rank(next) } else { 0 });
                    let cannon = me == 2;
                    let king_and_pawn = me == 7 && you == 1;
                    if next == '.' || enemy(next) && !cannon && !king_and_pawn && (me >= you || me == 1 && you == 7) {
                        found.push((row, column, row + down, column + right));
                    }
                    if cannon {
                        let mut jumped = 0;
                        for far in 1.. {
                            let Some(there) = self.at(row + far * down, column + far * right) else { break };
                            if there != '.' {
                                if jumped == 1 {
                                    if enemy(there) {
                                        found.push((row, column, row + far * down, column + far * right));
                                    }
                                    break;
                                }
                                jumped += 1;
                            }
                        }
                    }
                }
            }
        }
        found.sort_unstable();
        found
    }

    fn play(&mut self, (r, c, to_r, to_c): (i32, i32, i32, i32), turned: char) {
        let (r, c, to_r, to_c) = (r as usize, c as usize, to_r as usize, to_c as usize);
        if (r, c) == (to_r, to_c) {
            self.rows[r][c] = turned;
            self.turn = Some(!self.turn.unwrap_or(turned.is_ascii_uppercase()));
        } else {
            self.rows[to_r][to_c] = self.rows[r][c];
            self.rows[r][c] = '.';
            self.turn = self.turn.map(|red| !red);
        }
    }
}

fn look(position: &Position, shape: &Shape) -> Vec<Vec<char>> {
    let letter = |what: &u8| match *what {
        EMPTY => '.',
        HIDDEN => '?',
        piece => LETTERS.chars().nth(piece.into()).unwrap(),
    };
    position.board[..shape.squares().into()].chunks(shape.columns.into()).map(|row| row.iter().map(letter).collect()).collect()
}

struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }
}

fn games(shape: &Shape, left: [u8; 14], count: u64) -> [usize; 3] {
    let (mut turns, mut captures, mut lost) = (0, 0, 0);
    for seed in 0..count {
        let mut dice = Dice(seed * 77 + 5);
        let mut position = Position::new(left);
        let mut plain = Plain { rows: look(&position, shape), turn: None };
        for _ in 0..400 {
            let columns = i32::from(shape.columns);
            let place = |s: u8| (i32::from(s) / columns, i32::from(s) % columns);
            let moves = position.moves(shape);
            let mut mine: Vec<_> = moves.iter().map(|m| (place(m.from), place(m.to))).map(|((a, b), (c, d))| (a, b, c, d)).collect();
            mine.sort_unstable();
            assert_eq!(mine, plain.moves(), "{:?} {:?}", plain.rows, plain.turn);
            assert_eq!(position.stuck(shape), moves.is_empty());
            if moves.is_empty() {
                lost += 1;
                break;
            }
            let m = moves[dice.below(moves.len())];
            let mut turned = '?';
            if m.is_flip() {
                let bag: Vec<u8> = (0..14).flat_map(|p| vec![p; position.left[usize::from(p)].into()]).collect();
                let piece = bag[dice.below(bag.len())];
                position.turn_over(m.from, piece);
                turned = LETTERS.chars().nth(piece.into()).unwrap();
            } else {
                captures += usize::from(position.board[usize::from(m.to)] != EMPTY);
                position.go(m);
            }
            let ((a, b), (c, d)) = (place(m.from), place(m.to));
            plain.play((a, b, c, d), turned);
            assert_eq!(look(&position, shape), plain.rows);
            assert_eq!(position.turn, plain.turn.map_or(NOBODY, |red| u8::from(!red)));
            assert_eq!(position, Position { quiet: position.quiet, ..Position::set_up(position.board, position.left, position.turn) });
            turns += 1;
        }
    }
    [turns, captures, lost]
}

#[test]
fn random_games_are_the_same() {
    let [turns, captures, lost] = games(&Shape::new(4, 8), Position::full().left, 1000);
    assert!(turns > 100_000 && captures > 10_000 && lost > 10, "{turns} {captures} {lost}");
    let mut left = [0; 14];
    for p in [0, 0, 1, 6, 2, 7, 7, 8, 13, 9] {
        left[p] += 1;
    }
    let [_, captures, lost] = games(&Shape::new(2, 5), left, 2000);
    assert!(captures > 1000 && lost > 100, "{captures} {lost}");
}

#[test]
fn symmetries_keep_neighbours() {
    for shape in [Shape::new(4, 8), Shape::new(2, 4), Shape::new(3, 3)] {
        let ways = shape.symmetries();
        assert_eq!(ways.len(), if shape.rows == shape.columns { 8 } else { 4 });
        for way in &ways {
            for s in 0..shape.squares() {
                let mut moved = 0;
                banqi::each(shape.near[usize::from(s)], |n| moved |= 1 << way[usize::from(n)]);
                assert_eq!(moved, shape.near[usize::from(way[usize::from(s)])]);
            }
        }
        assert!((1..ways.len()).all(|i| !ways[..i].contains(&ways[i])));
    }
}

#[test]
fn flips_are_moves_to_the_same_square() {
    assert!(Move::flip(3).is_flip() && !Move { from: 3, to: 4 }.is_flip());
}
