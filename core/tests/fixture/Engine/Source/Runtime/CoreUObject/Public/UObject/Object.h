#pragma once
class COREUOBJECT_API UObjectBase
{
public:
	UClass* GetClass() const { return nullptr; }
};
class COREUOBJECT_API UObject : public UObjectBase
{
	GENERATED_BODY()
public:
	/** Devuelve el mundo de este objeto. */
	virtual class UWorld* GetWorld() const;
	virtual void PostLoad();
	template<class T>
	T* GetTypedOuter() const { return nullptr; }
};
template<class TClass>
TClass* NewObject(UObject* Outer);
