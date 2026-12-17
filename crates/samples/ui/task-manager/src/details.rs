use crate::inspect::{self, Counters, Identity};
use crate::model::{Process, ProcessId};
use std::rc::Rc;
use std::result::Result;
use windows_ui::*;

/// A panel showing one process and what has been read about it. The Details page shows one, or
/// two side by side to compare. Identity is read once; counters are read again after each
/// snapshot while the page is shown, so pausing also pauses them. Nothing is read during demo or
/// replay.
pub struct Inspector {
    pub id: ProcessId,
    /// The process's row key, which also identifies its panel.
    pub key: u64,
    pub name: String,
    live: bool,
    /// The process in the latest snapshot, or `None` once it has exited.
    process: Option<Rc<Process>>,
    /// Lays the sections out in two columns rather than one.
    pub wide: bool,
    identity: Option<Result<Identity, String>>,
    counters: Option<Result<Counters, String>>,
    previous: Option<Counters>,
    identity_task: Option<Task>,
    counters_task: Option<Task>,
    /// Finds this panel for focus requests; every panel has the same element ids.
    handle: FocusHandle,
}

pub enum Message {
    Identity(Result<Identity, String>),
    Counters(Result<Counters, String>),
    /// Asks the page to close the panel. The page routes it to itself; a panel cannot remove
    /// itself.
    Close,
}

impl Inspector {
    pub fn new(process: &Rc<Process>, live: bool, cx: &Context<Self>) -> Self {
        let id = process.id;
        let mut inspector = Self {
            id,
            key: process.key,
            name: process.name.clone(),
            live,
            process: Some(Rc::clone(process)),
            wide: true,
            identity: None,
            counters: None,
            previous: None,
            identity_task: None,
            counters_task: None,
            handle: FocusHandle::new(),
        };
        if live {
            inspector.identity_task = Some(cx.spawn(async move {
                Message::Identity(background(move || inspect::identity(id)).await)
            }));
            inspector.refresh(cx);
        }
        inspector
    }

    /// Moves focus into this panel.
    pub fn focus(&self, cx: &Context<Self>) {
        cx.focus(&self.handle);
    }

    /// Takes the process from a new snapshot, `None` if it has exited, and reads the counters
    /// again if `refresh` and it is still running.
    pub fn snapshot(&mut self, process: Option<&Rc<Process>>, refresh: bool, cx: &Context<Self>) {
        self.process = process.cloned();
        if refresh && self.live && self.process.is_some() {
            self.refresh(cx);
        }
    }

    /// Reads the counters again unless a read is in progress.
    fn refresh(&mut self, cx: &Context<Self>) {
        if self.counters_task.is_none() {
            let id = self.id;
            self.counters_task = Some(cx.spawn(async move {
                Message::Counters(background(move || inspect::counters(id)).await)
            }));
        }
    }

    fn identity_section(&self) -> Element {
        let rows = match &self.identity {
            None => vec![("Status", "Loading...".to_string())],
            Some(Err(error)) => vec![("Status", format!("Unavailable: {error}"))],
            Some(Ok(identity)) => {
                let version = identity.version.as_ref();
                let field = |value: Option<&Option<String>>| {
                    value.and_then(Option::clone).unwrap_or_else(|| "--".into())
                };
                vec![
                    ("Path", text(identity.path.as_ref())),
                    ("Description", field(version.map(|v| &v.description))),
                    ("Company", field(version.map(|v| &v.company))),
                    ("File version", field(version.map(|v| &v.file_version))),
                    ("User", text(identity.user.as_ref())),
                    (
                        "Elevated",
                        text(
                            identity
                                .elevated
                                .as_ref()
                                .map(|&e| if e { "Yes" } else { "No" }),
                        ),
                    ),
                    ("Architecture", text(identity.architecture.as_ref())),
                    ("Started", identity.started.clone()),
                ]
            }
        };
        section("Image", rows)
    }

