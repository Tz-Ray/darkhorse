import engineText from 'virtual:engine';
import netText from 'virtual:net';
import { Ask } from './engine.ts';
import {
    BIG, type Board, EMPTY, GLYPHS, HIDDEN, KINDS, LIMIT, type Ledger, type Move, type Position, SMALL, type Turn,
    colour, draw, fraction, hidden, ledger, left, luck, mistake, nameOf, place, points, quiet, same, shares, start, turnOf,
} from './game.ts';
import { type Asker, type Judge, type View, opinion, truth } from './judge.ts';
import Mind from './worker.ts?worker&inline';

const $ = <T extends Element = HTMLElement>(id: string): T => document.getElementById(id) as unknown as T;
const pause = (ms: number): Promise<void> => new Promise((done) => setTimeout(done, ms));

/** So many positions the judge of the big board looks at for each turn */
const CARE = 20_000;
/** All positions of the small game */
const ALL = 9_044_106;

// The engine, on a thread of its own for each board

const unpack = async (text: string): Promise<Uint8Array<ArrayBuffer>> => {
    const bytes = Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
    return new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream('deflate-raw'))).arrayBuffer());
};
const engine = unpack(engineText).then((bytes) => WebAssembly.compile(bytes));

function hire(opening: () => Promise<number[]>, progress: (positions: number) => void, stopped: () => void): Asker {
    const worker = new Mind();
    const waiting: ((answer: Float64Array) => void)[] = [];
    worker.onmessage = ({ data }: MessageEvent<Float64Array | number>) => (typeof data === 'number' ? progress(data) : waiting.shift()!(data));
    worker.onerror = stopped;
    const send = (what: number, numbers: readonly number[]): Promise<Float64Array> =>
        new Promise((done) => {
            waiting.push(done);
            worker.postMessage({ what, numbers: Float64Array.from(numbers) });
        });
    const ready = (async () => {
        worker.postMessage({ module: await engine });
        await send(Ask.open, await opening());
    })();
    return async (what, numbers) => {
        await ready;
        return send(what, numbers);
    };
}

interface Room {
    board: Board;
    ask: Asker;
    judge: Judge;
    exact: boolean;
}
const rooms: { big?: Room; small?: Room } = {};
/** Whether the small game is solved already */
let solved = false;

/** The engine of a board has failed. Whoever plays there has to know; the other board can go on. */
function stopped(which: 'big' | 'small'): void {
    delete rooms[which];
    if (kind !== which) return;
    $('wait').hidden = true;
    $('say').textContent = 'The engine has stopped. Please start a new game.';
}

/** Solves the small game while the big one is played, so that nobody has to wait for it. */
function ahead(): void {
    if (rooms.small) return;
    void room('small')
        .judge.look(start(SMALL))
        .then(() => (solved = true));
}

function room(kind: 'big' | 'small'): Room {
    if (kind === 'big') {
        return (rooms.big ??= (() => {
            const ask = hire(async () => [BIG.rows, BIG.columns, ...(await unpack(netText))], () => {}, () => stopped('big'));
            return { board: BIG, ask, judge: opinion(ask, CARE), exact: false };
        })());
    }
    return (rooms.small ??= (() => {
        const ask = hire(async () => [SMALL.rows, SMALL.columns], solving, () => stopped('small'));
        return { board: SMALL, ask, judge: truth(ask), exact: true };
    })());
}

// The game

interface Game extends Room {
    p: Position;
    turns: Turn[];
    /** 0: I begin. */
    me: 0 | 1;
    /** What the game is worth to me now, or its result */
    now: number;
    over: boolean;
    view?: View;
}
let game: Game;
let kind: 'big' | 'small' = 'big';
let begins: 0 | 1 = 0;
let auto = false;
/** The turn that is looked at again, if any */
let past: number | undefined;
let held: number | undefined;
let targets: Move[] = [];
let choose: ((move: Move) => void) | undefined;
let hinting = false;

const player = (g: Game): 0 | 1 => (g.turns.length % 2) as 0 | 1;
const mine = (g: Game): boolean => player(g) === g.me;

