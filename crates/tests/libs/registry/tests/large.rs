#![cfg(windows)]
use windows_registry::*;

// Values on either side of the size read without a second query.
#[test]
fn large() -> Result<()> {
    let test_key = "software\\windows-rs\\tests\\large";
    _ = CURRENT_USER.remove_tree(test_key);
    let key = CURRENT_USER.create(test_key)?;

    for len in [0, 1, 511, 512, 513, 4096, 100_000] {
        let bytes: Vec<u8> = (0..len).map(|i| i as u8).collect();
        key.set_bytes("bytes", Type::Bytes, &bytes)?;
        assert_eq!(key.get_bytes("bytes")?, bytes);
        assert_eq!(*key.get_value("bytes")?, *bytes);

        let string: String = (0..len)
            .map(|i| char::from(b'a' + (i % 26) as u8))
            .collect();
        key.set_string("string", &string)?;
        assert_eq!(key.get_string("string")?, string);
        assert_eq!(key.get_hstring("string")?, string);

        // An empty string would end the list.
        if len > 0 {
            let strings = [string.as_str(), "x"];
            key.set_multi_string("multi", &strings)?;
            assert_eq!(key.get_multi_string("multi")?, strings);
        }
    }

    CURRENT_USER.remove_tree(test_key)
}
