import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { deflateRawSync } from 'node:zlib';
import { defineConfig, type Plugin } from 'vite';

const hash = (text: string): string => `'sha256-${createHash('sha256').update(text).digest('base64')}'`;
const ROOT = new URL('../', import.meta.url);

/** `import engine from 'virtual:engine'` gives the compiled engine, and `virtual:net` the network for the big board. */
function data(): Plugin {
    const packed = (file: string): string => deflateRawSync(readFileSync(new URL(file, ROOT)), { level: 9 }).toString('base64');
    const files: Record<string, string> = { 'virtual:engine': 'target/wasm32-unknown-unknown/wasm/web.wasm', 'virtual:net': 'nets/4x8.net' };
    return {
        name: 'data',
        resolveId: (id) => (id in files ? `\0${id}` : undefined),
        load: (id) => (id.startsWith('\0virtual:') ? `export default ${JSON.stringify(packed(files[id.slice(1)]!))}` : undefined),
    };
}

/** Puts script and style into the page, which then needs no other file, and may not fetch any. */
function single(): Plugin {
    return {
        name: 'single-file',
        enforce: 'post',
        generateBundle(_, bundle) {
            const files = Object.values(bundle);
            const page = files.find((f) => f.fileName === 'index.html');
            const script = files.find((f) => f.type === 'chunk');
            const style = files.find((f) => f.fileName.endsWith('.css'));
            if (page?.type !== 'asset' || script?.type !== 'chunk' || style?.type !== 'asset') throw new Error('expected one page, one script and one style');
            const code = script.code.trim().replaceAll('</script', '<\\/script').replaceAll('<!--', '<\\!--');
            const css = String(style.source).trim();
            const policy = `default-src 'none'; script-src ${hash(code)} 'wasm-unsafe-eval'; worker-src blob: data:; style-src ${hash(css)}; base-uri 'none'; form-action 'none'`;
            page.source = String(page.source)
                .replace(/\s*<script type="module"[^>]*><\/script>/, '')
                .replace(/\s*<link rel="stylesheet"[^>]*>/, '')
                .replace('<meta name="viewport"', () => `<meta http-equiv="Content-Security-Policy" content="${policy}">\n<meta name="viewport"`)
                .replace('</head>', () => `<style>${css}</style>\n</head>`)
                .replace('</body>', () => `<script type="module">${code}</script>\n</body>`);
            for (const f of [script, style]) delete bundle[f.fileName];
        },
    };
}

export default defineConfig({
    // Browsers refuse a worker that is a module when the page is opened as a file.
    worker: { format: 'iife' },
    base: './',
    build: { target: 'es2023', modulePreload: false, assetsInlineLimit: 1e6 },
    plugins: [data(), single()],
});
