//! Conocimiento de Unreal: especificadores, snippets y plantillas de clases.
use serde_json::{json, Value};

type S = (&'static str, &'static str, &'static str);

const PROP: &[S] = &[
    ("EditAnywhere", "EditAnywhere", "Editable en el Blueprint y en cada instancia del nivel."),
    ("EditDefaultsOnly", "EditDefaultsOnly", "Editable solo en el Blueprint, no por instancia."),
    ("EditInstanceOnly", "EditInstanceOnly", "Editable solo en instancias colocadas en el nivel."),
    ("VisibleAnywhere", "VisibleAnywhere", "Visible pero no editable. Lo habitual para componentes."),
    ("VisibleDefaultsOnly", "VisibleDefaultsOnly", "Visible solo en el Blueprint."),
    ("VisibleInstanceOnly", "VisibleInstanceOnly", "Visible solo en instancias. Útil para depurar."),
    ("BlueprintReadWrite", "BlueprintReadWrite", "Los Blueprints pueden leerla y escribirla. No puede ser private."),
    ("BlueprintReadOnly", "BlueprintReadOnly", "Los Blueprints solo pueden leerla. No puede ser private."),
    ("Category", "Category = \"$1\"", "Sección en la que aparece en el panel de detalles."),
    ("Replicated", "Replicated", "Se copia del servidor a los clientes. Requiere DOREPLIFETIME en GetLifetimeReplicatedProps."),
    ("ReplicatedUsing", "ReplicatedUsing = OnRep_$1", "Replicada y llama a esa función en el cliente al cambiar."),
    ("Transient", "Transient", "No se guarda en disco."),
    ("SaveGame", "SaveGame", "Se incluye al serializar partidas guardadas."),
    ("Config", "Config", "Se lee del archivo .ini de la clase."),
    ("Instanced", "Instanced", "Cada dueño tiene su propia copia del objeto."),
    ("BlueprintAssignable", "BlueprintAssignable", "Delegate multicast que los Blueprints pueden enlazar como evento."),
    ("BlueprintCallable", "BlueprintCallable", "Delegate multicast que los Blueprints pueden emitir."),
    ("AdvancedDisplay", "AdvancedDisplay", "Se oculta en la sección avanzada."),
    ("Interp", "Interp", "Animable desde Sequencer."),
    ("NoClear", "NoClear", "No se puede dejar en None desde el editor."),
    ("Export", "Export", "Exporta el objeto completo al copiar."),
    ("DuplicateTransient", "DuplicateTransient", "Se reinicia al duplicar."),
    ("meta", "meta = ($1)", "Metadatos para el editor."),
];
const FUNC: &[S] = &[
    ("BlueprintCallable", "BlueprintCallable", "Se puede llamar desde Blueprints (nodo con ejecución)."),
    ("BlueprintPure", "BlueprintPure", "Nodo sin pin de ejecución; no debe modificar estado."),
    ("BlueprintImplementableEvent", "BlueprintImplementableEvent", "La implementa el Blueprint. No escribas cuerpo en C++."),
    ("BlueprintNativeEvent", "BlueprintNativeEvent", "C++ da la versión base en Nombre_Implementation y el Blueprint puede sustituirla."),
    ("BlueprintAuthorityOnly", "BlueprintAuthorityOnly", "En Blueprints solo se ejecuta en el servidor."),
    ("BlueprintCosmetic", "BlueprintCosmetic", "No se ejecuta en servidores dedicados."),
    ("Category", "Category = \"$1\"", "Categoría en el menú de nodos."),
    ("CallInEditor", "CallInEditor", "Aparece como botón en el panel de detalles."),
    ("Exec", "Exec", "Ejecutable desde la consola del juego."),
    ("Server", "Server, Reliable", "RPC: el cliente la llama y se ejecuta en el servidor."),
    ("Client", "Client, Reliable", "RPC: el servidor la llama y se ejecuta en el cliente dueño."),
    ("NetMulticast", "NetMulticast, Unreliable", "RPC: el servidor la llama y se ejecuta en todos."),
    ("Reliable", "Reliable", "Entrega garantizada. No abusar en llamadas por frame."),
    ("Unreliable", "Unreliable", "Puede perderse. Para efectos frecuentes."),
    ("WithValidation", "WithValidation", "Añade Nombre_Validate para rechazar llamadas inválidas."),
    ("meta", "meta = ($1)", "Metadatos para el editor."),
];
const CLASS: &[S] = &[
    ("Blueprintable", "Blueprintable", "Se pueden crear Blueprints a partir de esta clase."),
    ("BlueprintType", "BlueprintType", "Se puede usar como tipo de variable en Blueprints."),
    ("NotBlueprintable", "NotBlueprintable", "Impide crear Blueprints a partir de ella."),
    ("Abstract", "Abstract", "No se puede instanciar directamente."),
    ("ClassGroup", "ClassGroup = ($1)", "Grupo en el menú Añadir componente."),
    ("Config", "Config = Game", "Lee propiedades Config de ese .ini."),
    ("DefaultToInstanced", "DefaultToInstanced", "Las referencias a esta clase son instancias propias."),
    ("EditInlineNew", "EditInlineNew", "Se puede crear desde el panel de detalles."),
    ("HideCategories", "HideCategories = ($1)", "Oculta categorías heredadas."),
    ("Transient", "Transient", "Sus objetos no se guardan."),
    ("MinimalAPI", "MinimalAPI", "Solo exporta lo mínimo para hacer Cast desde otros módulos."),
    ("Within", "Within = $1", "Solo puede existir dentro de esa clase."),
    ("meta", "meta = ($1)", "Metadatos: BlueprintSpawnableComponent, DisplayName..."),
];
const STRUCT: &[S] = &[
    ("BlueprintType", "BlueprintType", "Se puede usar como tipo de variable en Blueprints."),
    ("Atomic", "Atomic", "Siempre se serializa completo."),
    ("NoExport", "NoExport", "No genera código para el struct."),
    ("meta", "meta = ($1)", "Metadatos para el editor."),
];
const ENUM: &[S] = &[("BlueprintType", "BlueprintType", "Se puede usar en Blueprints. Debe ser enum class X : uint8."), ("meta", "meta = ($1)", "Por ejemplo Bitflags o UseEnumValuesAsMaskValuesInEditor.")];
const META: &[S] = &[
    ("AllowPrivateAccess", "AllowPrivateAccess = \"true\"", "Permite usar BlueprintReadOnly/ReadWrite en miembros private."),
    ("ClampMin", "ClampMin = \"$1\"", "Valor mínimo permitido."),
    ("ClampMax", "ClampMax = \"$1\"", "Valor máximo permitido."),
    ("UIMin", "UIMin = \"$1\"", "Mínimo del deslizador."),
    ("UIMax", "UIMax = \"$1\"", "Máximo del deslizador."),
    ("Units", "Units = \"$1\"", "Unidad mostrada: cm, s, deg, kg..."),
    ("DisplayName", "DisplayName = \"$1\"", "Nombre visible en el editor."),
    ("ToolTip", "ToolTip = \"$1\"", "Texto de ayuda."),
    ("EditCondition", "EditCondition = \"$1\"", "Editable solo si se cumple la condición."),
    ("EditConditionHides", "EditConditionHides", "Oculta la propiedad si EditCondition es falsa."),
    ("ExposeOnSpawn", "ExposeOnSpawn = \"true\"", "Aparece como pin al hacer Spawn."),
    ("MakeEditWidget", "MakeEditWidget", "Muestra un manipulador 3D para vectores."),
    ("BindWidget", "BindWidget", "Enlaza con el widget del mismo nombre en el Blueprint. Obligatorio que exista."),
    ("BindWidgetOptional", "BindWidgetOptional", "Como BindWidget, pero puede no existir."),
    ("BindWidgetAnim", "BindWidgetAnim", "Enlaza con una animación del widget. Requiere Transient."),
    ("BlueprintSpawnableComponent", "BlueprintSpawnableComponent", "El componente se puede añadir desde Blueprints."),
    ("WorldContext", "WorldContext = \"WorldContextObject\"", "Parámetro que recibe el mundo de forma automática."),
    ("DeterminesOutputType", "DeterminesOutputType = \"$1\"", "El tipo de salida depende de ese parámetro."),
    ("Categories", "Categories = \"$1\"", "Limita los Gameplay Tags seleccionables."),
    ("TitleProperty", "TitleProperty = \"$1\"", "Título de cada elemento en arrays de structs."),
    ("ExpandEnumAsExecs", "ExpandEnumAsExecs = \"$1\"", "Un pin de ejecución por valor del enum."),
    ("AllowedClasses", "AllowedClasses = \"$1\"", "Clases aceptadas por el selector."),
    ("ShowOnlyInnerProperties", "ShowOnlyInnerProperties", "Muestra los campos del struct sin agruparlos."),
];

pub fn list(m: &str) -> &'static [S] {
    match m {
        "UPROPERTY" => PROP,
        "UFUNCTION" => FUNC,
        "UCLASS" | "UINTERFACE" => CLASS,
        "USTRUCT" => STRUCT,
        "UENUM" => ENUM,
        _ => META,
    }
}
pub fn doc(m: &str, w: &str) -> Option<&'static str> {
    list(m).iter().chain(META).find(|x| x.0 == w).map(|x| x.2)
}

