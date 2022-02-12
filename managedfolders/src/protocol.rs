//! folder manager protocol
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::io::Write;
use std::os::unix::net::UnixStream;

use nmh::folder;

use crate::{command, Message, Result};

pub mod message;
mod read;
mod write;

#[derive(Debug)]
pub struct FolderManagerProtocol {
    stream: UnixStream,
}

impl FolderManagerProtocol {
    pub fn new(stream: UnixStream) -> Self {
        FolderManagerProtocol { stream }
    }

    fn error(mut self, message: &str) -> Result<Self> {
        self.write_all(&write::write(&Message::from(
            &[(KEY_STATUS, STATUS_NOTOK), (KEY_ERROR, message)][..],
        )))?;
        Ok(self)
    }

    fn write_all(&mut self, bytes: &[u8]) -> Result<()> {
        self.stream.write_all(bytes).map_err(nmh::Error::wrap)
    }
}

impl FolderManagerProtocol {
    pub fn read_message(mut self, message_buffer: &mut [u8]) -> Result<(Message, Self)> {
        match read::read_message(message_buffer, &mut self.stream) {
            Err(e) => {
                self.stream
                    .shutdown(std::net::Shutdown::Both)
                    .map_err(crate::Error::wrap)?;
                Err(e)
            }
            Ok(message) => {
                log::debug!("read_message {:?}", message);
                Ok((message, self))
            }
        }
    }

    pub fn read_command<'a>(self, message: &'a Message) -> Result<Command<'a>> {
        match message.get("op") {
            None => todo!("no 'op' component"),
            Some(value) => match value {
                "no" => Ok(Command::No(EmptyResponse::new(self))),
                "quit" => {
                    self.close().unwrap();
                    Ok(Command::Quit)
                }
                "folder" => Ok(Command::Folder(
                    EmptyResponse::new(self),
                    command::Folder::new(message)?,
                )),
                "comp" => Ok(Command::MakeDraft(
                    MessageNumberResponse::new(self),
                    command::Folder::new(message)?,
                )),
                "comp-update" => Ok(Command::UpdateDraft(
                    EmptyResponse::new(self),
                    command::UpdateDraft::new(message)?,
                )),
                "inc" => Ok(Command::Inc(
                    IncResponse::new(self),
                    command::Folder::new(message)?,
                )),
                "make-folder" => Ok(Command::MakeFolder(
                    EmptyResponse::new(self),
                    command::Folder::new(message)?,
                )),
                "mark-add" => Ok(Command::MarkAdd(
                    EmptyResponse::new(self),
                    command::Mark::new(message)?,
                )),
                "mark-del" => Ok(Command::MarkDel(
                    EmptyResponse::new(self),
                    command::Mark::new(message)?,
                )),
                "mark-replace" => Ok(Command::MarkReplace(
                    EmptyResponse::new(self),
                    command::Mark::new(message)?,
                )),
                "pick" => Ok(Command::Pick(
                    EmptyResponse::new(self),
                    command::Pick::new(message)?,
                )),
                "refile-file" => Ok(Command::RefileFile(
                    EmptyResponse::new(self),
                    command::RefileFile::new(message)?,
                )),
                "refile-move" => Ok(Command::RefileMove(
                    EmptyResponse::new(self),
                    command::RefileMove::new(message)?,
                )),
                "rmf" => Ok(Command::Rmf(
                    EmptyResponse::new(self),
                    command::Folder::new(message)?,
                )),
                "rmm" => Ok(Command::Rmm(
                    EmptyResponse::new(self),
                    command::Rmm::new(message)?,
                )),
                _ => todo!("unknown 'op' {}", value),
            },
        }
    }

    pub fn close(self) -> std::io::Result<()> {
        self.stream.shutdown(std::net::Shutdown::Both)
    }
}

#[derive(Debug)]
pub struct EmptyResponse {
    protocol: FolderManagerProtocol,
}

impl EmptyResponse {
    pub fn ok(mut self) -> Result<FolderManagerProtocol> {
        self.protocol
            .stream
            .write_all(MESSAGE_OK.as_bytes())
            .unwrap();
        self.protocol.stream.flush().unwrap();
        Ok(self.protocol)
    }

