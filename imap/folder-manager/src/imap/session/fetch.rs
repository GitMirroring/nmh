//! message fetching routines
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use log::trace;

use nmh::Error;
use nmhimaptypes::Uid;

use crate::imap;
use imap::mailbox;
use imap::protocol::{read_response, Fetch, LineReader, ReadResult, Response, ServerData, Status};

/// This is the center of the message fetching system.  Use it to consume FETCH respones, receiving
/// message payloads with [MessageReader], like so:
///
/// ```
/// let session: mailbox::Session;
/// let mut f: FetchResult = session.fetch(...);
/// let session: mailbox::Session = loop {
///     match f {
///         Done(session) => break session,
///         Message(uid, seen, mut reader) => {
///             let writer = open(uid);
///             f = loop {
///                 match reader.read(...) {
///                     Done(f) => break f,
///                     Reading(bytes, next_reader) => {
///                         writer.write_all(bytes);
///                         reader = next_reader;
///                     }
///                 }
///             }
///         }
///     }
/// }
/// ```
pub enum FetchResult<'a> {
    Message(Uid, bool, MessageReader<'a>),
    Done(mailbox::Session),
}

/// See [FetchResult] for overview.
pub struct MessageReader<'a> {
    session: FetchSession<'a>,
    bytes_remaining: usize,
    line_reader: LineReader,
}

impl<'a> MessageReader<'a> {
    /// Return [MessageResult::Reading] when message bytes have been received from the server,
    /// [MessageResult::Done] with the [FetchResult] for the next message, if any remain.
    pub fn read(mut self, buf: &mut [u8]) -> Result<MessageResult<'a>, Error> {
        Ok(if self.bytes_remaining == 0 {
            MessageResult::Done(self.session.finish_untagged_response(self.line_reader)?)
        } else {
            let bytes_to_read = std::cmp::min(buf.len(), self.bytes_remaining);
            let bytes_read = self
                .session
                .session
                .netsec
                .read(&mut buf[..bytes_to_read])?;
            self.bytes_remaining -= bytes_read;
            MessageResult::Reading(bytes_read, self)
        })
    }
}

pub enum MessageResult<'a> {
    Reading(usize, MessageReader<'a>),
    Done(FetchResult<'a>),
}

/// Internal state of [FetchResult].
pub(super) struct FetchSession<'a> {
    session: imap::Session,
    highest_uid: u32,
    uids_iter: &'a mut dyn std::iter::Iterator<Item = &'a u32>,
    max_fetch_messages_in_flight: usize,
    requests_in_flight: usize,
}

