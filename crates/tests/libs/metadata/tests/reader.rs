use windows_metadata::*;

mod endian {
    use super::*;

    #[test]
    fn read_default_metadata() {
        for (bytes, name) in [
            (windows_default::WINRT, "Windows"),
            (windows_default::WIN32, "Windows.Win32"),
        ] {
            let file = reader::File::new(bytes.to_vec()).unwrap();
            assert_eq!(file.assembly_name(), Some(name));
        }
    }

    #[test]
    fn read_little_endian_fixture() {
        let file = reader::File::new(include_bytes!("struct.winmd").to_vec()).unwrap();
        assert_eq!(file.assembly_name(), Some("test"));
        let index = reader::Index::new(vec![file]);
        let fields: Vec<_> = index.expect("Namespace", "Name").fields().collect();
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0].name(), "SomeGuid");
        assert_eq!(fields[0].ty(), Type::value_named("System", "Guid"));
        assert_eq!(fields[1].name(), "SomeNum");
        assert_eq!(fields[1].ty(), Type::I32);
    }

    #[test]
    fn write_little_endian_fixture() {
        let bytes = writer::File::new("test").into_stream();
        assert_eq!(bytes, include_bytes!("empty.winmd"));
    }
}

mod boundaries {
    use super::*;

    fn u16_at(bytes: &[u8], offset: usize) -> u16 {
        u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap())
    }

    fn u32_at(bytes: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }

    fn put_u32(bytes: &mut [u8], offset: usize, value: u32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    struct Fixture {
        bytes: Vec<u8>,
        nt: usize,
        section: usize,
        clr: usize,
        metadata: usize,
    }

    impl Fixture {
        fn new() -> Self {
            let mut file = writer::File::new("bounds");
            let base = file.TypeRef("System", "ValueType");
            file.TypeDef(
                "Test",
                "Record",
                writer::TypeDefOrRef::TypeRef(base),
                TypeAttributes::Public | TypeAttributes::SequentialLayout,
            );
            file.Field("Value", &Type::U32, FieldAttributes::Public);
            let bytes = file.into_stream();
            let nt = u32_at(&bytes, 0x3c) as usize;
            let section = nt + 24 + u16_at(&bytes, nt + 20) as usize;
            let clr = u32_at(&bytes, section + 20) as usize;
            let metadata = clr + (u32_at(&bytes, clr + 8) - u32_at(&bytes, section + 12)) as usize;
            Self {
                bytes,
                nt,
                section,
                clr,
                metadata,
            }
        }

        fn stream(&self, name: &[u8]) -> usize {
            let version_len = u32_at(&self.bytes, self.metadata + 12) as usize;
            let mut offset = self.metadata + 20 + version_len;
            for _ in 0..u16_at(&self.bytes, offset - 2) {
                let start = offset + 8;
                let len = self.bytes[start..].iter().position(|b| *b == 0).unwrap();
                if &self.bytes[start..start + len] == name {
                    return offset;
                }
                offset = (start + len + 4) & !3;
            }
            panic!("missing fixture stream");
        }
    }

    fn check_record(bytes: Vec<u8>) {
        let index = reader::Index::new(vec![reader::File::new(bytes).unwrap()]);
        let record = index.expect("Test", "Record");
        let field = record.fields().next().unwrap();
        assert_eq!(field.name(), "Value");
        assert_eq!(field.ty(), Type::U32);
    }

    #[test]
    fn truncated_container() {
        let fixture = Fixture::new();
        let end = fixture.metadata + u32_at(&fixture.bytes, fixture.clr + 12) as usize;
        check_record(fixture.bytes[..end].to_vec());
        for end in [0, 63, fixture.section + 39, fixture.clr + 71, end - 1] {
            assert!(
                reader::File::new(fixture.bytes[..end].to_vec()).is_none(),
                "accepted a file truncated at {end}"
            );
        }
    }

    #[test]
    fn declared_header_bounds() {
        let mut fixture = Fixture::new();
        fixture.bytes[fixture.nt + 20..fixture.nt + 22].copy_from_slice(&0u16.to_le_bytes());
        assert!(reader::File::new(fixture.bytes).is_none());
    }

    #[test]
    fn section_and_directory_bounds() {
        let mut fixture = Fixture::new();
        put_u32(&mut fixture.bytes, fixture.section + 16, 71);
        assert!(reader::File::new(fixture.bytes).is_none());

        let mut fixture = Fixture::new();
        put_u32(&mut fixture.bytes, fixture.section + 8, u32::MAX);
        assert!(reader::File::new(fixture.bytes).is_none());

        let mut fixture = Fixture::new();
        put_u32(&mut fixture.bytes, fixture.nt + 24 + 212, u32::MAX);
        assert!(reader::File::new(fixture.bytes).is_none());
    }

    #[test]
    fn declared_stream_bounds() {
        for name in [b"#~".as_slice(), b"#Strings", b"#Blob", b"#GUID"] {
            let mut fixture = Fixture::new();
            let stream = fixture.stream(name);
            put_u32(&mut fixture.bytes, stream + 4, u32::MAX);
            assert!(reader::File::new(fixture.bytes).is_none());
        }
        let mut fixture = Fixture::new();
        let stream = fixture.stream(b"#Strings");
        put_u32(&mut fixture.bytes, stream, u32::MAX);
        assert!(reader::File::new(fixture.bytes).is_none());
    }

    #[test]
    fn table_rows_must_fit_stream() {
        let mut fixture = Fixture::new();
        let stream = fixture.stream(b"#~");
        put_u32(&mut fixture.bytes, stream + 4, 24);
        assert!(reader::File::new(fixture.bytes).is_none());

        let mut fixture = Fixture::new();
        let stream = fixture.stream(b"#~");
        let tables = fixture.metadata + u32_at(&fixture.bytes, stream) as usize;
        put_u32(&mut fixture.bytes, tables + 24, u32::MAX);
        assert!(reader::File::new(fixture.bytes).is_none());
    }

    #[test]
    fn heap_access_stays_in_stream() {
        for name in [b"#Strings".as_slice(), b"#Blob"] {
            let mut fixture = Fixture::new();
            let stream = fixture.stream(name);
            put_u32(&mut fixture.bytes, stream + 4, 1);
            let result = std::panic::catch_unwind(|| check_record(fixture.bytes));
            assert!(result.is_err(), "read beyond {name:?}");
        }
    }

    #[test]
    fn oversized_metadata_version() {
        let mut fixture = Fixture::new();
        put_u32(&mut fixture.bytes, fixture.metadata + 12, u32::MAX);
        assert!(reader::File::new(fixture.bytes).is_none());
    }

    #[test]
    fn pe64_headers() {
        let mut fixture = Fixture::new();
        let optional = fixture.nt + 24;
        let section = fixture.bytes[fixture.section..fixture.section + 40].to_vec();
        let clr_rva = u32_at(&fixture.bytes, optional + 208);
        fixture.bytes[optional..optional + 240].fill(0);
        fixture.bytes[optional..optional + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        put_u32(&mut fixture.bytes, optional + 108, 16);
        put_u32(&mut fixture.bytes, optional + 224, clr_rva);
        put_u32(&mut fixture.bytes, optional + 228, 72);
        fixture.bytes[fixture.nt + 20..fixture.nt + 22].copy_from_slice(&240u16.to_le_bytes());
        fixture.bytes[optional + 240..optional + 280].copy_from_slice(&section);
        check_record(fixture.bytes);
    }
}

mod blobs {
    use super::*;

    fn rejects(bytes: &[u8], read: impl FnOnce(&mut reader::Blob<'_>)) {
        let index = reader::Index::new(vec![]);
        let mut blob = reader::Blob::new(&index, 0, bytes);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(&mut blob)));
        // Satisfy Blob's consumption assertion after catching the decoding failure.
        while !blob.is_empty() {
            blob.read_u8();
        }
        assert!(result.is_err(), "accepted malformed blob: {bytes:?}");
    }

    #[test]
    fn compressed_integer_boundaries() {
        let index = reader::Index::new(vec![]);
        for (bytes, value) in [
            (&[0x00][..], 0),
            (&[0x7f][..], 0x7f),
            (&[0x80, 0x80][..], 0x80),
            (&[0xbf, 0xff][..], 0x3fff),
            (&[0xc0, 0x00, 0x40, 0x00][..], 0x4000),
            (&[0xdf, 0xff, 0xff, 0xff][..], 0x1fff_ffff),
        ] {
            let mut input = bytes.to_vec();
            input.push(0x42);
            let mut blob = reader::Blob::new(&index, 0, &input);
            assert!(!blob.try_read(value + 1));
            assert_eq!(blob.read_compressed(), value);
            assert_eq!(blob.read_u8(), 0x42);

            let mut blob = reader::Blob::new(&index, 0, &input);
            assert!(blob.try_read(value));
            assert_eq!(blob.read_u8(), 0x42);
        }
    }

    #[test]
    fn reserved_compressed_prefixes() {
        for prefix in [0xe0, 0xef, 0xff] {
            rejects(&[prefix, 0, 0, 0], |blob| {
                blob.read_compressed();
            });
        }
    }

    #[test]
    fn truncated_compressed_integers() {
        for bytes in [&[0x80, 0x80][..], &[0xc0, 0x00, 0x40, 0x00][..]] {
            for len in 0..bytes.len() {
                rejects(&bytes[..len], |blob| {
                    blob.read_compressed();
                });
            }
        }
    }

    #[test]
    fn utf8_bounds() {
        let index = reader::Index::new(vec![]);
        let mut blob = reader::Blob::new(&index, 0, &[0, 3, b'A', 0, b'B', 0x42]);
        assert_eq!(blob.read_utf8(), "");
        assert_eq!(blob.read_utf8(), "A\0B");
        assert_eq!(blob.read_u8(), 0x42);

        for bytes in [&[3, b'A', b'B'][..], &[1, 0xff][..]] {
            rejects(bytes, |blob| {
                blob.read_utf8();
            });
        }
    }

    #[test]
    fn utf16_alignment() {
        #[repr(C, align(2))]
        struct Storage([u8; 14]);

        let index = reader::Index::new(vec![]);
        let bytes = [0x41, 0, 0, 0, 0x3d, 0xd8, 0, 0xde, 0, 0xd8, 0x42, 0];
        for offset in 0..=1 {
            let mut storage = Storage([0; 14]);
            let input = &mut storage.0[offset..offset + bytes.len()];
            input.copy_from_slice(&bytes);
            assert_eq!(input.as_ptr().addr() % 2, offset);
            let mut blob = reader::Blob::new(&index, 0, input);
            assert_eq!(blob.read_utf16(), "A\0\u{1f600}\u{fffd}B");
        }
        assert_eq!(reader::Blob::new(&index, 0, &[]).read_utf16(), "");
    }

    #[test]
    fn odd_utf16_length() {
        for bytes in [&[0x41][..], &[0x41, 0, 0x42][..]] {
            rejects(bytes, |blob| {
                blob.read_utf16();
            });
        }
    }
}

