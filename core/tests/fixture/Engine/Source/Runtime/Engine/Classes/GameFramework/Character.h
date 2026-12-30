#pragma once
#include "GameFramework/Pawn.h"
#include "Character.generated.h"
UCLASS()
class ENGINE_API ACharacter : public APawn
{
	GENERATED_BODY()
public:
	TObjectPtr<USkeletalMeshComponent> Mesh;
	FORCEINLINE class USkeletalMeshComponent* GetMesh() const { return Mesh; }
	virtual void Jump();
};