async function play(): Promise<void> {
    const g: Game = { ...room(kind), p: start(kind === 'big' ? BIG : SMALL), turns: [], me: begins, now: 0, over: false };
    game = g;
    past = undefined;
    hinting = false;
    choose = undefined;
    lay(g.board);
    $('wait').hidden = !g.exact || solved;
    show();
    for (;;) {
        // The moves first: whoever plays need not wait for the judge.
        const [asked, looking] = [g.ask(Ask.moves, g.p), g.judge.look(g.p)];
        const moves = Array.from(await asked);
        if (game !== g) return;
        const all: Move[] = moves.flatMap((from, i) => (i % 2 ? [] : [{ from, to: moves[i + 1]! }]));
        const begun = performance.now();
        const picking = mine(g) && !auto && all.length && quiet(g.p) < LIMIT ? pick(all) : undefined;
        const view = await looking;
        if (game !== g) return;
        $('wait').hidden = true;
        if (g.exact) solved = true;
        else ahead();
        const sign = mine(g) ? 1 : -1;
        if (view.stuck || quiet(g.p) >= LIMIT) {
            g.now = view.stuck ? -sign : 0;
            g.over = true;
            show();
            return;
        }
        g.view = view;
        g.now = sign * view.worth;
        go_on();
        show();
        let move: Move;
        if (picking) {
            move = await picking;
        } else {
            const level = Number($<HTMLSelectElement>('level').value);
            if (g.exact || mine(g)) move = view.best;
            else {
                const [from, to] = Array.from(await g.ask(Ask.think, [...g.p, level]));
                move = { from: from!, to: to! };
            }
            await pause(Math.max(0, (auto ? 350 : 650) - (performance.now() - begun)));
        }
        if (game !== g) return;
        await make(g, view, move);
        if (game !== g) return;
    }
}

async function make(g: Game, view: View, move: Move): Promise<void> {
    const before = g.p;
    const flip = move.from === move.to;
    // Chance speaks here, and not in the engine: it cannot know what will turn up.
    const piece = flip ? draw(before) : before[move.from]!;
    const [worth, next] = await Promise.all([g.judge.worth(before, view, move), g.ask(Ask.go, [...before, move.from, move.to, piece])]);
    const p = Array.from(next);
    const given = flip ? await g.judge.given(p, view) : worth;
    if (game !== g) return;
    const who = player(g);
    g.turns.push({ before, player: who, move, piece, taken: flip ? EMPTY : before[move.to]!, best: view.best, hope: Math.max(view.worth, worth), worth, given });
    g.p = p;
    g.now = (who === g.me ? 1 : -1) * given;
    delete g.view;
    hinting = false;
    show();
}

function pick(all: Move[]): Promise<Move> {
    targets = all;
    return new Promise((done) => {
        choose = (move) => {
            choose = undefined;
            held = undefined;
            targets = [];
            done(move);
        };
        // The page says "Your turn" already, so the squares have to be open, unless the small game is still being solved.
        if ($('wait').hidden) draw_board();
    });
}

/** "Play for me" chooses as soon as the game waits for my move and the judge has found the best one. */
function go_on(): void {
    if (auto && choose && game.view) choose(game.view.best);
}

function click(square: number): void {
    if (past !== undefined || !choose || cells[square]!.getAttribute('aria-disabled') === 'true') return;
    const flip = targets.find((m) => m.from === square && m.to === square);
    const go = targets.find((m) => m.from === held && m.to === square);
    if (go && held !== undefined) return choose(go);
    if (flip) return choose(flip);
    held = held === square || !targets.some((m) => m.from === square) ? undefined : square;
    draw_board();
}

// The board

let cells: HTMLButtonElement[] = [];
interface Disc {
    at: HTMLElement;
    what: number;
    square: number;
}
let discs: Disc[] = [];

function lay(board: Board): void {
    const at = $('board');
    at.style.setProperty('--rows', `${board.rows}`);
    at.style.setProperty('--columns', `${board.columns}`);
    const count = board.rows * board.columns;
    cells = Array.from({ length: count }, (_, s) => {
        const cell = document.createElement('button');
        cell.type = 'button';
        cell.className = 'cell';
        put(cell, s, board);
        cell.onclick = () => click(s);
        return cell;
    });
    discs = [];
    const arrow = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    arrow.id = 'arrow';
    arrow.setAttribute('viewBox', `0 0 ${board.columns * 100} ${board.rows * 100}`);
    at.replaceChildren(...cells, arrow);
}

