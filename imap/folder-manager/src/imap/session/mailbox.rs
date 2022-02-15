//! routines for mailbox session
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use log::trace;

use nmhimaptypes::{uid, Uid, UidValidity};

use crate::error::RecoverMapper;
use crate::imap;
use imap::protocol::{Response, ResponseCode, ServerData, Status};
use imap::{mailbox, Capability, Flag, Mailbox};

pub type Error = crate::error::RecoverableError<Session, nmh::Error>;

/// Returned by [imap::Session::select].
#[derive(Debug)]
pub struct Selected {
    /// Number of messages in the mailbox at SELECT time; may be zero.
    pub message_count: u32,
    /// Projected UID of next message to be appended to the mailbox.
    pub uid_next: Uid,
    /// UIDVALIDITY of mailbox at SELECT time.
    pub uid_validity: UidValidity,
    pub mailbox_session: Session,
}

/// See [imap::Session::select].
// TODO  Commands from imap::Session should be supported here too:
//  6.4.    Client Commands - Selected State
//    In addition to the universal commands:
//    - CAPABILITY
//    - NOOP
//    - LOGOUT
//    and the authenticated state commands:
//    - CREATE
//    - DELETE
//    - RENAME
//    - LIST
//    - APPEND
//  the following commands are valid in the selected state:
//    - CLOSE
//    - EXPUNGE
//    - SEARCH
//    - FETCH
//    - STORE
//    - COPY
#[derive(Debug)]
pub struct Session {
    highest_uid: u32,
    session: imap::Session,
}

impl Session {
    /// Same as [imap::Session::list].
    pub fn list(self, mailbox_root: &str) -> Result<(Vec<Mailbox>, Self)> {
        Ok({
            let (session, mut rm) = self.recover_mapper();
            let (mailboxes, session) = session.list(mailbox_root).map_err(|e| rm.map(e))?;
            (
                mailboxes,
                Self {
                    highest_uid: rm.ok(),
                    session,
                },
            )
        })
    }

    pub fn has_capability(&self, capability: Capability) -> bool {
        self.session.has_capability(capability)
    }

    /// Return the set of all UIDs in the mailbox.
    pub fn search_all(self) -> Result<(uid::Set, Self)> {
        search(self, "ALL")
    }

    /// Return set of UIDs of messages lacking [Flag::Seen].
    pub fn search_unseen(self) -> Result<(uid::Set, Self)> {
        search(self, "NOT SEEN")
    }

    /// Close this session and open one for the named `mailbox`.
    pub fn select(self, mailbox: &mailbox::Name) -> Result<Selected> {
        let (session, mut rm) = self.recover_mapper();
        session.select(mailbox).map_err(|e| rm.map(e))
    }

    /// Close this session, returning to the authenticated state.
    pub fn close(self) -> Result<imap::Session> {
        // TODO Can we test this failing?  RFC 3501 says CLOSE may return BAD but it isn't clear why.
        Ok(self.session.close()?)
    }

    // => UID COPY 2:4 dest
    // <= 1 OK [COPYUID 1613513882 3 2] UID COPY completed
    /// Copy the message in this mailbox identified by `uid` to the mailbox named `dst_mailbox`.
    /// Return the new message's UID and the destination mailbox's UIDVALIDITY, which may have changed.
    pub fn copy_message(
        mut self,
        uid: Uid,
        dst_mailbox: &mailbox::Name,
    ) -> Result<((UidValidity, Uid), Self)> {
        self.session
            .write_and_flush(&format!("1 UID COPY {} {}\r\n", uid, dst_mailbox))?;
        loop {
            match self.session.read_response()? {
                // TODO Bail out (unrecoverable) if UIDVALIDITY changed; tell user to fix with inc.
                Response::TaggedStatus(_, Status::Ok(ResponseCode::CopyUid(uidvalidity, uid))) => {
                    break Ok(((uidvalidity, uid), self));
                }
                Response::TaggedStatus(_, Status::Ok(_)) => {
                    todo!("COPYUID response too small")
                }
                Response::TaggedStatus(_, _) => todo!("non-OK status"),
                ignored => {
                    trace!("ignoring {:?}", ignored);
                }
            }
        }
    }

    // => UID MOVE 2:4 dest
    // <= 1 OK [COPYUID 1613513882 3 2] UID COPY completed
    /// Move the message in this mailbox identified by `uid` to the mailbox named `dst_mailbox`.
    /// Return the new message's UID and the destination mailbox's UIDVALIDITY, which may have changed.
    pub fn move_message(
        mut self,
        uid: Uid,
        dst_mailbox: &mailbox::Name,
    ) -> Result<((UidValidity, Uid), Self)> {
        assert!(
            self.session.has_capability(Capability::Move),
            "you need to check for MOVE capability"
        );
        self.session
            .write_and_flush(&format!("1 UID MOVE {} {}\r\n", uid, dst_mailbox))?;
        let (mut copy_uid, mut dst_uidvalidity) = (None, None);
        loop {
            match self.session.read_response()? {
                // TODO Bail out (unrecoverable) if UIDVALIDITY changed; tell user to fix with inc.
                Response::UntaggedStatus(Status::Ok(ResponseCode::CopyUid(uidvalidity, uid))) => {
                    // Cyrus and Dovecot put COPYUID here.
                    copy_uid = Some(uid);
                    dst_uidvalidity = Some(uidvalidity);
                }
                Response::TaggedStatus(_, Status::Ok(code)) => match (copy_uid, dst_uidvalidity) {
                    (Some(uid), Some(uidvalidity)) => break Ok(((uidvalidity, uid), self)),
                    _ => match code {
                        ResponseCode::CopyUid(uidvalidity, uid) => {
                            // Gmail puts COPYUID here.
                            break Ok(((uidvalidity, uid), self));
                        }
                        _ => todo!("where's COPYUID response?"),
                    },
                },
                Response::TaggedStatus(_, _) => todo!("non-OK status"),
                ignored => trace!("ignoring {:?}", ignored),
            }
        }
    }

