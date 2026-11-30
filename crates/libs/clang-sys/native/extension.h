#pragma once
#include <clang-c/Index.h>

#ifdef WINDOWS_CLANG_EXPORTS
#define WINDOWS_CLANG_API __declspec(dllexport)
#else
#define WINDOWS_CLANG_API __declspec(dllimport)
#endif

#ifdef __cplusplus
extern "C" {
#endif

enum WindowsClangStatus {
    WindowsClangSuccess = 0,
    WindowsClangInvalidArgument = 1,
    WindowsClangWrongKind = 2,
    WindowsClangDependent = 3,
    WindowsClangParseFailed = 4,
    WindowsClangIndeterminate = 5
};

enum WindowsClangMacroKind {
    WindowsClangMacroUndefined = 0,
    WindowsClangMacroFunctionLike = 1,
    WindowsClangMacroEmpty = 2,
    WindowsClangMacroRejected = 3,
    WindowsClangMacroValue = 4,
    WindowsClangMacroFunction = 5
};

// Conservatively detects active empty marker macros referenced by a macro's replacement graph.
// This does not establish a parameter owner or expand function-like macro arguments.
// Token pasting returns Indeterminate rather than claiming marker absence without rescanning.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_macroHasParameterMarkers(
    CXCursor cursor, unsigned* result);

// Active definition at the end of the source and the outcome of its expression probes.
struct WindowsClangMacroProbe {
    enum WindowsClangMacroKind kind;
    CXString file;
    unsigned line;
    unsigned column;
    CXString diagnostics;
    // Name of the declaration a function probe references.
    CXString target;
};

enum WindowsClangFunctionProperties {
    WindowsClangExtendedParameters = 1,
    WindowsClangExtraAttributes = 2,
    WindowsClangArmSMEAttributes = 4,
    WindowsClangFunctionEffects = 8,
    WindowsClangMethodQualifiers = 16,
    WindowsClangRefQualifier = 32,
    WindowsClangCFIUncheckedCallee = 64
};

enum WindowsClangTypeQualifiers {
    WindowsClangConst = 1,
    WindowsClangVolatile = 2,
    WindowsClangRestrict = 4,
    WindowsClangUnaligned = 8,
    WindowsClangOtherQualifiers = 16
};

enum WindowsClangPointerRepresentation {
    WindowsClangNativePointer = 0,
    WindowsClangPointer64 = 1,
    WindowsClangSignedPointer32 = 2,
    WindowsClangUnsignedPointer32 = 3,
    WindowsClangOtherPointer = 4
};

struct WindowsClangPointerInfo {
    enum WindowsClangPointerRepresentation representation;
    CXType pointee;
};

struct WindowsClangFunctionInfo {
    unsigned has_regparm;
    unsigned regparm;
    unsigned no_return;
    unsigned produces_result;
    unsigned no_caller_saved_registers;
    unsigned no_cf_check;
    unsigned cmse_nonsecure_call;
    unsigned additional_properties;
};

struct WindowsClangRecordInfo {
    unsigned can_pass_in_registers;
    unsigned empty;
    unsigned non_trivial_copy_assignment;
    unsigned deleted_copy_assignment;
    unsigned non_trivial_destructor;
    unsigned user_provided_constructor;
    unsigned constructor_template;
};

enum WindowsClangConventionOrigin {
    WindowsClangConventionUnknown = 0,
    WindowsClangConventionDefault = 1,
    WindowsClangConventionExplicit = 2
};

struct WindowsClangImportConvention {
    enum WindowsClangConventionOrigin origin;
    CXType stdcall_type;
    CXString stdcall_symbol;
};

enum WindowsClangAlignmentKind {
    WindowsClangAlignmentGNU = 0,
    WindowsClangAlignmentStandard = 1,
    WindowsClangAlignmentDeclspec = 2
};

struct WindowsClangAlignmentInfo {
    unsigned bits;
    enum WindowsClangAlignmentKind kind;
};

enum WindowsClangLanguageLinkage {
    WindowsClangNoLanguageLinkage = 0,
    WindowsClangCLanguageLinkage = 1,
    WindowsClangCXXLanguageLinkage = 2
};

WINDOWS_CLANG_API unsigned windows_clang_getABIVersion(void);
WINDOWS_CLANG_API const char* windows_clang_getLLVMVersion(void);
WINDOWS_CLANG_API const void* windows_clang_getRuntimeIdentity(void);
// Outermost expansion endpoints, retaining their file instances without a filename lookup.
// The input range must belong to unit. Cross-file ranges remain cross-file.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getExpansionRange(
    CXTranslationUnit unit, CXSourceRange range, CXSourceRange* result);
// Names are static strings owned by the library; non-attribute inputs return null.
WINDOWS_CLANG_API const char* windows_clang_getAttributeKindName(CXCursor cursor);
WINDOWS_CLANG_API const char* windows_clang_getTypeAttributeKindName(CXType type);
// Ordinary narrow string literal after implicit conversions, with no embedded null bytes.
// The caller disposes the returned string. Does not accept references to string variables.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getStringLiteral(
    CXCursor cursor, CXString* value);
// Includes qualifiers inherited through typedefs; OtherQualifiers requires further decoding.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getTypeQualifiers(
    CXType type, unsigned* qualifiers);
// Removes only decoded pointer-size address spaces from the returned pointee.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getPointerInfo(
    CXType type, struct WindowsClangPointerInfo* info);
