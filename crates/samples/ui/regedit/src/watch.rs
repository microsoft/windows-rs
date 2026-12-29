use super::*;
use registry::Item;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows_sys::Win32::{Foundation::*, System::Registry::*, System::Threading::*};

impl Browser {
    pub fn can_watch(&self) -> bool {
        self.read.is_none() && self.error.is_none() && self.current().path.contains('\\')
    }

    pub fn rescan(&mut self, cx: &Context<Self>) {
        let Some(watch) = &mut self.watch else { return };
        // Keep the draft and its original bytes together until the dialog closes.
        if self.edit.is_some() {
            watch.task = None;
            return;
        }
        let path = self.current().path.to_string();
        self.watch.as_mut().unwrap().task = Some(cx.spawn(async move {
            match background(move || Snapshot::read(&path)).await {
                Ok(snapshot) => match snapshot.dirty() {
                    Ok(false) => Message::Snapshot(Ok(snapshot)),
                    result => Message::Changed(result.map(|_| ())),
                },
                Err(error) => Message::Snapshot(Err(error)),
            }
        }));
    }

    pub fn snapshot(&mut self, mut snapshot: Snapshot, cx: &Context<Self>) {
        if self.edit.is_some() {
            self.rescan(cx);
            return;
        }
        let watch = self.watch.as_mut().unwrap();
        let values = std::mem::take(&mut snapshot.values);
        watch.task = Some(snapshot.listen(cx));
        if self.values.len() == values.len()
            && self
                .values
                .iter()
                .zip(&values)
                .all(|(a, b)| a.name == b.name && a.raw == b.raw)
        {
            return;
        }
        let find = |index: usize| {
            values
                .iter()
                .position(|item| item.name == self.values[index].name)
        };
        self.base += self.values.len();
        self.inspection = self.inspection.and_then(|current| {
            let index = find(current.index)?;
            Some(if values[index].raw == self.values[current.index].raw {
                Inspection { index, ..current }
            } else {
                Inspection::new(self.base, index)
            })
        });
        self.undo = self.undo.take().and_then(|mut undo| {
            let index = find(undo.index)?;
            if self.values[undo.index].raw != values[index].raw {
                return None;
            }
            undo.index = index;
            Some(undo)
        });
        self.values = values.into_iter().map(Rc::new).collect();
        watch.compare(&self.values);
        self.sort_values(cx);
    }
}

pub struct Watch {
    baseline: Vec<Rc<Item>>,
    pub changes: Vec<Difference>,
    pub visible: Vec<usize>,
    pub comparing: bool,
    pub task: Option<Task>,
}

pub struct Difference {
    pub status: &'static str,
    pub name: String,
    pub before: String,
    pub after: String,
}

impl Watch {
    pub fn new(values: &[Rc<Item>]) -> Self {
        Self {
            baseline: values.to_vec(),
            changes: Vec::new(),
            visible: Vec::new(),
            comparing: false,
            task: None,
        }
    }

    pub fn compare(&mut self, values: &[Rc<Item>]) {
        let mut previous: HashMap<_, _> = self.baseline.iter().map(|v| (&v.name, v)).collect();
        self.changes.clear();
        for item in values {
            let old = previous.remove(&item.name);
            if old.is_some_and(|v| v.raw == item.raw) {
                continue;
            }
            let mut before = old.map_or_else(|| "-".into(), |v| describe(v));
            let mut after = describe(item);
            if let Some(old) = old
                && before == after
            {
                // A difference can be beyond the preview or hidden by lossy decoding.
                let offset = old
                    .raw
                    .iter()
                    .zip(item.raw.iter())
                    .take_while(|(a, b)| a == b)
                    .count();
                before = at(&old.raw, offset);
                after = at(&item.raw, offset);
            }
            self.changes.push(Difference {
                status: if old.is_some() { "Changed" } else { "Added" },
                name: item.title().into_owned(),
                before,
                after,
            });
        }
        for item in previous.into_values() {
            self.changes.push(Difference {
                status: "Removed",
                name: item.title().into_owned(),
                before: describe(item),
                after: "-".into(),
            });
        }
        self.changes.sort_by_cached_key(|v| v.name.to_lowercase());
    }

    pub fn filter(&mut self, filter: &str) {
        self.visible.clear();
        self.visible
            .extend(self.changes.iter().enumerate().filter_map(|(i, change)| {
                (filter.is_empty() || change.name.to_lowercase().contains(filter)).then_some(i)
            }));
    }
}

fn describe(item: &Item) -> String {
    format!("{}: {}", registry::kind(item.raw.ty()), item.data)
}

fn at(bytes: &[u8], offset: usize) -> String {
    let byte = bytes
        .get(offset)
        .map_or_else(|| "end".into(), |b| format!("{b:02X}"));
    format!("Byte {offset}: {byte}")
}

pub struct Snapshot {
    key: windows_registry::Key,
    event: OwnedHandle,
    values: Vec<Item>,
}

impl Snapshot {
    fn read(path: &str) -> std::result::Result<Self, String> {
        let key = registry::open(path).map_err(|e| e.to_string())?;
        let handle = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if handle.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let event = unsafe { OwnedHandle::from_raw_handle(handle) };
        // Arm before enumeration. A change during the read signals this same event.
        let code = unsafe {
            RegNotifyChangeKeyValue(
                key.as_raw(),
                0,
                REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_THREAD_AGNOSTIC,
                handle,
                1,
            )
        };
        if code != ERROR_SUCCESS {
            return Err(std::io::Error::from_raw_os_error(code as i32).to_string());
        }
        let values = registry::enumerate(&key).map_err(|e| e.to_string())?;
        Ok(Self { key, event, values })
    }

    fn listen(self, cx: &Context<Browser>) -> Task {
        let Self { key, event, .. } = self;
        cx.spawn(async move {
            // The task owns the key, not the worker. Cancelling closes it, which signals
            // the registration and releases the worker even if no more writes occur.
            let result = background(move || wait(&event, INFINITE)).await;
            drop(key);
            Message::Changed(result.map(|_| ()))
        })
    }

    fn dirty(&self) -> std::result::Result<bool, String> {
        wait(&self.event, 0)
    }
}

fn wait(event: &OwnedHandle, timeout: u32) -> std::result::Result<bool, String> {
    match unsafe { WaitForSingleObject(event.as_raw_handle(), timeout) } {
        WAIT_OBJECT_0 => Ok(true),
        WAIT_TIMEOUT => Ok(false),
        _ => Err(std::io::Error::last_os_error().to_string()),
    }
}

#[test]
fn closing_the_watched_key_wakes_the_waiter_without_a_write() {
    let (_temporary, _key, app) = tests::fixture();
    let snapshot = Snapshot::read(&app.current().path).unwrap();
    let event = snapshot.event.try_clone().unwrap();
    assert!(!snapshot.dirty().unwrap());
    drop(snapshot);
    assert!(wait(&event, 5000).unwrap());
}