    // TODO `uids` should be &[Uid] or &uid::Set
    // TODO returning silly unit to ease usage of error recovery macros; make them smarter
    /// Add `flags` on messages listed in `uids`.  May not be persisted until
    /// this session is closed by [Session::close] or [Session::select].
    pub fn add_flags(mut self, uids: &str, flags: &[Flag]) -> Result<((), Self)> {
        self.session.write_and_flush(&format!(
            "1 UID STORE {} +FLAGS.SILENT ({})\r\n",
            uids,
            super::to_string_join(flags, " ")
        ))?;
        loop {
            match self.session.read_response()? {
                Response::TaggedStatus(_, Status::Ok(_)) => break Ok(((), self)),
                Response::TaggedStatus(_, _) => todo!("non-OK status"),
                ignored => {
                    trace!("ignoring {:?}", ignored);
                }
            }
        }
    }

    // TODO `uids` should be &[Uid] or &uid::Set
    // TODO returning silly unit to ease usage of error recovery macros; make them smarter
    /// Delete `flags` on messages listed in `uids`.  May not be persisted
    /// until this session is closed by [Session::close] or [Session::select].
    pub fn del_flags(mut self, uids: &str, flags: &[Flag]) -> Result<((), Self)> {
        self.session.write_and_flush(&format!(
            "1 UID STORE {} -FLAGS.SILENT ({})\r\n",
            uids,
            super::to_string_join(flags, " ")
        ))?;
        loop {
            match self.session.read_response()? {
                Response::TaggedStatus(_, Status::Ok(_)) => break Ok(((), self)),
                Response::TaggedStatus(_, _) => todo!("non-OK status"),
                ignored => {
                    trace!("ignoring {:?}", ignored);
                }
            }
        }
    }

    // TODO currently unrecoverable because we might have an error with further response coming down
    // that would need processing and it's easier just to abandon that connection.  If we really cared,
    // we could recover in the case where no further requests are in flight but is it worth the complexity...
    /// Send up to `max_fetch_messages_in_flight` message FETCH requests, and keep that many FETCH
    /// requests in flight at a time, as long as `uids_iter` does not run out.
    /// See [imap::FetchResult] for information on fetching messages.
    pub fn fetch<'a>(
        self,
        max_fetch_messages_in_flight: std::num::NonZeroUsize,
        uids_iter: &'a mut dyn std::iter::Iterator<Item = &'a u32>,
    ) -> std::result::Result<imap::FetchResult<'a>, nmh::Error> {
        super::fetch::FetchSession::start(
            self.session,
            self.highest_uid,
            uids_iter,
            max_fetch_messages_in_flight,
        )
    }

    pub(super) fn new(highest_uid: u32, session: imap::Session) -> Self {
        Self {
            highest_uid,
            session,
        }
    }

    fn recover_mapper<'a>(self) -> (imap::Session, RecoverMapper<'a, imap::Session, Self, u32>) {
        (
            self.session,
            RecoverMapper::new(
                &|session, highest_uid| Self {
                    highest_uid,
                    session,
                },
                self.highest_uid,
            ),
        )
    }
}

type Result<T> = std::result::Result<T, Error>;

fn search(mut mailbox_session: Session, search: &str) -> Result<(uid::Set, Session)> {
    mailbox_session
        .session
        .write_and_flush(&format!(
            "1 UID SEARCH{} {}\r\n",
            if mailbox_session.session.has_capability(Capability::ESearch) {
                " RETURN ()"
            } else {
                ""
            },
            search
        ))
        .map_err(Error::unrecoverable)?;
    let mut result = uid::Set::new();
    let status: Status = {
        // https://www.imapwiki.org/ClientImplementation/Search says we need to handle
        // the SEARCH results being split across multiple untagged responses.
        loop {
            match mailbox_session
                .session
                .read_response()
                .map_err(Error::unrecoverable)?
            {
                Response::ServerData(ServerData::ESearch(uids)) => {
                    result.append(uids);
                }
                Response::ServerData(ServerData::Search(uids)) => {
                    result.append(uids);
                }
                // <= $tag OK UID SEARCH completed
                Response::TaggedStatus(_, status) => break status,
                ignored => {
                    log::trace!("ignoring {:?}", ignored);
                }
            }
        }
    };

    match status {
        Status::No(code, message) => {
            // TODO pretty this up; can `code` be interpreted?
            Err(Error::recoverable(
                nmh::Error::new(format!("{:?} {}", code, message)),
                mailbox_session,
            ))
        }
        Status::Bad(code, message) => {
            // TODO does BAD always mean our bug or can it be user error?
            Err(Error::unrecoverable(nmh::Error::new(format!(
                "{:?} {}",
                code, message
            ))))
        }
        Status::Ok(_) => Ok((result, mailbox_session)),
    }
}

impl From<nmh::Error> for Error {
    fn from(e: nmh::Error) -> Self {
        Self::unrecoverable(e)
    }
}
