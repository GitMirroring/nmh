//! folder database transaction routines
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::num::NonZeroI32;

use nmh::message;
use nmhimaptypes::Uid;

use crate::{
    bytes_to_i32, bytes_to_msgnum, bytes_to_uid, lmdb, msgnum_to_bytes, uid_to_bytes, Error,
    FolderStore, Result,
};

use super::FolderStoreWithoutEnv;

mod cursor;
pub use cursor::{
    MaybeUid, MessageCursor, MessageNumber2UidCursor, MessageNumberAnd, MessageNumberCursor,
    Uid2MessageNumberCursor,
};

pub struct MessageNumberTransaction {
    pub(super) txn: ReadOnlyTransaction,
    pub(super) msg2uid: lmdb::Dbi,
}

impl MessageNumberTransaction {
    pub fn cursor(&self) -> Result<MessageNumberCursor> {
        let txn = self.txn.txn.as_ref().expect("Txn has gone missing!");
        Ok(MessageNumberCursor::new(
            lmdb::Cursor::open(txn, self.msg2uid)
                .map_err(|e| Error::describe(e, format_args!("open cursor in msg2uid database")))?,
        ))
    }

    pub fn close(self) -> FolderStore {
        self.txn.close()
    }
}

/// Read operations available to perform on read or write transactions.
pub trait ReadTransaction {
    // TODO copy_message only wants highest msgnum; do we need a variant?
    /// Return the highest [Uid] and [message::Number] in the folder.  These probably do not correspond to each other.
    fn highest(&self) -> Result<Option<(Uid, message::Number)>>;

    fn lookup_message_number(&self, uid: Uid) -> Result<Option<message::Number>>;
    fn lookup_uid(&self, msgnum: message::Number) -> Result<Option<Uid>>;
    fn message_number_to_uid_cursor(&self) -> Result<MessageNumber2UidCursor>;
    fn uid_to_message_number_cursor(&self) -> Result<Uid2MessageNumberCursor>;
}

pub struct ReadOnlyTransaction {
    pub(super) txn: Option<lmdb::Txn>,
    pub(super) store: Option<FolderStoreWithoutEnv>,
}

impl ReadOnlyTransaction {
    pub fn close(mut self) -> FolderStore {
        (
            self.txn.take().expect("Txn has gone missing!").abort(),
            self.store.take().expect("FolderStore has gone missing!"),
        )
            .into()
    }

    fn store(&self) -> &FolderStoreWithoutEnv {
        self.store.as_ref().expect("FolderStore has gone missing!")
    }

    fn txn(&self) -> &lmdb::Txn {
        self.txn.as_ref().expect("Txn has gone missing!")
    }
}

impl ReadTransaction for ReadOnlyTransaction {
    fn highest(&self) -> Result<Option<(Uid, message::Number)>> {
        let path = &self.store().lmdb_path;
        highest(self.txn(), self.store().msg2uid, self.store().uid2msg, path)
    }

    fn lookup_message_number(&self, uid: Uid) -> Result<Option<message::Number>> {
        let path = &self.store().lmdb_path;
        lookup_message_number(self.txn(), self.store().uid2msg, path, uid)
    }

    fn lookup_uid(&self, msgnum: message::Number) -> Result<Option<Uid>> {
        let path = &self.store().lmdb_path;
        lookup_uid(self.txn(), self.store().msg2uid, path, msgnum)
    }

    fn message_number_to_uid_cursor(&self) -> Result<MessageNumber2UidCursor> {
        message_number_to_uid_cursor(self.txn(), self.store().msg2uid)
    }

    fn uid_to_message_number_cursor(&self) -> Result<Uid2MessageNumberCursor> {
        uid_to_message_number_cursor(self.txn(), self.store().uid2msg)
    }
}

pub struct WriteTransaction {
    pub(super) txn: lmdb::Txn,
    pub(super) store: FolderStoreWithoutEnv,
}

impl WriteTransaction {
    pub fn set_uid_msgnum(&mut self, uid: Uid, msgnum: message::Number) -> Result<()> {
        let mut uid_bytes: [u8; 4] = uid_to_bytes(uid);
        let mut msg_bytes: [u8; 4] = msgnum_to_bytes(msgnum);
        self.txn
            .insert(self.store.uid2msg, &mut uid_bytes, &mut msg_bytes)
            .map_err(|e| {
                Error::describe(
                    e,
                    format_args!("set {}={} in uid2msg database", uid, msgnum),
                )
            })?;
        self.txn
            .insert(self.store.msg2uid, &mut msg_bytes, &mut uid_bytes)
            .map_err(|e| Error::describe(e, format_args!("put in msg2uid database")))
    }