pub const SNIPPETS: &[S] = &[
    ("UPROPERTY", "UPROPERTY($1)", "propiedad reflejada"),
    ("UFUNCTION", "UFUNCTION($1)", "función reflejada"),
    ("UPROPERTY EditAnywhere", "UPROPERTY(EditAnywhere, BlueprintReadOnly, Category = \"${1:Config}\")\n${2:float} ${3:Value} = ${4:0.f};", "propiedad editable"),
    ("UPROPERTY Component", "UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = \"Components\")\nTObjectPtr<${1:UStaticMeshComponent}> ${2:Mesh};", "componente"),
    ("UPROPERTY Replicated", "UPROPERTY(ReplicatedUsing = OnRep_${1:Value})\n${2:float} ${1:Value};\n\nUFUNCTION()\nvoid OnRep_${1:Value}();", "propiedad replicada"),
    ("UFUNCTION Callable", "UFUNCTION(BlueprintCallable, Category = \"${1:Gameplay}\")\n${2:void} ${3:Name}($4);", "función para Blueprints"),
    ("UFUNCTION Server", "UFUNCTION(Server, Reliable)\nvoid Server_${1:Name}($2);", "RPC al servidor"),
    ("UE_LOG", "UE_LOG(${1:LogTemp}, ${2|Log,Display,Warning,Error,Verbose|}, TEXT(\"${3}\")$4);", "escribir en el log"),
    ("GEngine message", "if (GEngine)\n{\n\tGEngine->AddOnScreenDebugMessage(-1, ${1:5.f}, FColor::${2:Yellow}, FString::Printf(TEXT(\"${3}\")$4));\n}", "mensaje en pantalla"),
    ("CreateDefaultSubobject", "${1:Mesh} = CreateDefaultSubobject<${2:UStaticMeshComponent}>(TEXT(\"${1:Mesh}\"));", "crear componente"),
    ("Cast if", "if (${1:AActor}* ${2:Actor} = Cast<${1:AActor}>(${3:Other}))\n{\n\t$0\n}", "Cast con comprobación"),
    ("SetTimer", "GetWorldTimerManager().SetTimer(${1:TimerHandle}, this, &${2:ThisClass}::${3:OnTimer}, ${4:1.f}, ${5:false});", "temporizador"),
    ("LineTrace", "FHitResult Hit;\nFCollisionQueryParams Params;\nParams.AddIgnoredActor(${1:this});\nif (GetWorld()->LineTraceSingleByChannel(Hit, ${2:Start}, ${3:End}, ${4:ECC_Visibility}, Params))\n{\n\t$0\n}", "trazo de línea"),
    ("DOREPLIFETIME", "DOREPLIFETIME(${1:ThisClass}, ${2:Property});", "registrar propiedad replicada"),
    ("DECLARE_DYNAMIC_MULTICAST_DELEGATE", "DECLARE_DYNAMIC_MULTICAST_DELEGATE_OneParam(F${1:OnChanged}Signature, ${2:float}, ${3:Value});", "delegate para Blueprints"),
    ("for each", "for (${1:auto&} ${2:Item} : ${3:Items})\n{\n\t$0\n}", "recorrer contenedor"),
    ("for", "for (int32 ${1:i} = 0; ${1:i} < ${2:Num}; ++${1:i})\n{\n\t$0\n}", "bucle"),
    ("USTRUCT", "USTRUCT(BlueprintType)\nstruct F${1:Name}\n{\n\tGENERATED_BODY()\n\n\tUPROPERTY(EditAnywhere, BlueprintReadWrite)\n\t${2:float} ${3:Value} = ${4:0.f};\n};", "struct reflejado"),
    ("UENUM", "UENUM(BlueprintType)\nenum class E${1:Name} : uint8\n{\n\t${2:None},\n};", "enum reflejado"),
];

