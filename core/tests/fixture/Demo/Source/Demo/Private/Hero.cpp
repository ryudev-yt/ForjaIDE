#include "Hero.h"
#include "Engine/World.h"

AHero::AHero()
{
	PrimaryActorTick.bCanEverTick = true;
}

void AHero::BeginPlay()
{
	Super::BeginPlay();
	AHero* Other = Cast<AHero>(GetWorld()->GetFirstPlayerController()->GetPawn());
	Other->GetMesh()->PlayAnimation(nullptr, true);
	for (auto& Ally : Allies)
	{
		Ally->GetHealth({}, false);
	}
	auto* Spawned = GetWorld()->SpawnActor<AHero>();
	Spawned->Health = 1.f;
	const FVector Loc = Allies[0]->GetActorLocation();
	Loc.GetSafeNormal();
	Allies.Last()->Jump();
	State = EHeroState::Running;
	ServerFire(Loc, 2);
	UE_LOG(LogTemp, Warning, TEXT("hola"));
}

void AHero::Tick(float DeltaTime)
{
	Mesh->SetupAttachment(RootComponent);
}

void AHero::ServerFire_Implementation(FVector Direction, int32 Count)
{
}
