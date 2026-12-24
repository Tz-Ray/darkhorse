/** What can be asked. The numbers are those of `answer` in crates/web. */
export const Ask = { open: 0, moves: 1, go: 2, think: 3, worth: 4, stand: 5, truth: 6, end: 7 } as const;

interface Exports {
    memory: WebAssembly.Memory;
    room(length: number): number;
    ask(what: number): number;
    answer(): number;
}

/** The engine on this thread */
export class Engine {
    private readonly at: Exports;
    /** `progress` hears how many positions of a small board have been solved. */
    constructor(module: WebAssembly.Module, progress: (positions: number) => void = () => {}) {
        this.at = new WebAssembly.Instance(module, { page: { progress } }).exports as unknown as Exports;
    }

    ask(what: number, numbers: ArrayLike<number> = []): Float64Array<ArrayBuffer> {
        const { at } = this;
        const room = at.room(numbers.length);
        new Float64Array(at.memory.buffer, room, numbers.length).set(numbers);
        const length = at.ask(what);
        return new Float64Array(at.memory.buffer, at.answer(), length).slice();
    }
}