    pub fn store_message(&mut self, uid: Uid) -> Result<message::Number> {
        let one_past_highest_msgnum_in_folder = message::Number::from(
            NonZeroI32::new(1 + highest_msgnum_or_zero(&self.txn, self.store.msg2uid)?)
                .expect("1 + anything to be non-zero"),
        );

        self.set_uid_msgnum(uid, one_past_highest_msgnum_in_folder)?;

        Ok(one_past_highest_msgnum_in_folder)
    }

    /// Lookup old UID of `msgnum` and delete it, storing a new relation between `new_uid` and `msgnum`.
    /// Return old UID.
    pub fn replace_uid_msgnum(&mut self, new_uid: Uid, msgnum: message::Number) -> Result<Uid> {
        // Lookup old UID.
        let mut msg_bytes: [u8; 4] = msgnum_to_bytes(msgnum);
        let mut old_uid_bytes: Vec<u8> = self
            .txn
            .get(self.store.msg2uid, &mut msg_bytes, |v| v.to_owned())
            .map_err(|e| Error::describe(e, format_args!("{}", &self.store.lmdb_path.display())))?
            .ok_or_else(|| {
                Error::new(format!("canot replace unknown message number {}", msgnum))
            })?;
        let old_uid: Uid = bytes_to_uid(&old_uid_bytes);

        // Delete old UID / msgnum.
        self.del(self.store.uid2msg, &mut old_uid_bytes)?;
        self.del(self.store.msg2uid, &mut msg_bytes)?;

        // Put new UID / msgnum.
        self.set_uid_msgnum(new_uid, msgnum)?;

        Ok(old_uid)
    }

    // TODO dedup with delete below and FolderStore::delete_message
    /// Returns [nmh::Error] when message number or UID are not in the database.
    /// Caller is expected to have looked it up first.
    pub fn delete_message(&mut self, msgnum: message::Number, uid: Uid) -> Result<()> {
        let mut msg_bytes: [u8; 4] = msgnum_to_bytes(msgnum);
        let mut uid_bytes: [u8; 4] = uid_to_bytes(uid);
        let m2u = self.store.msg2uid;
        let u2m = self.store.uid2msg;
        self.del(m2u, &mut msg_bytes)
            .map_err(|e| Error::describe(e, format_args!("WriteTransaction::del")))?;
        self.del(u2m, &mut uid_bytes)
            .map_err(|e| Error::describe(e, format_args!("WriteTransaction::del")))?;
        Ok(())
    }

    // TODO dedup with delete_message above
    pub fn delete(&mut self, msg_uid: MessageNumberAnd<Uid>) -> Result<()> {
        self.del(self.store.uid2msg, &mut uid_to_bytes(msg_uid.and))
            .map_err(|e| Error::describe(e, format_args!("{}", &self.store.lmdb_path.display())))?;
        self.del(self.store.msg2uid, &mut msgnum_to_bytes(msg_uid.number))
            .map_err(|e| Error::describe(e, format_args!("{}", &self.store.lmdb_path.display())))?;
        let path: std::path::PathBuf = self.store.folder_path.join(msg_uid.number.to_string());
        if let Err(e) = std::fs::remove_file(&path) {
            match e.kind() {
                std::io::ErrorKind::NotFound => {}
                _ => {
                    return Err(Error::describe(
                        e,
                        format_args!("unlink({})", path.display()),
                    ))
                }
            }
        }
        Ok(())
    }

    pub fn commit(self) -> Result<FolderStore> {
        let path = &self.store.lmdb_path;
        let env = self
            .txn
            .commit()
            .map_err(|e| Error::describe(e, format_args!("commit {}", path.display())))?;
        Ok((env, self.store).into())
    }

    fn del(&mut self, dbi: lmdb::Dbi, key: &mut [u8]) -> Result<()> {
        self.txn
            .del(dbi, key)
            .map_err(|e| Error::describe(e, format_args!("{}", &self.store.lmdb_path.display())))
    }
}

