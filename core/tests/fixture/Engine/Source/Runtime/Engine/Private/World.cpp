#include "Engine/World.h"
AActor* UWorld::SpawnActor( UClass* Class, FVector const* Location, FRotator const* Rotation, const FActorSpawnParameters& SpawnParameters )
{
	return nullptr;
}
float UWorld::GetTimeSeconds() const
{
	return TimeSeconds;
}
