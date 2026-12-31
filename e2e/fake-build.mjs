// Imita la salida de UnrealBuildTool para probar la interfaz sin un motor real.
import fs from 'node:fs';
const a = process.argv.slice(2), S = a.find(x => x.startsWith('-Project=')).slice(9).replace(/\\/g, '/').replace(/\/[^/]*$/, '') + '/Source/Demo';
const wait = ms => new Promise(r => setTimeout(r, ms)), out = s => console.log(s);
out(`Building ${a[0]}...`); await wait(400);
if (a.some(x => x.startsWith('-SingleFile='))) {
  out('[1/1] Compile [x64] Hero.cpp');
  const src = fs.readFileSync(S + '/Private/Hero.cpp', 'utf8');
  if (src.includes('SOLO_PCH')) {
    // Lo que deja UnrealBuildTool en Intermediate cuando el módulo ya se compiló con PCH.
    const I = S + '/../../Intermediate', M = I + '/Build/Win64/x64/UnrealEditor/Development/Demo', pch = I + '/SharedPCH.h';
    fs.mkdirSync(M + '/SingleFile', { recursive: true }); fs.writeFileSync(pch + '.pch', '');
    fs.writeFileSync(M + '/SingleFile/Hero.cpp.rsp', `"${S}/Private/Hero.cpp"\n`); fs.writeFileSync(M + '/Module.Demo.cpp.obj.rsp', `/Yu"${pch}"\n/Fp"${pch}.pch"\n`);
    out(`Using Visual Studio 2022 14.44.0 toolchain (${process.env.DEMO}/VC) and Windows 10.0 SDK (x).`);
    out(`${S}/Private/Hero.cpp(19): error C2027: use of undefined type 'UWorld'`); process.exit(6);
  }
  if (src.includes('BOOM')) { out(`${S}/Private/Hero.cpp(19): error C2065: 'BOOM': undeclared identifier`); process.exit(6); }
  process.exit(0);
}
for (let i = 1; i <= 4; i++) { out(`[${i}/4] Compile [x64] Module.Demo.${i}.cpp`); await wait(250); }
if (fs.existsSync(S + '/../../Saved/compila-bien')) { out('Result: Succeeded'); process.exit(0); }
for (let i = 0; i < 2; i++) out(`${S}/Private/Hero.cpp(12): error C2065: 'UUserWidget': undeclared identifier`);
out(`${S}/Private/Hero.cpp(3): fatal error C1083: Cannot open include file: 'Blueprint/UserWidget.h': No such file or directory`);
out(`${S}/Public/Hero.h(38): warning C4996: 'APawn::Foo': Foo is deprecated`);
out('Module.Demo.cpp.obj : error LNK2019: unresolved external symbol "public: float __cdecl AHero::GetHealth(void)const " (?GetHealth@AHero@@) referenced in function "x"');
out('Result: Failed (OtherCompilationError)');
process.exit(6);
