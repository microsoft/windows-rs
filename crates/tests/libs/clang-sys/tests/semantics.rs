#![allow(non_upper_case_globals)]

use std::ffi::{CStr, CString};
use windows_clang_sys::*;

#[test]
fn native_semantics() {
    helpers::ensure_libclang();
    load().unwrap();
    for target in [
        "i686-pc-windows-msvc",
        "x86_64-pc-windows-msvc",
        "aarch64-pc-windows-msvc",
    ] {
        let session = Session::new(target);
        let declarations = children(unsafe { clang_getTranslationUnitCursor(session.unit) });
        let find = |name: &str| {
            *declarations
                .iter()
                .find(|cursor| text(unsafe { clang_getCursorSpelling(**cursor) }) == name)
                .unwrap()
        };
        expansion_ranges(session.unit, &find);
        for (name, expected) in [
            ("NativeGroupedParameter", vec![0, 1]),
            ("NativeUnnamedGroupedParameter", vec![0, 1]),
            ("NativeNestedParameter", vec![0, 1, 0, 0]),
            ("NativeParameterExpression", vec![0, 0]),
            ("NativeParameterAttribute", vec![0, 0, 0, 0]),
        ] {
            let parameter = children(find(name))[0];
            let mut tokens = std::ptr::null_mut();
            let mut count = 0;
            unsafe {
                clang_tokenize(
                    session.unit,
                    clang_getCursorExtent(find(name)),
                    &raw mut tokens,
                    &raw mut count,
                );
            }
            let mut actual = Vec::new();
            for index in 0..count as usize {
                let token = unsafe { *tokens.add(index) };
                if text(unsafe { clang_getTokenSpelling(session.unit, token) }) != "(" {
                    continue;
                }
                let mut result = 99;
                assert_eq!(
                    unsafe {
                        windows_clang_isParameterDeclaratorParen(
                            parameter,
                            clang_getTokenLocation(session.unit, token),
                            &raw mut result,
                        )
                    },
                    WindowsClangSuccess,
                    "{target}: {name}",
                );
                actual.push(result);
            }
            unsafe { clang_disposeTokens(session.unit, tokens, count) };
            assert_eq!(actual, expected, "{target}: {name}");
        }
        let parameter = children(find("NativeGroupedParameter"))[0];
        let mut result = 99;
        assert_eq!(
            unsafe {
                windows_clang_isParameterDeclaratorParen(
                    parameter,
                    clang_getNullLocation(),
                    &raw mut result,
                )
            },
            WindowsClangInvalidArgument,
        );
        assert_eq!(result, 99);
        assert_eq!(
            unsafe {
                windows_clang_isParameterDeclaratorParen(
                    find("NativeGroupedParameter"),
                    clang_getCursorLocation(parameter),
                    &raw mut result,
                )
            },
            WindowsClangWrongKind,
        );
        assert_eq!(
            unsafe {
                windows_clang_isParameterDeclaratorParen(
                    parameter,
                    clang_getCursorLocation(parameter),
                    std::ptr::null_mut(),
                )
            },
            WindowsClangInvalidArgument,
        );
        let macro_definitions: Vec<_> = declarations
            .iter()
            .filter(|cursor| {
                cursor.kind == CXCursor_MacroDefinition
                    && text(unsafe { clang_getCursorSpelling(**cursor) }) == "HISTORY_MACRO"
            })
            .collect();
        for (name, expected) in [
            ("PARAM_MARKED", Some(1)),
            ("PARAM_INDIRECT", Some(1)),
            ("PARAM_PLAIN", Some(0)),
            ("PARAM_STRING", Some(0)),
            ("PARAM_PASTE", None),
            ("PARAM_PASTED_OUT", None),
            ("PARAM_INDIRECT_PASTE", None),
            ("PARAM_CYCLE", Some(0)),
            ("PARAM_AFTER", Some(0)),
        ] {
            let cursor = *declarations
                .iter()
                .find(|cursor| {
                    cursor.kind == CXCursor_MacroExpansion
                        && text(unsafe { clang_getCursorSpelling(**cursor) }) == name
                })
                .unwrap();
            let mut markers = 99;
            assert_eq!(
                unsafe { windows_clang_macroHasParameterMarkers(cursor, &raw mut markers) },
                if expected.is_some() {
                    WindowsClangSuccess
                } else {
                    WindowsClangIndeterminate
                },
                "{target}: {name}",
            );
            if let Some(expected) = expected {
                assert_eq!(markers, expected, "{target}: {name}");
            }
        }
        let mut markers = 99;
        assert_eq!(
            unsafe {
                windows_clang_macroHasParameterMarkers(find("RecordPlain"), &raw mut markers)
            },
            WindowsClangWrongKind,
        );
        assert_eq!(markers, 99);
        assert_eq!(
            unsafe {
                windows_clang_macroHasParameterMarkers(find("RecordPlain"), std::ptr::null_mut())
            },
            WindowsClangInvalidArgument,
        );
        assert_eq!(macro_definitions.len(), 4);
        for (name, expected) in [
            ("HistoryOriginal", Some(0)),
            ("HistoryUndefined", None),
            ("HistoryReplacement", Some(1)),
            ("HistoryNested", Some(2)),
            ("HistoryInnerRestored", Some(1)),
            ("HistoryRestored", Some(0)),
            ("HistoryAfter", None),
            ("HistoryFunction", None),
        ] {
            let mut definition = *macro_definitions[0];
            let status = unsafe {
                windows_clang_getMacroDefinition(
                    session.unit,
                    c"HISTORY_MACRO".as_ptr(),
                    clang_getCursorLocation(find(name)),
                    &raw mut definition,
                )
            };
            if let Some(expected) = expected {
                assert_eq!(status, WindowsClangSuccess, "{target}: {name}");
                assert_ne!(
                    unsafe { clang_equalCursors(definition, *macro_definitions[expected]) },
                    0,
                    "{target}: {name}",
                );
            } else {
                assert_eq!(status, WindowsClangWrongKind, "{target}: {name}");
                assert_ne!(
                    unsafe { clang_equalCursors(definition, *macro_definitions[0]) },
                    0,
                );
            }
        }
        let location = unsafe { clang_getCursorLocation(find("HistoryOriginal")) };
        for (unit, name, location) in [
            (std::ptr::null_mut(), c"HISTORY_MACRO".as_ptr(), location),
            (session.unit, std::ptr::null(), location),
            (session.unit, c"".as_ptr(), location),
            (session.unit, c"HISTORY_MACRO".as_ptr(), unsafe {
                clang_getNullLocation()
            }),
        ] {
            let mut definition = *macro_definitions[0];
            assert_eq!(
                unsafe {
                    windows_clang_getMacroDefinition(unit, name, location, &raw mut definition)
                },
                WindowsClangInvalidArgument,
            );
            assert_ne!(
                unsafe { clang_equalCursors(definition, *macro_definitions[0]) },
                0,
            );
        }
        assert_eq!(
            unsafe {
                windows_clang_getMacroDefinition(
                    session.unit,
                    c"HISTORY_MACRO".as_ptr(),
                    clang_getCursorLocation(find("HistoryOriginal")),
                    std::ptr::null_mut(),
                )
            },
            WindowsClangInvalidArgument,
        );
        let redeclarations: Vec<_> = declarations
            .iter()
            .filter(|cursor| {
                text(unsafe { clang_getCursorSpelling(**cursor) }) == "NativeRedeclared"
            })
            .collect();
        assert_eq!(redeclarations.len(), 3);
        for cursor in &redeclarations {
            let mut latest = unsafe { clang_getNullCursor() };
            assert_eq!(
                unsafe { windows_clang_getLatestFunctionDeclaration(**cursor, &raw mut latest) },
                WindowsClangSuccess,
            );
            assert_ne!(
                unsafe { clang_equalCursors(latest, **redeclarations.last().unwrap()) },
                0,
            );
        }
        let mut unchanged = find("NativeRedeclared");
        assert_eq!(
            unsafe {
                windows_clang_getLatestFunctionDeclaration(find("RecordPlain"), &raw mut unchanged)
            },
            WindowsClangWrongKind,
        );
        assert_ne!(
            unsafe { clang_equalCursors(unchanged, find("NativeRedeclared")) },
            0,
        );
        assert_eq!(
            unsafe { windows_clang_getLatestFunctionDeclaration(unchanged, std::ptr::null_mut()) },
            WindowsClangInvalidArgument,
        );
        let annotation = children(find("NativeAnnotationStrings"))
            .into_iter()
            .find(|cursor| (unsafe { clang_getCursorKind(*cursor) }) == CXCursor_AnnotateAttr)
            .unwrap();
        let arguments = children(annotation);
        assert_eq!(arguments.len(), 7);
        for (argument, expected) in arguments.iter().zip([
            Some("name.dll"),
            Some("parenthesized"),
            Some("raw"),
            None,
            None,
            None,
            None,
        ]) {
            let mut value = CXString::default();
            let status = unsafe { windows_clang_getStringLiteral(*argument, &raw mut value) };
            if let Some(expected) = expected {
                assert_eq!(status, WindowsClangSuccess);
                assert_eq!(text(value), expected);
            } else {
                assert_eq!(status, WindowsClangWrongKind);
            }
        }
        assert_eq!(
            unsafe { windows_clang_getStringLiteral(arguments[0], std::ptr::null_mut()) },
            WindowsClangInvalidArgument,
        );
        let mut value = CXString::default();
        assert_eq!(
            unsafe { windows_clang_getStringLiteral(clang_getNullCursor(), &raw mut value) },
            WindowsClangWrongKind,
        );
        for (name, expected) in [
            ("RecordPlain", [1, 0, 0, 0, 0, 0]),
            ("RecordConstructed", [1, 0, 0, 0, 1, 0]),
            ("RecordDefaulted", [1, 0, 0, 0, 0, 0]),
            ("RecordCopied", [0, 0, 0, 0, 1, 0]),
            ("RecordAssigned", [1, 1, 0, 0, 0, 0]),
            ("RecordDeleted", [1, 0, 1, 0, 0, 0]),
            ("RecordImplicitDeleted", [1, 0, 1, 0, 0, 0]),
            (
                "RecordDestroyed",
                [u32::from(!target.starts_with("i686")), 0, 0, 1, 0, 0],
            ),
            ("RecordTemplate", [1, 0, 0, 0, 0, 1]),
        ] {
            let mut info = WindowsClangRecordInfo::default();
            assert_eq!(
                unsafe { windows_clang_getRecordInfo(find(name), &raw mut info) },
                WindowsClangSuccess,
                "{target}: {name}",
            );
            assert_eq!(
                [
                    info.can_pass_in_registers,
                    info.non_trivial_copy_assignment,
                    info.deleted_copy_assignment,
                    info.non_trivial_destructor,
                    info.user_provided_constructor,
                    info.constructor_template,
                ],
                expected,
                "{target}: {name}"
            );
        }
        let mut record_info = WindowsClangRecordInfo {
            can_pass_in_registers: 99,
            ..Default::default()
        };
        for (cursor, expected) in [
            (find("RecordForward"), WindowsClangDependent),
            (find("NativeCpp"), WindowsClangWrongKind),
            (unsafe { clang_getNullCursor() }, WindowsClangWrongKind),
        ] {
            assert_eq!(
                unsafe { windows_clang_getRecordInfo(cursor, &raw mut record_info) },
                expected
            );
            assert_eq!(record_info.can_pass_in_registers, 99);
        }
        assert_eq!(
            unsafe { windows_clang_getRecordInfo(find("RecordPlain"), std::ptr::null_mut()) },
            WindowsClangInvalidArgument,
        );
        for (name, expected) in [
            ("NativePointerNull", 0),
            ("NativePointerSentinel", -1),
            (
                "NativePointer32",
                if target.starts_with("i686") {
                    -1
                } else {
                    0xffffffff
                },
            ),
        ] {
            let mut value = 99;
            assert_eq!(
                unsafe { windows_clang_getConstantPointerInitializer(find(name), &raw mut value) },
                WindowsClangSuccess,
                "{name}"
            );
            assert_eq!(value, expected, "{name}");
        }
        for (name, expected) in [
            ("NativePointerRelocation", WindowsClangWrongKind),
            ("NativePointerSideEffect", WindowsClangDependent),
            ("NativePointerUndefined", WindowsClangDependent),
            ("NativeCppValue", WindowsClangWrongKind),
        ] {
            let mut value = 99;
            assert_eq!(
                unsafe { windows_clang_getConstantPointerInitializer(find(name), &raw mut value) },
                expected,
                "{name}"
            );
            assert_eq!(value, 99);
        }
        assert_eq!(
            unsafe {
                windows_clang_getConstantPointerInitializer(
                    find("NativePointerNull"),
                    std::ptr::null_mut(),
                )
            },
            WindowsClangInvalidArgument
        );
        let mut constant = 1;
        assert_eq!(
            unsafe {
                windows_clang_getConstantInitializer(
                    find("NativePointerSentinel"),
                    &raw mut constant,
                )
            },
            WindowsClangSuccess
        );
        assert_eq!(constant, 1);
        let mut pointer = 99;
        assert_eq!(
            unsafe {
                windows_clang_getConstantPointerInitializer(clang_getNullCursor(), &raw mut pointer)
            },
            WindowsClangWrongKind
        );
        assert_eq!(pointer, 99);
        for (name, expected) in [
            ("NativeTypeOfWord", "NativeMacroWord"),
            ("NativeTypeOfAlias", "NativeMacroWord"),
            ("NativeTypeOfText", "const char[7]"),
        ] {
            let mut expression = unsafe { clang_getNullCursor() };
            assert_eq!(
                unsafe { windows_clang_getTypeOfOperand(find(name), &raw mut expression) },
                WindowsClangSuccess
            );
            assert_eq!(
                text(unsafe { clang_getTypeSpelling(clang_getCursorType(expression)) }),
                expected
            );
        }
        let mut expression = unsafe { clang_getNullCursor() };
        assert_eq!(
            unsafe {
                windows_clang_getTypeOfOperand(find("NativeTypeOfFunction"), &raw mut expression)
            },
            WindowsClangSuccess
        );
        while expression.kind == CXCursor_ParenExpr {
            let operands = children(expression);
            assert_eq!(operands.len(), 1);
            expression = operands[0];
        }
        assert_eq!(expression.kind, CXCursor_DeclRefExpr);
        let referenced = unsafe { clang_getCursorReferenced(expression) };
        assert_eq!(referenced.kind, CXCursor_FunctionDecl);
        assert_eq!(
            text(unsafe { clang_getCursorSpelling(referenced) }),
            "NativeC"
        );
        let mut size = unsafe { clang_getNullCursor() };
        assert_eq!(
            unsafe { windows_clang_getTypeOfOperand(find("NativeTypeOfSize"), &raw mut size) },
            WindowsClangSuccess
        );
        let size = unsafe { clang_getCursorType(size) };
        let mut underlying = unsafe { clang_getCursorType(find("NativeCppValue")) };
        assert_eq!(
            unsafe { windows_clang_getPredefinedType(size, &raw mut underlying) },
            WindowsClangSuccess
        );
        assert_eq!(
            underlying.kind,
            if target.starts_with("i686") {
                CXType_UInt
            } else {
                CXType_ULongLong
            }
        );
        assert_eq!(
            unsafe { windows_clang_getPredefinedType(size, std::ptr::null_mut()) },
            WindowsClangInvalidArgument
        );
        let alias = unsafe { clang_getCursorType(find("NativeMacroWord")) };
        assert_eq!(alias.kind, CXType_Typedef);
        let sentinel = underlying;
        assert_eq!(
            unsafe { windows_clang_getPredefinedType(alias, &raw mut underlying) },
            WindowsClangWrongKind
        );
        assert_ne!(unsafe { clang_equalTypes(underlying, sentinel) }, 0);
        let mut unchanged = find("NativeCppValue");
        assert_eq!(
            unsafe { windows_clang_getTypeOfOperand(unchanged, &raw mut unchanged) },
            WindowsClangWrongKind
        );
        assert_ne!(
            unsafe { clang_equalCursors(unchanged, find("NativeCppValue")) },
            0
        );
        assert_eq!(
            unsafe {
                windows_clang_getTypeOfOperand(find("NativeTypeOfWord"), std::ptr::null_mut())
            },
            WindowsClangInvalidArgument
        );
        let methods: Vec<_> = children(find("NativeSlots"))
            .into_iter()
            .filter(|cursor| cursor.kind == CXCursor_CXXMethod)
            .collect();
        for (method, expected) in methods
            .iter()
            .zip([Some(3), Some(4), Some(2), Some(1), None])
        {
            let mut slot = 99;
            let status = unsafe { windows_clang_getVirtualMethodSlot(*method, &raw mut slot) };
            assert_eq!(
                status,
                if expected.is_some() {
                    WindowsClangSuccess
                } else {
                    WindowsClangWrongKind
                }
            );
            assert_eq!(slot, expected.unwrap_or(99));
        }
        assert_eq!(methods.len(), 5);
        let method = children(find("NativeSlotVirtual"))
            .into_iter()
            .find(|cursor| cursor.kind == CXCursor_CXXMethod)
            .unwrap();
        let mut slot = 99;
        assert_eq!(
            unsafe { windows_clang_getVirtualMethodSlot(method, &raw mut slot) },
            WindowsClangWrongKind
        );
        assert_eq!(slot, 99);
        assert_eq!(
            unsafe { windows_clang_getVirtualMethodSlot(find("NativeSlots"), &raw mut slot) },
            WindowsClangWrongKind
        );
        assert_eq!(slot, 99);
        assert_eq!(
            unsafe { windows_clang_getVirtualMethodSlot(method, std::ptr::null_mut()) },
            WindowsClangInvalidArgument
        );
        for (name, path, status, expected) in [
            ("NativeGuid", vec![0], WindowsClangSuccess, 0xffffffff),
            ("NativeGuid", vec![1], WindowsClangSuccess, 0x8000),
            ("NativeGuid", vec![2], WindowsClangSuccess, 5),
            ("NativeGuid", vec![3, 0], WindowsClangSuccess, 0xff),
            ("NativeGuid", vec![3, 7], WindowsClangSuccess, 0),
            ("NativeGuid", vec![3, 8], WindowsClangWrongKind, 99),
            ("NativeGuid", vec![4], WindowsClangWrongKind, 99),
            ("NativeGuid", vec![0, 0], WindowsClangWrongKind, 99),
            ("NativeGuid", vec![], WindowsClangWrongKind, 99),
            ("NativeGuidSideEffect", vec![0], WindowsClangDependent, 99),
            ("NativeUninitialized", vec![], WindowsClangWrongKind, 99),
            ("NativeCpp", vec![], WindowsClangWrongKind, 99),
            ("NativeWideString", vec![0], WindowsClangSuccess, 65),
            ("NativeWideString", vec![1], WindowsClangSuccess, 0xd83d),
            ("NativeWideString", vec![2], WindowsClangSuccess, 0xde00),
            ("NativeWideString", vec![3], WindowsClangSuccess, 0),
            ("NativeNegativeByte", vec![0], WindowsClangWrongKind, 99),
        ] {
            let mut value = 99;
            assert_eq!(
                unsafe {
                    windows_clang_getConstantIntegerElement(
                        find(name),
                        path.as_ptr(),
                        path.len() as u32,
                        &raw mut value,
                    )
                },
                status,
                "{name} {path:?}",
            );
            assert_eq!(value, expected, "{name} {path:?}");
        }
        let mut value = 99;
        assert_eq!(
            unsafe {
                windows_clang_getConstantIntegerElement(
                    find("NativeGuid"),
                    std::ptr::null(),
                    1,
                    &raw mut value,
                )
            },
            WindowsClangInvalidArgument,
        );
        assert_eq!(value, 99);
        assert_eq!(
            unsafe {
                windows_clang_getConstantIntegerElement(
                    find("NativeGuid"),
                    std::ptr::null(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            WindowsClangInvalidArgument,
        );
        for (name, expected) in [
            ("NativeDeprecated", ("use \"new\"\nnext", "")),
            ("NativeReplacement", ("old", "NewFunction")),
            ("NativeEmptyDeprecation", ("", "")),
        ] {
            let declaration = find(name);
            let attribute = children(declaration)
                .into_iter()
                .find(|cursor| {
                    (unsafe { clang_isAttribute(cursor.kind) }) != 0
                        && native_name(unsafe { windows_clang_getAttributeKindName(*cursor) })
                            == "Deprecated"
                })
                .unwrap();
            let mut message = CXString::default();
            let mut replacement = CXString::default();
            assert_eq!(
                unsafe {
                    windows_clang_getDeprecation(attribute, &raw mut message, &raw mut replacement)
                },
                WindowsClangSuccess,
            );
            assert_eq!(
                (text(message), text(replacement)),
                (expected.0.into(), expected.1.into())
            );
            assert_eq!(
                unsafe {
                    windows_clang_getDeprecation(
                        declaration,
                        &raw mut message,
                        &raw mut replacement,
                    )
                },
                WindowsClangWrongKind,
            );
            assert_eq!(
                unsafe {
                    windows_clang_getDeprecation(
                        attribute,
                        std::ptr::null_mut(),
                        &raw mut replacement,
                    )
                },
                WindowsClangInvalidArgument,
            );
            assert_eq!(
                unsafe {
                    windows_clang_getDeprecation(attribute, &raw mut message, std::ptr::null_mut())
                },
                WindowsClangInvalidArgument,
            );
        }
        for (parameter, expected) in
            children(find("NativeDefaults"))
                .into_iter()
                .zip([None, Some("3"), Some("nullptr")])
        {
            let mut expression = CXCursor::default();
            let mut spelling = CXString::default();
            assert_eq!(
                unsafe {
                    windows_clang_getParameterDefaultArgument(
                        parameter,
                        &raw mut expression,
                        &raw mut spelling,
                    )
                },
                WindowsClangSuccess,
            );
            assert_eq!(text(spelling), expected.unwrap_or(""));
            assert_eq!(
                unsafe { clang_Cursor_isNull(expression) } != 0,
                expected.is_none()
            );
            if expected.is_some() {
                assert!(
                    children(parameter)
                        .iter()
                        .any(|child| unsafe { clang_equalCursors(*child, expression) } != 0)
                );
            }
            assert_eq!(
                unsafe {
                    windows_clang_getParameterDefaultArgument(
                        parameter,
                        std::ptr::null_mut(),
                        &raw mut spelling,
                    )
                },
                WindowsClangInvalidArgument,
            );
            assert_eq!(
                unsafe {
                    windows_clang_getParameterDefaultArgument(
                        parameter,
                        &raw mut expression,
                        std::ptr::null_mut(),
                    )
                },
                WindowsClangInvalidArgument,
            );
        }
        let written_names = find("NativeWrittenNames");
        for (cursor, expected) in
            std::iter::once((written_names, "")).chain(children(written_names).into_iter().zip([
                "WrittenAlias",
                "",
                "",
            ]))
        {
            let mut name = CXString::default();
            assert_eq!(
                unsafe { windows_clang_getWrittenName(cursor, &raw mut name) },
                WindowsClangSuccess,
            );
            assert_eq!(text(name), expected);
        }
        assert_eq!(
            unsafe { windows_clang_getWrittenName(written_names, std::ptr::null_mut()) },
            WindowsClangInvalidArgument,
        );
        for (name, expected) in [
            ("QualifiedFunction", WindowsClangConst),
            ("VolatileFunction", WindowsClangVolatile),
            ("CVFunction", WindowsClangConst | WindowsClangVolatile),
            ("RestrictedFunction", WindowsClangRestrict),
        ] {
            let ty = unsafe { clang_getTypedefDeclUnderlyingType(find(name)) };
            let mut value = 99;
            assert_eq!(
                unsafe { windows_clang_getMethodQualifiers(ty, &raw mut value) },
                WindowsClangSuccess
            );
            assert_eq!(value, expected as u32);
            assert_eq!(
                unsafe { windows_clang_getMethodQualifiers(ty, std::ptr::null_mut()) },
                WindowsClangInvalidArgument
            );
        }
        for (cursor, expected) in std::iter::once((find("NativeComputed"), vec![1])).chain(
            children(find("NativeExpressions"))
                .into_iter()
                .map(|field| {
                    let expected = match text(unsafe { clang_getCursorSpelling(field) }).as_str() {
                        "bound" | "bits" | "initialized_bits" => vec![1],
                        "initialized" => vec![0],
                        "initialized_array" => vec![1, 0],
                        name => panic!("unexpected field {name}"),
                    };
                    (field, expected)
                }),
        ) {
            let mut initialized = 99;
            let status = unsafe { windows_clang_getFieldInitializer(cursor, &raw mut initialized) };
            if cursor.kind == CXCursor_FieldDecl {
                assert_eq!(status, WindowsClangSuccess);
                assert_eq!(
                    initialized,
                    u32::from(
                        text(unsafe { clang_getCursorSpelling(cursor) }).starts_with("initialized")
                    )
                );
                assert_eq!(
                    unsafe { windows_clang_getFieldInitializer(cursor, std::ptr::null_mut()) },
                    WindowsClangInvalidArgument
                );
            } else {
                assert_eq!(status, WindowsClangWrongKind);
                assert_eq!(initialized, 99);
            }
            let expressions: Vec<_> = children(cursor)
                .into_iter()
                .filter(|child| unsafe { clang_isExpression(child.kind) } != 0)
                .collect();
            let actual: Vec<_> = expressions
                .iter()
                .map(|&expression| {
                    let mut value = 99;
                    assert_eq!(
                        unsafe {
                            windows_clang_getLayoutExpression(cursor, expression, &raw mut value)
                        },
                        WindowsClangSuccess
                    );
                    assert_eq!(
                        unsafe {
                            windows_clang_getLayoutExpression(
                                cursor,
                                expression,
                                std::ptr::null_mut(),
                            )
                        },
                        WindowsClangInvalidArgument
                    );
                    value
                })
                .collect();
            assert_eq!(
                actual,
                expected,
                "{target}: {}",
                text(unsafe { clang_getCursorSpelling(cursor) })
            );
            let mut value = 99;
            assert_eq!(
                unsafe { windows_clang_getLayoutExpression(cursor, cursor, &raw mut value) },
                WindowsClangWrongKind
            );
            assert_eq!(value, 99);
        }
        let uuid = children(find("NativeUuid"))
            .into_iter()
            .find(|cursor| {
                (unsafe { clang_isAttribute(cursor.kind) }) != 0
                    && native_name(unsafe { windows_clang_getAttributeKindName(*cursor) }) == "Uuid"
            })
            .unwrap();
        let mut value = CXString::default();
        assert_eq!(
            unsafe { windows_clang_getUuid(uuid, &raw mut value) },
            WindowsClangSuccess
        );
        assert_eq!(
            text(value).to_ascii_lowercase(),
            "01234567-89ab-cdef-0123-456789abcdef"
        );
        assert_eq!(
            unsafe { windows_clang_getUuid(uuid, std::ptr::null_mut()) },
            WindowsClangInvalidArgument
        );
        let mut value = CXString::default();
        assert_eq!(
            unsafe { windows_clang_getUuid(find("NativeUuid"), &raw mut value) },
            WindowsClangWrongKind
        );
        let mut linkage_declarations = declarations.clone();
        for &cursor in &declarations {
            if cursor.kind == CXCursor_LinkageSpec {
                linkage_declarations.extend(children(cursor));
            }
        }
        import_conventions(target, &|name| {
            *linkage_declarations
                .iter()
                .find(|cursor| text(unsafe { clang_getCursorSpelling(**cursor) }) == name)
                .unwrap()
        });
        assert_eq!(
            children(unsafe { clang_getTranslationUnitCursor(session.unit) }).len(),
            declarations.len()
        );
        for (name, expected) in [
            ("NativeC", WindowsClangCLanguageLinkage),
            ("NativeCpp", WindowsClangCXXLanguageLinkage),
            ("NativeCValue", WindowsClangCLanguageLinkage),
            ("NativeCppValue", WindowsClangNoLanguageLinkage),
        ] {
            let cursor = *linkage_declarations
                .iter()
                .find(|cursor| text(unsafe { clang_getCursorSpelling(**cursor) }) == name)
                .unwrap();
            let mut value = WindowsClangNoLanguageLinkage;
            assert_eq!(
                unsafe { windows_clang_getLanguageLinkage(cursor, &raw mut value) },
                WindowsClangSuccess
            );
            assert_eq!(value, expected);
            assert_eq!(
                unsafe { windows_clang_getLanguageLinkage(cursor, std::ptr::null_mut()) },
                WindowsClangInvalidArgument
            );
        }
        let mut value = 99;
        assert_eq!(
            unsafe { windows_clang_getLanguageLinkage(find("NativeUuid"), &raw mut value) },
            WindowsClangWrongKind
        );
        assert_eq!(value, 99);
        for (name, expected) in [("NativeCppValue", 1), ("NativeSideEffect", 0)] {
            let cursor = find(name);
            let mut value = 99;
            assert_eq!(
                unsafe { windows_clang_getIntegerConstantInitializer(cursor, &raw mut value) },
                WindowsClangSuccess
            );
            assert_eq!(value, expected);
            assert_eq!(
                unsafe {
                    windows_clang_getIntegerConstantInitializer(cursor, std::ptr::null_mut())
                },
                WindowsClangInvalidArgument
            );
        }
        let mut value = 99;
        assert_eq!(
            unsafe {
                windows_clang_getIntegerConstantInitializer(find("NativeCpp"), &raw mut value)
            },
            WindowsClangWrongKind
        );
        assert_eq!(value, 99);
        let folded = unsafe { clang_Cursor_Evaluate(find("NativeSideEffect")) };
        assert!(!folded.is_null());
        assert_eq!(unsafe { clang_EvalResult_getAsInt(folded) }, 3);
        unsafe { clang_EvalResult_dispose(folded) };
        for (name, expected) in [
            ("NativeCppValue", 1),
            ("NativeFloat", 1),
            ("NativeDouble", 1),
            ("NativeBool", 1),
            ("NativeSideEffect", 0),
            ("NativeFloatSideEffect", 0),
            ("NativeUninitialized", 0),
            ("NativeMemberEnd", 1),
            ("NativeMemberOffset", 1),
            ("NativeSignedOverflow", 0),
            ("NativeDivisionByZero", 0),
            ("NativeNullRead", 0),
        ] {
            let cursor = find(name);
            let mut value = 99;
            assert_eq!(
                unsafe { windows_clang_getConstantInitializer(cursor, &raw mut value) },
                WindowsClangSuccess
            );
            assert_eq!(value, expected);
            assert_eq!(
                unsafe { windows_clang_getConstantInitializer(cursor, std::ptr::null_mut()) },
                WindowsClangInvalidArgument
            );
        }
        let mut value = 99;
        assert_eq!(
            unsafe { windows_clang_getConstantInitializer(find("NativeCpp"), &raw mut value) },
            WindowsClangWrongKind
        );
        assert_eq!(value, 99);
        let mut layouts = Vec::new();
        for (name, expected) in [
            ("NativeOwned", 1),
            ("NativeBuiltinArguments", 0),
            ("NativeAlias", 0),
            ("NativeTagAlias", 0),
            ("NativePointer", 0),
            ("NativeUsing", 0),
            ("NativeForwardAlias", 0),
            ("NativeOne", 1),
            ("NativeTwo", 1),
            ("NativeMultiPointer", 0),
            ("NativeArray", 0),
            ("NativeEnumAlias", 1),
            ("NativeAnonymous", 1),
            ("MacroOwned", 1),
        ] {
            let cursor = *declarations
                .iter()
                .find(|cursor| {
                    matches!(cursor.kind, CXCursor_TypedefDecl | CXCursor_TypeAliasDecl)
                        && text(unsafe { clang_getCursorSpelling(**cursor) }) == name
                })
                .unwrap();
            let mut value = 99;
            assert_eq!(
                unsafe { windows_clang_getTypedefDefinition(cursor, &raw mut value) },
                WindowsClangSuccess,
                "{target}: {name}, kind {}",
                cursor.kind
            );
            assert_eq!(value, expected, "{target}: {name}");
            assert_eq!(
                unsafe { windows_clang_getTypedefImplicit(cursor, &raw mut value) },
                WindowsClangSuccess
            );
            assert_eq!(value, 0, "{target}: {name}");
            assert_eq!(
                unsafe { windows_clang_getTypedefDefinition(cursor, std::ptr::null_mut()) },
                WindowsClangInvalidArgument
            );
        }
        let mut value = 99;
        assert_eq!(
            unsafe { windows_clang_getTypedefDefinition(find("NativeTag"), &raw mut value) },
            WindowsClangWrongKind
        );
        assert_eq!(value, 99);
        let builtin = unsafe {
            clang_getTypeDeclaration(clang_getTypedefDeclUnderlyingType(find(
                "NativeBuiltinArguments",
            )))
        };
        assert_eq!(
            unsafe { windows_clang_getTypedefImplicit(builtin, &raw mut value) },
            WindowsClangSuccess
        );
        assert_eq!(value, 1);
        assert_eq!(
            unsafe { windows_clang_getTypedefImplicit(builtin, std::ptr::null_mut()) },
            WindowsClangInvalidArgument
        );
        value = 99;
        assert_eq!(
            unsafe { windows_clang_getTypedefImplicit(find("NativeTag"), &raw mut value) },
            WindowsClangWrongKind
        );
        assert_eq!(value, 99);
        for (name, expected) in [("PackOne", 8), ("PackTwo", 16)] {
            let record = find(name);
            let ty = unsafe { clang_getCursorType(record) };
            layouts.push(unsafe { (clang_Type_getSizeOf(ty), clang_Type_getAlignOf(ty)) });
            let attributes: Vec<_> = children(record)
                .into_iter()
                .filter(|cursor| unsafe { clang_isAttribute(cursor.kind) } != 0)
                .collect();
            assert_eq!(attributes.len(), 1);
            let attribute = attributes[0];
            assert_eq!(attribute.kind, CXCursor_UnexposedAttr);
            assert_eq!(
                native_name(unsafe { windows_clang_getAttributeKindName(attribute) }),
                "MaxFieldAlignment"
            );
            let mut bits = 0;
            assert_eq!(
                unsafe { windows_clang_getMaxFieldAlignment(attribute, &raw mut bits) },
                WindowsClangSuccess
            );
            assert_eq!(bits, expected);
            assert_eq!(
                unsafe { windows_clang_getMaxFieldAlignment(attribute, std::ptr::null_mut()) },
                WindowsClangInvalidArgument
            );
            assert_eq!(
                unsafe { windows_clang_getMaxFieldAlignment(record, &raw mut bits) },
                WindowsClangWrongKind
            );
            assert_eq!(bits, expected);
        }
        assert_eq!(layouts, [(1, 1), (1, 1)]);
        for (name, expected) in [
            ("Visible", CXVisibility_Default),
            ("Hidden", CXVisibility_Hidden),
            ("Protected", CXVisibility_Protected),
            ("TypeVisible", CXVisibility_Default),
            ("_GUID", CXVisibility_Default),
        ] {
            let record = find(name);
            let attribute = children(record)
                .into_iter()
                .find(|cursor| {
                    (unsafe { clang_isAttribute(cursor.kind) }) != 0
                        && native_name(unsafe { windows_clang_getAttributeKindName(*cursor) })
                            == "TypeVisibility"
                })
                .unwrap();
            let mut value = CXVisibility_Invalid;
            assert_eq!(
                unsafe { windows_clang_getTypeVisibility(attribute, &raw mut value) },
                WindowsClangSuccess
            );
            assert_eq!(value, expected, "{target}: {name}");
            assert_eq!(
                unsafe { windows_clang_getTypeVisibility(record, &raw mut value) },
                WindowsClangWrongKind
            );
            assert_eq!(value, expected);
            assert_eq!(
                unsafe { windows_clang_getTypeVisibility(attribute, std::ptr::null_mut()) },
                WindowsClangInvalidArgument
            );
        }
        let symbol = children(find("SymbolHidden"))
            .into_iter()
            .find(|cursor| unsafe { clang_isAttribute(cursor.kind) } != 0)
            .unwrap();
        let mut visibility = CXVisibility_Invalid;
        assert_eq!(
            unsafe { windows_clang_getTypeVisibility(symbol, &raw mut visibility) },
            WindowsClangWrongKind
        );
        assert_eq!(visibility, CXVisibility_Invalid);
        for (name, bits, kind) in [
            ("AlignFour", 32, WindowsClangAlignmentDeclspec),
            ("AlignEight", 64, WindowsClangAlignmentDeclspec),
            ("AlignZero", 0, WindowsClangAlignmentStandard),
            ("AlignStandard", 128, WindowsClangAlignmentStandard),
            ("AlignType", 128, WindowsClangAlignmentStandard),
            ("AlignGNU", 256, WindowsClangAlignmentGNU),
            ("AlignDefault", 128, WindowsClangAlignmentGNU),
        ] {
            let record = find(name);
            let attribute = children(record)
                .into_iter()
                .find(|cursor| unsafe { clang_isAttribute(cursor.kind) } != 0)
                .unwrap();
            let mut value = WindowsClangAlignmentInfo::default();
            assert_eq!(
                unsafe { windows_clang_getAlignment(attribute, &raw mut value) },
                WindowsClangSuccess
            );
            assert_eq!((value.bits, value.kind), (bits, kind), "{target}: {name}");
            assert_eq!(
                unsafe { windows_clang_getAlignment(record, &raw mut value) },
                WindowsClangWrongKind
            );
            assert_eq!((value.bits, value.kind), (bits, kind));
            assert_eq!(
                unsafe { windows_clang_getAlignment(attribute, std::ptr::null_mut()) },
                WindowsClangInvalidArgument
            );
        }
        let layout = |name| {
            let ty = unsafe { clang_getCursorType(find(name)) };
            unsafe { (clang_Type_getSizeOf(ty), clang_Type_getAlignOf(ty)) }
        };
        assert_eq!(layout("AlignFour"), layout("AlignEight"));
        let dependent = children(find("AlignDependent"))
            .into_iter()
            .find(|cursor| unsafe { clang_isAttribute(cursor.kind) } != 0)
            .unwrap();
        let mut value = WindowsClangAlignmentInfo {
            bits: 99,
            ..Default::default()
        };
        assert_eq!(
            unsafe { windows_clang_getAlignment(dependent, &raw mut value) },
            WindowsClangDependent
        );
        assert_eq!(value.bits, 99);
        let function =
            |name| unsafe { clang_getPointeeType(clang_getTypedefDeclUnderlyingType(find(name))) };
        for (name, kind) in [("Cdecl", "CDecl"), ("Stdcall", "StdCall")] {
            let ty = function(name);
            assert_eq!(ty.kind, CXType_Attributed);
            assert_eq!(
                native_name(unsafe { windows_clang_getTypeAttributeKindName(ty) }),
                kind
            );
        }
        let plain = function("Plain");
        assert!(unsafe { windows_clang_getTypeAttributeKindName(plain) }.is_null());
        let plain_info = info(plain);
        assert_eq!(
            (
                plain_info.has_regparm,
                plain_info.regparm,
                plain_info.no_return,
                plain_info.additional_properties
            ),
            (0, 0, 0, 0)
        );
        for (name, count) in [("Registers", 2), ("ZeroRegisters", 0)] {
            let ty = function(name);
            assert_eq!(ty.kind, CXType_FunctionProto);
            assert_eq!(unsafe { clang_getFunctionTypeCallingConv(ty) }, unsafe {
                clang_getFunctionTypeCallingConv(plain)
            });
            let value = info(ty);
            if target.starts_with("i686") {
                assert_eq!((value.has_regparm, value.regparm), (1, count));
                assert_eq!(unsafe { clang_equalTypes(ty, plain) }, 0);
            } else {
                assert_eq!((value.has_regparm, value.regparm), (0, 0));
            }
            assert_eq!(value.additional_properties, 0);
        }
        assert_eq!(info(function("PlainVoid")).no_return, 0);
        assert_eq!(info(function("NoReturn")).no_return, 1);
        let qualified = unsafe { clang_getTypedefDeclUnderlyingType(find("QualifiedFunction")) };
        assert_ne!(
            info(qualified).additional_properties & WindowsClangMethodQualifiers as u32,
            0
        );
        let invalid = CXType::default();
        let mut value = WindowsClangFunctionInfo {
            regparm: 99,
            ..Default::default()
        };
        assert_eq!(
            unsafe { windows_clang_getFunctionInfo(invalid, &raw mut value) },
            WindowsClangWrongKind
        );
        assert_eq!(value.regparm, 99);
        for (name, expected) in [
            ("PlainInt", 0),
            ("CVInt", WindowsClangConst | WindowsClangVolatile),
            ("InheritedCVInt", WindowsClangConst | WindowsClangVolatile),
            ("RestrictedPointer", WindowsClangRestrict),
            ("UnalignedInt", WindowsClangUnaligned),
            ("InheritedUnalignedInt", WindowsClangUnaligned),
            ("UnalignedByteRecord", WindowsClangUnaligned),
            ("InheritedUnalignedByteRecord", WindowsClangUnaligned),
            ("AddressSpaceInt", WindowsClangOtherQualifiers),
        ] {
            let ty = unsafe { clang_getTypedefDeclUnderlyingType(find(name)) };
            let mut qualifiers = 99;
            assert_eq!(
                unsafe { windows_clang_getTypeQualifiers(ty, &raw mut qualifiers) },
                WindowsClangSuccess
            );
            assert_eq!(qualifiers, expected as u32, "{target}: {name}");
        }
        for (name, alignment) in [
            ("UnalignedInt", 4),
            ("InheritedUnalignedInt", 4),
            ("UnalignedByteRecord", 1),
            ("InheritedUnalignedByteRecord", 1),
        ] {
            let ty = unsafe {
                clang_getUnqualifiedType(clang_getCanonicalType(
                    clang_getTypedefDeclUnderlyingType(find(name)),
                ))
            };
            let mut qualifiers = 99;
            assert_eq!(
                unsafe { windows_clang_getTypeQualifiers(ty, &raw mut qualifiers) },
                WindowsClangSuccess
            );
            assert_eq!(qualifiers, 0, "{target}: {name}");
            assert_eq!(
                unsafe { clang_Type_getAlignOf(ty) },
                alignment,
                "{target}: {name}"
            );
        }
        let mut qualifiers = 99;
        let x86 = target.starts_with("i686");
        for (name, size, nondefault) in [
            ("NativeDefaultPointer", if x86 { 4 } else { 8 }, false),
            ("NativePointer64", 8, x86),
            ("NativeSignedPointer32", 4, !x86),
            ("NativeUnsignedPointer32", 4, true),
        ] {
            let ty =
                unsafe { clang_getCanonicalType(clang_getTypedefDeclUnderlyingType(find(name))) };
            assert_eq!(ty.kind, CXType_Pointer, "{target}: {name}");
            assert_eq!(
                unsafe { clang_Type_getSizeOf(ty) },
                size,
                "{target}: {name}"
            );
            assert_eq!(
                unsafe { clang_Type_getAlignOf(ty) },
                size,
                "{target}: {name}"
            );
            let pointee = unsafe { clang_getPointeeType(ty) };
            assert_eq!(
                unsafe { windows_clang_getTypeQualifiers(pointee, &raw mut qualifiers) },
                WindowsClangSuccess
            );
            assert_eq!(
                qualifiers,
                if nondefault {
                    WindowsClangOtherQualifiers as u32
                } else {
                    0
                },
                "{target}: {name}"
            );
            assert_eq!(
                unsafe { clang_getAddressSpace(pointee) } != 0,
                nondefault,
                "{target}: {name}"
            );
        }
        qualifiers = 99;
        for (name, representation, expected_qualifiers) in [
            ("NativeDefaultPointer", WindowsClangNativePointer, 0),
            ("NativePointer64", WindowsClangPointer64, 0),
            ("NativeSignedPointer32", WindowsClangSignedPointer32, 0),
            ("NativeUnsignedPointer32", WindowsClangUnsignedPointer32, 0),
            (
                "NativeQualifiedPointer64",
                WindowsClangPointer64,
                WindowsClangConst | WindowsClangVolatile,
            ),
            (
                "NativeInheritedPointer64",
                WindowsClangPointer64,
                WindowsClangConst | WindowsClangVolatile,
            ),
            (
                "NativeOtherPointer",
                WindowsClangOtherPointer,
                WindowsClangOtherQualifiers,
            ),
        ] {
            let ty = unsafe { clang_getTypedefDeclUnderlyingType(find(name)) };
            let mut info = WindowsClangPointerInfo::default();
            assert_eq!(
                unsafe { windows_clang_getPointerInfo(ty, &raw mut info) },
                WindowsClangSuccess,
                "{target}: {name}"
            );
            assert_eq!(info.representation, representation, "{target}: {name}");
            let mut actual = 99;
            assert_eq!(
                unsafe { windows_clang_getTypeQualifiers(info.pointee, &raw mut actual) },
                WindowsClangSuccess
            );
            assert_eq!(actual, expected_qualifiers as u32, "{target}: {name}");
        }
        let mut pointer_info = WindowsClangPointerInfo::default();
        assert_eq!(
            unsafe { windows_clang_getPointerInfo(invalid, &raw mut pointer_info) },
            WindowsClangWrongKind
        );
        assert_eq!(
            unsafe { windows_clang_getPointerInfo(plain, std::ptr::null_mut()) },
            WindowsClangInvalidArgument
        );
        assert_eq!(
            unsafe { windows_clang_getTypeQualifiers(invalid, &raw mut qualifiers) },
            WindowsClangWrongKind
        );
        assert_eq!(qualifiers, 99);
        assert_eq!(
            unsafe { windows_clang_getTypeQualifiers(plain, std::ptr::null_mut()) },
            WindowsClangInvalidArgument
        );
        assert_eq!(
            unsafe { windows_clang_getFunctionInfo(plain, std::ptr::null_mut()) },
            WindowsClangInvalidArgument
        );
    }
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                assert_eq!(unsafe { windows_clang_getABIVersion() }, 27);
                assert_eq!(
                    native_name(unsafe { windows_clang_getLLVMVersion() }),
                    LIBCLANG_VERSION
                );
            });
        }
    });
}

