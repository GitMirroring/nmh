//! routines for checking folder integirty
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use nmh::{folder, message};
use nmhimaptypes::Uid;

use crate::{ReadOnlyTransaction, ReadTransaction};

/// Check folder integrity.
/// Spams stderr with report and panics on error.  TODO: stop that
pub fn check(folder_name: &folder::Name, fpm: crate::FolderPathMapper) -> crate::Result<()> {
    let mut errors = vec![];
    let store = crate::FolderStore::do_open(fpm.folder_path(folder_name), fpm.db_path(folder_name))
        .unwrap();
    let txn: ReadOnlyTransaction = store.read_transaction()?;
    for result in txn.message_number_to_uid_cursor()? {
        let msgnum_and_uid = result?;
        let (msgnum, uid): (message::Number, Uid) = (msgnum_and_uid.number, msgnum_and_uid.and);
        // Lookup uid and ensure that results in msgnum.
        match txn.lookup_message_number(uid)? {
            None => errors.push(format!("msg {} missing from uid table", msgnum)),
            Some(msgnum_from_uid) => {
                if msgnum_from_uid != msgnum {
                    errors.push(format!(
                        "msg table has {}={}, uid has {}={}",
                        msgnum, uid, uid, msgnum_from_uid
                    ))
                }
            }
        }
        // Ensure msgnum file exists and is not empty.
        match std::fs::metadata(fpm.msg_path(folder_name, msgnum)) {
            Err(e) => match e.kind() {
                std::io::ErrorKind::NotFound => {
                    errors.push(format!("message file {} missing", msgnum))
                }
                _ => todo!("stat({:?}): {}", msgnum, e),
            },
            Ok(st) => {
                if st.len() == 0 {
                    errors.push(format!("message file {} empty", msgnum))
                }
            }
        }
    }
    for result in txn.uid_to_message_number_cursor()? {
        let (uid, msgnum): (Uid, message::Number) = result?;
        // Lookup msgnum and ensure that results in uid.
        match txn.lookup_uid(msgnum)? {
            None => errors.push(format!("uid {} missing from msg table", uid)),
            Some(uid_from_msgnum) => {
                if uid_from_msgnum != uid {
                    errors.push(format!(
                        "uid table has {}={}, msg has {}={}",
                        uid, msgnum, msgnum, uid_from_msgnum
                    ))
                }
            }
        }
    }
    if !errors.is_empty() {
        Err(crate::Error::new(errors.join("\n")))
    } else {
        Ok(())
    }
}
