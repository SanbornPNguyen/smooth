//! Blip 1.2 local DRPC, state version 1. Decode only fields used by the pill.
use prost::Message;
use std::{
    collections::HashMap,
    io::{self, Read, Write},
    time::Duration,
};
use uds_windows::UnixStream;
type Result<T> = io::Result<T>;
#[derive(Clone, PartialEq, Message)]
struct Response {
    #[prost(message, optional, tag = "2")]
    state: Option<State>,
}
#[derive(Clone, PartialEq, Message)]
struct State {
    #[prost(int32, tag = "1")]
    version: i32,
    #[prost(message, optional, tag = "201")]
    auth: Option<Auth>,
    #[prost(message, optional, tag = "500")]
    users: Option<Users>,
    #[prost(map = "string, message", tag = "600")]
    transfers: HashMap<String, Transfer>,
}
#[derive(Clone, PartialEq, Message)]
struct Auth {
    #[prost(string, tag = "202")]
    user: String,
    #[prost(string, tag = "204")]
    device: String,
}
#[derive(Clone, PartialEq, Message)]
struct Users {
    #[prost(map = "string, message", tag = "1")]
    discovered: HashMap<String, User>,
}
#[derive(Clone, PartialEq, Message)]
struct User {
    #[prost(string, tag = "8")]
    id: String,
    #[prost(map = "string, message", tag = "7")]
    devices: HashMap<String, Device>,
}
#[derive(Clone, PartialEq, Message)]
struct Device {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(string, tag = "3")]
    name: String,
    #[prost(bool, tag = "6")]
    own: bool,
}
#[derive(Clone, PartialEq, Message)]
struct Peer {
    #[prost(string, tag = "1")]
    user: String,
    #[prost(string, tag = "2")]
    device: String,
}
#[derive(Clone, PartialEq, Message)]
struct Transfer {
    #[prost(int32, tag = "800")]
    status: i32,
    #[prost(int64, tag = "1100")]
    progress: i64,
    #[prost(message, optional, tag = "400")]
    archive: Option<Archive>,
    #[prost(message, optional, tag = "600")]
    local: Option<Failure>,
    #[prost(message, optional, tag = "601")]
    remote: Option<Failure>,
}
#[derive(Clone, PartialEq, Message)]
struct Failure {
    #[prost(bool, tag = "4")]
    fatal: bool,
}
#[derive(Clone, PartialEq, Message)]
struct Archive {
    #[prost(map = "string, message", tag = "1")]
    items: HashMap<String, Item>,
}
#[derive(Clone, PartialEq, Message)]
struct Item {
    #[prost(message, optional, tag = "1")]
    file: Option<Size>,
    #[prost(message, optional, tag = "4")]
    folder: Option<Size>,
}
#[derive(Clone, PartialEq, Message)]
struct Size {
    #[prost(int64, tag = "1")]
    bytes: i64,
}
#[derive(Clone, PartialEq, Message)]
struct Dispatch {
    #[prost(message, optional, tag = "1")]
    event: Option<Envelope>,
}
#[derive(Clone, PartialEq, Message)]
struct Envelope {
    #[prost(string, tag = "1")]
    url: String,
    #[prost(bytes, tag = "2")]
    value: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
struct Action {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(message, optional, tag = "2")]
    peer: Option<Peer>,
}
#[derive(Clone, PartialEq, Message)]
struct Content {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(string, repeated, tag = "2")]
    paths: Vec<String>,
}

