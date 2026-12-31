use forja_core::{build, parser, service::*};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Once};

static ENV: Once = Once::new();
fn fx() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixture")
}
/// Copia independiente del proyecto de ejemplo y servicio con el motor ya indexado.
fn svc(tag: &str) -> (Arc<Service>, PathBuf) {
    let root = std::env::temp_dir().join(format!("forja-test-{}", std::process::id()));
    ENV.call_once(|| std::env::set_var("FORJA_DATA", root.join("data")));
    let d = root.join(tag);
    cp(&fx(), &d);
    let s = Service::new(Arc::new(|_, _| {}));
    s.call("open", json!({"path": d.join("Demo/Demo.uproject")})).unwrap();
    for _ in 0..200 {
        if s.call("stats", json!({})).unwrap()["ready"] == true {
            return (s, d);
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("el motor no se indexó");
}
fn cp(a: &Path, b: &Path) {
    std::fs::create_dir_all(b).unwrap();
    for e in std::fs::read_dir(a).unwrap().flatten() {
        if e.path().is_dir() {
            cp(&e.path(), &b.join(e.file_name()))
        } else {
            std::fs::copy(e.path(), b.join(e.file_name())).unwrap();
        }
    }
}
struct F {
    s: Arc<Service>,
    path: String,
    text: String,
}
impl F {
    fn new(s: &Arc<Service>, d: &Path, r: &str) -> Self {
        let path = forja_core::index::norm(&d.join(r));
        F { s: s.clone(), text: std::fs::read_to_string(&path).unwrap(), path }
    }
    /// posición del marcador: `needle` y desplazamiento de `at` dentro de él
    fn pos(&self, needle: &str, at: &str) -> (usize, usize) {
        let i = self.text.find(needle).unwrap_or_else(|| panic!("falta {needle}")) + needle.find(at).unwrap() + 1;
        let l = self.text[..i].matches('\n').count() + 1;
        (l, i - self.text[..i].rfind('\n').map(|x| x + 1).unwrap_or(0) + 1)
    }
    fn go(&self, m: &str, needle: &str, at: &str) -> Value {
        let (l, c) = self.pos(needle, at);
        self.s.call(m, json!({"path": self.path, "text": self.text, "line": l, "col": c})).unwrap()
    }
    #[track_caller]
    fn def(&self, needle: &str, at: &str, file: &str, name: &str) {
        let r = self.go("definition", needle, at);
        let f = &r[0];
        assert!(f["path"].as_str().unwrap_or("").ends_with(file), "{needle}/{at}: esperado {file}, obtuve {r}");
        let line = f["line"].as_u64().unwrap() as usize;
        let t = std::fs::read_to_string(f["path"].as_str().unwrap()).unwrap();
        let got = t.lines().nth(line - 1).unwrap();
        assert!(got.contains(name), "{needle}/{at}: la línea `{got}` no contiene {name}");
    }
    fn complete_after(&self, needle: &str, typed: &str) -> Vec<Value> {
        let i = self.text.find(needle).unwrap() + needle.len();
        let text = format!("{}{typed}{}", &self.text[..i], &self.text[i..]);
        let e = i + typed.len();
        let l = text[..e].matches('\n').count() + 1;
        let c = e - text[..e].rfind('\n').map(|x| x + 1).unwrap_or(0) + 1;
        self.s.call("complete", json!({"path": self.path, "text": text, "line": l, "col": c})).unwrap()["items"].as_array().unwrap().clone()
    }
}
fn labels(v: &[Value]) -> Vec<&str> {
    v.iter().map(|x| x["label"].as_str().unwrap()).collect()
}

#[test]
fn definiciones() {
    let (s, d) = svc("def");
    let f = F::new(&s, &d, "Demo/Source/Demo/Private/Hero.cpp");
    f.def("#include \"Engine/World.h\"", "World", "Engine/World.h", "");
    f.def("Super::BeginPlay", "BeginPlay", "Private/Actor.cpp", "AActor::BeginPlay");
    f.def("Super::BeginPlay", "Super", "Character.h", "ACharacter");
    f.def("Cast<AHero>(", "Cast", "Casts.h", "Cast");
    f.def("Cast<AHero>(", "AHero", "Hero.h", "class DEMO_API AHero");
    f.def("(GetWorld()->GetFirst", "GetWorld", "Object.h", "GetWorld");
    f.def("GetWorld()->GetFirstPlayerController", "GetFirstPlayerController", "World.h", "GetFirstPlayerController");
    f.def("->GetPawn()", "GetPawn", "Pawn.h", "GetPawn");
    f.def("Other->GetMesh", "GetMesh", "Character.h", "GetMesh");
    f.def("GetMesh()->PlayAnimation", "PlayAnimation", "SkeletalMeshComponent.h", "PlayAnimation");
    f.def("Ally->GetHealth", "GetHealth", "Hero.h", "GetHealth");
    f.def("Ally->GetHealth", "Ally", "Hero.cpp", "auto& Ally");
    f.def("Spawned->Health", "Health", "Hero.h", "float Health");
    f.def("->SpawnActor<AHero>()", "SpawnActor", "World.h", "SpawnActor");
    f.def("Allies[0]->GetActorLocation", "GetActorLocation", "Actor.h", "GetActorLocation");
    f.def("Loc.GetSafeNormal", "GetSafeNormal", "Vector.h", "GetSafeNormal");
    f.def("Allies.Last()->Jump", "Jump", "Character.h", "Jump");
    f.def("Allies.Last()->Jump", "Last", "Array.h", "Last");
    f.def("EHeroState::Running", "Running", "Hero.h", "Running");
    f.def("ServerFire(Loc", "ServerFire", "Hero.cpp", "ServerFire_Implementation");
    f.def("UE_LOG(", "UE_LOG", "CoreMinimal.h", "UE_LOG");
    f.def("Mesh->SetupAttachment", "SetupAttachment", "SkeletalMeshComponent.h", "SetupAttachment");
    f.def("(RootComponent)", "RootComponent", "Actor.h", "RootComponent");
    f.def("PrimaryActorTick.bCan", "PrimaryActorTick", "Actor.h", "PrimaryActorTick");
    f.def("void AHero::BeginPlay", "BeginPlay", "Hero.h", "BeginPlay");
    // comentarios y cadenas no llevan a ninguna parte
    assert_eq!(f.go("definition", "TEXT(\"hola\")", "hola"), json!([]));
    let h = F::new(&s, &d, "Demo/Source/Demo/Public/Hero.h");
    h.def("virtual void BeginPlay", "BeginPlay", "Hero.cpp", "AHero::BeginPlay");
    h.def(": public ACharacter", "ACharacter", "Character.h", "class ENGINE_API ACharacter");
    h.def("\tAHero();", "AHero", "Hero.cpp", "AHero::AHero");
    h.def("FOnHealthChanged OnHealth", "FOnHealthChanged", "Hero.h", "DECLARE_DYNAMIC");
    h.def("TArray<AHero*>", "TArray", "Array.h", "class TArray");
}

#[test]
fn hover_y_firmas() {
    let (s, d) = svc("hover");
    let f = F::new(&s, &d, "Demo/Source/Demo/Private/Hero.cpp");
    let h = f.go("hover", "Super::BeginPlay", "BeginPlay");
    assert!(h["doc"].as_str().unwrap().contains("Se ejecuta al empezar"), "{h}");
    assert_eq!(h["sig"], "virtual void BeginPlay()");
    assert_eq!(h["module"], "Engine");
    let g = f.go("signature", "PlayAnimation(nullptr, true)", "true");
    assert_eq!(g["active"], 1);
    assert!(g["sigs"][0]["sig"].as_str().unwrap().contains("bLooping"), "{g}");
}

#[test]
fn autocompletado() {
    let (s, d) = svc("comp");
    let f = F::new(&s, &d, "Demo/Source/Demo/Private/Hero.cpp");
    let v = f.complete_after("PlayAnimation(nullptr, true);", "\n\tOther->Get");
    let l = labels(&v);
    for w in ["GetHealth", "GetMesh", "GetActorLocation", "GetWorld", "Health"] {
        assert!(l.contains(&w), "falta {w} en {l:?}");
    }
    let v = f.complete_after("Super::BeginPlay();", "\n\tGetWorld()->");
    let l = labels(&v);
    assert!(l.contains(&"SpawnActor") && !l.contains(&"Secret"), "{l:?}");
    let v = f.complete_after("Super::BeginPlay();", "\n\tEHeroState::");
    assert_eq!(labels(&v), ["Idle", "Running"]);
    let v = f.complete_after("Loc.GetSafeNormal();", "\n\tLo");
    assert_eq!(v.iter().find(|x| x["label"] == "Loc").unwrap()["detail"], "const FVector");
    // tipo del motor sin incluir: trae su include
    let v = f.complete_after("Loc.GetSafeNormal();", "\n\tUUserWid");
    assert_eq!(v.iter().find(|x| x["label"] == "UUserWidget").unwrap()["include"], "Blueprint/UserWidget.h");
    let h = F::new(&s, &d, "Demo/Source/Demo/Public/Hero.h");
    let v = h.complete_after("OnHealthChanged;", "\n\tUPROPERTY(Edit");
    assert!(labels(&v).contains(&"EditAnywhere"));
    let v = h.complete_after("OnHealthChanged;", "\n\tUPROPERTY(EditAnywhere, meta = (Cl");
    assert!(labels(&v).contains(&"ClampMin"));
    let v = h.complete_after("float Health = 100.f;", "\n\tCanB");
    assert_eq!(v[0]["insert"], "virtual bool CanBeSeen(const FVector& Loc, int32 Num) const override;");
    let v = f.complete_after("#include \"Hero.h\"", "\n#include \"UserW");
    assert_eq!(v[0]["label"], "Blueprint/UserWidget.h");
}

#[test]
fn avisos_de_unreal() {
    let (s, d) = svc("lint");
    let h = F::new(&s, &d, "Demo/Source/Demo/Public/Hero.h");
    let run = |t: &str, p: &str| s.call("lint", json!({"path": p, "text": t})).unwrap().as_array().unwrap().iter().map(|x| x["code"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(run(&h.text, &h.path), ["UE010", "UE011"]);
    assert!(run(&h.text.replace("\tGENERATED_BODY()\n", ""), &h.path).contains(&"UE004".into()));
    assert!(run(&h.text.replace("#include \"Hero.generated.h\"\n", ""), &h.path).contains(&"UE001".into()));
    assert!(run(&h.text.replace("Hero.generated", "Heroe.generated"), &h.path).contains(&"UE003".into()));
    assert!(run(&h.text.replace("(Server, Reliable)", "(Server)"), &h.path).contains(&"UE012".into()));
    assert!(run(&h.text.replace("AHero", "UHero"), &h.path).contains(&"UE005".into()));
    let c = F::new(&s, &d, "Demo/Source/Demo/Private/Hero.cpp");
    assert_eq!(run(&c.text, &c.path), ["UE020"]); // Tick sin Super::Tick
}

#[test]
fn errores_de_compilacion() {
    let d = build::parse_line(r"D:\Epic\Demo\Source\Demo\Private\Hero.cpp(12): error C2065: 'UUserWidget': undeclared identifier").unwrap();
    assert_eq!((d.path.as_str(), d.line, d.code.as_str()), ("D:/Epic/Demo/Source/Demo/Private/Hero.cpp", 12, "C2065"));
    let d = build::parse_line(r"D:\a b\Hero.h(20): Error: Unable to find 'class', 'delegate', 'enum', or 'struct' with name 'UFoo'").unwrap();
    assert_eq!((d.severity.as_str(), d.line), ("error", 20));
    let d = build::parse_line(r"[3/9] D:\x\Hero.cpp(7,15): fatal error C1083: Cannot open include file: 'Blueprint/UserWidget.h': No such file or directory").unwrap();
    assert_eq!((d.line, d.col), (7, 15));
    assert!(build::parse_line("Module.Demo.cpp.obj : error LNK2019: unresolved external symbol \"x\"").is_some());
    assert!(build::parse_line("[1/4] Compile [x64] Hero.cpp").is_none());
    assert!(build::parse_line("Total execution time: 3.2 seconds").is_none());

    let (s, dir) = svc("fix");
    let cpp = forja_core::index::norm(&dir.join("Demo/Source/Demo/Private/Hero.cpp"));
    // el arreglo combina include y módulo
    let r = s.call("fix", json!({"path": cpp, "include": "Blueprint/UserWidget.h", "module": "UMG"})).unwrap();
    assert_eq!(r[0]["insert"], "#include \"Blueprint/UserWidget.h\"\n");
    assert_eq!(r[0]["line"], 3);
    assert!(r[1]["replace"].as_str().unwrap().contains("\"Engine\", \"UMG\" }"), "{r}");
    assert!(s.call("fix", json!({"path": cpp, "module": "Engine"})).is_err());
}

#[test]
fn revisar_con_el_pch() {
    let (_, dir) = svc("pch");
    let n = |p: &str| forja_core::index::norm(&dir.join(p));
    let cpp = n("Demo/Source/Demo/Private/Hero.cpp");
    assert!(build::pch_args(&cpp).is_none(), "sin compilar antes no hay PCH");

    let out = dir.join("Demo/Intermediate/Build/Win64/x64/UnrealEditor/Development/Demo");
    std::fs::create_dir_all(out.join("SingleFile")).unwrap();
    std::fs::write(out.join("SingleFile/Hero.cpp.rsp"), format!("\"{cpp}\"\n/FI\"Definitions.Demo.h\"\n/Fo\"Hero.obj\"\n/sourceDependencies \"Hero.json\"\n/std:c++20\n")).unwrap();
    assert!(build::pch_args(&cpp).is_none(), "el módulo no usa PCH");

    let pch = n("Demo/Intermediate/SharedPCH.h");
    std::fs::write(out.join("Module.Demo.cpp.obj.rsp"), format!("/Yu\"{pch}\"\n/Fp\"{pch}.pch\"\n")).unwrap();
    assert!(build::pch_args(&cpp).is_none(), "falta el archivo .pch");
    std::fs::write(format!("{pch}.pch"), "").unwrap();

    let a = build::pch_args(&cpp).unwrap();
    assert_eq!(a.lines().collect::<Vec<_>>(), [&format!("/FI\"{pch}\""), &format!("/Yu\"{pch}\""), &format!("/Fp\"{pch}.pch\""), "/Zs", &format!("\"{cpp}\""), "/FI\"Definitions.Demo.h\"", "/std:c++20"]);
}

#[test]
fn colores_de_la_salida() {
    for (l, t) in [
        (r"D:\x\Hero.cpp(12): error C2065: 'UFoo': undeclared identifier", Some("error")),
        ("LINK : fatal error LNK1181: cannot open input file 'x.lib'", Some("error")),
        ("cl : Command line error D8021 : invalid numeric argument '/Wx'", Some("error")),
        ("Result: Failed (OtherCompilationError)", Some("error")),
        (r"D:\x\Hero.h(38): warning C4996: 'APawn::Foo': Foo is deprecated", Some("warning")),
        ("cl : Command line warning D9002 : ignoring unknown option '/x'", Some("warning")),
        ("Result: Succeeded", Some("ok")),
        ("BUILD SUCCESSFUL", Some("ok")),
        ("Target is up to date", Some("ok")),
        ("Build: 1 succeeded, 1 failed", None),
        ("[1/4] Compile [x64] ErrorScreen.cpp", None),
        ("Running UnrealHeaderTool Demo.uproject -WarningsAsErrors -installed", None),
        ("Total execution time: 3.2 seconds", None),
    ] {
        assert_eq!(build::build_tone(l), t, "{l}");
    }
    for (l, t) in [
        ("[2026.01.01-10.00.00:000][  1]LogTemp: Error: could not finish successfully", Some("error")),
        ("LogWindows: Fatal: x", Some("error")),
        ("[a][  0]LogTemp: Warning: cuidado", Some("warning")),
        ("[a][  0]LogLiveCoding: Display: Successfully initialized", Some("ok")),
        ("LogWindows: Failed to load 'aqProf.dll' (GetLastError=126)", None),
        ("LogTemp: Display: unsuccessful", None),
        ("LogTemp: hola", None),
    ] {
        assert_eq!(build::log_tone(l), t, "{l}");
    }
}

#[test]
fn generar_codigo() {
    let (s, d) = svc("gen");
    let h = F::new(&s, &d, "Demo/Source/Demo/Public/Hero.h");
    let r = h.go("implement", "float GetHealth", "GetHealth");
    assert_eq!(r["edits"][0]["insert"], "\nfloat AHero::GetHealth(const TArray<AHero*>& Others, bool bMax) const\n{\n}\n");
    let r = h.go("implement", "void BeginPlay", "BeginPlay");
    assert_eq!(r["edits"], json!([]));
    let mut names = vec![];
    for t in s.call("classTemplates", json!({})).unwrap().as_array().unwrap() {
        let n = format!("Mi{}", t["base"].as_str().unwrap());
        s.call("newClass", json!({"name": n, "base": t["base"], "folder": "Cosas"})).unwrap();
        names.push(n);
    }
    for n in names {
        let f = F::new(&s, &d, &format!("Demo/Source/Demo/Public/Cosas/{n}.h"));
        let l = s.call("lint", json!({"path": f.path, "text": f.text})).unwrap();
        assert_eq!(l, json!([]), "{n}");
    }
    assert!(s.call("newClass", json!({"name": "../x", "base": "AActor"})).is_err());
    assert!(s.call("newClass", json!({"name": "X", "base": "AActor", "folder": "../../.."})).is_err());
    let eng = d.join("Engine/Source/Runtime/Engine/Private/World.cpp");
    assert!(s.call("write", json!({"path": forja_core::index::norm(&eng), "text": "x", "enc": "utf8"})).is_err());
}

/// Windows avisa también de la carpeta cuando cambia algo dentro: eso no debe sacar del índice a sus otros archivos.
#[test]
fn cambios_en_carpetas() {
    let (s, d) = svc("carpetas");
    let found = |n: &str| s.call("search", json!({"q": n, "mode": "files"})).unwrap().as_array().unwrap().iter().any(|x| x["name"] == n);
    // más que la espera con la que Forja agrupa los avisos del disco
    let settle = || std::thread::sleep(std::time::Duration::from_millis(1000));
    settle();
    s.call("newClass", json!({"name": "Enemy", "base": "AActor"})).unwrap();
    s.call("newClass", json!({"name": "Boss", "base": "AActor", "folder": "Cosas"})).unwrap();
    settle();
    for n in ["Hero.h", "Hero.cpp", "Enemy.h", "Boss.h"] {
        assert!(found(n), "{n} debe seguir en el índice");
    }
    std::fs::remove_dir_all(d.join("Demo/Source/Demo/Public/Cosas")).unwrap();
    settle();
    assert!(!found("Boss.h"), "una carpeta borrada sale del índice");
    assert!(found("Hero.h") && found("Enemy.h"));
}

#[test]
fn analizador() {
    let f = parser::parse(&std::fs::read_to_string(fx().join("Engine/Source/Runtime/Engine/Private/Actor.cpp")).unwrap(), false);
    let v: Vec<(&str, u32, u32)> = f.syms.iter().filter(|s| s.kind == parser::K_METHOD).map(|s| (f.str(s.name), s.line, s.end)).collect();
    assert_eq!(v, [("AActor", 3, 8), ("BeginPlay", 9, 19), ("Tick", 20, 23), ("SetActorLocation", 24, 27), ("EndPlay", 28, 31)]);
}

#[test]
fn atajos_configurables() {
    let (s, _) = svc("atajos");
    let keys = |s: &Arc<Service>| s.call("init", json!({})).unwrap()["settings"]["keys"].clone();
    s.call("settings", json!({"keys": {"swap": ["Ctrl+K", "Ctrl+O"]}})).unwrap();
    assert_eq!(keys(&s), json!({"swap": ["Ctrl+K", "Ctrl+O"]}));
    // otros ajustes y los datos mal formados no los tocan
    s.call("settings", json!({"config": "Development"})).unwrap();
    assert!(s.call("settings", json!({"keys": {"swap": 3}})).is_err());
    assert_eq!(keys(&s), json!({"swap": ["Ctrl+K", "Ctrl+O"]}));
    s.call("settings", json!({"keys": {}})).unwrap();
    assert_eq!(keys(&s), json!({}));
    // un settings.json de una versión anterior, sin atajos, se sigue leyendo
    let old: forja_core::project::Settings = serde_json::from_str(r#"{"recent":["a"],"config":"Shipping"}"#).unwrap();
    assert!(old.keys.is_empty() && old.config == "Shipping");
}

#[test]
fn codificaciones() {
    use forja_core::text::*;
    for e in ["utf8", "utf8bom", "utf16le", "utf16be", "cp1252"] {
        let b = encode("// acción €\r\n", e);
        let t = decode(b.clone());
        assert_eq!((t.text.as_str(), t.enc), ("// acción €\r\n", e));
        assert_eq!(encode(&t.text, t.enc), b);
    }
}
