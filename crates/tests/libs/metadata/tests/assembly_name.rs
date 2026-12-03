use windows_metadata::*;

#[test]
fn file() {
    let writer = writer::File::new("TestName");

    let bytes = writer.into_stream();
    std::fs::write("tests/assembly_name.winmd", bytes).unwrap();

    let reader = reader::File::read("tests/assembly_name.winmd").unwrap();
    assert_eq!(reader.assembly_name(), Some("TestName"));

    let reader = reader::File::new(windows_default::WIN32.to_vec()).unwrap();
    assert_eq!(reader.assembly_name(), Some("Windows.Win32"));
}

#[test]
fn index() {
    let index = reader::Index::new(vec![
        reader::File::new(windows_default::WINRT.to_vec()).unwrap(),
        reader::File::new(windows_default::WIN32.to_vec()).unwrap(),
    ]);

    assert_eq!(
        index.assembly_name("Windows.Foundation.Metadata", "ActivatableAttribute"),
        Some("Windows")
    );
    assert_eq!(
        index.assembly_name("Windows.Win32", "SID_IDENTIFIER_AUTHORITY"),
        Some("Windows.Win32")
    );
    assert_eq!(
        index.assembly_name("Windows.Win32", "DRIVER_OBJECT"),
        Some("Windows.Win32")
    );
    assert_eq!(index.assembly_name("Windows.Win32", "NotAttribute"), None);
}

#[test]
fn shared_name_suffixes() {
    let mut file = writer::File::new("Name");
    file.set_module_name("LongName");
    let base = file.TypeRef("System", "ValueType");
    file.TypeDef(
        "Name",
        "OtherLongName",
        writer::TypeDefOrRef::TypeRef(base),
        TypeAttributes::Public | TypeAttributes::SequentialLayout,
    );
    file.Field("LongName", &Type::I32, FieldAttributes::Public);
    file.Field("Name", &Type::I32, FieldAttributes::Public);

    let file = reader::File::new(file.into_stream()).unwrap();
    assert_eq!(file.assembly_name(), Some("Name"));
    assert_eq!(file.module_name(), Some("LongName"));
    let index = reader::Index::new(vec![file]);
    let ty = index.expect("Name", "OtherLongName");
    assert_eq!(
        ty.fields().map(|field| field.name()).collect::<Vec<_>>(),
        ["LongName", "Name"]
    );
}
