//! routines for appending messages to folders
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::io::Write as _;

use nmh::{folder, message};
use nmhimaptypes::Uid;

use crate::{Error, FolderPathMapper, FolderStore, ReadTransaction, Result, WriteTransaction};

/// For appending messages into a folder.
/// Start with [FolderStore::append].
pub struct FolderAppender<'a> {
    pub highest_uid: Option<Uid>,
    pub uidnext: Option<Uid>,

    next_msgnum: message::Number,
    store: FolderStore,

    fpm: &'a FolderPathMapper,
    folder_name: &'a folder::Name,
}

impl<'a> FolderAppender<'a> {
    /// Open a [MessageWriter] to begin writing a a new message in the folder.  Until successful
    /// [MessageWriter::close], the message is not stored.  Any message file left behind after
    /// failure to append a message will be overwritten by the next message append.
    pub fn append(mut self, uid: Uid) -> Result<MessageWriter<'a>> {
        let msgnum = self.next_msgnum;
        self.next_msgnum.increment();
        let path: std::path::PathBuf = self.fpm.msg_path(self.folder_name, msgnum);
        log::trace!("MessageWriter opens {}", path.display());
        MessageWriter {
            msgnum,
            uid,
            appender: self,
            path,
            file: None,
        }
        .open()
    }

    pub fn close(self) -> FolderStore {
        self.store
    }

    pub(super) fn new(
        store: FolderStore,
        fpm: &'a FolderPathMapper,
        folder_name: &'a folder::Name,
    ) -> Result<Self> {
        let txn = store.read_transaction()?;
        let highest_uid: Option<Uid>;
        let mut next_msgnum: message::Number;
        if let Some((uid, msgnum)) = txn.highest()? {
            highest_uid = Some(uid);
            next_msgnum = msgnum;
            next_msgnum.increment();
        } else {
            highest_uid = None;
            next_msgnum = message::Number::one();
        }
        let store = txn.close();
        let uidnext: Option<Uid> = crate::read_nonzero_u32(&store.uidnext_path)?.map(Uid::from);
        Ok(Self {
            highest_uid,
            fpm,
            folder_name,
            next_msgnum,
            store,
            uidnext,
        })
    }
}

/// For writing to new messages in a folder.
/// Start with [FolderAppender::append].
pub struct MessageWriter<'a> {
    appender: FolderAppender<'a>,
    path: std::path::PathBuf,
    file: Option<std::fs::File>,
    msgnum: message::Number,
    uid: Uid,
}

impl<'a> MessageWriter<'a> {
    /// Sink bytes into the message file.
    pub fn write_all(&mut self, bytes: &[u8]) -> Result<()> {
        self.file
            .as_ref()
            .expect("opened")
            .write_all(bytes)
            .map_err(|e| Error::describe(e, format_args!("{}", self.path.display())))
    }

    /// See [FolderAppender::append].
    pub fn close(mut self) -> Result<(message::Number, FolderAppender<'a>)> {
        self.file
            .as_ref()
            .expect("opened")
            .sync_all()
            .map_err(|e| Error::describe(e, format_args!("{}", self.path.display())))?;
        let mut txn: WriteTransaction = self.appender.store.write_transaction()?;
        txn.set_uid_msgnum(self.uid, self.msgnum)?;
        self.appender.store = txn.commit()?;
        Ok((self.msgnum, self.appender))
    }

    pub fn abort(self) -> Result<()> {
        // TODO attempt to unlink file, warn but ignore if fail; we'll clobber it later
        Ok(())
    }

    fn open(mut self) -> Result<Self> {
        self.file = Some(
            std::fs::File::create(&self.path)
                .map_err(|e| Error::describe(e, format_args!("{}", self.path.display())))?,
        );
        Ok(self)
    }
}
