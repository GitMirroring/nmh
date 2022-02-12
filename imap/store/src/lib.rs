//! Storing IMAP mailboxes in nmh folders.
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.
//!
//! Start with [MessageNumberView] for a read-only, message-number-only view of an existing folder.
//! Everything else is in [FolderStore], opening of which requires a server connection in order to
//! ensure UIDVALIDITY is not violated.

// trait imports
use std::convert::TryInto as _;
use std::io::Write as _;

use std::path::{Path, PathBuf};

use nmh::{folder, message, Error};
use nmhimaptypes::{Uid, UidValidity};

mod append;
mod check;
mod lmdb;
mod mapper;
mod transaction;

pub use append::{FolderAppender, MessageWriter};
pub use check::check;
pub use mapper::FolderPathMapper;
pub use transaction::{
    MaybeUid, MessageCursor, MessageNumber2UidCursor, MessageNumberAnd, MessageNumberCursor,
    MessageNumberTransaction, ReadOnlyTransaction, ReadTransaction, WriteTransaction,
};

/// Offers the full capabilities of the folder store, including mapping between local message
/// numbers and server UIDs.  Because that mapping is unstable, UIDVALIDITY is required to open
/// this.  If the server's value differs from the local value, the folder cannot be opened.
/// In cases where only message numbers are needed and a server connection is undesired,
/// use [MessageNumberView] instead.
pub struct FolderStore {
    lmdb_path: PathBuf,
    pub folder_path: PathBuf, // TODO pub hack
    env: lmdb::Env,
    msg2uid: lmdb::Dbi,
    uid2msg: lmdb::Dbi,
    uidnext_path: PathBuf,
}

impl FolderStore {
    pub fn create(
        fpm: &FolderPathMapper,
        folder_name: &folder::Name,
        uid_next: Uid,
        uid_validity: UidValidity,
    ) -> Result<Self> {
        let folder_path: PathBuf = fpm.folder_path(folder_name);
        let db_path: PathBuf = fpm.db_path(folder_name);
        if db_path.exists() {
            return Err(Error::new(format!("{} exists", db_path.display())));
        }
        Self::do_create(folder_path, db_path, uid_next.into(), uid_validity)
    }

    pub fn open_or_create(
        fpm: &FolderPathMapper,
        folder_name: &folder::Name,
        uidvalidity: UidValidity,
    ) -> Result<Self> {
        let db_path: PathBuf = fpm.db_path(folder_name);
        if db_path.exists() {
            Self::open(fpm, folder_name, uidvalidity)
        } else {
            let folder_path = fpm.folder_path(folder_name);
            Self::do_create(folder_path, db_path, 0, uidvalidity)
        }
    }

    pub fn open(
        fpm: &FolderPathMapper,
        folder_name: &folder::Name,
        uidvalidity: UidValidity,
    ) -> Result<Self> {
        let folder_path: PathBuf = fpm.folder_path(folder_name);
        let db_path: PathBuf = fpm.db_path(folder_name);
        if read_uidvalidity(&db_path)? != uidvalidity {
            todo!("UIDVALIDITY changed");
        }
        Self::do_open(folder_path, db_path)
    }

    // TODO dedup with WriteTransaction::delete_message
    /// Returns [nmh::Error] when message number or UID are not in the database.
    /// Caller is expected to have looked it up first.
    pub fn delete_message(mut self, msgnum: message::Number, uid: Uid) -> Result<Self> {
        let mut txn = self.write_transaction()?;
        txn.delete_message(msgnum, uid)?;
        self = txn.commit()?;

        let path: PathBuf = self.folder_path.join(msgnum.to_string());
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
        Ok(self)
    }

