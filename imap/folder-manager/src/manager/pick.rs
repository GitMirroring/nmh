//! Local and remote message picking
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.
//!
//! The names here could use some work but hopefully it all makes sense.  Various commands take
//! "message specifications" which describe the set of messages on which to operate.  See the
//! `mh-sequence(5)` man page for details.
//!
//! Most of these specifications can be resolved locally.  Only one case requires contacting the
//! server: resolving the unseen sequence.
//!
//! To avoid hitting the server unnecessarily we have [LocalPicker] for local-only message
//! resolution, and [RemotePicker] for local and remote (maybe we should call it
//! `LocalAndRemotePicker` or something).
//!
//! To start with, use [check_for_all_or_unseen] to determine whether assistance from the server is
//! required.  This function also helps special-case "all" and "first-last" specifications.  If,
//! after passing a [Vec] to [check_for_all_or_unseen], element 0 is "all", the caller knows the
//! operation will be purely local.
//!
//! Next, use [LocalPicker] or [RemotePicker] with [pick_messages] to pick local messages.
//! With [RemotePicker], the caller also gets the [Uid]s.
//!
//! [parse_msgs] and [write_sequences] are used to update sequences files.

use std::io::Read as _;
use std::io::Write as _;

use std::num::NonZeroU32;

use managed_folders as nmf;
use nmh::{folder, message};
use nmhimapstore::{
    FolderPathMapper, FolderStore, MessageNumber2UidCursor, MessageNumberCursor,
    MessageNumberTransaction, MessageNumberView, ReadOnlyTransaction, ReadTransaction,
};
use nmhimaptypes::{uid, Uid, UidValidity};

use crate::manager::store;
use nmh::Error;

mod messages;
pub use messages::pick_messages;

// TODO Unseen-Sequence
/// Set `msgs[0]` to `"all"` (leaving all other elements untouched) if any element is "all" or
/// "first-last" and return true if the Unseen-Sequence is referenced.
pub fn check_for_all_or_unseen(msgs: &mut Vec<&str>) -> bool {
    let mut need_unseen = false;
    for i in 0..msgs.len() {
        let spec = msgs[i];
        if spec == "all" || spec == "first-last" {
            msgs[0] = "all";
            return false;
        }
        if spec == "unseen" {
            need_unseen = true;
        }
    }
    need_unseen
}

pub struct LocalPicker {
    msg_only: MessageNumberView,
}

impl LocalPicker {
    pub fn new(fpm: &FolderPathMapper, folder_name: &folder::Name) -> Result<Self> {
        Ok(Self {
            msg_only: MessageNumberView::open(fpm, folder_name)
                .map_err(|e| Error::describe(e, format_args!("{}", folder_name)))?,
        })
    }

    pub fn txn(self) -> Result<LocalPickerTransaction> {
        Ok(LocalPickerTransaction {
            txn: self.msg_only.read_transaction()?,
        })
    }
}

pub struct LocalPickerTransaction {
    txn: MessageNumberTransaction,
}

impl LocalPickerTransaction {
    pub fn cursor(&self) -> Result<MessageNumberCursor> {
        self.txn.cursor()
    }
}

pub struct RemotePicker {
    store: FolderStore,
}

impl RemotePicker {
    pub fn new(
        fpm: &FolderPathMapper,
        uid_validity: UidValidity,
        folder_name: &folder::Name,
    ) -> Result<Self> {
        Ok(Self {
            store: store::open(fpm, folder_name, uid_validity)?,
        })
    }

    pub fn txn(self) -> Result<RemotePickerTransaction> {
        Ok(RemotePickerTransaction {
            txn: self.store.read_transaction()?,
        })
    }
}

pub struct RemotePickerTransaction {
    txn: ReadOnlyTransaction,
}

impl RemotePickerTransaction {
    pub fn to_message_numbers(&self, uids: uid::Set) -> Result<message::Set> {
        match self.txn.highest()? {
            Some((highest_uid, _)) => self.lookup_uids(uids, highest_uid.into()),
            // No local messages:  nothing to do here.
            None => message::Set::builder().build(),
        }
    }

    fn lookup_uids(&self, uids: uid::Set, highest_uid: u32) -> Result<message::Set> {
        let mut msgnums = message::Set::builder();
        for uid in uids.iter() {
            // TODO is this faster or would it be faster to iterate
            // lowest-highest unseen UID and pick what matches?
            if *uid > highest_uid {
                // UID increases monotonically, so any UID not appearing in
                // local db MUST be greater than the highest UID we've seen
                // before, so don't even try to look it up.
                continue;
            }
            msgnums.insert(
                self.txn
                    .lookup_message_number(Uid::from(
                        NonZeroU32::new(*uid)
                            .ok_or_else(|| Error::new(format!("Uid <= 0:  {}", uid)))?,
                    ))?
                    .ok_or_else(|| {
                        Error::new(format!(
                            "internal error:  local database has no entry for UID {}!",
                            uid
                        ))
                    })?
                    .into(),
            );
        }
        msgnums.build()
    }

    pub fn cursor(&self) -> Result<MessageNumber2UidCursor> {
        self.txn.message_number_to_uid_cursor()
    }
}

pub fn parse_msgs(msgs: &str) -> Result<message::Set> {
    parse_msgs_to_builder(msgs)?.build()
}

pub fn parse_msgs_to_builder(msgs: &str) -> Result<message::set::Builder> {
    let mut ranges = message::Set::builder();
    for spec in msgs.split_ascii_whitespace() {
        let pieces: Vec<&str> = spec.split('-').collect();
        if pieces.len() == 1 {
            // no '-'
            match pieces[0].parse() {
                Err(_) => todo!(
                    "check for cur etc. else return error 'bad message list {}'",
                    spec
                ),
                Ok(msgnum) => {
                    ranges.insert(msgnum);
                }
            }
        } else if pieces.len() == 2 {
            // one '-'
            let beg: i32 = match pieces[0].parse() {
                Err(_) => todo!(
                    "check for cur etc. else return error 'bad message list {}'",
                    spec
                ),
                Ok(value) => value,
            };
            let end: i32 = match pieces[1].parse() {
                Err(_) => todo!(
                    "check for cur etc. else return error 'bad message list {}'",
                    spec
                ),
                Ok(value) => value,
            };
            for msgnum in beg..end + 1 {
                ranges.insert(msgnum);
            }
        } else {
            todo!("you can't have two dashes in here")
        }
    }
    Ok(ranges)
}

pub fn read_sequences<'a>(
    seq_contents: &'a mut String,
    file: &mut nmh::lock::ReadWrite,
) -> Result<nmf::Components<'a>> {
    file.read_to_string(seq_contents)
        .map_err(|e| Error::describe(e, format_args!("{}", file.path_as_str())))?;
    nmf::parse_components(seq_contents)
        .map_err(|e| Error::describe(e, format_args!("{}", file.path_as_str())))
}

pub fn write_sequences(
    mut file: nmh::lock::ReadWrite,
    sequences: Vec<(String, String)>,
) -> Result<()> {
    file.truncate(0)?;
    for (name, value) in sequences {
        file.write_all(format!("{}: {}\n", name, value).as_bytes())
            .map_err(|e| Error::describe(e, format_args!("{}", file.path_as_str())))?;
    }
    file.sync_all()?;
    file.close()
}

type Result<T> = std::result::Result<T, Error>;
