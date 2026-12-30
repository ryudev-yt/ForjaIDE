#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Character.h"
#include "Hero.generated.h"

DECLARE_DYNAMIC_MULTICAST_DELEGATE_OneParam(FOnHealthChanged, float, NewHealth);

UENUM(BlueprintType)
enum class EHeroState : uint8
{
	Idle UMETA(DisplayName = "Quieto"),
	Running,
};

UCLASS()
class DEMO_API AHero : public ACharacter
{
	GENERATED_BODY()

public:
	AHero();
	virtual void Tick(float DeltaTime) override;

	UPROPERTY(BlueprintAssignable)
	FOnHealthChanged OnHealthChanged;

	UFUNCTION(Server, Reliable)
	void ServerFire(FVector Direction, int32 Count = 1);

	UFUNCTION(BlueprintCallable)
	float GetHealth(const TArray<AHero*>& Others, bool bMax = false) const;

protected:
	virtual void BeginPlay() override;

	UPROPERTY(ReplicatedUsing = OnRep_Health)
	float Health = 100.f;

	UPROPERTY()
	TArray<TObjectPtr<AHero>> Allies;

	UObject* Dangling;
	EHeroState State = EHeroState::Idle;
};