#[test]
fn in_memory_roundtrip() {
    let mut file = writer::File::new("test");
    let value_type = file.TypeRef("System", "ValueType");
    file.TypeDef(
        "Test",
        "Record",
        writer::TypeDefOrRef::TypeRef(value_type),
        TypeAttributes::Public | TypeAttributes::SequentialLayout,
    );
    file.Field("Value", &Type::U32, FieldAttributes::Public);
    file.Field(
        "Values",
        &Type::ArrayFixed(Box::new(Type::U16), 3),
        FieldAttributes::Public,
    );

    let index = reader::Index::new(vec![reader::File::new(file.into_stream()).unwrap()]);
    let record = index.expect("Test", "Record");
    let fields: Vec<_> = record.fields().collect();
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0].name(), "Value");
    assert_eq!(fields[0].ty(), Type::U32);
    assert_eq!(fields[1].name(), "Values");
    assert_eq!(fields[1].ty(), Type::ArrayFixed(Box::new(Type::U16), 3));
}

#[test]
fn keyed_lookups() {
    let mut file = writer::File::new("test");
    let object = file.TypeRef("System", "Object");
    let first = file.TypeRef("Test", "FirstAttribute");
    let second = file.TypeRef("Test", "SecondAttribute");
    let signature = Signature {
        flags: MethodCallAttributes::HASTHIS,
        types: vec![Type::I32],
        ..Default::default()
    };
    let first = file.MemberRef(".ctor", &signature, writer::MemberRefParent::TypeRef(first));
    let second = file.MemberRef(
        ".ctor",
        &signature,
        writer::MemberRefParent::TypeRef(second),
    );
    let attribute = |file: &mut writer::File, parent, ctor, value| {
        file.Attribute(
            parent,
            writer::AttributeType::MemberRef(ctor),
            &[(String::new(), Value::I32(value))],
        );
    };

    let outer = file.TypeDef(
        "Test",
        "Outer",
        writer::TypeDefOrRef::TypeRef(object),
        TypeAttributes::Public,
    );
    let a = file.Field("A", &Type::I32, FieldAttributes::Public);
    let b = file.Field("B", &Type::I32, FieldAttributes::Public);
    let method = file.MethodDef(
        "Method",
        &Signature::default(),
        MethodAttributes::Public,
        MethodImplAttributes::default(),
    );
    let inner = file.TypeDef(
        "Test",
        "Inner",
        writer::TypeDefOrRef::TypeRef(object),
        TypeAttributes::NestedPublic,
    );
    file.NestedClass(inner, outer);
    file.GenericParam(
        "T",
        writer::TypeOrMethodDef::TypeDef(outer),
        0,
        GenericParamAttributes::default(),
    );
    file.Constant(writer::HasConstant::Field(a), &Value::I32(1));
    file.Constant(writer::HasConstant::Field(b), &Value::I32(2));
    attribute(&mut file, writer::HasAttribute::TypeDef(outer), first, 1);
    attribute(&mut file, writer::HasAttribute::TypeDef(outer), second, 2);
    attribute(&mut file, writer::HasAttribute::TypeDef(inner), first, 3);
    attribute(&mut file, writer::HasAttribute::Field(b), second, 4);
    attribute(&mut file, writer::HasAttribute::MethodDef(method), first, 5);

    fn values<'a>(row: impl HasAttributes<'a>) -> Vec<(&'a str, Value)> {
        row.attributes()
            .map(|attribute| (attribute.name(), attribute.value().remove(0).1))
            .collect()
    }

    let index = reader::Index::new(vec![reader::File::new(file.into_stream()).unwrap()]);
    let outer = index.expect("Test", "Outer");
    let inner: Vec<_> = index.nested(outer).collect();
    let [inner] = inner[..] else {
        panic!("expected one nested type");
    };
    let fields: Vec<_> = outer.fields().collect();
    let method = outer.methods().next().unwrap();

    assert_eq!(inner.name(), "Inner");
    assert_eq!(
        values(outer),
        [
            ("FirstAttribute", Value::I32(1)),
            ("SecondAttribute", Value::I32(2))
        ]
    );
    assert_eq!(values(inner), [("FirstAttribute", Value::I32(3))]);
    assert_eq!(values(fields[0]), []);
    assert_eq!(values(fields[1]), [("SecondAttribute", Value::I32(4))]);
    assert_eq!(values(method), [("FirstAttribute", Value::I32(5))]);
    assert_eq!(fields[0].constant().unwrap().value(), Value::I32(1));
    assert_eq!(fields[1].constant().unwrap().value(), Value::I32(2));
    let params: Vec<_> = outer.generic_params().collect();
    assert_eq!(params.len(), 1);
    assert_eq!(params[0].name(), "T");
    assert!(inner.generic_params().next().is_none());
}

