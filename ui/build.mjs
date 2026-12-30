import { build } from 'esbuild';
import { cpSync, rmSync, mkdirSync } from 'node:fs';
rmSync('dist', { recursive: true, force: true });
mkdirSync('dist');
const common = { bundle: true, minify: true, format: 'esm', target: 'chrome120', loader: { '.ttf': 'file', '.woff2': 'file', '.svg': 'dataurl' }, outdir: 'dist', logLevel: 'warning', legalComments: 'eof' };
await build({ ...common, entryPoints: { main: 'src/main.ts' }, entryNames: '[name]', assetNames: '[name]' });
await build({ ...common, format: 'iife', entryPoints: { worker: 'node_modules/monaco-editor/esm/vs/editor/editor.worker.js' } });
cpSync('src/index.html', 'dist/index.html');
