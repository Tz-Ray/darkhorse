/// <reference lib="webworker" />
import { Engine } from './engine.ts';

const page = self as unknown as DedicatedWorkerGlobalScope;
let engine: Engine | undefined;
let last = 0;

page.onmessage = ({ data }: MessageEvent<{ module: WebAssembly.Module } | { what: number; numbers: Float64Array }>) => {
    if ('module' in data) {
        engine = new Engine(data.module, (positions) => {
            const now = performance.now();
            if (now - last < 80) return;
            last = now;
            page.postMessage(positions);
        });
    } else {
        // If this fails, the page hears of it as an error of the worker.
        const answer = engine!.ask(data.what, data.numbers);
        page.postMessage(answer, [answer.buffer]);
    }
};
