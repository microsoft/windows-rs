#define INPUT __attribute__((annotate("windows_clang:sal:2:_In_\n()\n()")))
#define OPTIONAL_INPUT __attribute__((annotate("windows_clang:sal:2:_In_opt_\n()\n()")))

extern "C" void __stdcall SetCallback(
    void (__stdcall *callback)(INPUT void* context, OPTIONAL_INPUT void* address));

typedef void (__cdecl *Nested)(
    void (__stdcall *callback)(INPUT int* value));

struct NestedStorage {
    void (__cdecl *callback)(
        void (__stdcall *inner)(INPUT int* value));
    void (__stdcall *array[2])(OPTIONAL_INPUT void* value);
    void (__stdcall **pointer)(INPUT int* value);
};

extern "C" void __cdecl SetNested(
    void (__cdecl *outer)(void (__stdcall *inner)(INPUT int* value)));

extern "C" void __cdecl SetFunction(void callback(INPUT int* value));