function put(at: HTMLElement, square: number, { rows, columns }: Board): void {
    at.style.left = `${(100 * (square % columns)) / columns}%`;
    at.style.top = `${(100 * Math.floor(square / columns)) / rows}%`;
}

function disc(what: number, square: number): Disc {
    const at = document.createElement('div');
    at.className = 'piece';
    at.innerHTML = '<div class="disc"><div class="face"></div><div class="face front"><span class="glyph"></span><span class="rank"></span></div></div>';
    put(at, square, game.board);
    $('board').append(at);
    const d = { at, what: HIDDEN, square };
    if (what !== HIDDEN) reveal(d, what);
    return d;
}

function reveal(d: Disc, what: number): void {
    d.what = what;
    d.at.classList.add('up', colour(what) ? 'black' : 'red');
    d.at.querySelector('.glyph')!.textContent = GLYPHS[what]!;
    d.at.querySelector('.rank')!.textContent = `${(what % 7) + 1}`;
}

/** Moves the discs to where a position has them. The last move, if there is one, says which one went where. */
function arrange(p: Position, move?: Move): void {
    const at = (s: number): Disc | undefined => discs.find((d) => d.square === s);
    if (move && move.from !== move.to && at(move.from) && p[move.from] === EMPTY && at(move.from)!.what === p[move.to]) {
        const taken = at(move.to);
        if (taken) remove(taken);
        const mover = at(move.from)!;
        mover.square = move.to;
        put(mover.at, move.to, game.board);
    }
    cells.forEach((_, s) => {
        const [want, here] = [p[s]!, at(s)];
        if (here && here.what !== want && !(here.what === HIDDEN && want < EMPTY)) remove(here, true);
        const now = at(s);
        if (want === EMPTY) {
            if (now) remove(now, true);
        } else if (!now) discs.push(disc(want, s));
        else if (now.what !== want) reveal(now, want);
    });
}

function remove(d: Disc, soon = false): void {
    discs = discs.filter((x) => x !== d);
    d.square = -1;
    if (soon) return d.at.remove();
    d.at.classList.add('gone');
    setTimeout(() => d.at.remove(), 300);
}

const middle = (s: number): [number, number] => [100 * (s % game.board.columns) + 50, 100 * Math.floor(s / game.board.columns) + 50];

function mark(move: Move, colours: string, dash = ''): string {
    const [[x, y], [u, v]] = [middle(move.from), middle(move.to)];
    const wide = 8 * (game.board.columns / BIG.columns);
    if (move.from === move.to) return `<circle cx="${x}" cy="${y}" r="45" fill="none" stroke="${colours}" stroke-width="${wide}" ${dash}/>`;
    const far = Math.hypot(u - x, v - y);
    const [a, b] = [(u - x) / far, (v - y) / far];
    const [ex, ey] = [u - 12 * a, v - 12 * b];
    const head = `${u},${v} ${ex - 18 * a - 15 * b},${ey - 18 * b + 15 * a} ${ex - 18 * a + 15 * b},${ey - 18 * b - 15 * a}`;
    return `<line x1="${x}" y1="${y}" x2="${ex - 14 * a}" y2="${ey - 14 * b}" stroke="${colours}" stroke-width="${wide}" stroke-linecap="round" ${dash}/><polygon points="${head}" fill="${colours}"/>`;
}

/** Where the last move came from: a line that ends at the disc and does not cover it */
function trace({ from, to }: Move): string {
    const [[x, y], [u, v]] = [middle(from), middle(to)];
    const far = Math.hypot(u - x, v - y);
    const [a, b] = [(u - x) / far, (v - y) / far];
    return `<circle cx="${x}" cy="${y}" r="9" fill="#ffd257"/><line x1="${x}" y1="${y}" x2="${u - 47 * a}" y2="${v - 47 * b}" stroke="#ffd257" stroke-width="6"/><circle cx="${u}" cy="${v}" r="44" fill="none" stroke="#ffd257" stroke-width="5"/>`;
}

