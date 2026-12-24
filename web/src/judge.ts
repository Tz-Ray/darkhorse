import { Ask } from './engine.ts';
import { type Move, type Position, hidden, same } from './game.ts';

export type Asker = (what: number, numbers: readonly number[]) => Promise<ArrayLike<number>>;

/** What a judge sees in a position. Values are for the one whose turn it is: 1 is a certain win, -1 a certain loss. */
export interface View {
    /** Nothing can be done: the one whose turn it is has lost. */
    stuck: boolean;
    best: Move;
    worth: number;
    /** What is known about every move: only on small boards */
    moves: { move: Move; above: number; below: number }[];
    depth: number;
}

export interface Judge {
    look(p: Position): Promise<View>;
    /** What a move is worth */
    worth(p: Position, view: View, move: Move): Promise<number>;
    /** What a position is worth to the one who has just turned a piece over; `view` is that of the position before */
    given(next: Position, view: View): Promise<number>;
}

const NONE: View = { stuck: true, best: { from: 0, to: 0 }, worth: -1, moves: [], depth: 0 };

/** Knows the truth about a small board. */
export function truth(ask: Asker): Judge {
    const look = async (p: Position): Promise<View> => {
        const [below, from, to, ...rest] = Array.from(await ask(Ask.truth, p));
        if (from === undefined) return NONE;
        const moves = Array.from({ length: rest.length / 3 }, (_, i) => ({ move: { from: rest[3 * i]!, to: rest[3 * i + 1]! }, above: rest[3 * i + 2]!, below: below! }));
        return { stuck: false, best: { from, to: to! }, worth: Math.max(...moves.map((m) => m.above)) / below!, moves, depth: Infinity };
    };
    return {
        look,
        worth: async (_, view, move) => {
            const m = view.moves.find((x) => same(x.move, move))!;
            return m.above / m.below;
        },
        given: async (next) => -(await look(next)).worth,
    };
}

/** Thinks about so many positions. A turn later, a value counts a little less (see crates/mind/src/search.rs). */
export function opinion(ask: Asker, positions: number): Judge {
    const LATER = 0.999;
    return {
        look: async (p) => {
            if (!(await ask(Ask.moves, p)).length) return NONE;
            const found = await ask(Ask.think, [...p, positions]);
            return { stuck: false, best: { from: found[0]!, to: found[1]! }, worth: found[2]!, moves: [], depth: found[3]! };
        },
        worth: async (p, view, move) => (same(move, view.best) ? view.worth : (await ask(Ask.worth, [...p, move.from, move.to, view.depth]))[0]!),
        given: async (next, view) => (hidden(next) || (await ask(Ask.moves, next)).length ? -LATER * (await ask(Ask.stand, [...next, view.depth - 2]))[0]! : 1),
    };
}