fn expansion_ranges(unit: CXTranslationUnit, find: &impl Fn(&str) -> CXCursor) {
    let plain = unsafe { clang_getCursorExtent(find("NativeGroupedParameter")) };
    let macro_range = unsafe { clang_getCursorExtent(children(find("NativeMacroLocation"))[0]) };
    let argument = unsafe { clang_getCursorExtent(children(find("PlainParameter"))[0]) };
    let cross_file = unsafe {
        clang_getRange(
            clang_getCursorLocation(find("__clang__")),
            clang_getCursorLocation(find("NativeGroupedParameter")),
        )
    };
    for original in [plain, macro_range, argument, cross_file] {
        let mut expanded = unsafe { clang_getNullRange() };
        assert_eq!(
            unsafe { windows_clang_getExpansionRange(unit, original, &raw mut expanded) },
            WindowsClangSuccess,
        );
        // The built-in buffer has no CXFile for a filename round-trip.
        if unsafe { clang_equalRanges(original, cross_file) } != 0 {
            assert_ne!(unsafe { clang_equalRanges(expanded, original) }, 0);
            continue;
        }
        for (before, after) in unsafe {
            [
                (clang_getRangeStart(original), clang_getRangeStart(expanded)),
                (clang_getRangeEnd(original), clang_getRangeEnd(expanded)),
            ]
        } {
            let mut file = std::ptr::null_mut();
            let mut offset = 0;
            unsafe {
                clang_getExpansionLocation(
                    before,
                    &raw mut file,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    &raw mut offset,
                );
            }
            let expected = unsafe { clang_getLocationForOffset(unit, file, offset) };
            assert_ne!(
                unsafe { clang_equalLocations(after, expected) },
                0,
                "file={file:p} offset={offset} before={} after={} expected={}",
                before.int_data,
                after.int_data,
                expected.int_data,
            );
        }
        if unsafe { clang_equalRanges(original, macro_range) } != 0 {
            assert_eq!(unsafe { clang_equalRanges(original, expanded) }, 0);
            let mut tokens = std::ptr::null_mut();
            let mut count = 0;
            unsafe { clang_tokenize(unit, expanded, &raw mut tokens, &raw mut count) };
            let spelling: Vec<_> = (0..count as usize)
                .map(|index| text(unsafe { clang_getTokenSpelling(unit, *tokens.add(index)) }))
                .collect();
            unsafe { clang_disposeTokens(unit, tokens, count) };
            assert_eq!(spelling, ["NATIVE_LOCATION_NESTED"]);
        }
    }
    for (unit, range) in [
        (std::ptr::null_mut(), plain),
        (unit, unsafe { clang_getNullRange() }),
    ] {
        let mut output = plain;
        assert_eq!(
            unsafe { windows_clang_getExpansionRange(unit, range, &raw mut output) },
            WindowsClangInvalidArgument,
        );
        assert_ne!(unsafe { clang_equalRanges(output, plain) }, 0);
    }
    assert_eq!(
        unsafe { windows_clang_getExpansionRange(unit, plain, std::ptr::null_mut()) },
        WindowsClangInvalidArgument,
    );
}