pub const KEYWORDS: &[&str] = &[
    "alignas", "auto", "bool", "break", "case", "class", "const", "constexpr", "continue", "default", "delete", "do", "double", "else", "enum", "explicit",
    "extern", "false", "final", "float", "goto", "if", "inline", "mutable", "namespace", "new", "noexcept", "nullptr", "operator", "override", "private",
    "protected", "public", "return", "sizeof", "static", "static_assert", "static_cast", "struct", "switch", "template", "this", "true", "typedef",
    "typename", "using", "virtual", "void", "while", "int8", "int16", "int32", "int64", "uint8", "uint16", "uint32", "uint64", "Super", "TEXT",
    "GENERATED_BODY", "check", "ensure", "checkf", "ensureMsgf",
];

struct Tpl {
    base: &'static str,
    label: &'static str,
    desc: &'static str,
    include: &'static str,
    h: &'static str,
    ctor: &'static str,
    cpp: &'static str,
}
const TPLS: &[Tpl] = &[
    Tpl { base: "AActor", label: "Actor", desc: "Se coloca o aparece en el mundo", include: "GameFramework/Actor.h", h: "protected:\n\tvirtual void BeginPlay() override;\n\npublic:\n\tvirtual void Tick(float DeltaTime) override;\n", ctor: "\tPrimaryActorTick.bCanEverTick = true;\n", cpp: "void {C}::BeginPlay()\n{\n\tSuper::BeginPlay();\n}\n\nvoid {C}::Tick(float DeltaTime)\n{\n\tSuper::Tick(DeltaTime);\n}\n" },
    Tpl { base: "ACharacter", label: "Character", desc: "Personaje que camina, con cápsula y malla", include: "GameFramework/Character.h", h: "protected:\n\tvirtual void BeginPlay() override;\n\npublic:\n\tvirtual void Tick(float DeltaTime) override;\n\tvirtual void SetupPlayerInputComponent(class UInputComponent* PlayerInputComponent) override;\n", ctor: "\tPrimaryActorTick.bCanEverTick = true;\n", cpp: "void {C}::BeginPlay()\n{\n\tSuper::BeginPlay();\n}\n\nvoid {C}::Tick(float DeltaTime)\n{\n\tSuper::Tick(DeltaTime);\n}\n\nvoid {C}::SetupPlayerInputComponent(UInputComponent* PlayerInputComponent)\n{\n\tSuper::SetupPlayerInputComponent(PlayerInputComponent);\n}\n" },
    Tpl { base: "APawn", label: "Pawn", desc: "Actor que puede ser controlado", include: "GameFramework/Pawn.h", h: "protected:\n\tvirtual void BeginPlay() override;\n\npublic:\n\tvirtual void SetupPlayerInputComponent(class UInputComponent* PlayerInputComponent) override;\n", ctor: "", cpp: "void {C}::BeginPlay()\n{\n\tSuper::BeginPlay();\n}\n\nvoid {C}::SetupPlayerInputComponent(UInputComponent* PlayerInputComponent)\n{\n\tSuper::SetupPlayerInputComponent(PlayerInputComponent);\n}\n" },
    Tpl { base: "UActorComponent", label: "Actor Component", desc: "Lógica reutilizable sin posición", include: "Components/ActorComponent.h", h: "protected:\n\tvirtual void BeginPlay() override;\n\npublic:\n\tvirtual void TickComponent(float DeltaTime, ELevelTick TickType, FActorComponentTickFunction* ThisTickFunction) override;\n", ctor: "\tPrimaryComponentTick.bCanEverTick = true;\n", cpp: "void {C}::BeginPlay()\n{\n\tSuper::BeginPlay();\n}\n\nvoid {C}::TickComponent(float DeltaTime, ELevelTick TickType, FActorComponentTickFunction* ThisTickFunction)\n{\n\tSuper::TickComponent(DeltaTime, TickType, ThisTickFunction);\n}\n" },
    Tpl { base: "USceneComponent", label: "Scene Component", desc: "Componente con transformación", include: "Components/SceneComponent.h", h: "protected:\n\tvirtual void BeginPlay() override;\n", ctor: "\tPrimaryComponentTick.bCanEverTick = false;\n", cpp: "void {C}::BeginPlay()\n{\n\tSuper::BeginPlay();\n}\n" },
    Tpl { base: "UObject", label: "Object", desc: "Clase base ligera, sin mundo", include: "UObject/NoExportTypes.h", h: "", ctor: "", cpp: "" },
    Tpl { base: "UInterface", label: "Interface", desc: "Contrato que implementan otras clases", include: "UObject/Interface.h", h: "", ctor: "", cpp: "" },
    Tpl { base: "APlayerController", label: "Player Controller", desc: "Representa al jugador", include: "GameFramework/PlayerController.h", h: "protected:\n\tvirtual void BeginPlay() override;\n\tvirtual void SetupInputComponent() override;\n", ctor: "", cpp: "void {C}::BeginPlay()\n{\n\tSuper::BeginPlay();\n}\n\nvoid {C}::SetupInputComponent()\n{\n\tSuper::SetupInputComponent();\n}\n" },
    Tpl { base: "AGameModeBase", label: "Game Mode Base", desc: "Reglas de la partida", include: "GameFramework/GameModeBase.h", h: "", ctor: "", cpp: "" },
    Tpl { base: "UGameInstance", label: "Game Instance", desc: "Vive durante toda la ejecución", include: "Engine/GameInstance.h", h: "public:\n\tvirtual void Init() override;\n", ctor: "", cpp: "void {C}::Init()\n{\n\tSuper::Init();\n}\n" },
    Tpl { base: "UGameInstanceSubsystem", label: "Game Instance Subsystem", desc: "Gestor global sin tocar el Game Instance", include: "Subsystems/GameInstanceSubsystem.h", h: "public:\n\tvirtual void Initialize(FSubsystemCollectionBase& Collection) override;\n\tvirtual void Deinitialize() override;\n", ctor: "", cpp: "void {C}::Initialize(FSubsystemCollectionBase& Collection)\n{\n\tSuper::Initialize(Collection);\n}\n\nvoid {C}::Deinitialize()\n{\n\tSuper::Deinitialize();\n}\n" },
    Tpl { base: "UWorldSubsystem", label: "World Subsystem", desc: "Gestor que vive con el nivel", include: "Subsystems/WorldSubsystem.h", h: "public:\n\tvirtual void Initialize(FSubsystemCollectionBase& Collection) override;\n\tvirtual void Deinitialize() override;\n", ctor: "", cpp: "void {C}::Initialize(FSubsystemCollectionBase& Collection)\n{\n\tSuper::Initialize(Collection);\n}\n\nvoid {C}::Deinitialize()\n{\n\tSuper::Deinitialize();\n}\n" },
    Tpl { base: "UDataAsset", label: "Data Asset", desc: "Datos editables como asset", include: "Engine/DataAsset.h", h: "", ctor: "", cpp: "" },
    Tpl { base: "UUserWidget", label: "User Widget", desc: "Interfaz UMG (requiere el módulo UMG)", include: "Blueprint/UserWidget.h", h: "protected:\n\tvirtual void NativeConstruct() override;\n", ctor: "", cpp: "void {C}::NativeConstruct()\n{\n\tSuper::NativeConstruct();\n}\n" },
    Tpl { base: "UAnimInstance", label: "Anim Instance", desc: "Lógica del Animation Blueprint", include: "Animation/AnimInstance.h", h: "public:\n\tvirtual void NativeInitializeAnimation() override;\n\tvirtual void NativeUpdateAnimation(float DeltaSeconds) override;\n", ctor: "", cpp: "void {C}::NativeInitializeAnimation()\n{\n\tSuper::NativeInitializeAnimation();\n}\n\nvoid {C}::NativeUpdateAnimation(float DeltaSeconds)\n{\n\tSuper::NativeUpdateAnimation(DeltaSeconds);\n}\n" },
];