function draw_board(): void {
    const g = game;
    const turn = past === undefined ? g.turns.at(-1) : g.turns[past];
    const p = past === undefined ? g.p : turn!.before;
    arrange(p, past === undefined ? turn?.move : undefined);
    discs.forEach((d) => d.at.classList.toggle('held', past === undefined && d.square === held));
    const open = past === undefined && choose ? targets : [];
    cells.forEach((cell, s) => {
        const target = held !== undefined && open.some((m) => m.from === held && m.to === s && m.from !== m.to);
        cell.classList.toggle('target', target);
        cell.classList.toggle('taken', target && p[s] !== EMPTY);
        // Not `disabled`: the keyboard would lose its place on the board after every move.
        cell.setAttribute('aria-disabled', `${!target && !open.some((m) => m.from === s)}`);
        const what = p[s] === EMPTY ? 'empty' : p[s] === HIDDEN ? 'face down' : nameOf(p[s]!);
        cell.setAttribute('aria-label', `${place(s, g.board)}, ${what}${target ? ', go here' : ''}`);
    });
    const marks: string[] = [];
    if (past !== undefined) {
        marks.push(mark(turn!.move, same(turn!.move, turn!.best) ? '#ffd257' : '#ff8a4f'));
        if (!same(turn!.move, turn!.best) && mistake(turn!) >= 0.05) marks.push(mark(turn!.best, '#ffd257', 'stroke-dasharray="10 8"'));
    } else if (hinting && g.view) marks.push(mark(g.view.best, '#ffd257'));
    else if (turn && turn.player !== g.me && !g.over && turn.move.from !== turn.move.to && held === undefined) marks.push(trace(turn.move));
    $('arrow').innerHTML = marks.join('');
}

// Beside the board

const signed = (n: number): string => (Math.abs(n) < 0.05 ? '0' : `${n > 0 ? '+' : '−'}${Math.abs(n).toFixed(1)}`);

function solving(positions: number): void {
    const at = $('wait');
    at.querySelector('span')!.textContent = `Solving the whole small game: ${(positions / 1e6).toFixed(1)} of ${(ALL / 1e6).toFixed(1)} million positions`;
    at.querySelector('progress')!.value = positions / ALL;
}

function what_happened(t: Turn, board: Board): string {
    if (t.move.from === t.move.to) return `${place(t.move.from, board)} is the ${nameOf(t.piece)}`;
    const way = `${place(t.move.from, board)} to ${place(t.move.to, board)}`;
    return t.taken === EMPTY ? way : `${KINDS[t.piece % 7]} takes ${KINDS[t.taken % 7]}, ${place(t.move.to, board)}`;
}

function sentence(g: Game): string {
    if (past !== undefined) {
        const t = g.turns[past]!;
        const lost = mistake(t);
        const who = t.player === g.me ? 'You' : 'It';
        const exact = g.exact && lost > 0 ? ` (${worth_text(t.worth, t.before)} instead of ${worth_text(t.hope, t.before)})` : '';
        if (lost < 0.05) return `Turn ${past + 1}: ${who.toLowerCase() === 'it' ? 'it' : 'you'} found the best move.`;
        return `Turn ${past + 1}: ${who.toLowerCase()} gave away ${lost.toFixed(1)} points${exact}. The dashed mark is better.`;
    }
    if (g.over) return g.now > 0 ? 'You win.' : g.now < 0 ? 'It wins.' : `A draw: ${LIMIT} turns without a capture or a flip.`;
    const side = turnOf(g.p) === 2 ? '' : ` You play ${mine(g) === (turnOf(g.p) === 0) ? 'red' : 'black'}.`;
    if (mine(g) && !auto) return turnOf(g.p) === 2 ? 'Turn over any piece. Its colour will be yours.' : `Your turn.${side}`;
    return auto ? `It plays for both.${side}` : `It is thinking.${side}`;
}