    pub fn error(self, message: &str) -> Result<FolderManagerProtocol> {
        self.protocol.error(message)
    }

    fn new(protocol: FolderManagerProtocol) -> Self {
        Self { protocol }
    }
}
#[derive(Debug)]
pub struct MessageNumberResponse {
    protocol: FolderManagerProtocol,
}

impl MessageNumberResponse {
    pub fn ok(mut self, msgnum: nmh::message::Number) -> Result<FolderManagerProtocol> {
        self.protocol
            .stream
            .write_all(&write::write(&Message::from(
                &[(KEY_STATUS, STATUS_OK), (KEY_MSG, &msgnum.to_string())][..],
            )))
            .unwrap();
        self.protocol.stream.flush().unwrap();
        Ok(self.protocol)
    }

    pub fn error(self, message: &str) -> Result<FolderManagerProtocol> {
        self.protocol.error(message)
    }

    fn new(protocol: FolderManagerProtocol) -> Self {
        Self { protocol }
    }
}

#[derive(Debug)]
pub struct IncResponse {
    protocol: FolderManagerProtocol,
    folder: folder::Name,
}

impl IncResponse {
    pub fn message(
        &mut self,
        folder: &folder::Name,
        msgnum: nmh::message::Number,
        unseen: bool,
    ) -> Result<()> {
        let mut m = Message::new();
        if *folder != self.folder {
            self.folder = folder.clone();
            m.push((KEY_STATUS, STATUS_INC_FOLDER));
            m.push((KEY_FOLDER, folder.to_str()));
        }
        let msgnum_s = msgnum.to_string();
        m.push((KEY_MSG, &msgnum_s));
        m.push((KEY_UNSEEN, if unseen { "1" } else { "0" }));
        log::trace!("IncResponse::message({:?})", m);
        self.protocol.stream.write_all(&write::write(&m)).unwrap();
        self.protocol.stream.flush().unwrap();
        Ok(())
    }

    pub fn ok(mut self) -> Result<FolderManagerProtocol> {
        self.protocol
            .stream
            .write_all(MESSAGE_OK.as_bytes())
            .unwrap();
        Ok(self.protocol)
    }

    pub fn error(self, message: &str) -> Result<FolderManagerProtocol> {
        self.protocol.error(message)
    }

    fn new(protocol: FolderManagerProtocol) -> Self {
        Self {
            protocol,
            folder: folder::Name::from_utf8(std::path::PathBuf::new()).unwrap(),
        }
    }
}

#[derive(Debug)]
pub enum Command<'a> {
    Quit,

    Inc(IncResponse, command::Folder),
    MakeDraft(MessageNumberResponse, command::Folder),

    // All the rest use EmptyResponse.
    No(EmptyResponse),
    Folder(EmptyResponse, command::Folder),
    MakeFolder(EmptyResponse, command::Folder),
    MarkAdd(EmptyResponse, command::Mark<'a>),
    MarkDel(EmptyResponse, command::Mark<'a>),
    MarkReplace(EmptyResponse, command::Mark<'a>),
    Pick(EmptyResponse, command::Pick<'a>),
    RefileFile(EmptyResponse, command::RefileFile),
    RefileMove(EmptyResponse, command::RefileMove<'a>),
    Rmf(EmptyResponse, command::Folder),
    Rmm(EmptyResponse, command::Rmm<'a>),
    UpdateDraft(EmptyResponse, command::UpdateDraft),
}

pub fn close_with_error(mut stream: UnixStream, message: &str) -> std::io::Result<()> {
    stream.write_all(&write::write(&Message::from(
        &[(KEY_STATUS, STATUS_NOTOK), (KEY_ERROR, message)][..],
    )))?;
    stream.flush()?;
    FolderManagerProtocol { stream }.close()
}

const MESSAGE_OK: &str = "len:17\nstatus:OK\n";

const KEY_ERROR: &str = "error";
const KEY_FOLDER: &str = "folder";
const KEY_MSG: &str = "msg";
const KEY_STATUS: &str = "status";
const KEY_UNSEEN: &str = "unseen";

const STATUS_NOTOK: &str = "NOTOK";
const STATUS_OK: &str = "OK";
const STATUS_INC_FOLDER: &str = "INC_FOLDER";