pub fn templates() -> Value {
    json!(TPLS.iter().map(|t| json!({"base": t.base, "label": t.label, "desc": t.desc})).collect::<Vec<_>>())
}

/// Devuelve (header, cpp).
pub fn generate(base: &str, name: &str, module: &str, sub: &str, split: bool, find: impl Fn(&str) -> Option<String>) -> Result<(String, String), String> {
    let api = format!("{}_API", module.to_uppercase());
    let own = if sub.is_empty() { format!("{name}.h") } else { format!("{sub}/{name}.h") };
    let own = if split || !sub.is_empty() { own } else { format!("{name}.h") };
    if base == "UInterface" {
        return Ok((
            format!("#pragma once\n\n#include \"CoreMinimal.h\"\n#include \"UObject/Interface.h\"\n#include \"{name}.generated.h\"\n\nUINTERFACE(MinimalAPI, Blueprintable)\nclass U{name} : public UInterface\n{{\n\tGENERATED_BODY()\n}};\n\nclass {api} I{name}\n{{\n\tGENERATED_BODY()\n\npublic:\n}};\n"),
            format!("#include \"{own}\"\n"),
        ));
    }
    let t = TPLS.iter().find(|t| t.base == base);
    let inc = match t {
        Some(t) => t.include.to_string(),
        None => find(base).ok_or(format!("No encuentro la clase base {base}"))?,
    };
    let prefix = if base.starts_with('A') { "A" } else { "U" };
    let c = format!("{prefix}{name}");
    let (h, ctor, cpp) = t.map(|t| (t.h, t.ctor, t.cpp)).unwrap_or_default();
    let spec = if base.ends_with("Component") { "UCLASS(ClassGroup = (Custom), meta = (BlueprintSpawnableComponent))" } else { "UCLASS()" };
    let mut hs = format!("#pragma once\n\n#include \"CoreMinimal.h\"\n#include \"{inc}\"\n#include \"{name}.generated.h\"\n\n{spec}\nclass {api} {c} : public {base}\n{{\n\tGENERATED_BODY()\n");
    if !ctor.is_empty() {
        hs += &format!("\npublic:\n\t{c}();\n");
    }
    if !h.is_empty() {
        hs += &format!("\n{h}");
    }
    hs += "};\n";
    let mut cs = format!("#include \"{own}\"\n");
    if !ctor.is_empty() {
        cs += &format!("\n{c}::{c}()\n{{\n{ctor}}}\n");
    }
    if !cpp.is_empty() {
        cs += &format!("\n{}", cpp.replace("{C}", &c));
    }
    Ok((hs, cs))
}