const worth_text = (value: number, p: Position): string => {
    let below = 1;
    for (let i = 2; i <= hidden(p); i++) below *= i;
    return fraction(Math.round(value * below), below).replace('-', '−');
};

function show(): void {
    const g = game;
    draw_board();
    $('say').textContent = $('wait').hidden || !g.exact ? sentence(g) : '';
    const now = points(g.now);
    const [you, it] = shares(now);
    $('mine').hidden = now < 0.5;
    $('its').hidden = now > 99.5;
    $('mine').style.flexBasis = `${now}%`;
    $('its').style.flexBasis = `${100 - now}%`;
    $('mine').textContent = now >= 15 ? `You ${you}` : '';
    $('its').textContent = now <= 85 ? `It ${it}` : '';
    $('meter').setAttribute('aria-label', `You ${you} points, it ${it}`);
    curve(g);
    reasons(ledger(g.turns, g.me, g.now), g);
    turns(g);
    count(past === undefined ? g.p : g.turns[past]!.before, g.board);
    $<HTMLButtonElement>('hint').disabled = !(choose && g.view) || past !== undefined;
    $('strength').hidden = g.exact;
}

function reasons(l: Ledger, g: Game): void {
    const rows: [string, number, string][] = [
        ['Your luck', l.myLuck, ''],
        ['Its luck', l.itsLuck, ''],
        ['Your mistakes', l.myMistakes, 'slip'],
        ['Its mistakes', l.itsMistakes, 'slip'],
    ];
    if (!g.exact || Math.abs(l.doubt) >= 0.05) rows.push([g.exact ? 'The clock (40 turns)' : 'Misjudged', l.doubt, 'doubt']);
    const most = Math.max(25, ...rows.map(([, n]) => Math.abs(n)));
    const bar = (n: number): string => `<span class="bar"><i class="${n < 0 ? 'down' : 'up'}" data-width="${(50 * Math.abs(n)) / most}"></i></span>`;
    $('ledger').innerHTML = [
        `<tr><td>At the beginning</td><td></td><td>${l.begin.toFixed(1)}</td></tr>`,
        ...rows.map(([name, n, type]) => `<tr class="${type}"><td>${name}</td><td>${bar(n)}</td><td>${signed(n)}</td></tr>`),
        `<tr class="sum"><td>${g.over ? 'Result' : 'Now'}</td><td></td><td>${l.end.toFixed(1)}</td></tr>`,
    ].join('');
    // The page allows no style in its markup, only from here.
    for (const at of $('ledger').querySelectorAll<HTMLElement>('[data-width]')) at.style.width = `${at.dataset['width']}%`;
    const scale = 'Points for you: a win is 100, a draw 50, a loss 0.';
    $('note').textContent = g.exact
        ? `${scale} ${$('wait').hidden ? 'This board is solved, so these numbers are exact.' : 'The real numbers come when this board is solved.'}`
        : `${scale} On this board they are estimates of a network that looks at ${CARE.toLocaleString('en')} positions; “misjudged” is where it changed its mind.`;
}

function curve(g: Game): void {
    const values = [...g.turns.map((t) => points((t.player === g.me ? 1 : -1) * t.hope)), points(g.now)];
    const [w, h, side, top] = [340, 110, 26, 8];
    const x = (i: number): number => side + ((w - side - 6) * i) / Math.max(12, values.length - 1);
    const y = (v: number): number => top + ((h - 2 * top) * (100 - v)) / 100;
    const lines = [0, 50, 100].map((v) => `<line x1="${side}" x2="${w}" y1="${y(v)}" y2="${y(v)}" stroke="#b5c5bc" stroke-width="1"/><text x="${side - 5}" y="${y(v) + 4}" text-anchor="end">${v}</text>`);
    const i = past ?? values.length - 1;
    $('curve').innerHTML = `${lines.join('')}<polyline points="${values.map((v, j) => `${x(j).toFixed(1)},${y(v).toFixed(1)}`).join(' ')}" fill="none" stroke="#1f5145" stroke-width="2" stroke-linejoin="round"/><circle cx="${x(i)}" cy="${y(values[i]!)}" r="4.5" fill="#1f5145" stroke="#eef3ef" stroke-width="2"/>`;
    const near = (e: MouseEvent): number => {
        const box = $('curve').getBoundingClientRect();
        const at = (((e.clientX - box.left) / box.width) * w - side) / (w - side - 6);
        return Math.min(values.length - 1, Math.max(0, Math.round(at * Math.max(12, values.length - 1))));
    };
    const curveAt = $('curve');
    curveAt.onmousemove = (e) => {
        const j = near(e);
        const t = g.turns[j];
        $('tip').textContent = t ? `Before turn ${j + 1}: ${values[j]!.toFixed(1)} points. Then ${what_happened(t, g.board)}.` : `Now: ${values[j]!.toFixed(1)} points`;
    };
    curveAt.onmouseleave = () => ($('tip').textContent = '');
    curveAt.onclick = (e) => {
        const j = near(e);
        review(j < g.turns.length ? j : undefined);
    };
}

