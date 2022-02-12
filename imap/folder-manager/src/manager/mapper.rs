//! [FolderMailboxMapper] maps between folder paths and mailbox names.
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

// TODO This assumes mailbox hierarchy separator is '/' which is not true.
//  We have to check the LIST "" % response to find it.
//  This is also just messy.  What do we really need?
#[derive(Debug)]
pub struct FolderMailboxMapper {
    name: String,
    // TODO
    pub mailbox_root: String,
}

impl FolderMailboxMapper {
    pub fn new(name: String, mailbox_root: String) -> Self {
        Self { name, mailbox_root }
    }

    pub fn folder_name_to_mailbox(
        &self,
        folder: &nmh::folder::Name,
    ) -> Result<crate::imap::mailbox::Name, nmh::Error> {
        let stripped = match folder.as_path().strip_prefix(&self.name) {
            Ok(value) => value,
            Err(e) => todo!("handle wrong folder {}", e),
        };
        match stripped.to_str() {
            Some(value) => Ok(crate::imap::mailbox::Name::from(format!(
                "{}{}",
                self.mailbox_root, value
            ))),
            None => todo!("mailbox name conversion"),
        }
    }

    pub fn mailbox_name_to_folder(&self, mailbox: &str) -> Result<nmh::folder::Name, nmh::Error> {
        nmh::folder::Name::from_utf8(
            std::path::Path::new(&self.name)
                .join(mailbox.strip_prefix(&self.mailbox_root).unwrap_or(mailbox)),
        )
    }
}
