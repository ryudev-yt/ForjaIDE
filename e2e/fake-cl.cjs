// Imita a cl.exe con el PCH: UWorld ya existe y solo falla BOOM. Se carga en todos los procesos de Node y actúa solo en cl.exe.
const fs = require('node:fs'), path = require('node:path');
if (path.basename(process.execPath) === 'cl.exe' || process.env.FORJA_CL) {
  // Node antepone la carpeta actual al argumento "@archivo.rsp".
  const a = process.argv.find(x => x.includes('@')), rsp = fs.readFileSync(a.slice(a.lastIndexOf('@') + 1), 'utf8');
  const f = rsp.match(/^"([^"]+)"/m)[1], src = fs.readFileSync(f, 'utf8');
  if (!/^\/Yu/m.test(rsp)) { console.log(`${f}(19): error C2027: use of undefined type 'UWorld'`); process.exit(2); }
  if (src.includes('BOOM') && !src.includes('SOLO_PCH_OK')) { console.log(`${f}(19): error C2065: 'BOOM': undeclared identifier`); process.exit(2); }
  process.exit(0);
}
