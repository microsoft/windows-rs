#![cfg(windows)]
use test_implement::*;
use windows_core::*;

#[implement(test_implement::IStringable, test_implement::IDisplayPathInterop)]
struct Mix;

impl IStringable_Impl for Mix_Impl {
    fn ToString(&self) -> Result<HSTRING> {
        Ok("Mix".into())
    }
}

impl IDisplayPathInterop_Impl for Mix_Impl {
    fn GetSourceId(&self) -> Result<u32> {
        Ok(123)
    }

    fn CreateSourcePresentationHandle(&self) -> Result<HANDLE> {
        Ok(HANDLE::default())
    }
}

#[test]
fn mix() -> Result<()> {
    let a: IUnknown = Mix.into();

    let b: IStringable = a.cast()?;
    assert!(b.ToString()? == "Mix");

    let c: IStringable = Mix.into();
    assert!(c.ToString()? == "Mix");

    let d: IUnknown = c.cast()?;

    let e: IDisplayPathInterop = d.cast()?;
    unsafe { assert!(e.GetSourceId()? == 123) };
    unsafe { assert!(e.CreateSourcePresentationHandle()? == HANDLE::default()) };

    Ok(())
}

// Hidden `IUnknownImpl` helpers must not shadow the implementation's own methods.
#[implement(IStringable)]
struct Outer;

impl Outer {
    fn outer(&self) -> &'static str {
        "Outer"
    }
}

impl IStringable_Impl for Outer_Impl {
    fn ToString(&self) -> Result<HSTRING> {
        Ok(self.outer().into())
    }
}

#[test]
fn own_methods() -> Result<()> {
    let a: IStringable = Outer.into();
    assert!(a.ToString()? == "Outer");
    Ok(())
}