function turns(g: Game): void {
    const list = $('turns');
    const focused = list.contains(document.activeElement) ? (document.activeElement as HTMLElement).dataset['turn'] : undefined;
    const part = (n: number, type: string, name: string): string => (Math.abs(n) >= 0.05 ? `<span class="${type}">${name} ${signed(n)}</span>` : '<span></span>');
    list.innerHTML = g.turns
        .map((t, i) => {
            const flip = t.move.from === t.move.to;
            return `<li><button type="button" data-turn="${i}" aria-pressed="${i === past}"><span class="n">${i + 1}</span><span>${t.player === g.me ? 'You' : 'It'}: ${what_happened(t, g.board)}</span>${flip ? part(luck(t), 'l', 'luck') : '<span></span>'}${part(-mistake(t), 'm', 'slip')}</button></li>`;
        })
        .join('');
    // The list is new, and the keyboard goes on where it was.
    if (focused) list.querySelector<HTMLElement>(`[data-turn="${focused}"]`)?.focus({ preventScroll: true });
    const at = list.querySelector<HTMLElement>('[aria-pressed="true"]')?.parentElement;
    list.scrollTop = at ? at.offsetTop - list.offsetTop - 90 : list.scrollHeight;
    $('back').hidden = past === undefined;
}

function review(turn: number | undefined): void {
    past = turn;
    held = undefined;
    show();
}

function count(p: Position, { army }: Board): void {
    const cells = [6, 5, 4, 3, 2, 1, 0].map((k) => {
        if (!army[k]) return '';
        const one = (piece: number): string => {
            const up = p.slice(0, 32).filter((w) => w === piece).length;
            return `<i class="${piece < 7 ? 'r' : ''} ${up + left(p, piece) ? '' : 'none'} glyph">${GLYPHS[piece]}</i>`;
        };
        const down = [left(p, k), left(p, k + 7)];
        return `<div>${one(k)} ${one(k + 7)}<b>${k + 1} ${KINDS[k]}</b><span>${down[0]} + ${down[1]}</span></div>`;
    });
    $('pieces').innerHTML = cells.join('');
    $('pieces').style.gridTemplateColumns = `repeat(${army.filter(Boolean).length}, minmax(0, 1fr))`;
}

// Buttons

$('turns').onclick = (e) => {
    const at = (e.target as Element).closest<HTMLElement>('[data-turn]');
    if (at) review(Number(at.dataset['turn']) === past ? undefined : Number(at.dataset['turn']));
};
$('back').onclick = () => {
    review(undefined);
    $('turns').focus({ preventScroll: true }); // for this button is gone now
};
$('new').onclick = () => {
    begins = begins ? 0 : 1;
    void play();
};
$('hint').onclick = () => {
    hinting = true;
    draw_board();
};
$('auto').onclick = () => {
    auto = !auto;
    $('auto').setAttribute('aria-pressed', `${auto}`);
    go_on();
    if (auto && game.over) void play();
    else show();
};
for (const k of ['big', 'small'] as const) {
    $(k).onclick = () => {
        kind = k;
        begins = 0;
        for (const other of ['big', 'small'] as const) $(other).setAttribute('aria-pressed', `${other === k}`);
        void play();
    };
}

void play();
