#pragma once
#include "CoreMinimal.h"
#include "Actor.generated.h"

DECLARE_DYNAMIC_MULTICAST_SPARSE_DELEGATE_FiveParams( FTakeAnyDamageSignature, AActor, OnTakeAnyDamage, AActor*, DamagedActor, float, Damage );

/**
 * Actor is the base class for an Object that can be placed or spawned in a level.
 */
UCLASS(BlueprintType, Blueprintable, config=Engine, meta=(ShortTooltip="An Actor is an object that can be placed or spawned in the world."), MinimalAPI)
class AActor : public UObject
{
	GENERATED_BODY()
public:
	ENGINE_API AActor();
	UPROPERTY(EditDefaultsOnly, Category=Tick)
	struct FActorTickFunction PrimaryActorTick;
	/** Bandera de red. */
	UPROPERTY(Replicated)
	uint8 bReplicates:1;
	UFUNCTION(BlueprintCallable, Category="Transformation")
	FVector GetActorLocation() const { return FVector(); }
	UFUNCTION(BlueprintCallable, Category="Transformation")
	ENGINE_API bool SetActorLocation(const FVector& NewLocation, bool bSweep=false, FHitResult* OutSweepHitResult=nullptr, ETeleportType Teleport = ETeleportType::None);
	template<class T>
	T* FindComponentByClass() const { return nullptr; }
	ENGINE_API virtual void Tick( float DeltaSeconds );
	ENGINE_API virtual void EndPlay(const EEndPlayReason::Type EndPlayReason);
	ENGINE_API virtual bool CanBeSeen(const FVector& Loc, int32 Num = 3) const;
protected:
	/** Se ejecuta al empezar el juego para este actor. */
	ENGINE_API virtual void BeginPlay();
	UPROPERTY(BlueprintGetter=K2_GetRootComponent, Category=Transformation)
	TObjectPtr<USceneComponent> RootComponent;
};
