use super::*;
use model::{Process, SECOND};
use std::collections::VecDeque;

pub struct Properties {
    pub process: Rc<Process>,
    pub exited: bool,
    pub command: Rope,
    pub path: Option<Rope>,
    loading: Option<Task>,
    pub history: VecDeque<Point>,
}

pub struct Point {
    pub time: u64,
    pub cpu: Option<f64>,
    pub memory: Option<u64>,
    bytes: Option<u64>,
    pub rate: Option<u64>,
}

impl Properties {
    pub fn new(process: Rc<Process>, app: &Monitor, cx: &Context<Monitor>) -> Self {
        let id = process.id;
        let key = process.key;
        let (path, command, loading) = match app.mode {
            Mode::Live => {
                let task = cx.spawn(async move {
                    Message::CommandLine(key, background(move || inspect::command_line(id)).await)
                });
                (None, Rope::from("Loading..."), Some(task))
            }
            Mode::Demo => (
                Some(format!(r"C:\Demo\{}", process.name).into()),
                format!("{} --demo", process.name).into(),
                None,
            ),
        };
        let mut window = Self {
            process,
            exited: false,
            command,
            path,
            loading,
            history: VecDeque::new(),
        };
        window.metadata(&app.catalog.entries);
        window.update(&app.model);
        window
    }

    pub fn metadata(&mut self, batch: &metadata::Batch) {
        if self.path.is_none()
            && let Some(app) = batch.get(&self.process.id)
        {
            self.path = Some(
                app.as_ref()
                    .map_or("Unavailable", |app| app.path.as_str())
                    .into(),
            );
        }
    }

    pub fn loaded(&mut self, line: Option<String>) {
        self.loading = None;
        self.command = line.as_deref().unwrap_or("Unavailable").into();
    }

    pub fn update(&mut self, model: &Model) {
        if self.exited {
            return;
        }
        let id = self.process.id;
        let Some(process) = model.processes.get(&id) else {
            self.exited = true;
            return;
        };
        self.process = Rc::clone(process);
        let reading = &model.readings[&id];
        let time = reading.time;
        let bytes = reading.bytes;
        if self.history.back().is_some_and(|last| time <= last.time) {
            return;
        }
        let rate = self.history.back().and_then(|last| {
            let elapsed = time - last.time;
            let delta = bytes?.checked_sub(last.bytes?)?;
            (u128::from(delta) * u128::from(SECOND) / u128::from(elapsed))
                .try_into()
                .ok()
        });
        if self.history.len() == model::HISTORY_CAPACITY {
            self.history.pop_front();
        }
        self.history.push_back(Point {
            time,
            cpu: process.cpu_tenths.map(|v| f64::from(v) / 10.0),
            memory: process.working_set,
            bytes,
            rate,
        });
    }
}
