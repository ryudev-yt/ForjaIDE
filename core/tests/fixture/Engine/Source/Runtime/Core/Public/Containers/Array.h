#pragma once
template<typename InElementType, typename InAllocatorType>
class TArray
{
public:
	typedef InElementType ElementType;
	/** Agrega un elemento al final. */
	int32 Add(const ElementType& Item) { return 0; }
	int32 Num() const { return 0; }
	ElementType& Last(int32 IndexFromTheEnd = 0) { return *Data; }
private:
	ElementType* Data;
};
template<typename T>
struct TObjectPtr
{
	T* Get() const;
};
