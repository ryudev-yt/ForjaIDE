#pragma once
#define UE_DECLARE_MATH_VARIANT(N) \
	using F##N = T##N<double>;
namespace UE { namespace Math {
template<typename T>
struct TVector
{
	union { struct { T X; T Y; T Z; }; T XYZ[3]; };
	static const TVector<T> ZeroVector;
	FORCEINLINE T Size() const;
	TVector<T> GetSafeNormal(T Tolerance = UE_SMALL_NUMBER) const;
};
} }
