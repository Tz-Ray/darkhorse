/** Uses the finished page like a visitor who has opened web/dist/index.html as a file. Needs `npm run build` first, and Chrome or Chromium. */

import assert from 'node:assert/strict';
import { type ChildProcess, spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';

const page = new URL('../dist/index.html', import.meta.url);
const chrome = [process.env['CHROME'], 'google-chrome', 'chromium', 'chromium-browser'].find((name) => name && spawnSync(name, ['--version']).status === 0);
// Where the checks run there has to be a browser. On other computers these tests may be left out.
const skip = !chrome && !process.env['CI'] && 'there is no Chrome or Chromium here';

let browser: ChildProcess;
let folder: string;
let socket: WebSocket;
const waiting: ((answer: { result: Record<string, unknown> }) => void)[] = [];
const problems: string[] = [];

const call = (method: string, params: object = {}): Promise<Record<string, unknown>> =>
    new Promise((done) => {
        socket.send(JSON.stringify({ id: waiting.push(({ result }) => done(result)) - 1, method, params }));
    });

/** What an expression is on the page */
async function get<T>(expression: string): Promise<T> {
    const { result, exceptionDetails } = (await call('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })) as { result: { value: T }; exceptionDetails?: object };
    assert.ok(!exceptionDetails, `${expression}: ${JSON.stringify(exceptionDetails)}`);
    return result.value;
}

async function until(expression: string, seconds = 60): Promise<void> {
    const end = Date.now() + 1000 * seconds;
    while (!(await get(`Boolean(${expression})`))) {
        if (Date.now() > end) assert.fail(`not after ${seconds} seconds: ${expression}. The page says "${await get('window.say?.textContent')}"`);
        await new Promise((done) => setTimeout(done, 20));
    }
}

/** Opens the page. The script runs before the page's own ones, and `ready` in it right after them. Nobody waits for the engine to look thoughtful. */
async function open(script = 'function ready() {}'): Promise<void> {
    const source = `{ const later = setTimeout; window.setTimeout = (f, ms) => later(f, ms / 50); } ${script}; addEventListener('DOMContentLoaded', () => ready());`;
    const { identifier } = await call('Page.addScriptToEvaluateOnNewDocument', { source });
    await call('Page.navigate', { url: page.href });
    await until(`document.readyState === 'complete' && window.say`);
    await call('Page.removeScriptToEvaluateOnNewDocument', { identifier });
}

async function enter(): Promise<void> {
    const key = { key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, text: '\r' };
    for (const type of ['keyDown', 'keyUp']) await call('Input.dispatchKeyEvent', { type, ...key });
}

const OPEN = `document.querySelectorAll('.cell:enabled:not([aria-disabled="true"])')`;
const TURNS = `document.querySelectorAll('[data-turn]').length`;
const MY_TURN = `!document.getElementById('hint').disabled`;
/** A line of the table that says what decided the game */
const row = (name: string): Promise<string | undefined> => get(`[...document.querySelectorAll('#ledger tr')].find((r) => r.cells[0].textContent === '${name}')?.cells[2].textContent`);

before(async () => {
    if (skip) return;
    assert.ok(chrome, 'no Chrome or Chromium: set CHROME to one');
    assert.ok(existsSync(page), 'run `npm run build` first');
    folder = mkdtempSync(join(tmpdir(), 'darkhorse-'));
    // It opens nothing but the page, and the machines that run the checks often allow no sandbox.
    browser = spawn(chrome, ['--headless=new', '--no-sandbox', '--remote-debugging-port=0', `--user-data-dir=${folder}`, '--no-first-run', 'about:blank']);
    const address = await new Promise<string>((done) => {
        let said = '';
        browser.stderr!.on('data', (text) => {
            said += text;
            const found = /ws:\/\/([^/]+)/.exec(said);
            if (found) done(found[1]!);
        });
    });
    const tabs = (await (await fetch(`http://${address}/json`)).json()) as { type: string; webSocketDebuggerUrl: string }[];
    socket = new WebSocket(tabs.find((tab) => tab.type === 'page')!.webSocketDebuggerUrl);
    await new Promise((done) => (socket.onopen = done));
    socket.onmessage = ({ data }) => {
        const message = JSON.parse(String(data));
        if (message.id !== undefined) waiting[message.id]!(message);
        else if (message.method === 'Runtime.exceptionThrown') problems.push(JSON.stringify(message.params.exceptionDetails));
    };
    await call('Page.enable');
    await call('Runtime.enable');
});

after(async () => {
    if (skip || !browser) return;
    // Not only `exit`: its other processes still write into the folder for a moment, and `close` comes when they are gone, too.
    const gone = new Promise((done) => browser.once('close', done));
    browser.kill();
    await gone;
    rmSync(folder, { recursive: true, force: true, maxRetries: 5 });
});

test('the big board: squares open before the judge has spoken, and the keyboard keeps its place', { skip }, async () => {
    // When the first square opens: may a hint be asked for already?
    await open(`function ready() { new MutationObserver(() => { if (window.hintToo === undefined && ${OPEN}.length) window.hintToo = ${MY_TURN}; }).observe(board, { subtree: true, attributes: true }); }`);
    await until(MY_TURN);
    assert.equal(await get(`${OPEN}.length`), 32);
    assert.equal(await get('window.hintToo'), false, 'the squares have to be open first');

    await get(`document.querySelectorAll('.cell')[12].focus()`);
    await enter();
    await until(`${TURNS} >= 2 && ${MY_TURN}`);
    assert.match(await get('String(document.activeElement.ariaLabel)'), /^e2, /);

    // The frame around the chosen square is as bright on a square that nobody can use now.
    const closed = `document.querySelector('.cell[aria-disabled="true"]')`;
    if (await get(`Boolean(${closed})`)) assert.equal(await get(`(${closed}.focus(), getComputedStyle(${closed}).opacity)`), '1');

    // Look at the first turn again, and go back
    await get(`document.querySelector('[data-turn="0"]').focus()`);
    await enter();
    assert.match(await get('say.textContent'), /^Turn 1/);
    assert.equal(await get('document.activeElement.dataset.turn'), '0');
    await get(`back.focus()`);
    await enter();
    assert.match(await get('say.textContent'), /^Your turn/);
    assert.equal(await get('document.activeElement.id'), 'turns');
    assert.deepEqual(problems, []);
});

test('the small board: "Play for me" while it is being solved, and what is left of the game', { skip }, async () => {
    await open(`function ready() { small.click(); }`);
    await until(`wait.textContent.startsWith('Solving')`);
    assert.match(await get('note.textContent'), /come when this board is solved/);
    await get('auto.click()');
    await until('wait.hidden', 600); // seconds, if the computer has nothing else to do
    await until(`/win|draw/.test(say.textContent)`);
    const turns = await get<number>(TURNS);
    assert.ok(turns > 2, `${turns}`);
    await get('auto.click()');
    assert.equal(await get(TURNS), turns, 'the game is still there');
    assert.match(await get('note.textContent'), /these numbers are exact/);
    assert.match(await get('say.textContent'), /win|draw/);

    // 50 + 50/630 points for whoever begins, before the first turn and after it
    await get('small.click()');
    await until(MY_TURN);
    assert.deepEqual([await row('At the beginning'), await row('Now'), await get(TURNS)], ['50.1', '50.1', 0]);
    await get(`${OPEN}[1].click()`);
    await until(`${TURNS} >= 1`);
    assert.equal(await row('At the beginning'), '50.1');
    assert.deepEqual(problems, []);
});

test('the board can be seen in a low window', { skip }, async () => {
    for (const [width, height] of [[998, 368], [1280, 330], [1440, 900]]) {
        await call('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
        const wide = await get<number>('board.offsetWidth');
        assert.ok(wide >= 320, `${wide} pixels at ${width} x ${height}`);
    }
});
