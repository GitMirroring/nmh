//! See [crate::imap] for overview.
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use log::trace;

use nmh::Netsec;
use nmhimaptypes::{Uid, UidValidity};

use crate::imap;
use imap::protocol::{
    read_response, ByteReader, Capabilities, ReadResult, Response, ResponseCode, ServerData, Status,
};
use imap::{Capability, Flag, Mailbox};

mod fetch;
pub mod mailbox;

pub use fetch::{FetchResult, MessageReader, MessageResult};

pub type Error = crate::error::RecoverableError<Session, nmh::Error>;

/// Manages the "authenticated" state of an IMAP session.
/// See [crate::imap] for overview.
/// Some errors are recoverable; for other errors, this sends a "BYE" command to the server and
/// closes the connection without reading a response.
/// To close the connection, simply [Drop] this.
pub struct Session {
    netsec: Netsec,
    buf: Vec<u8>,
    capabilities: Capabilities,
}

impl Session {
    /// Exists for [crate::imap::auth::login]; use that.
    pub fn new(netsec: Netsec, capabilities: Capabilities) -> Result<Self, nmh::Error> {
        if !capabilities.has(Capability::UIDPlus) {
            Err(nmh::Error::new(
                "server doesn't offer required capability UIDPLUS",
            ))
        } else {
            Ok(Self {
                netsec,
                buf: vec![0; 8192],
                capabilities,
            })
        }
    }

    pub fn has_capability(&self, capability: Capability) -> bool {
        self.capabilities.has(capability)
    }

    /// Delete the named `mailbox`.
    pub fn delete(mut self, mailbox: &imap::mailbox::Name) -> Result<Self, Error> {
        // TODO derive tag from request-in-flight counter?  We don't need these tags, and it wasn't
        //  clear to my eyes whether it's actually legal to reuse a tag like this.  So far I've
        //  gotten away with it, but best not to make assumptions.
        self.write_and_flush(&format!("1 DELETE {}\r\n", mailbox.as_str()))?;
        loop {
            match self.read_response()? {
                Response::TaggedStatus(_, Status::Ok(_)) => {
                    break;
                }
                Response::TaggedStatus(_, status) => todo!("non-OK status {:?}", status),
                ignored => {
                    trace!("ignoring {:?}", ignored);
                }
            }
        }
        Ok(self)
    }

    /// Append a new message to the named `mailbox`, with specified `contents` and `flags`.
    /// Return the message's UID and the mailbox's UIDVALIDITY, which may have changed.
    pub fn append(
        mut self,
        mailbox: &imap::mailbox::Name,
        flags: &[Flag],
        contents: &str,
    ) -> Result<((UidValidity, Uid), Self), Error> {
        let flags_str = if flags.is_empty() {
            String::new()
        } else {
            format!(" ({})", to_string_join(flags, " "))
        };
        self.write_and_flush(&format!(
            "1 APPEND {}{} {{{}}}\r\n",
            mailbox,
            flags_str,
            contents.len()
        ))?;
        match read_response(self.read_line()?)? {
            ReadResult::CommandContinuationRequest => {}
            // It's not clear from RFC3501, but I don't think anything else can come before the continuation request.
            other => todo!("expecting continue-req not {:?}", other),
        }
        self.write(contents)?;
        self.write_and_flush("\r\n")?;
        loop {
            match self.read_response()? {
                // TODO Bail out if UIDVALIDITY changed; tell user to fix with inc.
                Response::TaggedStatus(
                    _,
                    Status::Ok(ResponseCode::AppendUid(uidvalidity, uid)),
                ) => {
                    break Ok(((uidvalidity, uid), self));
                }
                Response::TaggedStatus(_, Status::Ok(_)) => {
                    todo!("APPENDUID response too small");
                }
                ignored => {
                    trace!("ignoring {:?}", ignored);
                }
            }
        }
    }

    /// Create the named `mailbox`.
    pub fn create(mut self, mailbox: &str) -> Result<Self, Error> {
        self.write_and_flush(&format!("1 CREATE \"{}\"\r\n", mailbox))?;
        let status: Status = loop {
            match self.read_response()? {
                Response::TaggedStatus(_tag, status) => break status,
                ignored => {
                    trace!("ignoring {:?}", ignored);
                }
            }
        };
        match status {
            Status::No(_, message) => Err(Error::recoverable(nmh::Error::new(message), self)),
            // TODO does BAD always mean our bug or can it be user error?
            Status::Bad(code, message) => todo!("BAD {:?} {}", code, message),
            Status::Ok(_) => Ok(self),
        }
    }

    /// Select the named `mailbox`, entering the Selected state.  See [crate::imap] for overview.
    pub fn select(mut self, mailbox: &imap::mailbox::Name) -> Result<mailbox::Selected, Error> {
        self.write_and_flush(&format!("1 SELECT {}\r\n", quote(mailbox.as_str())))?;
        let mut message_count = 0;
        let mut uid_next: Option<Uid> = None;
        let mut uid_validity: Option<UidValidity> = None;
        loop {
            match self.read_response()? {
                Response::TaggedStatus(_, Status::No(_, message)) => {
                    return Err(Error::recoverable(nmh::Error::new(message), self));
                }
                Response::ServerData(ServerData::Exists(value)) => {
                    message_count = value;
                }
                Response::UntaggedStatus(Status::Ok(ResponseCode::UidNext(value))) => {
                    uid_next = Some(value);
                }
                Response::UntaggedStatus(Status::Ok(ResponseCode::UidValidity(value))) => {
                    uid_validity = Some(value);
                }
                Response::TaggedStatus(_, Status::Ok(_)) => {
                    let uid_next = uid_next.ok_or_else(|| {
                        Error::unrecoverable(nmh::Error::new(
                            "expected UIDNEXT missing from response",
                        ))
                    })?;
                    let uid_validity = uid_validity.ok_or_else(|| {
                        Error::unrecoverable(nmh::Error::new(
                            "expected UIDVALIDITY missing from response",
                        ))
                    })?;
                    return Ok(mailbox::Selected {
                        message_count,
                        uid_next,
                        uid_validity,
                        mailbox_session: mailbox::Session::new(
                            {
                                let session_uidnext: u32 = uid_next.into();
                                session_uidnext - 1
                            },
                            self,
                        ),
                    });
                }
                ignored => {
                    trace!("ignoring {:?}", ignored);
                }
            }
        }
    }

