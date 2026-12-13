#![cfg(windows)]
use std::mem::ManuallyDrop;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::{Win32::System::Variant::*, Win32::UI::Accessibility::*, core::*};

#[implement(IUIAutomationPropertyChangedEventHandler)]
struct Handler(Arc<AtomicBool>);

impl Drop for Handler {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl IUIAutomationPropertyChangedEventHandler_Impl for Handler_Impl {
    fn HandlePropertyChangedEvent(
        &self,
        _: Ref<IUIAutomationElement>,
        _: UIA_PROPERTY_ID,
        value: &VARIANT,
    ) -> Result<()> {
        unsafe {
            assert_eq!(value.Anonymous.Anonymous.vt, VT_UNKNOWN);
        }
        Ok(())
    }
}

// The trampoline receives the caller's `VARIANT` by value; the callee must not clear it (#3818).
#[test]
fn callback_borrows_variant() -> Result<()> {
    let handler: IUIAutomationPropertyChangedEventHandler =
        Handler(Arc::new(AtomicBool::new(false))).into();

    let dropped = Arc::new(AtomicBool::new(false));
    let payload: IUnknown =
        IUIAutomationPropertyChangedEventHandler::from(Handler(dropped.clone())).into();

    let mut value = VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_UNKNOWN,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 {
                    punkVal: ManuallyDrop::new(Some(payload)),
                },
            }),
        },
    };

    unsafe {
        handler.HandlePropertyChangedEvent(None, UIA_NamePropertyId, &value)?;
        assert!(!dropped.load(Ordering::SeqCst));

        VariantClear(&mut value)?;
        assert!(dropped.load(Ordering::SeqCst));
    }

    Ok(())
}
