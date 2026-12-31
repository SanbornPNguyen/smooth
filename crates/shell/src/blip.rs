use crate::jobs::Msg;
use smooth_platform::blip::{self, Status};
use std::sync::mpsc::Sender;

pub struct Picker {
    pub title: String,
    pub names: Vec<String>,
    pub loading: bool,
    pub page: usize,
    pub reply: Sender<usize>,
}
pub struct Transfer {
    pub name: String,
    pub title: String,
    pub status: Status,
    pub cancel: Sender<()>,
}
impl Transfer {
    pub fn active(&self) -> bool {
        matches!(self.status, Status::Waiting | Status::Sending(..) | Status::Paused)
    }
    pub fn label(&self) -> String {
        match self.status {
            Status::Waiting => "Waiting".into(),
            Status::Sending(done, total) if total > 0 => format!("{:.0}%", (100.0 * done as f64 / total as f64).clamp(0., 99.)),
            Status::Sending(..) => "Sending".into(),
            Status::Paused => "Paused".into(),
            Status::Cancelled => "Cancelled".into(),
            Status::Sent => "Sent".into(),
            Status::Failed => "Check Blip".into(),
        }
    }
}
pub fn run(files: Vec<String>, id: u64, link: crate::jobs::Link, rx: std::sync::mpsc::Receiver<usize>, stop: std::sync::mpsc::Receiver<()>) {
    let Ok(list) = blip::devices() else {
        link.send(Msg::BlipChoices(id, vec![]));
        return;
    };
    link.send(Msg::BlipChoices(id, list.iter().map(|d| d.name.clone()).collect()));
    let Some(d) = rx.recv().ok().and_then(|i| list.get(i)) else { return };
    if blip::send(d, files, stop, |status| link.send(Msg::BlipUpdate(id, status))).is_err() {
        link.send(Msg::BlipUpdate(id, Status::Failed));
    }
}