    /// Return the list of mailboxes under `mailbox_root`, which may be empty.
    /// Returned in server order, which may or may not be sorted.
    pub fn list(mut self, mailbox_root: &str) -> Result<(Vec<Mailbox>, Self), Error> {
        self.write_and_flush(&format!("1 LIST \"\" {}*\r\n", mailbox_root))?;
        let mut mailboxes = Vec::<Mailbox>::new();
        loop {
            match self.read_response()? {
                Response::TaggedStatus(_, Status::No(code, message)) => {
                    log::error!("NO {:?} {}", code, message);
                    return Err(Error::recoverable(
                        // TODO pretty this up; can `code` be interpreted?
                        nmh::Error::new(format!("NO response from LIST:  {:?} {}", code, message)),
                        self,
                    ));
                }
                Response::TaggedStatus(_, Status::Bad(code, message)) => {
                    // TODO does BAD always mean our bug or can it be user error?
                    return Err(Error::unrecoverable(nmh::Error::new(format!(
                        "BAD response from LIST:  {:?} {}",
                        code, message
                    ))));
                }
                Response::TaggedStatus(_, Status::Ok(_)) => {
                    break;
                }
                Response::ServerData(ServerData::List(mailbox_name, flags)) => {
                    mailboxes.push(Mailbox {
                        name: imap::mailbox::Name::from(mailbox_name),
                        selectable: !flags.contains("\\noselect"),
                    });
                }
                ignored => {
                    trace!("ignoring {:?}", ignored);
                }
            }
        }
        Ok((mailboxes, self))
    }

    fn close(mut self) -> Result<Self, nmh::Error> {
        self.write_and_flush("close CLOSE\r\n")?;
        loop {
            match self.read_response()? {
                Response::TaggedStatus(_, Status::Ok(_)) => {
                    break;
                }
                Response::TaggedStatus(_, status) => {
                    todo!("only handling OK from CLOSE not {:?}", status)
                }
                ignored => {
                    trace!("ignoring {:?}", ignored);
                }
            }
        }
        Ok(self)
    }

    fn feed_bytes(&mut self, n: usize, reader: ByteReader) -> Result<ReadResult, nmh::Error> {
        if n > self.buf.len() {
            // We have 8K buffer and this is used not for reading messages (which may be large) but for
            // reading other literals such as mailbox names (which should be small).  If there's some
            // reason to support reading >8K here, imap::protocol::ByteReader can be made to loop.
            todo!("cowardly refusing to read {} bytes", n);
        }
        let mut bytes_read = 0;
        while bytes_read < n {
            bytes_read += self
                .netsec
                .read(&mut self.buf[bytes_read..n - bytes_read])?;
        }
        reader.read_bytes(&self.buf[..n])
    }

    fn read_response(&mut self) -> Result<Response, nmh::Error> {
        let mut result: ReadResult = read_response(self.read_line()?)?;
        loop {
            match result {
                ReadResult::CommandContinuationRequest => {
                    return Err(nmh::Error::new("unexpected continue-req"))
                }
                ReadResult::FetchBytes(_, _, _) => {
                    return Err(nmh::Error::new("unexpected FETCH BODY[] response"))
                }
                ReadResult::NeedBytes(n, reader) => result = self.feed_bytes(n, reader)?,
                ReadResult::NeedLine(reader) => result = reader.read_line(self.read_line()?)?,
                ReadResult::Response(response) => return Ok(response),
            }
        }
    }

    fn read_line(&mut self) -> Result<&mut str, nmh::Error> {
        self.netsec.read_line()
    }

    fn flush(&mut self) -> Result<(), nmh::Error> {
        self.netsec.flush()
    }

    fn write_and_flush(&mut self, s: &str) -> Result<(), nmh::Error> {
        self.write(s)?;
        self.flush()
    }

    fn write(&mut self, s: &str) -> Result<(), nmh::Error> {
        self.netsec.write(s.as_bytes())
    }
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").finish()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.netsec
            .write("logout LOGOUT\r\n".as_bytes())
            .unwrap_or(());
        self.flush().unwrap_or(());
    }
}

fn quote(s: &str) -> String {
    let mut result = String::new();
    result.push('"');
    for (_, c) in s.char_indices() {
        if c == '"' {
            result += "\\\"";
        } else {
            result.push(c);
        }
    }
    result.push('"');
    result
}

impl From<nmh::Error> for Error {
    fn from(e: nmh::Error) -> Self {
        Self::unrecoverable(e)
    }
}

// TODO odd home for this
fn to_string_join<T: ToString>(values: &[T], s: &str) -> String {
    values
        .iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join(s)
}

#[cfg(test)]
mod tests;