#[test]
fn type_index() {
    let index = reader::Index::new(vec![
        reader::File::new(windows_default::WINRT.to_vec()).unwrap(),
    ]);

    let def = index.expect("Windows.Foundation", "Point");
    assert_eq!(def.namespace(), "Windows.Foundation");
    assert_eq!(def.name(), "Point");

    let extends = def.extends().unwrap();
    assert_eq!(extends.namespace(), "System");
    assert_eq!(extends.name(), "ValueType");

    let fields: Vec<_> = def.fields().collect();
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0].name(), "X");
    assert_eq!(fields[1].name(), "Y");
    assert_eq!(fields[0].ty(), Type::F32);
    assert_eq!(fields[1].ty(), Type::F32);
}

#[test]
fn item_index() {
    let index = reader::Index::new(vec![
        reader::File::new(windows_default::WINRT.to_vec()).unwrap(),
        reader::File::new(windows_default::WIN32.to_vec()).unwrap(),
    ]);

    let reader::Item::Type(ty) = index.expect_item("Windows.Foundation", "Point") else {
        panic!()
    };
    assert_eq!(ty.namespace(), "Windows.Foundation");
    assert_eq!(ty.name(), "Point");

    let reader::Item::Fn(function) = index.expect_item("Windows.Win32", "ReadFileEx") else {
        panic!()
    };
    assert_eq!(function.name(), "ReadFileEx");

    let reader::Item::Const(constant) = index.expect_item("Windows.Win32", "CONTROL_C_EXIT") else {
        panic!()
    };
    assert_eq!(constant.name(), "CONTROL_C_EXIT");
}

