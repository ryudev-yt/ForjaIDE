#pragma once
#include "UserWidget.generated.h"
UCLASS(Abstract, editinlinenew, BlueprintType, Blueprintable, MinimalAPI)
class UUserWidget : public UObject
{
	GENERATED_BODY()
public:
	UMG_API void AddToViewport(int32 ZOrder = 0);
};
