use super::*;
use model::{Process, ProcessId};

pub struct Prompt {
    pub owner: u64,
    process: Rc<Process>,
    notice: Option<String>,
}

impl Monitor {
    pub fn can_end(&self, id: ProcessId) -> bool {
        self.mode == Mode::Live && id.created.is_some() && id.pid != std::process::id()
    }

    pub fn ask_end(&mut self, owner: u64, id: ProcessId) {
        if self.end.is_none()
            && self.can_end(id)
            && let Some(process) = self.model.processes.get(&id)
        {
            self.end = Some(Prompt {
                owner,
                process: Rc::clone(process),
                notice: None,
            });
        }
    }

    pub fn confirm_end(&mut self, id: ProcessId) {
        let Some(prompt) = &mut self.end else { return };
        if prompt.process.id != id
            || prompt.notice.is_some()
            || !self.model.processes.contains_key(&id)
        {
            return;
        }
        match inspect::end_process(id) {
            Err(error) => prompt.notice = Some(error.to_string()),
            Ok(()) if self.paused || self.stopped.is_some() => {
                prompt.notice = Some("End requested. The process list is not updating.".into());
            }
            Ok(()) => self.end = None,
        }
    }

    pub fn end_prompt(&self, owner: u64, cx: &ViewContext<Self>) -> Option<Element> {
        let prompt = self.end.as_ref().filter(|p| p.owner == owner)?;
        let process = &prompt.process;
        let id = process.id;
        let target = format!("{} (PID {})", process.name, id.pid);
        let cancel = cx.callback(|()| Message::DismissEnd);
        let notice = if self.model.processes.contains_key(&id) {
            prompt.notice.as_deref()
        } else {
            Some("Process exited.")
        };
        if let Some(text) = notice {
            return Some(dialog(target, label(text).wrap()).on_close(cancel).into());
        }
        Some(
            dialog(
                format!("End {target}?"),
                label("Unsaved work will be lost.").wrap(),
            )
            .primary_button(
                "End process",
                cx.callback(move |()| Message::ConfirmEnd(id)),
            )
            .close_button("Cancel")
            .default_button(DialogButton::Close)
            .on_close(cancel)
            .into(),
        )
    }
}
