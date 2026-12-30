#pragma once
#define TEXT(x) L ## x
/** Escribe un mensaje en el log. */
#define UE_LOG(CategoryName, Verbosity, Format, ...) \
	do { } while (0)
class CORE_API FString { public: int32 Len() const; static FString Printf(const TCHAR* Fmt, ...); };