// Function prototype method qualifiers, distinct from qualifiers on the function type itself.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getMethodQualifiers(
    CXType type, unsigned* qualifiers);
// Absolute Microsoft vftable slot; rejects virtual-base or secondary-vptr adjustment.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getVirtualMethodSlot(
    CXCursor cursor, unsigned long long* slot);
// Null cursor/empty string means no default. The caller disposes the compiler-printed expression.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getParameterDefaultArgument(
    CXCursor parameter, CXCursor* expression, CXString* spelling);
// Distinguishes declarator grouping from macro arguments, expressions, and nested parameter lists.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_isParameterDeclaratorParen(
    CXCursor parameter, CXSourceLocation location, unsigned* result);
// Name written in the source when only object-like macros whose replacement is exactly one
// identifier rewrote the declared name; otherwise, including unnamed declarations, empty.
// The caller disposes the string.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getWrittenName(
    CXCursor cursor, CXString* name);
// Resolves the object-like macro active at a file location using compiler history, including
// restored definitions. The location must belong to unit, with detailed preprocessing enabled.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getMacroDefinition(
    CXTranslationUnit unit, const char* name, CXSourceLocation location, CXCursor* definition);
// Reports the compiler's most recent function redeclaration in the same translation unit.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getLatestFunctionDeclaration(
    CXCursor cursor, CXCursor* declaration);
// Writes the requested maximum field alignment in bits, not the observed record alignment.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getMaxFieldAlignment(
    CXCursor cursor, unsigned* alignment_bits);
// Evaluated request, including zero, rather than the resulting declaration layout.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getAlignment(
    CXCursor cursor, struct WindowsClangAlignmentInfo* info);
// Reads TypeVisibilityAttr, not the declaration's effective symbol visibility.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getTypeVisibility(
    CXCursor cursor, enum CXVisibilityKind* visibility);
// Whether a typedef's direct type specifier defines its underlying record or enum.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getTypedefDefinition(
    CXCursor cursor, unsigned* defines_tag);
// Compiler-provided typedef declaration, independently of its source location.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getTypedefImplicit(
    CXCursor cursor, unsigned* is_implicit);
// Whether a child expression is a fixed array bound or bitfield width, not an initializer.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getLayoutExpression(
    CXCursor declaration, CXCursor expression, unsigned* is_layout_expression);
// Includes initializers that the stock cursor visitor omits, such as bitfield initializers.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getFieldInitializer(
    CXCursor cursor, unsigned* has_initializer);
// additional_properties flags prototype information that this structure does not decode.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getFunctionInfo(
    CXType type, struct WindowsClangFunctionInfo* info);
// Complete-record special-member semantics, distinct from field layout and C language linkage.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getRecordInfo(
    CXCursor cursor, struct WindowsClangRecordInfo* info);
// A compiler-derived x86 alternative, not a declaration or proof of DLL ownership.
// Invalid stdcall_type means no candidate. The caller disposes stdcall_symbol.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getImportConvention(
    CXCursor cursor, struct WindowsClangImportConvention* info);
// The caller owns the returned string and releases it with clang_disposeString.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getUuid(
    CXCursor cursor, CXString* uuid);
// Reads one DeprecatedAttr, not effective platform availability. Both strings are caller-owned.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getDeprecation(
    CXCursor cursor, CXString* message, CXString* replacement);
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getLanguageLinkage(
    CXCursor cursor, enum WindowsClangLanguageLinkage* linkage);
// Unlike clang_Cursor_Evaluate, this rejects folding that ignores runtime side effects.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getIntegerConstantInitializer(
    CXCursor cursor, unsigned* is_constant);
// Compiler-accepted static initializer without runtime side effects or undefined behavior.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getConstantInitializer(
    CXCursor cursor, unsigned* is_constant);
// Numeric data-pointer static initializer with no relocation, side effects, or undefined behavior.
// The result is the pointer bit pattern sign-extended from the target pointer width.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getConstantPointerInitializer(
    CXCursor cursor, long long* value);
// Original typeof operand in a variable or typedef declaration, before initializer conversions.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getTypeOfOperand(
    CXCursor cursor, CXCursor* expression);
// Desugars only compiler-predefined types, such as the result type of sizeof, not user typedefs.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getPredefinedType(
    CXType type, CXType* underlying);
// Evaluates an unsigned integer leaf in a constant aggregate initializer. Indices select
// struct fields or array elements; no source tokens or object-memory layout are interpreted.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_getConstantIntegerElement(
    CXCursor cursor, const unsigned* indices, unsigned count, unsigned long long* value);
// Parses the source once, then checks each named object-like macro in its own incremental input:
// a `__typeof__` probe followed by an initializer probe, as `windows-clang` generates them.
// Errors in one probe cannot affect another. Every returned string is caller-owned. If the source
// itself fails to parse, returns WindowsClangParseFailed with its diagnostics in `error`.
WINDOWS_CLANG_API enum WindowsClangStatus windows_clang_probeMacros(
    const char* source_filename, const char* const* command_line_args, int num_command_line_args,
    struct CXUnsavedFile* unsaved_files, unsigned num_unsaved_files, const char* const* names,
    unsigned num_names, struct WindowsClangMacroProbe* probes, CXString* error);

#ifdef __cplusplus
}
#endif
