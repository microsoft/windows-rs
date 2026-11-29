#include <sal.h>
#include <specstrings.h>

#ifndef IN
#define IN
#endif
#ifndef OUT
#define OUT
#endif
#ifndef OPTIONAL
#define OPTIONAL
#endif

typedef void (*ClassicInput)(IN int* value);
extern "C" __kernel_entry
__attribute__((annotate("Win32Metadata.ImportLibrary", "fixture.dll")))
void ClassicKernel(IN int* value);
typedef void (*ClassicOutput)(OUT int* value);
typedef void (*ClassicInputOutput)(IN OUT int* value OPTIONAL);
typedef void (*ClassicOptional)(int* value OPTIONAL);
typedef void (*ClassicUnspecified)(int* value);
typedef void (*ClassicMixed)(IN _In_reads_(count) int* values OPTIONAL, unsigned count);
extern "C" __attribute__((annotate("Win32Metadata.ImportLibrary", "fixture.dll")))
void ClassicDefault(IN int* value OPTIONAL = nullptr);
extern "C" __attribute__((annotate("Win32Metadata.ImportLibrary", "fixture.dll")))
void ClassicDefaultExpression(int* value = OUT nullptr);
typedef void (*ClassicAfterSal)(_In_range_(0, 100) IN int value);
typedef void (*ClassicConditional)(int flag, _When_(flag, _Out_) IN int* value);
#define CLASSIC_PLAIN(IN) IN
typedef void (*ClassicPlainMacro)(CLASSIC_PLAIN(int* value));
#define CLASSIC_PARAMETER(T, N) T N
typedef void (*ClassicMacroParameters)(IN CLASSIC_PARAMETER(int*, input), OUT CLASSIC_PARAMETER(int*, output));
typedef void (*ClassicGrouped)(int (IN *value));
typedef void (*ClassicGroupedTwice)(int (IN (*value)));
typedef void (*ClassicGroupedUnnamed)(int (IN *));
typedef void (*ClassicArrayBound)(int value[OUT 2]);

struct ClassicFields {
    int* first; OPTIONAL
    int* second; OPTIONAL
};

#undef IN
#define IN
#undef OUT
#define OUT
#undef OPTIONAL
#define OPTIONAL
typedef void (*ClassicRedefined)(IN int* input, OUT int* output OPTIONAL);
typedef void (*ClassicComment)(/* IN OUT OPTIONAL */ int* value);

#undef IN
#define IN const
typedef void (*ClassicNonempty)(IN int* value);