impl ReadTransaction for WriteTransaction {
    fn highest(&self) -> Result<Option<(Uid, message::Number)>> {
        let path = &self.store.lmdb_path;
        highest(&self.txn, self.store.msg2uid, self.store.uid2msg, path)
    }

    fn lookup_message_number(&self, uid: Uid) -> Result<Option<message::Number>> {
        lookup_message_number(&self.txn, self.store.uid2msg, &self.store.lmdb_path, uid)
    }

    fn lookup_uid(&self, msgnum: message::Number) -> Result<Option<Uid>> {
        lookup_uid(&self.txn, self.store.msg2uid, &self.store.lmdb_path, msgnum)
    }

    fn message_number_to_uid_cursor(&self) -> Result<MessageNumber2UidCursor> {
        message_number_to_uid_cursor(&self.txn, self.store.msg2uid)
    }

    fn uid_to_message_number_cursor(&self) -> Result<Uid2MessageNumberCursor> {
        uid_to_message_number_cursor(&self.txn, self.store.uid2msg)
    }
}

fn highest_msgnum_or_zero(txn: &lmdb::Txn, msg2uid: lmdb::Dbi) -> Result<i32> {
    let mut msg2uid_cursor = lmdb::Cursor::open(txn, msg2uid)
        .map_err(|e| Error::describe(e, format_args!("open cursor in msg2uid database")))?;
    Ok(match msg2uid_cursor.last(bytes_to_i32, |_| ()) {
        Err(error) => {
            todo!("cursor.get returned Err {}", error)
        }
        Ok(None) => 0,
        Ok(Some((key, _))) => key,
    })
}

fn highest(
    txn: &lmdb::Txn,
    msg2uid: lmdb::Dbi,
    uid2msg: lmdb::Dbi,
    db_path: &std::path::Path,
) -> Result<Option<(Uid, message::Number)>> {
    let msgnum = match highest_msgnum_or_zero(txn, msg2uid)? {
        0 => return Ok(None),
        n => message::Number::from(
            NonZeroI32::new(n).ok_or_else(|| Error::new("illegal message number zero"))?,
        ),
    };
    // TODO basically the same as highest_msgnum_or_zero; factor out
    let uid: Uid = {
        let mut uid2msg_cursor = lmdb::Cursor::open(txn, uid2msg)
            .map_err(|e| Error::describe(e, format_args!("{}", db_path.display())))?;
        match uid2msg_cursor.last(bytes_to_uid, |_| ()) {
            Err(error) => {
                todo!("cursor.get returned Err {}", error)
            }
            Ok(None) => todo!("db corrupt:  found msgnum but not uid"),
            Ok(Some((key, _))) => key,
        }
    };
    Ok(Some((uid, msgnum)))
}

fn lookup_message_number(
    txn: &lmdb::Txn,
    db: lmdb::Dbi,
    db_path: &std::path::Path,
    uid: Uid,
) -> Result<Option<message::Number>> {
    txn.get(db, &mut uid_to_bytes(uid), bytes_to_msgnum)
        .map_err(|e| Error::describe(e, format_args!("{} in {}", uid, db_path.display())))
}

fn lookup_uid(
    txn: &lmdb::Txn,
    db: lmdb::Dbi,
    db_path: &std::path::Path,
    msgnum: message::Number,
) -> Result<Option<Uid>> {
    txn.get(db, &mut msgnum_to_bytes(msgnum), bytes_to_uid)
        .map_err(|e| Error::describe(e, format_args!("{} in {}", msgnum, db_path.display())))
}

fn message_number_to_uid_cursor(txn: &lmdb::Txn, db: lmdb::Dbi) -> Result<MessageNumber2UidCursor> {
    Ok(MessageNumber2UidCursor::new(
        lmdb::Cursor::open(txn, db)
            .map_err(|e| Error::describe(e, format_args!("Cursor::open")))?,
    ))
}

fn uid_to_message_number_cursor(txn: &lmdb::Txn, db: lmdb::Dbi) -> Result<Uid2MessageNumberCursor> {
    Ok(Uid2MessageNumberCursor::new(
        lmdb::Cursor::open(txn, db)
            .map_err(|e| Error::describe(e, format_args!("Cursor::open")))?,
    ))
}
