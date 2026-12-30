#pragma once
#include "SkeletalMeshComponent.generated.h"
UCLASS(ClassGroup=(Rendering, Common), hidecategories=Object, meta=(BlueprintSpawnableComponent))
class ENGINE_API USkeletalMeshComponent : public USceneComponent
{
	GENERATED_BODY()
public:
	/** Reproduce una animación. */
	void PlayAnimation(class UAnimationAsset* NewAnimToPlay, bool bLooping);
	FName GetSocketBoneName(FName InSocketName) const;
};
UCLASS()
class ENGINE_API USceneComponent : public UObject
{
	GENERATED_BODY()
public:
	void SetupAttachment(USceneComponent* InParent, FName InSocketName = NAME_None);
	FVector GetComponentLocation() const;
};
