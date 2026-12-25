//! A survey of all endgames with few pieces

use crate::{LETTERS, Options, Problem};
use banqi::{EMPTY, Position, Shape};
use exact::endgame::{End, Pieces, Tables};

fn names(pieces: &Pieces) -> String {
    let side = |c: usize| (0..7).rev().map(|k| LETTERS[c * 7 + k..][..1].repeat(pieces[c * 7 + k].into())).collect::<String>();
    format!("{} {}", side(0), side(1))
}

fn picture(p: &Position, shape: &Shape) -> String {
    let letter = |what: &u8| if *what == EMPTY { '.' } else { char::from(LETTERS.as_bytes()[usize::from(*what)]) };
    let rows: Vec<String> = p.board[..shape.squares().into()].chunks(shape.columns.into()).map(|row| row.iter().map(letter).collect()).collect();
    format!("{} {}", rows.join("/"), if p.turn == 0 { "red" } else { "black" })
}

pub fn endings(o: &Options) -> Result<(), Problem> {
    let tables = Tables::new(o.shape()?);
    let most: u8 = o.get("most", 3)?;
    if most > tables.shape.squares() {
        return Err(format!("--most {most}: there are only {} squares", tables.shape.squares()).into());
    }
    println!("pieces of the table    sets like it    red wins      drawn  black wins    longest win, and where it begins");
    for count in 2..=most {
        let (mut classes, mut sets, mut positions, mut longest) = (0, 0, 0, 0);
        for (table, like) in tables.all(count, o.get("threads", 4)?) {
            // Red wins, drawn, black wins
            let mut ends = [0_usize; 3];
            let mut most = (0, 0);
            for at in 0..table.positions() {
                let black = at % 2;
                match table.end(at) {
                    End::Draw => ends[1] += 1,
                    End::Win(n) => {
                        ends[2 * black] += 1;
                        most = most.max((n, at));
                    }
                    End::Loss(_) => ends[2 - 2 * black] += 1,
                }
            }
            let share = |n: usize| 100.0 * n as f64 / table.positions() as f64;
            let place = picture(&table.position(most.1), &tables.shape);
            println!(
                "{:<20} {like:>14} {:>9.2} % {:>8.2} % {:>9.2} % {:>5} turns    {place}",
                names(&table.pieces),
                share(ends[0]),
                share(ends[1]),
                share(ends[2]),
                most.0
            );
            classes += 1;
            sets += like;
            positions += table.positions();
            longest = longest.max(most.0);
        }
        println!("{count} pieces: {sets} sets, {classes} tables, {positions} positions, longest win {longest} turns\n");
    }
    Ok(())
}
