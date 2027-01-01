use super::*;
use crate::properties::Properties;
use charts::{Chart, Timeline};

pub(super) fn view(state: &Properties, app: &Monitor, cx: &ViewContext<Monitor>) -> Window {
    let p = &state.process;
    let key = p.key;
    let close = cx.callback(move |()| Message::CloseProperties(key));
    let status = if state.exited {
        "Process exited"
    } else if app.stopped.is_some() {
        "Sampling stopped"
    } else if app.paused {
        "Paused"
    } else {
        "Last 30 seconds"
    };
    let field = |name: &str, text: Rope| {
        column()
            .spacing(2.0)
            .child(caption(format!("{name}:")))
            .child(text_field(text).name(name))
    };
    let bytes = |value: Option<u64>| value.map_or_else(|| "--".into(), byte_size);
    let stats = row()
        .spacing(24.0)
        .child(column_value("Parent PID", p.parent_pid.to_string()))
        .child(column_value("Threads", p.threads.to_string()))
        .child(column_value(
            "Handles",
            p.counters
                .handles
                .map_or_else(|| "--".into(), |v| v.to_string()),
        ))
        .child(column_value("Private", bytes(p.private_bytes)))
        .child(column_value(
            "Peak working set",
            bytes(p.counters.peak_working_set),
        ));
    let timeline = Timeline::from_times(state.history.iter().rev().map(|p| p.time), None);
    let plot = |title: &str, text: String, values, color, style| {
        panel()
            .name(format!("{title} history"))
            .height(Length::Fill(1.0))
            .padding(10.0)
            .spacing(4.0)
            .child(
                row()
                    .child(label(title).width(Length::Fill(1.0)))
                    .child(label(text).size(15.0)),
            )
            .child(charts::graph(values, color, style, None, None))
    };
    let points = state.history.iter().rev();
    let cpu = timeline.series(points.clone().map(|p| p.cpu));
    let memory = timeline.series(points.clone().map(|p| p.memory.map(|v| v as f64)));
    let io = timeline.series(points.map(|p| p.rate.map(|v| v as f64)));
    let rate = state
        .history
        .back()
        .and_then(|p| p.rate)
        .map_or_else(|| "--".into(), |v| format!("{}/s", byte_size(v)));
    let path = state.path.clone().unwrap_or_else(|| {
        if state.exited {
            "Unavailable"
        } else {
            "Loading..."
        }
        .into()
    });
    let content = column()
        .padding(16.0)
        .spacing(10.0)
        .on_key(VirtualKey::Escape, close)
        .child(field("Image path", path))
        .child(field("Command line", state.command.clone()))
        .child(stats)
        .child(
            row()
                .align(Align::Center)
                .child(caption(status).width(Length::Fill(1.0)))
                .children(app.can_end(p.id).then(|| {
                    let id = p.id;
                    button("End process")
                        .enabled(!state.exited && app.end.is_none())
                        .on_click(cx.callback(move |()| Message::AskEnd(key, id)))
                })),
        )
        .child(plot(
            "CPU",
            charts::percent(p.cpu_tenths.map(|v| f64::from(v) / 10.0)),
            cpu,
            charts::CPU,
            Chart::Plot,
        ))
        .child(plot(
            "Working set",
            bytes(p.working_set),
            memory,
            charts::MEMORY,
            Chart::Scaled,
        ))
        .child(plot(
            "I/O read + write",
            rate,
            io,
            (184, 112, 12),
            Chart::Scaled,
        ))
        .children(app.end_prompt(key, cx));
    window(content)
        .key(key)
        .owner(MAIN_WINDOW)
        .title(format!("{} ({}) - Properties", p.name, p.id.pid))
        .size(560.0, 660.0)
        .min_width(520.0)
        .min_height(540.0)
        .on_close(cx.callback(move |_| Message::CloseProperties(key)))
}
