#include "GameFramework/Actor.h"
#define LOCTEXT_NAMESPACE "Actor"
AActor::AActor()
	: Super{}
	, bReplicates(0)
{
	PrimaryActorTick.bCanEverTick = false;
}
void AActor::BeginPlay()
{
	const char* S = R"x( } } )x"; int B = 1'000'000; char c = '}';
#if WITH_EDITOR
	if (bReplicates) {
#else
	{
#endif
	}
	SetLifeSpan(1.f);
}
void AActor::Tick( float DeltaSeconds )
{
	if (GetClass()) { }
}
bool AActor::SetActorLocation(const FVector& NewLocation, bool bSweep, FHitResult* OutSweepHitResult, ETeleportType Teleport)
{
	return true;
}
void AActor::EndPlay(const EEndPlayReason::Type EndPlayReason)
{
	SetLifeSpan(0.f);
}
