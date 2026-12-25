import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { Ask, Engine } from '../src/engine.ts';
import { BIG, type Board, EMPTY, HIDDEN, LIMIT, type Move, SMALL, type Turn, draw, fraction, hidden, ledger, quiet, shares, start } from '../src/game.ts';
import { type Judge, opinion, truth } from '../src/judge.ts';

const root = new URL('../../', import.meta.url);
const module = new WebAssembly.Module(readFileSync(new URL('target/wasm32-unknown-unknown/wasm/web.wasm', root)));

function dice(seed: number): () => number {
    let n = seed;
    return () => (n = (n * 16807) % 2147483647) / 2147483647;
}

/** A whole game, with somebody who does anything against somebody who does what the judge thinks best */
async function game(engine: Engine, judge: Judge, board: Board, random: () => number): Promise<{ turns: Turn[]; result: number }> {
    let p = start(board);
    const turns: Turn[] = [];
    for (;;) {
        const player = (turns.length % 2) as 0 | 1;
        const view = await judge.look(p);
        if (view.stuck) return { turns, result: player === 0 ? -1 : 1 };
        if (quiet(p) >= LIMIT) return { turns, result: 0 };
        const all = engine.ask(Ask.moves, p);
        const any = Math.floor((random() * all.length) / 2);
        const move: Move = player === 0 ? { from: all[2 * any]!, to: all[2 * any + 1]! } : view.best;
        const worth = await judge.worth(p, view, move);
        const flip = move.from === move.to;
        const piece = flip ? draw(p, random) : p[move.from]!;
        const next = Array.from(engine.ask(Ask.go, [...p, move.from, move.to, piece]));
        const given = flip ? await judge.given(next, view) : worth;
        turns.push({ before: p, player, move, piece, taken: flip ? EMPTY : p[move.to]!, best: view.best, hope: Math.max(view.worth, worth), worth, given });
        p = next;
    }
}

const near = (a: number, b: number, by: number): void => assert.ok(Math.abs(a - b) <= by, `${a} is not ${b}`);

test('with the truth, luck and mistakes explain a result completely', async () => {
    const engine = new Engine(module);
    engine.ask(Ask.open, [2, 3]);
    const judge = truth(async (what, numbers) => engine.ask(what, numbers));
    const board: Board = { rows: 2, columns: 3, army: [1, 1, 0, 0, 0, 0, 1] };
    let decided = 0;
    for (let seed = 1; seed <= 60; seed++) {
        const { turns, result } = await game(engine, judge, board, dice(seed));
        const l = ledger(turns, 1, -result);
        near(l.begin, 50 + (50 * 23) / 360, 1e-9);
        near(l.myMistakes, 0, 1e-9);
        assert.ok(l.itsMistakes >= 0);
        if (result) {
            near(l.doubt, 0, 1e-9);
            decided++;
        }
    }
    assert.ok(decided > 30, `${decided}`);
});

test('the engine plays a game on the big board', async () => {
    const engine = new Engine(module);
    const net = readFileSync(new URL('nets/4x8.net', root));
    assert.equal(engine.ask(Ask.open, [BIG.rows, BIG.columns, ...net])[0], 1);
    const judge = opinion(async (what, numbers) => engine.ask(what, numbers), 1000);
    let won = 0;
    for (let seed = 1; seed <= 3; seed++) {
        const { turns, result } = await game(engine, judge, BIG, dice(seed));
        const l = ledger(turns, 1, -result);
        // Where the judge changed its mind: from what a turn left behind to what it said before the next one, or to the result
        const mine = (t: Turn): number => (t.player === 1 ? 1 : -1);
        const jumps = turns.map((t, i) => (turns[i + 1] ? mine(turns[i + 1]!) * turns[i + 1]!.hope : -result) - mine(t) * t.given);
        near(l.doubt, 50 * jumps.reduce((a, b) => a + b, 0), 1e-9);
        assert.ok(l.itsMistakes > -l.myMistakes, 'who moves at random makes the greater mistakes');
        won += Number(result === -1);
    }
    assert.ok(won >= 2, `${won}`);
});

test('a flip has no luck on average, and page and engine count the same quiet turns', async () => {
    const engine = new Engine(module);
    engine.ask(Ask.open, [BIG.rows, BIG.columns, ...readFileSync(new URL('nets/4x8.net', root))]);
    const judge = opinion(async (what, numbers) => engine.ask(what, numbers), 3000);
    // Red general and cannon against black general and horse, the first `down` of them face down
    const pieces = [[0, 6], [9, 13], [20, 1], [27, 9]] as const;
    for (const down of [1, 2, 3]) {
        const board = Array<number>(32).fill(EMPTY);
        const bag = Array<number>(14).fill(0);
        pieces.forEach(([square, piece], i) => {
            board[square] = i < down ? HIDDEN : piece;
            if (i < down) bag[piece]!++;
        });
        const p = [...board, ...bag, 0, 0];
        const view = await judge.look(p);
        let mean = 0;
        for (let piece = 0; piece < 14; piece++)
            if (bag[piece]) mean += (await judge.given(Array.from(engine.ask(Ask.go, [...p, 0, 0, piece])), view)) / down;
        near(50 * mean, 50 * (await judge.worth(p, view, { from: 0, to: 0 })), 0.01);
    }
    // A red general next to a black soldier, and everything else face down
    const p = [...start(BIG)];
    [p[0], p[1], p[32 + 6], p[32 + 7], p[46]] = [6, 7, 0, 4, 0];
    const at = (turns: number): number => engine.ask(Ask.stand, [...p.slice(0, 47), turns, 2])[0]!;
    assert.equal(at(LIMIT), 0);
    assert.notEqual(at(LIMIT - 1), 0);
});

test('chance turns over every piece equally often', () => {
    const random = dice(9);
    const seen = new Map<number, number>();
    for (let i = 0; i < 32000; i++) {
        const piece = draw(start(BIG), random);
        seen.set(piece, (seen.get(piece) ?? 0) + 1);
    }
    for (const [piece, n] of seen) near(n / 1000, BIG.army[piece % 7]!, 0.25);
    assert.equal(seen.size, 14);
    assert.equal(hidden(start(SMALL)), 8);
});

test('the points of both add up to 100', () => {
    for (let now = 0; now <= 100; now += 0.5) {
        const [mine, its] = shares(now);
        assert.equal(mine + its, 100);
        near(mine, now, 0.5);
    }
});

test('fractions', () => {
    assert.deepEqual([fraction(64, 40320), fraction(-2, 2), fraction(0, 6), fraction(-347 * 14, 40320)], ['1/630', '-1', '0', '-347/2880']);
});
