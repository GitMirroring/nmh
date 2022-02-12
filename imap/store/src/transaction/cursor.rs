//! folder database transaction cursors
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use nmh::message;
use nmhimaptypes::Uid;

use crate::{bytes_to_msgnum, bytes_to_uid, lmdb, msgnum_to_bytes, Result};

pub trait MaybeUid: Copy + std::fmt::Debug {}
impl<T: Copy + std::fmt::Debug> MaybeUid for T {}

#[derive(Clone, Copy, Debug)]
pub struct MessageNumberAnd<T: MaybeUid> {
    pub number: message::Number,
    pub and: T,
    _private: (),
}

/// Cursor over [message::Number] and something else (unit or [Uid]).  Use to write generic
/// functions which may operate on [crate::FolderStore] or [crate::MessageNumberView].
pub trait MessageCursor<T: MaybeUid> {
    /// Return the lowest message number in the database greater than or equal to msgnum if any, or
    /// [None] if no more remain.
    /// Set the position for subsequent next/prev calls.
    fn get(&mut self, msgnum: message::Number) -> Result<Option<MessageNumberAnd<T>>>;

    /// Return the highest message number in the database, or [None] if no more remain.
    /// Set the position for subsequent prev calls (calling next after this would just get [None]).
    fn highest(&mut self) -> Result<Option<MessageNumberAnd<T>>>;

    // TODO Is this really carrying its own weight?  Why not just use our Iterator::next?
    /// Return the next lowest message number greater than that returned by the previous next or get
    /// call, or [None] if no more remain.
    fn next(&mut self) -> Result<Option<MessageNumberAnd<T>>>;

    // TODO If we get rid of next in favor of Iterator::next, rephrase this to return Option<Result<_>> for symmetry.
    fn prev(&mut self) -> Result<Option<MessageNumberAnd<T>>>;
}

/// This [MessageCursor] provides access to message numbers and their corresponding UIDs.  This can
/// be used as an [Iterator], even after calling [MessageCursor::get].
pub struct MessageNumber2UidCursor<'a>(lmdb::Cursor<'a>);

impl<'a> MessageNumber2UidCursor<'a> {
    pub fn new(cursor: lmdb::Cursor<'a>) -> Self {
        Self(cursor)
    }
}

type Num2Uid = MessageNumberAnd<Uid>;
impl MessageCursor<Uid> for MessageNumber2UidCursor<'_> {
    fn get(&mut self, msgnum: message::Number) -> Result<Option<Num2Uid>> {
        process_msg2uid(self.0.first_ge(
            &mut msgnum_to_bytes(msgnum),
            bytes_to_msgnum,
            bytes_to_uid,
        ))
    }

    fn highest(&mut self) -> Result<Option<Num2Uid>> {
        process_msg2uid(self.0.last(bytes_to_msgnum, bytes_to_uid))
    }

    fn next(&mut self) -> Result<Option<Num2Uid>> {
        process_msg2uid(self.0.next(bytes_to_msgnum, bytes_to_uid))
    }

    fn prev(&mut self) -> Result<Option<Num2Uid>> {
        process_msg2uid(self.0.prev(bytes_to_msgnum, bytes_to_uid))
    }
}

impl Iterator for MessageNumber2UidCursor<'_> {
    type Item = Result<MessageNumberAnd<Uid>>;
    fn next(&mut self) -> Option<Self::Item> {
        to_iter(process_msg2uid(self.0.next(bytes_to_msgnum, bytes_to_uid)))
    }
}

/// Provides access to UIDs and their corresponding message numbers.  Its purpose is to be an [Iterator].
pub struct Uid2MessageNumberCursor<'a>(lmdb::Cursor<'a>);

impl<'a> Uid2MessageNumberCursor<'a> {
    pub fn new(cursor: lmdb::Cursor<'a>) -> Self {
        Self(cursor)
    }
}

impl Iterator for Uid2MessageNumberCursor<'_> {
    type Item = Result<(Uid, message::Number)>;
    fn next(&mut self) -> Option<Self::Item> {
        to_iter(self.0.next(bytes_to_uid, bytes_to_msgnum))
    }
}

/// This [MessageCursor] only provides access to message numbers.  This can be used as an
/// [Iterator], even after calling [MessageCursor::get].
pub struct MessageNumberCursor<'a>(lmdb::Cursor<'a>);

impl<'a> MessageNumberCursor<'a> {
    pub fn new(cursor: lmdb::Cursor<'a>) -> Self {
        Self(cursor)
    }
}

type OnlyNumber = MessageNumberAnd<()>;
impl MessageCursor<()> for MessageNumberCursor<'_> {
    fn get(&mut self, msgnum: message::Number) -> Result<Option<OnlyNumber>> {
        process_msgnum(
            self.0
                .first_ge(&mut msgnum_to_bytes(msgnum), bytes_to_msgnum, |_| ()),
        )
    }

    fn highest(&mut self) -> Result<Option<OnlyNumber>> {
        process_msgnum(self.0.last(bytes_to_msgnum, |_| ()))
    }

    fn next(&mut self) -> Result<Option<OnlyNumber>> {
        process_msgnum(self.0.next(bytes_to_msgnum, |_| ()))
    }

    fn prev(&mut self) -> Result<Option<OnlyNumber>> {
        process_msgnum(self.0.prev(bytes_to_msgnum, |_| ()))
    }
}

fn process_msg2uid(result: Result<Option<(message::Number, Uid)>>) -> Result<Option<Num2Uid>> {
    Ok(result?.map(|(number, and)| MessageNumberAnd {
        number,
        and,
        _private: (),
    }))
}

fn process_msgnum(result: Result<Option<(message::Number, ())>>) -> Result<Option<OnlyNumber>> {
    Ok(result?.map(|(number, and)| MessageNumberAnd {
        number,
        and,
        _private: (),
    }))
}

fn to_iter<T>(result: Result<Option<T>>) -> Option<Result<T>> {
    match result {
        Err(e) => Some(Err(e)),
        Ok(None) => None,
        Ok(Some(v)) => Some(Ok(v)),
    }
}
