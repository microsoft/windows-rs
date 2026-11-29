#include <rpcsal.h>
#define IN

typedef unsigned short* MutableText;
typedef int* MutableInt;

typedef void (*ReadOnlyDirect)(_In_ int* value);
typedef void (*ReadOnlyAlias)(_In_ MutableInt value);
typedef void (*ReadOnlyText)(_In_z_ MutableText value);
typedef void (*ReadOnlyPointers)(_In_ int** value);
typedef void (*ReadOnlyOptional)(_In_opt_ MutableInt value);
typedef void (*ReadOnlyVolatile)(_In_ volatile int* value);
typedef void (*DirectionClassic)(IN MutableInt value);
typedef void (*DirectionRpc)(__RPC__in MutableInt value);
typedef void (*DirectionMidl)(/* [in] */ MutableInt value);
typedef void (*Writable)(_Inout_ MutableInt value);
typedef void (*Conditional)(int flag, _When_(flag, _In_) MutableInt value);
typedef void (*PointerConst)(const MutableInt value);
typedef void (*PointeeConst)(const int* value);
typedef void (*Scalar)(_In_ int value);
