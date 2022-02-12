//! routines for mapping folder paths
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use nmh::{folder, message};

#[derive(Debug)]
pub struct FolderPathMapper {
    // E.g. ~/Mail
    mail_path: std::path::PathBuf,
    // E.g. ~/Mail/managed/imap
    //folder_path: std::path::PathBuf,
    // E.g. ~/.mhimapdata
    db_path: std::path::PathBuf,
}

impl FolderPathMapper {
    pub fn new(mail_path: std::path::PathBuf, db_path: std::path::PathBuf) -> Self {
        Self { mail_path, db_path }
    }

    pub fn seq_path(&self, folder: &folder::Name) -> std::path::PathBuf {
        // TODO .mh_sequences name is configurable
        self.mail_path.join(folder.as_path()).join(".mh_sequences")
    }

    pub fn msg_path(&self, folder: &folder::Name, msgnum: message::Number) -> std::path::PathBuf {
        self.mail_path
            .join(folder.as_path())
            .join(msgnum.to_string())
    }

    pub(super) fn folder_path(&self, folder: &folder::Name) -> std::path::PathBuf {
        self.mail_path.join(folder.as_path())
    }

    pub(super) fn db_path(&self, folder: &folder::Name) -> std::path::PathBuf {
        self.db_path.join(folder.as_path())
    }
}
