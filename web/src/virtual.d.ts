declare module 'virtual:engine' {
    /** The compiled engine, compressed, as base64 */
    const base64: string;
    export default base64;
}

declare module 'virtual:net' {
    /** The network that has learned the big board, compressed, as base64 */
    const base64: string;
    export default base64;
}
