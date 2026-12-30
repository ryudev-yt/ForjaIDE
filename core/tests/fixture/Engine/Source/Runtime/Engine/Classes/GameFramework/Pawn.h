#pragma once
#include "GameFramework/Actor.h"
#include "Pawn.generated.h"
UCLASS()
class ENGINE_API APawn : public AActor
{
	GENERATED_BODY()
public:
	AController* GetController() const;
	virtual void SetupPlayerInputComponent(UInputComponent* PlayerInputComponent);
};
UCLASS()
class ENGINE_API APlayerController : public AActor
{
	GENERATED_BODY()
public:
	APawn* GetPawn() const { return nullptr; }
};