    fn counter_sections(&self, process: &Process) -> Vec<Element> {
        let counters = match &self.counters {
            None => return vec![],
            Some(Err(error)) => {
                return vec![section(
                    "Counters",
                    vec![("Status", format!("Unavailable: {error}"))],
                )];
            }
            Some(Ok(counters)) => counters,
        };
        let rate = |current: u64, previous: fn(&Counters) -> u64| {
            self.previous.as_ref().map_or_else(
                || "--".to_string(),
                |previous_counters| {
                    let elapsed = counters
                        .sampled
                        .duration_since(previous_counters.sampled)
                        .as_nanos() as f64
                        / 100.0;
                    let delta = current.saturating_sub(previous(previous_counters)) as f64;
                    format!(
                        "{:.1}%",
                        delta * 100.0 / (elapsed * f64::from(counters.processors.max(1)))
                    )
                },
            )
        };
        let mut sections = vec![section(
            "CPU",
            vec![
                ("Usage", cpu(process)),
                ("Kernel usage", rate(counters.kernel, |c| c.kernel)),
                ("User usage", rate(counters.user, |c| c.user)),
                ("Kernel time", duration(counters.kernel)),
                ("User time", duration(counters.user)),
                ("Priority", text(counters.priority.as_ref())),
                ("Threads", count(u64::from(process.threads))),
            ],
        )];
        sections.push(section(
            "Memory",
            match &counters.memory {
                Ok(memory) => vec![
                    ("Working set", bytes(memory.WorkingSetSize as u64)),
                    ("Peak working set", bytes(memory.PeakWorkingSetSize as u64)),
                    ("Private bytes", bytes(memory.PrivateUsage as u64)),
                    ("Peak private bytes", bytes(memory.PeakPagefileUsage as u64)),
                    ("Page faults", count(u64::from(memory.PageFaultCount))),
                    ("Paged pool", bytes(memory.QuotaPagedPoolUsage as u64)),
                    ("Nonpaged pool", bytes(memory.QuotaNonPagedPoolUsage as u64)),
                ],
                Err(error) => vec![("Status", format!("Unavailable: {error}"))],
            },
        ));
        sections.push(section(
            "I/O",
            match &counters.io {
                Ok(io) => vec![
                    ("Reads", count(io.ReadOperationCount)),
                    ("Read bytes", bytes(io.ReadTransferCount)),
                    ("Writes", count(io.WriteOperationCount)),
                    ("Write bytes", bytes(io.WriteTransferCount)),
                    ("Other", count(io.OtherOperationCount)),
                    ("Other bytes", bytes(io.OtherTransferCount)),
                ],
                Err(error) => vec![("Status", format!("Unavailable: {error}"))],
            },
        ));
        sections.push(section(
            "Handles",
            vec![
                (
                    "Handles",
                    text(counters.handles.as_ref().map(|&h| count(u64::from(h)))),
                ),
                (
                    "GDI objects",
                    text(counters.gdi_objects.as_ref().map(|&n| count(u64::from(n)))),
                ),
                (
                    "USER objects",
                    text(counters.user_objects.as_ref().map(|&n| count(u64::from(n)))),
                ),
            ],
        ));
        sections
    }
}

