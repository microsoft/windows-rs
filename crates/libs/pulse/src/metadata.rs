use super::*;
use model::{Item, ProcessId};
use std::collections::HashMap;
use std::ptr::null_mut;
use windows_core::PCWSTR;

use bindings::*;

pub struct App {
    pub path: String,
    pub title: Option<String>,
    pub icon: Option<ImageSource>,
}

pub type Batch = HashMap<ProcessId, Option<Arc<App>>>;

#[derive(Default)]
pub struct Catalog {
    pub entries: Arc<Batch>,
    loading: Option<Task>,
}

impl Catalog {
    pub fn refresh(&mut self, model: &mut Model, mode: Mode, cx: &Context<Monitor>) {
        if mode == Mode::Replay {
            return;
        }
        if self
            .entries
            .keys()
            .any(|id| !model.processes.contains_key(id))
        {
            Arc::make_mut(&mut self.entries).retain(|id, _| model.processes.contains_key(id));
        }
        if mode == Mode::Demo {
            let mut batch = Batch::new();
            for process in model.processes.values() {
                let title = match process.name.as_str() {
                    "msedge.exe" => "Microsoft Edge",
                    "svchost.exe" => "Service Host",
                    _ => continue,
                };
                if !self.entries.contains_key(&process.id) {
                    batch.insert(
                        process.id,
                        Some(Arc::new(App {
                            path: process.name.clone(),
                            title: Some(title.into()),
                            icon: None,
                        })),
                    );
                }
            }
            if !batch.is_empty() {
                self.install(batch, model);
            }
        } else {
            self.load(model, cx);
        }
    }

    pub fn load(&mut self, model: &Model, cx: &Context<Monitor>) {
        if self.loading.is_some() {
            return;
        }
        let ids: Vec<_> = model
            .processes
            .keys()
            .copied()
            .filter(|id| id.created.is_some() && !self.entries.contains_key(id))
            .collect();
        if ids.is_empty() {
            return;
        }
        let known = Arc::clone(&self.entries);
        self.loading = Some(cx.spawn(async move {
            Message::Loaded(background(move || Self::resolve(ids, &known)).await)
        }));
    }

    pub fn install(&mut self, batch: Batch, model: &mut Model) {
        self.loading = None;
        Arc::make_mut(&mut self.entries).extend(
            batch
                .into_iter()
                .filter(|(id, _)| model.processes.contains_key(id)),
        );
        if !model.filter.is_empty() {
            self.search(model, model.filter.clone());
        }
    }

    fn resolve(ids: Vec<ProcessId>, known: &Batch) -> Batch {
        let mut paths: HashMap<_, _> = known
            .values()
            .flatten()
            .map(|app| (app.path.clone(), Arc::clone(app)))
            .collect();
        unsafe {
            CoInitializeEx(null_mut(), COINIT_MULTITHREADED as u32)
                .ok()
                .unwrap();
        }
        let factory: IWICImagingFactory =
            windows_core::create_instance(&CLSID_WICImagingFactory).unwrap();
        let mut batch = Batch::new();
        for id in ids {
            // Protected and exited processes keep their snapshot name and the generic icon.
            let path = inspect::image_path(id);
            let app = path.ok().map(|path| {
                Arc::clone(paths.entry(path).or_insert_with_key(|path| {
                    Arc::new(App {
                        path: path.clone(),
                        title: inspect::description(path),
                        icon: extract(&factory, path),
                    })
                }))
            });
            batch.insert(id, app);
        }
        drop(factory);
        unsafe { CoUninitialize() };
        batch
    }

    pub fn search(&self, model: &mut Model, text: String) {
        let names = self
            .entries
            .iter()
            .filter_map(|(&id, app)| Some((id, app.as_ref()?.title.as_deref()?)));
        model.set_filter_with(text, names);
    }
}

// A filename group can contain unrelated executables from different directories.
pub fn lookup<'a>(entries: &'a Batch, item: &Item) -> Option<&'a App> {
    let get = |id| entries.get(&id)?.as_deref();
    match item {
        Item::Process(process) => get(process.id),
        Item::Group(group) => {
            let first = get(group.members.first()?.id)?;
            group
                .members
                .iter()
                .all(|p| get(p.id).is_some_and(|app| app.path == first.path))
                .then_some(first)
        }
    }
}

fn extract(factory: &IWICImagingFactory, path: &str) -> Option<ImageSource> {
    let path: Vec<_> = path.encode_utf16().chain([0]).collect();
    let mut handle = null_mut();
    unsafe {
        SHDefExtractIconW(PCWSTR(path.as_ptr()), 0, 0, &mut handle, null_mut(), 32)
            .ok()
            .ok()?;
        if handle.is_null() {
            return None;
        }
        let bitmap = factory.CreateBitmapFromHICON(handle);
        DestroyIcon(handle).ok().unwrap();
        let bitmap = bitmap.ok()?;
        let converter = factory.CreateFormatConverter().unwrap();
        converter
            .Initialize(
                &bitmap,
                &GUID_WICPixelFormat32bppRGBA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()
            .ok()?;
        let (mut width, mut height) = (0, 0);
        converter.GetSize(&mut width, &mut height).ok().unwrap();
        let stride = width.checked_mul(4)?;
        let size = stride.checked_mul(height)?;
        if size == 0 {
            return None;
        }
        let mut bytes = vec![0; size as usize];
        converter
            .CopyPixels(None, stride, size, bytes.as_mut_ptr())
            .ok()
            .ok()?;
        Some(ImageSource::from_rgba(width, height, &bytes))
    }
}
