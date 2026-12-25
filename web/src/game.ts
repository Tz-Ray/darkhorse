/** What the page has to know about the game. The rules themselves are in crates/banqi. */

export const EMPTY = 14;
export const HIDDEN = 15;
/** After so many turns without a capture or a flip, the game is a draw, unless the next one cannot move. */
export const LIMIT = 40;

/** 32 squares, how many of each of the 14 pieces are face down, whose turn it is (2 before the first flip), and the quiet turns */
export type Position = readonly number[];
const LEFT = 32;
const TURN = 46;
const QUIET = 47;

/** From the weakest to the strongest; first the red ones, then the black ones */
export const KINDS = ['soldier', 'cannon', 'horse', 'chariot', 'elephant', 'advisor', 'general'] as const;
export const GLYPHS = ['兵', '炮', '傌', '俥', '相', '仕', '帥', '卒', '包', '馬', '車', '象', '士', '將'] as const;
export const colour = (piece: number): 0 | 1 => (piece < 7 ? 0 : 1);
export const nameOf = (piece: number): string => `${piece < 7 ? 'red' : 'black'} ${KINDS[piece % 7]}`;

export interface Board {
    rows: number;
    columns: number;
    /** How many there are of each kind, for one colour */
    army: readonly number[];
}

export const BIG: Board = { rows: 4, columns: 8, army: [5, 2, 2, 2, 2, 2, 1] };
export const SMALL: Board = { rows: 2, columns: 4, army: [1, 1, 0, 0, 0, 1, 1] };

export function start({ rows, columns, army }: Board): Position {
    const board = Array.from({ length: 32 }, (_, s) => (s < rows * columns ? HIDDEN : EMPTY));
    return [...board, ...army, ...army, 2, 0];
}

export const left = (p: Position, piece: number): number => p[LEFT + piece]!;
export const hidden = (p: Position): number => p.slice(LEFT, TURN).reduce((a, b) => a + b, 0);
export const turnOf = (p: Position): number => p[TURN]!;
export const quiet = (p: Position): number => p[QUIET]!;
export const place = (square: number, { columns }: Board): string => `${'abcdefgh'[square % columns]}${Math.floor(square / columns) + 1}`;

/** A piece as chance turns it over: each of those that are face down is as likely as the others. */
export function draw(p: Position, random: () => number = Math.random): number {
    let n = Math.floor(random() * hidden(p));
    for (let piece = 0; piece < 14; piece++) {
        n -= left(p, piece);
        if (n < 0) return piece;
    }
    throw new Error('nothing is face down');
}

export interface Move {
    from: number;
    to: number;
}
export const same = (a: Move, b: Move): boolean => a.from === b.from && a.to === b.to;

/** Something that has happened. All values are for the one who did it: 1 is a certain win, -1 a certain loss. */
export interface Turn {
    before: Position;
    /** 0 for whoever began */
    player: 0 | 1;
    move: Move;
    /** Which piece moved or turned up, and which one was captured (or `EMPTY`) */
    piece: number;
    taken: number;
    best: Move;
    /** What the best move was worth, what this one was, and what it was after chance had spoken. */
    hope: number;
    worth: number;
    given: number;
}

/** What has decided a game, seen by one player, in points: 100 is a win, 50 a draw, 0 a loss. */
export interface Ledger {
    begin: number;
    myLuck: number;
    itsLuck: number;
    myMistakes: number;
    itsMistakes: number;
    /** What the judge changed its mind about. Nothing, if it knows the truth. */
    doubt: number;
    end: number;
}

export const points = (value: number): number => 50 + 50 * value;
/** The points of both as they are shown: whole numbers that add up to 100 */
export const shares = (mine: number): [number, number] => [Math.round(mine), 100 - Math.round(mine)];
export const mistake = (t: Turn): number => 50 * Math.max(0, t.hope - t.worth);
export const luck = (t: Turn): number => 50 * (t.given - t.worth);

/** `now` is what the game is worth to `me` at this moment, or its result. */
export function ledger(turns: readonly Turn[], me: 0 | 1, now: number): Ledger {
    const mine = (t: Turn): number => (t.player === me ? 1 : -1);
    const sum = (who: number, of: (t: Turn) => number): number => turns.filter((t) => mine(t) === who).reduce((a, t) => a + who * of(t), 0);
    const [first] = turns;
    const sums = {
        begin: first ? points(mine(first) * first.hope) : points(now),
        myLuck: sum(1, luck),
        itsLuck: sum(-1, luck),
        myMistakes: sum(1, (t) => -mistake(t)),
        itsMistakes: sum(-1, (t) => -mistake(t)),
    };
    const end = points(now);
    return { ...sums, doubt: end - Object.values(sums).reduce((a, b) => a + b, 0), end };
}

/** As a fraction in lowest terms */
export function fraction(above: number, below: number): string {
    let [a, b] = [Math.abs(above), below];
    while (b) [a, b] = [b, a % b];
    return below === a ? `${above / a}` : `${above / a}/${below / a}`;
}