fn import_conventions(target: &str, find: &impl Fn(&str) -> CXCursor) {
    for (name, explicit, candidate) in [
        ("NativeC", false, true),
        ("NativeExplicitC", true, false),
        ("NativeExplicitStdcall", true, false),
        ("NativeExplicitAlias", true, false),
        ("NativeDefaultAlias", false, true),
        ("NativeImplicitComplex", false, true),
        ("NativeReturnedCallback", false, true),
        ("NativeVariadicImport", false, false),
        ("NativeRegparmImport", false, false),
        ("NativeAsmImport", false, false),
        ("NativeCpp", false, false),
    ] {
        let cursor = find(name);
        let original = unsafe { clang_getCursorType(cursor) };
        let original_symbol = text(unsafe { clang_Cursor_getMangling(cursor) });
        let mut info = WindowsClangImportConvention::default();
        assert_eq!(
            unsafe { windows_clang_getImportConvention(cursor, &raw mut info) },
            WindowsClangSuccess,
            "{target}: {name}"
        );
        assert_eq!(
            info.origin,
            if explicit {
                WindowsClangConventionExplicit
            } else {
                WindowsClangConventionDefault
            },
            "{target}: {name}"
        );
        let symbol = text(info.stdcall_symbol);
        if candidate && target.starts_with("i686") {
            assert_eq!(
                unsafe { clang_getFunctionTypeCallingConv(info.stdcall_type) },
                CXCallingConv_X86StdCall
            );
            let bytes = if name == "NativeImplicitComplex" {
                16
            } else {
                4
            };
            assert_eq!(symbol, format!("_{name}@{bytes}"));
            assert_eq!(
                unsafe { clang_getFunctionTypeCallingConv(original) },
                CXCallingConv_C
            );
            assert_ne!(
                unsafe {
                    clang_equalTypes(
                        clang_getResultType(original),
                        clang_getResultType(info.stdcall_type),
                    )
                },
                0
            );
            for index in 0..unsafe { clang_getNumArgTypes(original) } {
                assert_ne!(
                    unsafe {
                        clang_equalTypes(
                            clang_getArgType(original, index as u32),
                            clang_getArgType(info.stdcall_type, index as u32),
                        )
                    },
                    0
                );
            }
            if name == "NativeImplicitComplex" {
                assert_ne!(
                    unsafe {
                        clang_equalTypes(
                            clang_getCanonicalType(info.stdcall_type),
                            clang_getCanonicalType(clang_getCursorType(find(
                                "NativeStdcallComplex",
                            ))),
                        )
                    },
                    0
                );
            }
        } else {
            assert_eq!(info.stdcall_type.kind, CXType_Invalid, "{target}: {name}");
            assert!(symbol.is_empty());
        }
        assert_ne!(
            unsafe { clang_equalTypes(original, clang_getCursorType(cursor)) },
            0
        );
        assert_eq!(
            original_symbol,
            text(unsafe { clang_Cursor_getMangling(cursor) })
        );
    }
    let mut info = WindowsClangImportConvention::default();
    assert_eq!(
        unsafe { windows_clang_getImportConvention(clang_getNullCursor(), &raw mut info) },
        WindowsClangWrongKind
    );
    assert_eq!(
        unsafe { windows_clang_getImportConvention(find("NativeC"), std::ptr::null_mut()) },
        WindowsClangInvalidArgument
    );
}

