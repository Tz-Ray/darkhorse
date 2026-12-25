//! The rules of Banqi, Chinese dark chess, as played in Taiwan, on boards of up to 32 squares
//!
//! All pieces begin face down. A turn is one of these: turn a piece over, step to an empty square next to it, or capture. The first piece that is
//! turned over decides who has which colour. Who cannot move has lost.

mod shape;

pub use shape::Shape;

/// A set of squares, one bit for each
pub type Set = u32;

/// From the weakest to the strongest. A cannon can be captured by all but soldiers, and captures in its own way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Kind {
    Soldier,
    Cannon,
    Horse,
    Chariot,
    Elephant,
    Advisor,
    General,
}

pub const KINDS: [Kind; 7] = [Kind::Soldier, Kind::Cannon, Kind::Horse, Kind::Chariot, Kind::Elephant, Kind::Advisor, Kind::General];

/// A colour is 0 (red) or 1 (black). Before the first piece is turned over, it is nobody's turn.
pub const NOBODY: u8 = 2;

/// 7 for each colour: the colour times 7, plus the kind
pub type Piece = u8;
pub const PIECES: usize = 14;
/// What can be on a square besides a piece
pub const EMPTY: u8 = 14;
pub const HIDDEN: u8 = 15;

pub const fn piece(colour: u8, kind: Kind) -> Piece {
    colour * 7 + kind as u8
}

pub const fn colour(piece: Piece) -> u8 {
    piece / 7
}

pub const fn kind(piece: Piece) -> Kind {
    KINDS[piece as usize % 7]
}

/// How many there are of each kind on the big board, for one colour
pub const ARMY: [u8; 7] = [5, 2, 2, 2, 2, 2, 1];

/// Whether a piece next to another one can capture it
pub const fn beats(hunter: Kind, prey: Kind) -> bool {
    match (hunter, prey) {
        (Kind::Cannon, _) => false,
        (Kind::General, Kind::Soldier) => false,
        (Kind::Soldier, Kind::General) => true,
        _ => hunter as u8 >= prey as u8,
    }
}

/// Bit k of entry h: h beats k
const PREY: [u8; 7] = {
    let mut prey = [0; 7];
    let mut i = 0;
    while i < 49 {
        if beats(KINDS[i / 7], KINDS[i % 7]) {
            prey[i / 7] |= 1 << (i % 7);
        }
        i += 1;
    }
    prey
};

/// From a square to another one. The same square twice: the piece there is turned over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Move {
    pub from: u8,
    pub to: u8,
}

impl Move {
    pub const fn flip(square: u8) -> Move {
        Move { from: square, to: square }
    }

