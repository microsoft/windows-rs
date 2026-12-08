# windows-core

Shared COM and WinRT types, interface ownership, apartment initialization, and authoring macros.
Focused Windows crates often re-export the types they need; depend on `windows-core` directly when
your own code names them.

- 📦 [crates.io](https://crates.io/crates/windows-core)
- 📖 [docs.rs](https://docs.rs/windows-core)
- 📁 [Source](https://github.com/microsoft/windows-rs/tree/master/crates/libs/core)

## Get started

```toml
[dependencies]
windows-core = "0.101"
```

```rust
use windows_core::{h, Result, HRESULT, HSTRING};

let name: &HSTRING = h!("Windows.Foundation.Uri");
assert_eq!(name, &HSTRING::from("Windows.Foundation.Uri"));

fn check(code: HRESULT) -> Result<()> {
    code.ok()
}

assert!(check(HRESULT(0)).is_ok());
assert!(check(HRESULT(-2147467259)).is_err());
```

## Initialize COM

Follow an existing UI framework's apartment model. For standalone code:

| API | Use |
| --- | --- |
| `init_mta()` | Keep a process-wide MTA alive; uninitialized threads use it implicitly. |
| `init_sta()` | Initialize an STA on the calling thread and retain its guard. |

`init_mta` does not change a thread that has already joined another apartment. An STA guard must
outlive its thread's COM objects. `create_instance::<T>(&class_id)` activates an in-process COM
class; choose one compatible with the calling apartment.

## Own and share interfaces

Interface values own reference-counted COM pointers. Clone to retain a reference, let `Drop`
release it, and use `Interface::cast` to request another interface. Follow the interface's threading
rules when sharing it between threads.

Raw-pointer conversions require a known ownership and lifetime contract. A Win32 handle is not a
COM interface and may need a separate close operation.

The default `proc-macros` feature supplies `#[interface]` and `#[implement]` for declaring and
implementing interfaces. See
[windows-interface](https://docs.rs/windows-interface) and
[windows-implement](https://docs.rs/windows-implement).

## Implement STA-bound objects

`#[implement]` requires the implementation type to be `'static + Send + Sync`:

| Bound | Why it is required |
| --- | --- |
| `'static` | COM can outlive its creator, so shorter-lived borrows are not allowed. |
| `Send` | The object may be moved to or destroyed on another thread. |
| `Sync` | COM callers may invoke methods concurrently through shared references. |

`'static` does not mean the object lives forever. It constrains borrowed data; COM reference
counting determines when the object is destroyed.

Objects are agile by default: the macro exposes `IAgileObject` and provides free-threaded
marshaling through `IMarshal`, allowing calls from other apartments without dispatching to the
creating thread. `Agile = false` disables this automatic support, leaving normal COM apartment
rules in place. It does not initialize COM, enforce owner-thread access, or add synchronization.

An STA contains one thread; an MTA can contain many. A non-agile object in the MTA can still
receive concurrent calls, so `Agile = false` does not remove the Rust bounds.

When construction, calls, and final release are confined to one STA, the implementation can
supply the missing unsafe trait implementation based on that guarantee. Here, `Cell<u32>` allows
mutation through the COM method's `&self`. It is already `Send`, so only `Sync` needs an unsafe
implementation. COM reference counting manages the object's lifetime.

```rust
use std::cell::Cell;
use windows_core::*;

#[interface("31e658f6-e21c-4c64-98ad-3d5267d729b6")]
unsafe trait ICounter: IUnknown {
    fn increment(&self) -> u32;
}

/// # Safety
/// Construct on an STA and keep all calls and final release on that STA.
/// The apartment must remain initialized until the object is released.
unsafe fn create_counter(value: u32) -> ICounter {
    #[implement(ICounter, Agile = false)]
    struct Counter(Cell<u32>);

    // Only non-agile interfaces escape. The constructor requires calls and final release
    // on the creating STA, and the local type cannot escape through Rust implementation handles.
    unsafe impl Sync for Counter {}

    impl ICounter_Impl for Counter_Impl {
        unsafe fn increment(&self) -> u32 {
            self.0.set(self.0.get() + 1);
            self.0.get()
        }
    }

    Counter(Cell::new(value)).into()
}

let apartment = init_sta().unwrap();
// All calls and releases stay here, on this STA.
let counter = unsafe { create_counter(0) };
assert_eq!(unsafe { counter.increment() }, 1);
assert_eq!(unsafe { counter.increment() }, 2);
drop(counter);
drop(apartment);
```

The constructor is unsafe because it relies on the caller's STA lifetime contract. Defining
`Counter` inside it keeps the Rust implementation private: callers receive only an interface,
not transferable `ComObject<Counter>` handles or implementation downcasts that bypass COM.
The unsafe `Sync` implementation does not make `Cell` thread-safe; it relies on the caller
preventing cross-thread access.

When handing interfaces to native consumers, verify their callback and reference-retention
contracts, including teardown. Interfaces passed between apartments must be marshaled, where
supported, and the owning STA must keep dispatching calls until outstanding references are
released. STA calls can still be reentrant; single-threaded execution does not permit overlapping
mutable borrows.

Runtime thread checks are optional when ownership already establishes these guarantees.