fn info(ty: CXType) -> WindowsClangFunctionInfo {
    let mut result = WindowsClangFunctionInfo::default();
    assert_eq!(
        unsafe { windows_clang_getFunctionInfo(ty, &raw mut result) },
        WindowsClangSuccess
    );
    result
}

fn native_name(pointer: *const i8) -> String {
    assert!(!pointer.is_null());
    unsafe { CStr::from_ptr(pointer) }.to_str().unwrap().into()
}

fn text(value: CXString) -> String {
    let result = native_name(unsafe { clang_getCString(value) });
    unsafe { clang_disposeString(value) };
    result
}

fn children(cursor: CXCursor) -> Vec<CXCursor> {
    #[derive(Default)]
    struct State {
        values: Vec<CXCursor>,
        panic: Option<Box<dyn std::any::Any + Send>>,
    }
    extern "C" fn visit(cursor: CXCursor, _: CXCursor, data: CXClientData) -> CXChildVisitResult {
        let state = unsafe { &mut *data.cast::<State>() };
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| state.values.push(cursor))) {
            Ok(()) => CXChildVisit_Continue,
            Err(panic) => {
                state.panic = Some(panic);
                CXChildVisit_Break
            }
        }
    }
    let mut state = State::default();
    unsafe { clang_visitChildren(cursor, Some(visit), (&raw mut state).cast()) };
    if let Some(panic) = state.panic {
        std::panic::resume_unwind(panic);
    }
    state.values
}

