//! Source labels for WinUI DevTools. A debug build started with `REACTOR_DIAGNOSTICS=1` attaches
//! the line and component that currently describe each control. Release builds use `source_off.rs`.

use super::*;
use crate::component::virtualization::VirtualRow;
use std::panic::Location;

thread_local! {
    pub(crate) static SOURCE_LABELS: Cell<bool> =
        Cell::new(std::env::var_os("REACTOR_DIAGNOSTICS").is_some_and(|value| value == "1"));
    static OWNER: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// Where a control was declared. Empty unless labels are on. Comparing declarations ignores it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Origin(Option<Source>);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Source {
    location: &'static Location<'static>,
    /// The component whose view declared the control.
    owner: Option<&'static str>,
    /// The component whose outermost control this is.
    mounts: Option<&'static str>,
}

impl Origin {
    #[track_caller]
    pub fn caller() -> Self {
        let location = Location::caller();
        Self(SOURCE_LABELS.get().then(|| Source {
            location,
            owner: OWNER.get(),
            mounts: None,
        }))
    }

    /// Runs a lazy row builder so that the controls it declares record the list's owner.
    pub(crate) fn build_row<T>(self, build: impl FnOnce() -> T) -> T {
        let previous = OWNER.replace(self.0.and_then(|source| source.owner));
        let row = build();
        OWNER.set(previous);
        row
    }

    /// Writes the label to the native object. A failure only leaves the object without a label.
    pub fn publish(
        self,
        kind: ObjectType,
        object: impl FnOnce() -> Result<bindings::IDependencyObject, WinUiError>,
    ) {
        static PROPERTY: OnceLock<Option<bindings::DependencyProperty>> = OnceLock::new();

        if self.0.is_none() {
            return;
        }
        let Some(property) = PROPERTY.get_or_init(|| register().ok()) else {
            return;
        };
        let Ok(object) = object() else {
            return;
        };
        let _ = match self.label(kind) {
            Some(label) => {
                let label: IInspectable =
                    windows_reference::IReference::from(HSTRING::from(label)).into();
                object.SetValue(property, &label)
            }
            None => object.ClearValue(property),
        };
    }

    pub(crate) fn label(self, kind: ObjectType) -> Option<String> {
        let source = self.0?;
        let file = source.location.file();
        // Controls declared by Reactor or the standard library have no line in the app.
        let at = (!in_library(file)).then(|| {
            let (line, column) = (source.location.line(), source.location.column());
            (file, line, column)
        });
        label_text(at, source.owner, kind, source.mounts)
    }
}

/// Runs a component's view so that the controls it declares record the component.
pub(crate) fn render_with_owner<C: 'static>(component: &C, view: impl FnOnce(&C) -> View) -> View {
    // Reactor wraps each virtualized row in a component that the app never wrote.
    if !SOURCE_LABELS.get() || TypeId::of::<C>() == TypeId::of::<VirtualRow>() {
        return view(component);
    }
    let owner = Some(type_name::<C>());
    let previous = OWNER.replace(owner);
    let mut view = view(component);
    OWNER.set(previous);
    let mut root = &mut view.0;
    while let DeclaredNode::Provider(provider) = root {
        root = &mut provider.child;
    }
    if let DeclaredNode::Object(root) = root
        && let Some(source) = &mut root.origin.0
    {
        source.mounts = owner;
    }
    view
}

fn register() -> windows_core::Result<bindings::DependencyProperty> {
    let property = bindings::DependencyProperty::RegisterAttached(
        "ReactorSource",
        &bindings::TypeName {
            name: "String".into(),
            kind: bindings::TypeKind::Primitive,
        },
        &bindings::TypeName {
            name: "windows_reactor.DevTools".into(),
            kind: bindings::TypeKind::Custom,
        },
        None,
    )?;
    // Tells DevTools that this process publishes labels.
    // SAFETY: changing the environment is always safe on Windows.
    unsafe { std::env::set_var("REACTOR_SOURCE_PUBLISHED", "1") };
    Ok(property)
}

fn in_library(file: &str) -> bool {
    let reactor = Path::new(file!()).ancestors().nth(2).unwrap();
    let file = Path::new(file);
    // Standard library paths start with `/rustc`, or contain `rustlib` if its source is installed.
    file.starts_with(reactor)
        || file.starts_with("/rustc")
        || file.iter().any(|name| name == "rustlib")
}

fn label_text(
    at: Option<(&str, u32, u32)>,
    owner: Option<&str>,
    kind: ObjectType,
    mounts: Option<&str>,
) -> Option<String> {
    if at.is_none() && owner.is_none() && mounts.is_none() {
        return None;
    }
    let mut label = "v=1".to_string();
    if let Some((file, line, column)) = at {
        label += &format!("|at={}:{line}:{column}", escape(file));
    }
    if let Some(owner) = owner {
        label += &format!("|owner={}", escape(&component_name(owner)));
    }
    label += &format!("|element={kind:?}");
    if let Some(mounts) = mounts {
        label += &format!("|mounts={}", escape(&component_name(mounts)));
    }
    Some(label)
}

fn escape(value: &str) -> String {
    value.replace('%', "%25").replace('|', "%7C")
}

/// Drops the module path from a type name and its generic arguments.
fn component_name(type_name: &str) -> String {
    let mut name = String::new();
    let mut path = 0;
    for value in type_name.chars() {
        if value == ':' {
            name.truncate(path);
        } else {
            name.push(value);
            if !value.is_alphanumeric() && !"_{}#".contains(value) {
                path = name.len();
            }
        }
    }
    name
}

#[cfg(test)]
#[path = "../tests/native/source.rs"]
mod tests;