impl Component for Inspector {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Identity(result) => {
                self.identity_task = None;
                self.identity = Some(result);
            }
            Message::Counters(result) => {
                self.counters_task = None;
                if let Some(Ok(previous)) = self.counters.take() {
                    self.previous = Some(previous);
                }
                self.counters = Some(result);
            }
            Message::Close => {}
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let close = button("Close")
            .name(format!("Close {}", self.name))
            .on_click(cx.callback(|()| Message::Close));
        let body: Element = match &self.process {
            None => column()
                .spacing(12.0)
                .child(label(format!("{} (PID {}) has exited.", self.name, self.id.pid)).wrap())
                .child(close)
                .into(),
            Some(process) => {
                let mut header = column()
                    .spacing(4.0)
                    .child(
                        row()
                            .spacing(8.0)
                            .align(Align::Center)
                            .child(
                                label(&process.name)
                                    .size(Metric::SubtitleFontSize)
                                    .ellipsis()
                                    .width(Length::Fill(1.0)),
                            )
                            .child(close),
                    )
                    .child(
                        label(format!(
                            "PID {}  Parent PID {}",
                            process.id.pid, process.parent_pid
                        ))
                        .color(Color::TextSecondary),
                    );
                if let Some(reason) = &process.unavailable {
                    header = header.child(label(reason).wrap());
                }
                let unavailable = if !self.live {
                    Some("Live details are not queried during demo or replay.".to_string())
                } else {
                    None
                };
                let (left, right) = if let Some(status) = unavailable {
                    (
                        vec![section(
                            "Snapshot",
                            vec![
                                ("Status", status),
                                ("CPU usage", cpu(process)),
                                (
                                    "Working set",
                                    process.working_set.map_or_else(|| "--".into(), bytes),
                                ),
                                (
                                    "Private bytes",
                                    process.private_bytes.map_or_else(|| "--".into(), bytes),
                                ),
                                ("Threads", count(u64::from(process.threads))),
                            ],
                        )],
                        vec![],
                    )
                } else {
                    let mut counters = self.counter_sections(process).into_iter();
                    let mut left = vec![self.identity_section()];
                    left.extend(counters.next());
                    (left, counters.collect())
                };
                let sections: Element = if self.wide {
                    row()
                        .spacing(32.0)
                        .child(
                            column()
                                .width(Length::Fill(1.0))
                                .spacing(24.0)
                                .children(left),
                        )
                        .child(
                            column()
                                .width(Length::Fill(1.0))
                                .spacing(24.0)
                                .children(right),
                        )
                        .into()
                } else {
                    column().spacing(24.0).children(left).children(right).into()
                };
                column().spacing(24.0).child(header).child(sections).into()
            }
        };
        scroll_view(body)
            .focus_handle(&self.handle)
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0))
            .into()
    }
}

/// Shown on the Details page when no process is inspected.
pub fn empty() -> Element {
    label("Open a process on the Processes page to see its details.")
        .wrap()
        .into()
}

fn section(title: &str, rows: Vec<(&str, String)>) -> Element {
    column()
        .spacing(6.0)
        .child(label("").span(span(title).bold()))
        .children(rows.into_iter().map(|(name, value)| {
            row()
                .spacing(8.0)
                .child(
                    label(name)
                        .color(Color::TextSecondary)
                        .width(Length::Fixed(140.0)),
                )
                .child(label(value).wrap().width(Length::Fill(1.0)))
        }))
        .into()
}

fn cpu(process: &Process) -> String {
    process
        .cpu_tenths
        .map_or_else(|| "--".into(), |v| format!("{:.1}%", f64::from(v) / 10.0))
}

fn text<T: std::fmt::Display>(value: Result<T, &String>) -> String {
    match value {
        Ok(value) => value.to_string(),
        Err(error) => format!("Unavailable: {error}"),
    }
}

fn count(value: u64) -> String {
    let digits = value.to_string();
    let mut result = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            result.push(',');
        }
        result.push(digit);
    }
    result
}

fn bytes(value: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    let mut scaled = value as f64;
    let mut unit = "bytes";
    for next in UNITS {
        if scaled < 1024.0 {
            break;
        }
        scaled /= 1024.0;
        unit = next;
    }
    if unit == "bytes" {
        format!("{value} bytes")
    } else {
        format!("{scaled:.1} {unit}")
    }
}

/// Formats 100-nanosecond ticks as `h:mm:ss.ss`.
fn duration(ticks: u64) -> String {
    let hundredths = ticks / 100_000;
    let seconds = hundredths / 100;
    format!(
        "{}:{:02}:{:02}.{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        hundredths % 100
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting() {
        assert_eq!(count(0), "0");
        assert_eq!(count(999), "999");
        assert_eq!(count(1_000), "1,000");
        assert_eq!(count(1_234_567), "1,234,567");
        assert_eq!(bytes(512), "512 bytes");
        assert_eq!(bytes(1536), "1.5 KB");
        assert_eq!(bytes(3 * 1024 * 1024 * 1024), "3.0 GB");
        assert_eq!(duration(0), "0:00:00.00");
        assert_eq!(duration(36_610_000_000 + 100_000), "1:01:01.01");
    }
}