struct Session {
    index: CXIndex,
    unit: CXTranslationUnit,
}

impl Session {
    fn new(target: &str) -> Self {
        let mut session = Self {
            index: unsafe { clang_createIndex(0, 0) },
            unit: std::ptr::null_mut(),
        };
        assert!(!session.index.is_null());
        let source = include_bytes!("..\\input\\semantics.h");
        let mut file = CXUnsavedFile {
            Filename: c"semantics.h".as_ptr(),
            Contents: source.as_ptr().cast(),
            Length: source.len().try_into().unwrap(),
        };
        let target = CString::new(format!("--target={target}")).unwrap();
        let args = [
            c"-x".as_ptr(),
            c"c++".as_ptr(),
            c"-std=c++20".as_ptr(),
            target.as_ptr(),
        ];
        let status = unsafe {
            clang_parseTranslationUnit2(
                session.index,
                file.Filename,
                args.as_ptr(),
                args.len().try_into().unwrap(),
                &raw mut file,
                1,
                (CXTranslationUnit_IncludeAttributedTypes
                    | CXTranslationUnit_VisitImplicitAttributes
                    | CXTranslationUnit_DetailedPreprocessingRecord)
                    .try_into()
                    .unwrap(),
                &raw mut session.unit,
            )
        };
        assert_eq!(status, CXError_Success);
        assert!(!session.unit.is_null());
        for index in 0..unsafe { clang_getNumDiagnostics(session.unit) } {
            let diagnostic = unsafe { clang_getDiagnostic(session.unit, index) };
            let severity = unsafe { clang_getDiagnosticSeverity(diagnostic) };
            let message = text(unsafe { clang_getDiagnosticSpelling(diagnostic) });
            unsafe { clang_disposeDiagnostic(diagnostic) };
            assert!(severity < CXDiagnostic_Error, "{message}");
        }
        session
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if !self.unit.is_null() {
            unsafe { clang_disposeTranslationUnit(self.unit) };
        }
        if !self.index.is_null() {
            unsafe { clang_disposeIndex(self.index) };
        }
    }
}
