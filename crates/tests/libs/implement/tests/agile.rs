#![cfg(windows)]
use test_implement::*;
use windows_core::*;

#[interface("e9f8ddc5-7006-4c7f-9c1e-5a08e240cb13")]
unsafe trait ITest: IUnknown {}

#[implement(ITest)]
struct DefaultAgile;
impl ITest_Impl for DefaultAgile_Impl {}

#[implement(ITest, Agile = false)]
struct AgileFalse;
impl ITest_Impl for AgileFalse_Impl {}

#[implement(ITest, Agile = true)]
struct AgileTrue;
impl ITest_Impl for AgileTrue_Impl {}

#[implement(ITest, Agile = false, IAgileObject)]
struct ExplicitAgile;
impl ITest_Impl for ExplicitAgile_Impl {}
impl IAgileObject_Impl for ExplicitAgile_Impl {}

struct DeclarativeFalse;
implement_decl_sta! {
    impl DeclarativeFalse as DeclarativeFalse_Impl: [ITest]
}
impl ITest_Impl for DeclarativeFalse_Impl {}

struct ComposedFalse;
implement_decl_sta! {
    #[compose]
    impl ComposedFalse as ComposedFalse_Impl: [IStringable]
}
impl IStringable_Impl for ComposedFalse_Impl {
    fn ToString(&self) -> Result<HSTRING> {
        Ok("non-agile".into())
    }
}

struct ComposedTrue;
implement_decl! {
    #[compose]
    impl ComposedTrue as ComposedTrue_Impl: [IStringable]
}
impl IStringable_Impl for ComposedTrue_Impl {
    fn ToString(&self) -> Result<HSTRING> {
        Ok("agile".into())
    }
}

fn check_weak_agility(test: &ITest, agile: bool) {
    let source = test.cast::<IWeakReferenceSource>().unwrap();
    let weak = unsafe { source.GetWeakReference().unwrap() };
    if agile {
        weak.cast::<IAgileObject>().unwrap();
        weak.cast::<IMarshal>().unwrap();
    } else {
        assert_eq!(
            weak.cast::<IAgileObject>().unwrap_err().code(),
            E_NOINTERFACE
        );
        assert_eq!(weak.cast::<IMarshal>().unwrap_err().code(), E_NOINTERFACE);
    }
}

#[test]
fn test_default() {
    let test: ITest = DefaultAgile.into();
    test.cast::<ITest>().unwrap();
    test.cast::<IAgileObject>().unwrap();
    test.cast::<IMarshal>().unwrap();
    check_weak_agility(&test, true);
}

#[test]
fn test_agile_false() {
    let test: ITest = AgileFalse.into();
    test.cast::<ITest>().unwrap();
    test.cast::<IAgileObject>().unwrap_err();
    test.cast::<IMarshal>().unwrap_err();
    check_weak_agility(&test, false);
}

#[test]
fn test_agile_true() {
    let test: ITest = AgileTrue.into();
    test.cast::<ITest>().unwrap();
    test.cast::<IAgileObject>().unwrap();
    test.cast::<IMarshal>().unwrap();
    check_weak_agility(&test, true);
}

#[test]
fn test_explicit_agile() {
    let test: ITest = ExplicitAgile.into();
    test.cast::<ITest>().unwrap();
    test.cast::<IAgileObject>().unwrap();
    test.cast::<IMarshal>().unwrap_err();
    check_weak_agility(&test, false);
}

#[test]
fn declarative_non_agile() {
    let test: ITest = DeclarativeFalse.into();
    for iid in [IAgileObject::IID, IMarshal::IID] {
        let mut result = test.as_raw();
        assert_eq!(unsafe { test.query(&iid, &mut result) }, E_NOINTERFACE);
        assert!(result.is_null());
    }
    check_weak_agility(&test, false);
    let weak = test.downgrade().unwrap();
    assert_eq!(test, weak.upgrade().unwrap());
    drop(test);
    assert!(weak.upgrade().is_none());
}

#[test]
fn declarative_static_and_composed_agility() {
    static OBJECT: StaticComObject<DeclarativeFalse> = DeclarativeFalse.into_static();
    let test: ITest = OBJECT.get().to_interface();
    assert_eq!(
        test.cast::<IAgileObject>().unwrap_err().code(),
        E_NOINTERFACE
    );
    check_weak_agility(&test, false);

    let (non_agile, _) = unsafe { ComposedFalse::compose(ComposedFalse) };
    let (agile, _) = unsafe { ComposedTrue::compose(ComposedTrue) };
    for (object, expected) in [(non_agile, false), (agile, true)] {
        let stringable: IStringable = object.cast().unwrap();
        assert_eq!(
            stringable.ToString().unwrap(),
            if expected { "agile" } else { "non-agile" }
        );
        assert_eq!(object.cast::<IAgileObject>().is_ok(), expected);
        assert_eq!(object.cast::<IMarshal>().is_ok(), expected);
    }
}
