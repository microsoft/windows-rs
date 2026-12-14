#![cfg(windows)]
use test_implement::*;
use windows_core::*;

#[implement(IStringable)]
struct Value<T: Send + Sync + 'static = u8, const N: usize = 4>([T; N]);

impl<T: Send + Sync + 'static, const N: usize> IStringable_Impl for Value_Impl<T, N> {
    fn ToString(&self) -> Result<HSTRING> {
        Ok(format!("{N} {}", self.0.len()).into())
    }
}

#[test]
fn test() -> Result<()> {
    let value: IStringable = Value([0u8; 4]).into();
    assert_eq!(value.ToString()?, "4 4");

    let value: IStringable = Value::<u16, 2>([0; 2]).into();
    assert_eq!(value.ToString()?, "2 2");
    Ok(())
}
