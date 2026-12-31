// Prueba la interfaz de punta a punta con una copia temporal del proyecto de ejemplo y un motor simulado.
// Requiere: ui compilada y `cargo build --release` (genera forja-devserver).
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
const here = import.meta.dirname, root = path.dirname(here), win = process.platform === 'win32', port = process.env.PORT ?? '4173';
const D = fs.mkdtempSync(path.join(os.tmpdir(), 'forja-e2e-')).replace(/\\/g, '/');
fs.cpSync(path.join(root, 'core/tests/fixture'), D, { recursive: true });
const B = D + '/Engine/Build/BatchFiles', fake = path.join(here, 'fake-build.mjs');
fs.mkdirSync(B, { recursive: true });
if (win) fs.writeFileSync(B + '/Build.bat', `@echo off\r\n"${process.execPath}" "${fake}" %*\r\nexit /b %errorlevel%\r\n`);
else fs.writeFileSync(B + '/Build.sh', `#!/bin/sh\nexec "${process.execPath}" "${fake}" "$@"\n`, { mode: 0o755 });
const V = D + '/VC/bin/Hostx64/x64', cl = path.join(here, 'fake-cl.cjs').replace(/\\/g, '/');
fs.mkdirSync(V, { recursive: true }); fs.mkdirSync(D + '/Engine/Source', { recursive: true });
if (win) fs.copyFileSync(process.execPath, V + '/cl.exe');
else fs.writeFileSync(V + '/cl.exe', `#!/bin/sh\nFORJA_CL=1 exec "${process.execPath}" "${cl}" "$@"\n`, { mode: 0o755 });
fs.mkdirSync(D + '/Demo/Saved/Logs', { recursive: true });
fs.writeFileSync(D + '/Demo/Saved/Logs/Demo.log', '[a][  0]LogTemp: hola\n[a][  0]LogTemp: Warning: cuidado\n[a][  1]LogPlayLevel: Error: algo falló\n[a][  1]LogInit: Display: Successfully initialized\n');
fs.mkdirSync(path.join(here, 'shots'), { recursive: true });
const env = { ...process.env, ...(win && { NODE_OPTIONS: `--require "${cl}"` }), FORJA_DATA: D + '/data', FORJA_ENGINE: D, DEMO: D, PORT: port };
const srv = spawn(path.join(root, 'target/release/forja-devserver' + (win ? '.exe' : '')), [path.join(root, 'ui/dist'), port], { env, stdio: 'ignore' });
srv.on('error', e => { console.error('No se pudo iniciar forja-devserver:', e.message); process.exit(1); });
await new Promise(r => setTimeout(r, 500));
spawn(process.execPath, ['e2e.mjs'], { cwd: here, env, stdio: 'inherit' }).on('exit', c => { srv.kill(); process.exit(c ?? 1); });