#[test]
fn array() {
    let index = reader::Index::new(vec![
        reader::File::new(windows_default::WIN32.to_vec()).unwrap(),
    ]);
    let def = index
        .types()
        .find(|def| def.name() == "SID_IDENTIFIER_AUTHORITY")
        .unwrap();

    let field = def.fields().find(|field| field.name() == "Value").unwrap();

    assert_eq!(
        field.ty(),
        Type::ArrayFixed(Box::new(Type::value_named("Windows.Win32", "BYTE")), 6)
    );
    assert_eq!(
        index.expect("Windows.Win32", "BYTE").underlying_type(),
        Some(Type::U8)
    );
}

#[test]
fn nested() {
    let index = reader::Index::new(vec![
        reader::File::new(windows_default::WIN32.to_vec()).unwrap(),
    ]);

    let def = index
        .types()
        .find(|def| def.name() == "D3D10_BUFFER_RTV")
        .unwrap();

    let fields: Vec<reader::Field> = def.fields().collect();
    assert_eq!(fields.len(), 2);

    assert_eq!(fields[0].name(), "Anonymous");
    assert_eq!(fields[1].name(), "Anonymous2");

    assert_eq!(
        fields[0].ty(),
        Type::value_named("Windows.Win32", "D3D10_BUFFER_RTV/D3D10_BUFFER_RTV_0")
    );
    assert_eq!(
        fields[1].ty(),
        Type::value_named("Windows.Win32", "D3D10_BUFFER_RTV/D3D10_BUFFER_RTV_1")
    );

    let types: Vec<reader::TypeDef> = index.nested(def).collect();
    assert_eq!(types.len(), 2);

    assert_eq!(types[0].namespace(), "");
    assert_eq!(types[1].namespace(), "");

    assert_eq!(types[0].name(), "D3D10_BUFFER_RTV_0");
    assert_eq!(types[1].name(), "D3D10_BUFFER_RTV_1");

    let fields: Vec<reader::Field> = types[0].fields().collect();
    assert_eq!(fields.len(), 2);

    assert_eq!(fields[0].name(), "FirstElement");
    assert_eq!(fields[1].name(), "ElementOffset");

    let fields: Vec<reader::Field> = types[1].fields().collect();
    assert_eq!(fields.len(), 2);

    assert_eq!(fields[0].name(), "NumElements");
    assert_eq!(fields[1].name(), "ElementWidth");
}
