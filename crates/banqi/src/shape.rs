use crate::Set;

/// A board of some rows and columns. Square 0 is in a corner, and square 1 is next to it in the same row.
#[derive(Clone, Debug)]
pub struct Shape {
    pub rows: u8,
    pub columns: u8,
    /// All squares
    pub all: Set,
    /// The squares next to each one
    pub near: [Set; 32],
    /// The squares in line with each one: east, south, west, north
    lines: [[Set; 4]; 32],
}

impl Shape {
    pub fn new(rows: u8, columns: u8) -> Shape {
        assert!(rows > 0 && columns > 0 && rows * columns <= 32, "a board has at most 32 squares");
        let mut shape = Shape { rows, columns, all: u32::MAX >> (32 - rows * columns), near: [0; 32], lines: [[0; 4]; 32] };
        for square in 0..rows * columns {
            let (row, column) = (square / columns, square % columns);
            let line = |squares: &mut dyn Iterator<Item = (u8, u8)>| squares.fold(0, |set: Set, (r, c)| set | 1 << (r * columns + c));
            let lines = [
                line(&mut (column + 1..columns).map(|c| (row, c))),
                line(&mut (row + 1..rows).map(|r| (r, column))),
                line(&mut (0..column).map(|c| (row, c))),
                line(&mut (0..row).map(|r| (r, column))),
            ];
            let at = usize::from(square);
            shape.near[at] = lowest(lines[0]) | lowest(lines[1]) | highest(lines[2]) | highest(lines[3]);
            shape.lines[at] = lines;
        }
        shape
    }

    pub fn squares(&self) -> u8 {
        self.rows * self.columns
    }

    /// Where a cannon gets to by jumping over exactly one piece: the second piece in each direction
    #[inline]
    pub fn jumps(&self, from: u8, occupied: Set) -> Set {
        let [east, south, west, north] = self.lines[usize::from(from)].map(|line| line & occupied);
        let up = |line: Set| lowest(line & line.wrapping_sub(1));
        let down = |line: Set| highest(line & !highest(line));
        up(east) | up(south) | down(west) | down(north)
    }

    /// The board turned around and mirrored: where each square goes. The first way leaves everything where it is. Square boards have 8 ways, others 4.
    pub fn symmetries(&self) -> Vec<Vec<u8>> {
        let (rows, columns) = (self.rows, self.columns);
        let mut ways = Vec::new();
        for swap in 0..if rows == columns { 2 } else { 1 } {
            for mirror in 0..4 {
                let way = (0..rows * columns).map(|s| {
                    let (mut r, mut c) = (s / columns, s % columns);
                    if mirror & 1 == 1 {
                        c = columns - 1 - c;
                    }
                    if mirror & 2 == 2 {
                        r = rows - 1 - r;
                    }
                    if swap == 1 { c * columns + r } else { r * columns + c }
                });
                ways.push(way.collect());
            }
        }
        ways
    }
}

#[inline]
fn lowest(set: Set) -> Set {
    set.isolate_lowest_one()
}

#[inline]
fn highest(set: Set) -> Set {
    if set == 0 { 0 } else { 1 << (31 - set.leading_zeros()) }
}