    pub const fn is_flip(self) -> bool {
        self.from == self.to
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Position {
    /// What is on each square: a piece, `EMPTY` or `HIDDEN`
    pub board: [u8; 32],
    /// Where each piece is, face up
    pub pieces: [Set; PIECES],
    pub hidden: Set,
    /// How many of each piece are still face down
    pub left: [u8; PIECES],
    pub turn: u8,
    /// Turns since a piece was captured or turned over
    pub quiet: u8,
}

impl Position {
    /// All pieces face down. There must be as many as there are squares, or fewer: then the last squares are empty.
    pub fn new(left: [u8; PIECES]) -> Position {
        let count: u32 = left.iter().map(|n| u32::from(*n)).sum();
        assert!((1..=32).contains(&count), "there are 1 to 32 pieces, not {count}");
        let mut board = [EMPTY; 32];
        board[..count as usize].fill(HIDDEN);
        Position { board, pieces: [0; PIECES], hidden: u32::MAX >> (32 - count), left, turn: NOBODY, quiet: 0 }
    }

    /// The big board, 4 by 8, with all 32 pieces
    pub fn full() -> Position {
        Position::new(std::array::from_fn(|p| ARMY[p % 7]))
    }

    /// Everything is face up. `left` is for pieces that are still face down, on the squares marked `HIDDEN`.
    pub fn set_up(board: [u8; 32], left: [u8; PIECES], turn: u8) -> Position {
        let mut p = Position { board, pieces: [0; PIECES], hidden: 0, left, turn, quiet: 0 };
        for (s, what) in board.iter().enumerate() {
            match *what {
                EMPTY => {}
                HIDDEN => p.hidden |= 1 << s,
                piece => p.pieces[usize::from(piece)] |= 1 << s,
            }
        }
        debug_assert_eq!(p.hidden.count_ones(), left.iter().map(|n| u32::from(*n)).sum());
        p
    }

    /// All squares with pieces of a colour, face up
    pub fn army(&self, colour: u8) -> Set {
        self.pieces[usize::from(colour) * 7..][..7].iter().fold(0, |a, b| a | b)
    }

    pub fn occupied(&self) -> Set {
        self.army(0) | self.army(1) | self.hidden
    }

    /// How many pieces of a colour are left, face up or down
    pub fn strength(&self, colour: u8) -> u32 {
        self.army(colour).count_ones() + self.left[usize::from(colour) * 7..][..7].iter().map(|n| u32::from(*n)).sum::<u32>()
    }

    /// Calls `f` with every capture of the colour whose turn it is.
    pub fn captures(&self, shape: &Shape, mut f: impl FnMut(Move)) {
        if self.turn == NOBODY {
            return;
        }
        let (own, other) = (usize::from(self.turn) * 7, usize::from(1 - self.turn) * 7);
        let mut enemy = 0;
        // The squares with something that each kind beats
        let mut prey = [0; 7];
        for k in 0..7 {
            let at = self.pieces[other + k];
            enemy |= at;
            for (hunter, squares) in prey.iter_mut().enumerate() {
                if PREY[hunter] >> k & 1 == 1 {
                    *squares |= at;
                }
            }
        }
        for (k, squares) in prey.iter().enumerate() {
            each(self.pieces[own + k], |from| each(shape.near[usize::from(from)] & squares, |to| f(Move { from, to })));
        }
        let cannons = self.pieces[own + Kind::Cannon as usize];
        if cannons != 0 {
            let occupied = enemy | self.army(self.turn) | self.hidden;
            each(cannons, |from| each(shape.jumps(from, occupied) & enemy, |to| f(Move { from, to })));
        }
    }

    /// Calls `f` with every step to an empty square.
    pub fn steps(&self, shape: &Shape, mut f: impl FnMut(Move)) {
        if self.turn == NOBODY {
            return;
        }
        let free = shape.all & !self.occupied();
        each(self.army(self.turn), |from| each(shape.near[usize::from(from)] & free, |to| f(Move { from, to })));
    }

    /// Calls `f` with every piece that can be turned over.
    pub fn flips(&self, mut f: impl FnMut(Move)) {
        each(self.hidden, |square| f(Move::flip(square)));
    }

    pub fn moves(&self, shape: &Shape) -> Vec<Move> {
        let mut moves = Vec::with_capacity(48);
        self.captures(shape, |m| moves.push(m));
        self.steps(shape, |m| moves.push(m));
        self.flips(|m| moves.push(m));
        moves
    }

    /// Whether the colour whose turn it is cannot do anything, and has lost
    pub fn stuck(&self, shape: &Shape) -> bool {
        let mut some = self.hidden != 0;
        if !some {
            self.steps(shape, |_| some = true);
        }
        if !some {
            self.captures(shape, |_| some = true);
        }
        !some
    }

    /// Steps or captures. The move must be one that the rules allow.
    pub fn go(&mut self, m: Move) {
        debug_assert!(!m.is_flip());
        let (from, to) = (usize::from(m.from), usize::from(m.to));
        let (mover, there) = (self.board[from], self.board[to]);
        self.quiet = self.quiet.saturating_add(1);
        if there != EMPTY {
            self.pieces[usize::from(there)] &= !(1 << to);
            self.quiet = 0;
        }
        self.pieces[usize::from(mover)] ^= 1 << from | 1 << to;
        self.board[from] = EMPTY;
        self.board[to] = mover;
        self.turn = 1 - self.turn;
    }

    /// Turns over the piece on a square, and it is this one. There must be one left.
    pub fn turn_over(&mut self, square: u8, piece: Piece) {
        debug_assert!(self.hidden >> square & 1 == 1 && self.left[usize::from(piece)] > 0);
        self.hidden &= !(1 << square);
        self.left[usize::from(piece)] -= 1;
        self.pieces[usize::from(piece)] |= 1 << square;
        self.board[usize::from(square)] = piece;
        self.quiet = 0;
        // Who turns over the first piece has its colour, so the other one is next.
        self.turn = if self.turn == NOBODY { 1 - colour(piece) } else { 1 - self.turn };
    }
}

/// Calls `f` with every square of a set.
#[inline]
pub fn each(mut set: Set, mut f: impl FnMut(u8)) {
    while set != 0 {
        f(set.trailing_zeros() as u8);
        set &= set - 1;
    }
}
