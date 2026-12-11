#define INPUT __attribute__((annotate("windows_clang:sal:2:_In_\n()\n()")))
#define OUTPUT __attribute__((annotate("windows_clang:sal:2:_Out_\n()\n()")))
#define OPTIONAL_INPUT __attribute__((annotate("windows_clang:sal:2:_In_opt_\n()\n()")))

struct Callbacks {
    void (__stdcall *input)(INPUT int* value);
    void (__stdcall *output)(OUTPUT int* value);
    void (__stdcall *optional)(OPTIONAL_INPUT int* value);
    void (__stdcall *plain)(int* value);
};