    /// Open a [FolderAppender] for appending messages to the folder.
    pub fn append<'a>(
        self,
        fpm: &'a FolderPathMapper,
        folder_name: &'a folder::Name,
    ) -> Result<FolderAppender<'a>> {
        FolderAppender::new(self, fpm, folder_name)
    }

    pub fn read_transaction(self) -> Result<ReadOnlyTransaction> {
        let (env, store) = self.into();
        Ok(ReadOnlyTransaction {
            txn: Some(lmdb::Txn::begin_read_only(env)?),
            store: Some(store),
        })
    }

    pub fn write_transaction(self) -> Result<WriteTransaction> {
        let (env, store) = self.into();
        Ok(WriteTransaction {
            txn: lmdb::Txn::begin_read_write(env)?,
            store,
        })
    }

    pub fn write_uidnext(&self, uidnext: Uid) -> Result<()> {
        write_file(&self.uidnext_path, &uidnext.to_string())
    }

    fn do_open<P: AsRef<Path>>(folder_path: PathBuf, db_path: P) -> Result<Self> {
        let lmdb_path = db_path.as_ref().join("db");
        let mut env = lmdb::Env::open(&lmdb_path)?;
        let msg2uid = lmdb::Dbi::open(&mut env, "m2u")?;
        let uid2msg = lmdb::Dbi::open(&mut env, "u2m")?;
        Ok(Self {
            lmdb_path,
            folder_path,
            env,
            msg2uid,
            uid2msg,
            uidnext_path: db_path.as_ref().join("uidnext"),
        })
    }

    fn do_create(
        folder_path: PathBuf,
        db_path: PathBuf,
        uid_next: u32,
        uid_validity: UidValidity,
    ) -> Result<Self> {
        let lmdb_path = db_path.join("db");
        std::fs::create_dir_all(&lmdb_path)
            .map_err(|e| Error::describe(e, format_args!("{}", lmdb_path.display())))?;
        std::fs::create_dir_all(&folder_path)
            .map_err(|e| Error::describe(e, format_args!("{}", folder_path.display())))?;

        let uidnext_path = db_path.join("uidnext");
        write_file(&uidnext_path, &uid_next.to_string())?;
        write_uidvalidity(&db_path, uid_validity)?;

        let mut env = lmdb::Env::open(&lmdb_path)?;
        let msg2uid = lmdb::Dbi::create(&mut env, "m2u")?;
        let uid2msg = lmdb::Dbi::create(&mut env, "u2m")?;

        Ok(Self {
            lmdb_path,
            folder_path,
            env,
            msg2uid,
            uid2msg,
            uidnext_path,
        })
    }
}

/// Delete a folder.
pub fn delete(fpm: &FolderPathMapper, folder_name: &folder::Name) -> Result<()> {
    let folder_path: PathBuf = fpm.folder_path(folder_name);
    let db_path: PathBuf = fpm.db_path(folder_name);
    {
        let store = FolderStore::do_open(folder_path.clone(), &db_path)?;
        let txn = store.read_transaction()?;
        for result in txn.message_number_to_uid_cursor()? {
            let msgnum: message::Number = result?.number;
            let m = folder_path.join(Path::new(&msgnum.to_string()));
            if let Err(error) = std::fs::remove_file(&m) {
                match error.kind() {
                    std::io::ErrorKind::NotFound => {}
                    _ => todo!("{:?}", error),
                }
            }
        }
    }
    // TODO ignore ENOENT
    let seq = fpm.seq_path(folder_name);
    if let Err(error) = std::fs::remove_file(&seq) {
        match error.kind() {
            std::io::ErrorKind::NotFound => {}
            _ => todo!("{:?}", error),
        }
    };
    // TODO report failure back to rmf which already has messaging for other files in the folder.
    //  and keep going on ENOENT
    std::fs::remove_dir(folder_path).unwrap();
    // Nobody better be in the db path so be relentless.
    std::fs::remove_dir_all(&db_path).unwrap();

    Ok(())
}

// TODO Use FolderPathMapper to prevent opening FolderStore and then this?
/// Offers a subset of [FolderStore] operations allowing access only to local
/// message numbers.  Useful when a server connection is undesired.
pub struct MessageNumberView(FolderStore);

impl MessageNumberView {
    pub fn open(fpm: &FolderPathMapper, folder_name: &folder::Name) -> Result<Self> {
        let folder_path: PathBuf = fpm.folder_path(folder_name);
        let db_path: PathBuf = fpm.db_path(folder_name);
        Ok(Self(FolderStore::do_open(folder_path, db_path)?))
    }

