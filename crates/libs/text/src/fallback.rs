use super::*;

/// Families to try, in order, for characters the primary font cannot display.
///
/// After the listed families, the system fallback applies. Cloning is cheap and clones share the
/// same fallback.
#[derive(Clone)]
pub struct FontFallback(IDWriteFontFallback);

// A DirectWrite font fallback cannot change after creation and is not tied to a thread.
unsafe impl Send for FontFallback {}
unsafe impl Sync for FontFallback {}

impl FontFallback {
    /// Creates a fallback that tries `families`, in order. A family is used for a character only
    /// if the face matching the text's weight and style can display it.
    ///
    /// Each family is looked up in `collection` and then among the system fonts, using the names
    /// that [`FontCollection::find`] accepts. Families found in neither are skipped.
    pub fn new(collection: &FontCollection, families: &[&str]) -> Self {
        unsafe {
            let builder = factory().CreateFontFallbackBuilder().unwrap();
            let system = FontCollection::system();
            let all = DWRITE_UNICODE_RANGE {
                first: 0,
                last: 0x10FFFF,
            };

            for family in families {
                let Some((collection, (_, name))) = [collection, &system]
                    .into_iter()
                    .find_map(|collection| Some((collection, collection.find_family(family)?)))
                else {
                    continue;
                };

                builder
                    .AddMapping(
                        &all,
                        1,
                        &name.as_ptr(),
                        1,
                        collection.raw(),
                        None,
                        None,
                        1.0,
                    )
                    .unwrap();
            }

            builder
                .AddMappings(&factory().GetSystemFontFallback().unwrap())
                .unwrap();
            Self(builder.CreateFontFallback().unwrap())
        }
    }

    /// Borrows the underlying `IDWriteFontFallback` as `T` without a `QueryInterface` call.
    ///
    /// `T` is `IDWriteFontFallback` from other bindings, such as the `windows` crate; other
    /// interfaces fail to build.
    pub fn as_interface<T: Interface>(&self) -> &T {
        self.0.as_interface()
    }

    /// Casts the underlying `IDWriteFontFallback` to `T`.
    pub fn to_interface<T: Interface>(&self) -> Result<T> {
        self.0.cast()
    }

    pub(crate) fn raw(&self) -> &IDWriteFontFallback {
        &self.0
    }
}
