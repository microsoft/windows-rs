#define INPUT __attribute__((annotate("windows_clang:sal:2:_In_\n()\n()")))
#define OUTPUT __attribute__((annotate("windows_clang:sal:2:_Out_\n()\n()")))

#if defined(_M_IX86)
struct Across_0 { int value; };
#endif
#if defined(_M_ARM64)
struct Across_1 { int value; };
#endif
struct Across {
    void (*callback)(INPUT int* value);
};

struct Container {
    int leading;
    struct { int value; } first;
    int gap;
    struct { void (*callback)(INPUT int* value); } second;
    void (*callback)(OUTPUT int* value);
};

struct Named {
    struct Child_0 { int value; } child;
};
struct Named_Child {
    void (*callback)(INPUT int* value);
};

struct Shifted {
#if defined(_M_IX86)
    int padding;
#endif
    struct { void (*callback)(INPUT int* value); } nested;
};