fn invalid() -> io::Error {
    io::Error::from(io::ErrorKind::InvalidData)
}
fn number(r: &mut impl Read) -> Result<u64> {
    let mut b = [0; 10];
    for i in 0..10 {
        r.read_exact(&mut b[i..=i])?;
        if b[i] < 128 {
            return prost::encoding::decode_varint(&mut &b[..=i]).map_err(|_| invalid());
        }
    }
    Err(invalid())
}
fn call(method: &str, payload: &[u8]) -> Result<Vec<u8>> {
    let mut socket = UnixStream::connect(std::env::temp_dir().join("net.blip.desktop").join("sock"))?;
    let timeout = Some(Duration::from_secs(5));
    socket.set_read_timeout(timeout)?;
    socket.set_write_timeout(timeout)?;
    let mut request = vec![];
    for (control, id, data) in [(3, 1, method.as_bytes()), (5, 2, payload), (13, 3, &[][..])] {
        request.extend([control, 1, id]);
        prost::encoding::encode_varint(data.len() as u64, &mut request);
        request.extend(data);
    }
    socket.write_all(&request)?;
    let mut out = vec![];
    loop {
        let mut c = [0];
        socket.read_exact(&mut c)?;
        if c[0] >> 1 != 2 || number(&mut socket)? != 1 {
            return Err(invalid());
        }
        number(&mut socket)?;
        let n = number(&mut socket)?;
        let start = out.len();
        if n > 16 * 1024 * 1024 - start as u64 {
            return Err(invalid());
        }
        out.resize(start + n as usize, 0);
        socket.read_exact(&mut out[start..])?;
        if c[0] & 1 != 0 {
            return Ok(out);
        }
    }
}
fn state() -> Result<State> {
    let msg = Response::decode(call("/rpc.Service/GetState", &[])?.as_slice()).map_err(|_| invalid())?;
    msg.state.filter(|s| s.version == 1).ok_or_else(invalid)
}
fn dispatch(name: &str, body: impl Message) -> Result<()> {
    let event = Envelope { url: format!("type.googleapis.com/event.Transfer{name}"), value: body.encode_to_vec() };
    call("/rpc.Service/Dispatch", &Dispatch { event: Some(event) }.encode_to_vec())?;
    Ok(())
}
pub struct Recipient {
    pub name: String,
    peer: Peer,
}
pub fn devices() -> Result<Vec<Recipient>> {
    let s = state()?;
    let auth = s.auth.filter(|a| !a.user.is_empty() && !a.device.is_empty()).ok_or_else(invalid)?;
    let user = s.users.ok_or_else(invalid)?.discovered.into_values().find(|u| u.id == auth.user).ok_or_else(invalid)?;
    let mut list: Vec<_> =
        user.devices.into_values().filter(|d| !d.own && !d.id.is_empty() && d.id != auth.device).map(|d| Recipient { name: d.name, peer: Peer { user: auth.user.clone(), device: d.id } }).collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(list)
}
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Waiting,
    Sending(i64, i64),
    Paused,
    Sent,
    Cancelled,
    Failed,
}
impl Transfer {
    fn status(&self) -> Status {
        if self.status == 8 {
            return Status::Sent;
        }
        if self.status == 9 {
            return Status::Cancelled;
        }
        if [&self.local, &self.remote].iter().any(|e| e.as_ref().is_some_and(|e| e.fatal)) {
            return Status::Failed;
        }
        match self.status {
            5 => {
                let total = self.archive.iter().flat_map(|a| a.items.values()).filter_map(|i| i.file.as_ref().or(i.folder.as_ref())).fold(0i64, |n, f| n.saturating_add(f.bytes));
                Status::Sending(self.progress, total)
            }
            6 => Status::Paused,
            _ => Status::Waiting,
        }
    }
}
pub fn send(target: &Recipient, paths: Vec<String>, cancel: std::sync::mpsc::Receiver<()>, mut update: impl FnMut(Status)) -> Result<()> {
    if paths.is_empty() || paths.iter().any(|p| !std::path::Path::new(p).exists()) {
        return Err(invalid());
    }
    let id = format!("{:?}", windows::core::GUID::new().map_err(|_| invalid())?);
    let action = Action { id: id.clone(), peer: Some(target.peer.clone()) };
    let bare = Action { id: id.clone(), peer: None };
    dispatch("CreateRequested", action.clone())?;
    let start = dispatch("AddContentRequested", Content { id: id.clone(), paths }).and_then(|_| dispatch("InviteRequested", action));
    let _ = dispatch("Dismiss", bare.clone());
    start?;
    let mut last = None;
    loop {
        let snapshot = state()?;
        let status = snapshot.transfers.get(&id).ok_or_else(invalid)?.status();
        let done = matches!(status, Status::Sent | Status::Cancelled | Status::Failed);
        if last.as_ref() != Some(&status) {
            update(status.clone());
            last = Some(status);
        }
        if done {
            return Ok(());
        }
        match cancel.recv_timeout(Duration::from_millis(500)) {
            Ok(()) => dispatch("CancellationRequested", bare.clone())?,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            Err(_) => {}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirmed_only() {
        assert_eq!(Transfer { status: 5, progress: 100, ..Default::default() }.status(), Status::Sending(100, 0));
        assert_eq!(Transfer { status: 8, ..Default::default() }.status(), Status::Sent);
    }
    #[test]
    fn progress_and_cancellation_come_from_the_engine() {
        let file = Item { file: Some(Size { bytes: 1024 }), folder: None };
        let mut t = Transfer { status: 5, progress: 512, archive: Some(Archive { items: HashMap::from([("sample".into(), file)]) }), ..Default::default() };
        assert_eq!(t.status(), Status::Sending(512, 1024));
        t.status = 9;
        assert_eq!(t.status(), Status::Cancelled);
    }
    #[test]
    fn malformed_frame_lengths_fail() {
        assert!(number(&mut &[255u8; 10][..]).is_err());
        assert!(number(&mut &[128u8][..]).is_err());
    }
    #[test]
    #[ignore]
    fn installed() {
        let d = devices().unwrap();
        println!("devices {}", d.len());
    }
}
