import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { Ask, Engine } from '../src/engine.ts';
import { BIG, type Board, EMPTY, LIMIT, type Move, SMALL, type Turn, draw, fraction, hidden, ledger, quiet, start } from '../src/game.ts';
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
        near(l.begin + l.myLuck + l.itsLuck + l.myMistakes + l.itsMistakes + l.doubt, l.end, 1e-9);
        assert.ok(l.itsMistakes > -l.myMistakes, 'who moves at random makes the greater mistakes');
        won += Number(result === -1);
    }
    assert.ok(won >= 2, `${won}`);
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

test('fractions', () => {
    assert.deepEqual([fraction(64, 40320), fraction(-2, 2), fraction(0, 6), fraction(-347 * 14, 40320)], ['1/630', '-1', '0', '-347/2880']);
});
