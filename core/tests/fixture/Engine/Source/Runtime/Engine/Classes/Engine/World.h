#pragma once
#include "CoreMinimal.h"
UCLASS(customConstructor, config=Engine)
class ENGINE_API UWorld final : public UObject, public FNetworkNotify
{
	GENERATED_UCLASS_BODY()
	~UWorld();
public:
	/** Crea un actor del tipo indicado. */
	template< class T >
	T* SpawnActor( const FActorSpawnParameters& SpawnParameters = FActorSpawnParameters() )
	{
		return CastChecked<T>(SpawnActor(T::StaticClass(), NULL, NULL, SpawnParameters),ECastCheckedType::NullAllowed);
	}
	AActor* SpawnActor( UClass* InClass, FVector const* Location=NULL, FRotator const* Rotation=NULL, const FActorSpawnParameters& SpawnParameters = FActorSpawnParameters() );
	APlayerController* GetFirstPlayerController() const;
	float GetTimeSeconds() const;
private:
	int32 Secret;
#if WITH_EDITOR
	bool bEditorOnly = false;
#endif
};
