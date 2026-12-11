#define INPUT __attribute__((annotate("windows_clang:sal:2:_In_\n()\n()")))
#define OPTIONAL_INPUT __attribute__((annotate("windows_clang:sal:2:_In_opt_\n()\n()")))

struct Allocator {
    void* context;
    void* (__stdcall *allocate)(INPUT void* context, INPUT unsigned size);
    void (__stdcall *release)(INPUT void* context, OPTIONAL_INPUT void* address);
};