impl<'a> FetchSession<'a> {
    pub fn start(
        session: imap::Session,
        highest_uid: u32,
        uids_iter: &'a mut dyn std::iter::Iterator<Item = &'a u32>,
        max_fetch_messages_in_flight: std::num::NonZeroUsize,
    ) -> Result<FetchResult<'a>, Error> {
        let max_fetch_messages_in_flight: usize = max_fetch_messages_in_flight.into();
        let mut fetch = Self {
            session,
            highest_uid,
            uids_iter,
            max_fetch_messages_in_flight,
            requests_in_flight: 0,
        };
        trace!("fetch start");
        for _ in 0..max_fetch_messages_in_flight {
            if let Some(uid) = fetch.uids_iter.next() {
                fetch.fetch_body(*uid)?;
            } else {
                break;
            }
        }
        fetch.session.flush()?;
        fetch.next()
    }

    fn next(mut self) -> Result<FetchResult<'a>, Error> {
        trace!("requests_in_flight={}", self.requests_in_flight);
        while self.requests_in_flight > 0 {
            let mut result: ReadResult = read_response(self.session.read_line()?)?;
            let response: Response = loop {
                match result {
                    ReadResult::Response(r) => break r,
                    ReadResult::CommandContinuationRequest => {
                        return Err(Error::new("unexpected continue-req"))
                    }
                    ReadResult::FetchBytes(fetch_parts, bytes_to_read, line_reader) => {
                        return self.receive_body(fetch_parts, bytes_to_read, line_reader);
                    }
                    ReadResult::NeedBytes(n, reader) => {
                        result = self.session.feed_bytes(n, reader)?
                    }
                    ReadResult::NeedLine(reader) => {
                        result = reader.read_line(self.session.read_line()?)?
                    }
                }
            };
            match response {
                Response::TaggedStatus(_, Status::No(code, message)) => {
                    todo!("NO {:?} {}", code, message)
                }
                Response::TaggedStatus(_, Status::Bad(code, message)) => {
                    todo!("BAD {:?} {}", code, message)
                }
                Response::TaggedStatus(_, Status::Ok(_)) => {
                    trace!("FETCH OK requests_in_flight={}", self.requests_in_flight);
                    self.handle_tagged_response()?
                }
                ignored => {
                    trace!("ignoring {:?}", ignored);
                }
            }
        }
        Ok(FetchResult::Done(mailbox::Session::new(
            self.highest_uid,
            self.session,
        )))
    }

    fn receive_body(
        self,
        fetch_parts: Vec<Fetch>,
        bytes_remaining: usize,
        line_reader: LineReader,
    ) -> Result<FetchResult<'a>, Error> {
        trace!(
            "receive body fetch_parts={:?} bytes_to_read={} line_reader={:?}",
            fetch_parts,
            bytes_remaining,
            line_reader
        );
        let mut opt_uid: Option<Uid> = None;
        let mut opt_seen: Option<bool> = None;
        for fetch_part in fetch_parts {
            match fetch_part {
                Fetch::Uid(uid) => {
                    if opt_uid.is_some() {
                        todo!("UID twice!")
                    }
                    opt_uid = Some(uid)
                }
                Fetch::Flags(seen) => {
                    if opt_seen.is_some() {
                        todo!("FLAGS twice!")
                    }
                    opt_seen = Some(seen)
                }
            }
        }
        let uid = match opt_uid {
            None => todo!("assume UID comes before BODY"),
            Some(uid) => uid,
        };
        let seen = match opt_seen {
            None => todo!("assume FLAGS comes before BODY"),
            Some(seen) => seen,
        };
        Ok(FetchResult::Message(
            uid,
            seen,
            MessageReader {
                session: self,
                bytes_remaining,
                line_reader,
            },
        ))
    }

    /// Finish reading the untagged "* FETCH" response; we're just ignoring anything else that comes in here.
    fn finish_untagged_response(
        mut self,
        line_reader: LineReader,
    ) -> Result<FetchResult<'a>, Error> {
        let response: Response = {
            let mut result: ReadResult = line_reader.read_line(self.session.read_line()?)?;
            loop {
                match result {
                    ReadResult::CommandContinuationRequest => {
                        return Err(Error::new("unexpected continue-req"))
                    }
                    ReadResult::FetchBytes(_, _, _) => {
                        return Err(Error::new("unexpected second FETCH BODY[] response"))
                    }
                    ReadResult::NeedBytes(n, reader) => {
                        result = self.session.feed_bytes(n, reader)?;
                    }
                    ReadResult::NeedLine(reader) => {
                        result = reader.read_line(self.session.read_line()?)?;
                    }
                    ReadResult::Response(r) => break r,
                }
            }
        };
        match response {
            Response::ServerData(ServerData::Fetch(fetch_parts)) => {
                if !fetch_parts.is_empty() {
                    todo!("extra parts in untagged FETCH response {:?}", fetch_parts)
                }
            }
            response => todo!(
                "supposed to be seeing the end of the FETCH response here not {:?}",
                response
            ),
        }
        self.next()
    }

    fn handle_tagged_response(&mut self) -> Result<(), Error> {
        self.requests_in_flight -= 1;
        if let Some(uid) = self.uids_iter.next() {
            self.fetch_body(*uid)?;
            if self.requests_in_flight > self.max_fetch_messages_in_flight / 2 {
                self.session.flush()?;
            }
        } else {
            self.session.flush()?;
        }
        Ok(())
    }

    fn fetch_body(&mut self, uid: u32) -> Result<(), Error> {
        assert_ne!(0, uid, "refusing to FETCH zero UID");
        self.requests_in_flight += 1;
        trace!(
            "FETCH BODY uid={} requests_in_flight={}",
            uid,
            self.requests_in_flight
        );
        self.session.write(&format!(
            "f{} UID FETCH {} (UID FLAGS BODY.PEEK[])\r\n",
            uid, uid
        ))
    }
}