    pub fn read_transaction(self) -> Result<MessageNumberTransaction> {
        let msg2uid = self.0.msg2uid;
        let (env, without) = self.0.into();
        Ok(MessageNumberTransaction {
            txn: ReadOnlyTransaction {
                txn: Some(lmdb::Txn::begin_read_only(env)?),
                store: Some(without),
            },
            msg2uid,
        })
    }
}

type Result<T> = std::result::Result<T, Error>;

struct FolderStoreWithoutEnv {
    lmdb_path: PathBuf,
    folder_path: PathBuf,
    msg2uid: lmdb::Dbi,
    uid2msg: lmdb::Dbi,
    uidnext_path: PathBuf,
}

impl From<FolderStore> for (lmdb::Env, FolderStoreWithoutEnv) {
    fn from(store: FolderStore) -> Self {
        (
            store.env,
            FolderStoreWithoutEnv {
                lmdb_path: store.lmdb_path,
                folder_path: store.folder_path,
                msg2uid: store.msg2uid,
                uid2msg: store.uid2msg,
                uidnext_path: store.uidnext_path,
            },
        )
    }
}

impl From<(lmdb::Env, FolderStoreWithoutEnv)> for FolderStore {
    fn from(without: (lmdb::Env, FolderStoreWithoutEnv)) -> Self {
        let (env, without) = without;
        Self {
            lmdb_path: without.lmdb_path,
            folder_path: without.folder_path,
            env,
            msg2uid: without.msg2uid,
            uid2msg: without.uid2msg,
            uidnext_path: without.uidnext_path,
        }
    }
}

fn write_uidvalidity(db_path: &Path, uidvalidity: UidValidity) -> Result<()> {
    write_file(&db_path.join("uidvalidity"), &uidvalidity.to_string())
}

fn write_file(path: &Path, contents: &str) -> Result<()> {
    let mut file = std::fs::File::create(&path)
        .map_err(|e| Error::describe(e, format_args!("{}", path.display())))?;
    file.write_all(contents.as_bytes())
        .map_err(|e| Error::describe(e, format_args!("{}", path.display())))?;
    file.sync_all()
        .map_err(|e| Error::describe(e, format_args!("{}", path.display())))
}

fn read_uidvalidity(db_path: &Path) -> Result<UidValidity> {
    read_nonzero_u32(&db_path.join("uidvalidity"))?
        .ok_or_else(|| {
            Error::new(format!(
                "{} has illegal UIDVALIDITY zero",
                db_path.display()
            ))
        })
        .map(UidValidity::from)
}

fn read_nonzero_u32(path: &Path) -> Result<Option<std::num::NonZeroU32>> {
    Ok(std::num::NonZeroU32::new(
        std::fs::read_to_string(&path)
            .map_err(|e| Error::describe(e, format_args!("{}", path.display())))?
            .parse::<u32>()
            .map_err(|e| Error::describe(e, format_args!("{}", path.display())))?,
    ))
}

fn msgnum_to_bytes(msgnum: message::Number) -> [u8; 4] {
    i32::from(msgnum).to_ne_bytes()
}

fn uid_to_bytes(uid: Uid) -> [u8; 4] {
    u32::from(uid).to_ne_bytes()
}

fn bytes_to_uid(uid_bytes: &[u8]) -> Uid {
    std::num::NonZeroU32::new(u32::from_ne_bytes(uid_bytes.try_into().expect("4 bytes")))
        .expect("UID > 0")
        .into()
}

fn bytes_to_msgnum(msg_bytes: &[u8]) -> message::Number {
    std::num::NonZeroI32::new(bytes_to_i32(msg_bytes))
        .expect("message number > 0")
        .into()
}

fn bytes_to_i32(msg_bytes: &[u8]) -> i32 {
    i32::from_ne_bytes(msg_bytes.try_into().expect("4 bytes"))
}

#[cfg(test)]
mod tests;
