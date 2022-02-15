//! Where everything is tied together and IMAP mailboxes become MH folders.
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.
//!
//! [Manager] delegates much of its work to various sub-modules, and most of
//! what you see in here is for their usage.
//!
//! # Error recovery
//! The following macros are available to facilitate recovering from errors.
//! - [recover_authenticated]
//! - [recover_selected]

use log::trace;

use managed_folders as nmf;
use nmh::{folder, message};
use nmhimapstore::{
    FolderPathMapper, FolderStore, ReadOnlyTransaction, ReadTransaction, WriteTransaction,
};
use nmhimaptypes::{Uid, UidValidity};

use crate::imap;
use imap::{mailbox, Capability, Flag, Session};

mod command;
mod mapper;
mod pick;

pub type Error = crate::error::RecoverableError<Manager, nmh::Error>;

pub use mapper::FolderMailboxMapper;

/// The best manager of folders and IMAP mailboxes nmh has ever seen.
#[derive(Debug)]
pub struct Manager {
    fmm: FolderMailboxMapper,
    fpm: FolderPathMapper,
    state: State,
    cf: crate::cf::Manager,
    buf: Vec<u8>,
}

/// Use this to recover from errors in the authenticated state.  When passed a [Result] of:
/// - [Ok] - passes it along
/// - [imap::Error] with a recoverable [imap::Session] - reconstructs the [Manager] with the session
/// - [imap::Error] but not recoverable - passes the error along
///
/// Parameters
/// - `$mparts` is [ManagerParts] whose [ManagerParts::recover_authenticated] to use to recover
///   [imap::Session] from [imap::Error] into the [Manager] of an [Error].
/// - `$expression` evaluates to [imap::Error]
#[macro_export]
macro_rules! recover_authenticated {
    ($mparts:ident, $expression:expr) => {{
        let mut rm = $mparts.recover_authenticated();
        ($expression.map_err(|e| rm.map(e))?, rm.ok())
    }};
}

/// Use this to recover from errors in the selected state.  When passed a [Result] of:
/// - [Ok] - passes it along
/// - [imap::mailbox::Error] with a recoverable [imap::mailbox::Session] - reconstructs the [Manager] with the session
/// - [imap::mailbox::Error] but not recoverable - passes the error along
///
/// Parameters
/// - `$mparts` is [ManagerParts] whose [ManagerParts::recover_selected] to use along with `$selected` to
/// recover [imap::Session] from [imap::Error] into the [Manager] of an [Error].
/// - `$mailbox_name` is the name of the mailbox to go into [State::Selected]; used with `$mparts`
/// - `$selected` is the [SelectedParts] from the [imap::mailbox::Selected]; used with `$mparts`
/// - `$expression` evaluates to [imap::mailbox::Error]
#[macro_export]
macro_rules! recover_selected {
    ($mparts:ident, $mailbox_name:ident, $selected:ident, $expression:expr) => {{
        let mut rm = $mparts.recover_selected($mailbox_name, $selected);
        let (result, mailbox_session) = $expression.map_err(|e| rm.map(e))?;
        let (mparts, mailbox_name, selected_parts) = rm.ok();
        (
            result,
            mailbox_name,
            selected_parts.construct(mailbox_session),
            mparts,
        )
    }};
}

impl Manager {
    pub fn new(
        fmm: FolderMailboxMapper,
        fpm: FolderPathMapper,
        session: imap::Session,
        cf: crate::cf::Manager,
    ) -> Self {
        Self {
            fmm,
            fpm,
            state: State::Authenticated(session),
            cf,
            buf: vec![0; 8192],
        }
    }

    pub fn run(
        mut self,
        command: nmf::Command,
    ) -> Result<(Self, nmf::FolderManagerProtocol), String> {
        Ok(match command {
            nmf::Command::Quit => todo!(),

            nmf::Command::Inc(mut response, command) => {
                match command::inc::inc(self, &mut response, &command.folder) {
                    Err(recoverable) => {
                        crate::logging::error(&recoverable);
                        let message =
                            format!("failed to inc folder {}:  {}", command.folder, recoverable);
                        match recoverable.recover() {
                            Ok((recovered, _)) => (recovered, response.error(&message)?),
                            Err(e) => {
                                response.error(&message)?;
                                return Err(e.to_string());
                            }
                        }
                    }
                    Ok(new_self) => (new_self, response.ok()?),
                }
            }

            nmf::Command::MakeDraft(response, command) => {
                let (msgnum, new_self) = self.make_draft(command).unwrap();
                (new_self, response.ok(msgnum)?)
            }

            // All the rest use EmptyResponse.
            nmf::Command::No(response) => (self, response.ok()?),
            nmf::Command::Folder(_, _) => todo!(),
            nmf::Command::MakeFolder(response, command) => {
                match self.make_folder(&command.folder) {
                    Err(recoverable) => {
                        crate::logging::error(&recoverable);
                        let message = format!(
                            "failed to create folder {}:  {}",
                            command.folder, recoverable
                        );
                        match recoverable.recover() {
                            Ok((recovered, _)) => (recovered, response.error(&message)?),
                            Err(e) => {
                                response.error(&message)?;
                                return Err(e.to_string());
                            }
                        }
                    }
                    Ok(new_self) => (new_self, response.ok()?),
                }
            }
            nmf::Command::MarkAdd(response, command) => {
                self = command::mark::add(self, command).unwrap();
                (self, response.ok()?)
            }
            nmf::Command::MarkDel(response, command) => {
                self = command::mark::delete(self, command).unwrap();
                (self, response.ok()?)
            }
            nmf::Command::MarkReplace(response, command) => {
                self = command::mark::replace(self, command).unwrap();
                (self, response.ok()?)
            }
            nmf::Command::Pick(response, command) => match command::pick::pick(self, command) {
                Err(recoverable) => {
                    crate::logging::error(&recoverable);
                    let message = recoverable.to_string();
                    match recoverable.recover() {
                        Ok((recovered, _)) => (recovered, response.error(&message)?),
                        Err(e) => {
                            response.error(&message)?;
                            return Err(e.to_string());
                        }
                    }
                }
                Ok(new_self) => (new_self, response.ok()?),
            },
            nmf::Command::RefileFile(response, command) => {
                (self.refile_file(command).unwrap(), response.ok()?)
            }
            nmf::Command::RefileMove(response, command) => {
                (self.refile_move(command).unwrap(), response.ok()?)
            }
            nmf::Command::Rmf(response, command) => (self.rmf(command).unwrap(), response.ok()?),
            nmf::Command::Rmm(response, command) => {
                self = command::rmm::rmm(self, command).unwrap();
                (self, response.ok()?)
            }
            nmf::Command::UpdateDraft(response, command) => {
                (self.update_draft(command).unwrap(), response.ok()?)
            }
        })
    }

    /// Destruct into session `State` and everything else - used for error recovery.
    pub fn destruct(self) -> (State, ManagerParts) {
        (
            self.state,
            ManagerParts {
                fmm: self.fmm,
                fpm: self.fpm,
                cf: self.cf,
                buf: self.buf,
            },
        )
    }

    // TODO the rest of these methods are some of the oldest and most in need of work
    // TODO move these out

    fn make_draft(
        mut self,
        command: nmf::command::Folder,
    ) -> Result<(message::Number, Self), Error> {
        // TODO if drafts folder doesn't exist:
        // <= * OK [TRYCREATE] Must create mailbox before append
        // <= 1 NO [TRYCREATE] Must create mailbox before append
        // TODO folder is nmh folder!  map to imap mailbox name
        let mailbox: mailbox::Name = self.fmm.folder_name_to_mailbox(&command.folder)?;
        let (state, mparts) = self.destruct();
        let session = match state {
            State::Authenticated(session) => session,
            State::Selected(_, selected) => match selected.mailbox_session.close() {
                Err(e) => return Err(Error::unrecoverable(nmh::Error::wrap(e))),
                Ok(session) => {
                    trace!("comp CLOSEd into Authenticated state for APPEND (TODO don't)");
                    session
                }
            },
        };
        let (((uidvalidity, uid), session), mparts) = recover_authenticated!(
            mparts,
            session.append(
                &mailbox,
                &[Flag::Draft, Flag::Seen,],
                // TODO put something else here.  It's not that important; the
                //  user is composing a draft and we'll upload that as soon as
                //  they're done.  But if they should walk away, it would be good
                //  not to leave a weird message like this behind for them to be
                //  surprised by.  Maybe we shouldn't be appending a placeholder
                //  message at all, but should instead be able to reserve a
                //  pending message number which doesn't yet have a UID.
                "From:me\r\nTo:you\r\n\r\n\r\n",
            )
        );
        self = mparts.authenticated(session);

        let store: FolderStore = store::open(&self.fpm, &command.folder, uidvalidity)?;
        let mut txn: WriteTransaction = store.write_transaction()?;
        let msgnum: message::Number = txn.store_message(uid)?;
        txn.commit()?;
        Ok((msgnum, self))
    }

    fn make_folder(self, folder_name: &folder::Name) -> Result<Self, Error> {
        let mailbox: mailbox::Name = self.fmm.folder_name_to_mailbox(folder_name)?;
        let (state, mparts) = self.destruct();
        let session = match state {
            State::Authenticated(session) => session,
            State::Selected(_, selected) => match selected.mailbox_session.close() {
                Err(e) => return Err(Error::unrecoverable(nmh::Error::wrap(e))),
                Ok(session) => {
                    trace!("CLOSEd into Authenticated state for CREATE (TODO don't)");
                    session
                }
            },
        };
        let (session, mparts) = recover_authenticated!(mparts, session.create(mailbox.as_str()));
        let (selected, mparts): (mailbox::Selected, ManagerParts) =
            recover_authenticated!(mparts, session.select(&mailbox));
        FolderStore::create(
            &mparts.fpm,
            folder_name,
            selected.uid_next,
            selected.uid_validity,
        )?;
        // TODO don't CLOSE
        Ok(mparts.authenticated(selected.mailbox_session.close().map_err(nmh::Error::wrap)?))
    }

    fn delete_message(
        mut self,
        folder: &folder::Name,
        msgnum: message::Number,
    ) -> Result<Self, Error> {
        // 0. Open mailbox
        let (state, mparts) = self.destruct();
        let session = match state {
            State::Authenticated(session) => session,
            State::Selected(_, selected) => match selected.mailbox_session.close() {
                Err(e) => return Err(Error::unrecoverable(nmh::Error::wrap(e))),
                Ok(session) => {
                    trace!("rmm CLOSEd into Authenticated state for STORE (TODO check first)");
                    session
                }
            },
        };

        let mailbox_name = mparts.fmm.folder_name_to_mailbox(folder)?;
        let (selected, mparts): (mailbox::Selected, ManagerParts) =
            recover_authenticated!(mparts, session.select(&mailbox_name));

        // 1. Resolve message ranges to UID ranges
        let store: FolderStore = store::open(&mparts.fpm, folder, selected.uid_validity)?;
        let txn = store.read_transaction()?;
        let uid: Uid = txn
            .lookup_uid(msgnum)?
            .ok_or_else(|| {
                todo!("recoverable error:  user-specified message does not exist");
            })
            .unwrap();
        let store = txn.close();

        // 2. STORE + EXPUNGE on deleting all UIDs
        let (mailbox_session, selected_parts) = SelectedParts::destruct(selected);
        let (_, _, selected, mparts) = recover_selected!(
            mparts,
            mailbox_name,
            selected_parts,
            mailbox_session.add_flags(&uid.to_string(), &[Flag::Deleted])
        );
        // TODO EXPUNGE rather than CLOSE
        self = mparts.authenticated(selected.mailbox_session.close().map_err(nmh::Error::wrap)?);

        // 3. Delete all msgnum/UID pairs from db in one transaction
        store.delete_message(msgnum, uid)?;

        Ok(self)
    }

    fn move_message(
        mut self,
        src_folder: &folder::Name,
        src: message::Number,
        dst_folder: &folder::Name,
    ) -> Result<Self, Error> {
        // MOVE
        let (state, mparts) = self.destruct();
        let src_mailbox_name: mailbox::Name = mparts.fmm.folder_name_to_mailbox(src_folder)?;
        let (src_selected, mparts): (mailbox::Selected, ManagerParts) = match state {
            State::Authenticated(session) => {
                recover_authenticated!(mparts, session.select(&src_mailbox_name))
            }
            State::Selected(selected_name, selected) => {
                if selected_name == src_mailbox_name {
                    (selected, mparts)
                } else {
                    match selected.mailbox_session.close() {
                        Err(e) => return Err(Error::unrecoverable(nmh::Error::wrap(e))),
                        Ok(session) => {
                            recover_authenticated!(mparts, session.select(&src_mailbox_name))
                        }
                    }
                }
            }
        };

        let src_uidvalidity = src_selected.uid_validity;
        let src_store: FolderStore = store::open(&mparts.fpm, src_folder, src_uidvalidity)?;
        let txn: ReadOnlyTransaction = src_store.read_transaction()?;
        let src_uid: Uid = match txn.lookup_uid(src)? {
            None => {
                return Err(Error::recoverable(
                    nmh::Error::new(format!("message {} doesn't exist", src)),
                    mparts.selected(src_mailbox_name, src_selected),
                ));
            }
            Some(v) => v,
        };
        let src_store = txn.close();

        // 1. MOVE
        let dst_mailbox_name: mailbox::Name = mparts.fmm.folder_name_to_mailbox(dst_folder)?;
        let (src_mailbox_session, src_selected_parts) = SelectedParts::destruct(src_selected);
        let ((dst_uidvalidity, dst_uid), src_mailbox_name, src_selected, mparts) = recover_selected!(
            mparts,
            src_mailbox_name,
            src_selected_parts,
            src_mailbox_session.move_message(src_uid, &dst_mailbox_name)
        );
        self = mparts.selected(src_mailbox_name, src_selected);

        // 2. Find latest msgnum from target folder msg2uid table
        // TODO check UIDVALIDITY later when we get it
        // TODO move to FolderStore
        let dst_store: FolderStore = store::open(&self.fpm, dst_folder, dst_uidvalidity)?;
        let mut dst_txn: WriteTransaction = dst_store.write_transaction()?;
        // TODO don't want highest UID; worth having msgnum-only form?
        let dst_msgnum: message::Number = dst_txn
            .highest()?
            .map(|(_, mut msgnum)| {
                msgnum.increment();
                msgnum
            })
            .unwrap_or_else(message::Number::one);

        // 3. Link msg file into target folder
        // TODO std::fs::remove_file(dst_msg_path)
        std::fs::hard_link(
            self.fpm.msg_path(src_folder, src),
            self.fpm.msg_path(dst_folder, dst_msgnum),
        )
        .unwrap();

        // TODO check dst_store UIDVALIDITY against that returned by mailbox::Session::copy.

        // 4. Update tables
        // Tested by test-live:'mark unseen after refile'.
        dst_txn.set_uid_msgnum(dst_uid, dst_msgnum)?;

        dst_txn.commit()?;

        // Delete from src folder.
        let txn = src_store.read_transaction()?;
        let uid: Uid = txn
            .lookup_uid(src)?
            .ok_or_else(|| {
                todo!("recoverable error:  user-specified message does not exist");
            })
            .unwrap();
        let src_store = txn.close();
        src_store.delete_message(src, uid)?;

        Ok(self)
    }

    fn copy_message(
        mut self,
        src_folder: &folder::Name,
        src: message::Number,
        dst_folder: &folder::Name,
    ) -> Result<Self, Error> {
        let (state, mparts) = self.destruct();
        let session = match state {
            State::Authenticated(session) => session,
            State::Selected(_, selected) => match selected.mailbox_session.close() {
                Err(e) => return Err(Error::unrecoverable(nmh::Error::wrap(e))),
                Ok(session) => {
                    trace!("rmm CLOSEd into Authenticated state for COPY (TODO check first)");
                    session
                }
            },
        };
        let src_mailbox_name: mailbox::Name = mparts.fmm.folder_name_to_mailbox(src_folder)?;
        let (src_selected, mparts): (mailbox::Selected, ManagerParts) =
            recover_authenticated!(mparts, session.select(&src_mailbox_name));

        let src_uid: Uid = {
            let src_store: FolderStore =
                store::open(&mparts.fpm, src_folder, src_selected.uid_validity)?;
            let txn: ReadOnlyTransaction = src_store.read_transaction()?;
            match txn.lookup_uid(src)? {
                None => {
                    return Err(Error::recoverable(
                        nmh::Error::new(format!("message {} doesn't exist", src)),
                        mparts.selected(src_mailbox_name, src_selected),
                    ));
                }
                Some(v) => v,
            }
        };

        // 1. COPY
        let dst_mailbox_name: mailbox::Name = mparts.fmm.folder_name_to_mailbox(dst_folder)?;
        let (src_mailbox_session, src_selected_parts) = SelectedParts::destruct(src_selected);
        let ((dst_uidvalidity, dst_uid), _, src_selected, mparts) = recover_selected!(
            mparts,
            src_mailbox_name,
            src_selected_parts,
            src_mailbox_session.copy_message(src_uid, &dst_mailbox_name)
        );
        self = mparts.authenticated(
            // TODO need to CLOSE?
            src_selected
                .mailbox_session
                .close()
                .map_err(nmh::Error::wrap)?,
        );

        // 2. Find latest msgnum from target folder msg2uid table
        // TODO check UIDVALIDITY later when we get it
        // TODO move to FolderStore
        let dst_store: FolderStore = store::open(&self.fpm, dst_folder, dst_uidvalidity)?;
        let mut dst_txn: WriteTransaction = dst_store.write_transaction()?;
        // TODO don't want highest UID; worth having msgnum-only form?
        let dst_msgnum: message::Number = dst_txn
            .highest()?
            .map(|(_, mut msgnum)| {
                msgnum.increment();
                msgnum
            })
            .unwrap_or_else(message::Number::one);

        // 3. Link msg file into target folder
        // TODO std::fs::remove_file(dst_msg_path)
        std::fs::hard_link(
            self.fpm.msg_path(src_folder, src),
            self.fpm.msg_path(dst_folder, dst_msgnum),
        )
        .unwrap();

        // TODO check dst_store UIDVALIDITY against that returned by mailbox::Session::copy.

        // 4. Update tables
        // Tested by test-live:'mark unseen after refile'.
        dst_txn.set_uid_msgnum(dst_uid, dst_msgnum)?;

        dst_txn.commit()?;

        Ok(self)
    }

    fn rmf(mut self, command: nmf::command::Folder) -> Result<Self, Error> {
        // 1. Attempt mailbox deletion first so we don't delete local cache pointlessly.
        let session = match self.state {
            State::Authenticated(session) => session,
            State::Selected(_, selected) => match selected.mailbox_session.close() {
                Err(e) => return Err(Error::unrecoverable(nmh::Error::wrap(e))),
                Ok(session) => {
                    trace!("rmf CLOSEd into Authenticated state for DELETE (TODO don't)");
                    session
                }
            },
        };
        self.state = State::Authenticated(
            session
                .delete(&self.fmm.folder_name_to_mailbox(&command.folder)?)
                .map_err(nmh::Error::wrap)?,
        );
        // 2. Delete local files.  If any foreign objects in folder, leave them.
        nmhimapstore::delete(&self.fpm, &command.folder)?;
        Ok(self)
    }

    fn refile_file(self, command: nmf::command::RefileFile) -> Result<Self, Error> {
        // 1. read file
        let contents: String = load_message(&command.file_path).map_err(|e| {
            nmh::Error::describe(e, format_args!("read {}", command.file_path.display()))
        })?;

        // 2. APPEND to mailbox.
        let (state, mparts) = self.destruct();
        let session = match state {
            State::Authenticated(session) => session,
            State::Selected(_, selected) => match selected.mailbox_session.close() {
                Err(e) => return Err(Error::unrecoverable(nmh::Error::wrap(e))),
                Ok(session) => {
                    trace!("refile CLOSEd into Authenticated state for APPEND (TODO don't)");
                    session
                }
            },
        };
        let mailbox_name: mailbox::Name = mparts.fmm.folder_name_to_mailbox(&command.dst_folder)?;
        let (((dst_uidvalidity, dst_uid), session), mparts) = recover_authenticated!(
            mparts,
            session.append(&mailbox_name, &[Flag::Seen], &contents,)
        );

        // 3. Append to folder.
        let mut writer: nmhimapstore::MessageWriter =
            store::open(&mparts.fpm, &command.dst_folder, dst_uidvalidity)?
                .append(&mparts.fpm, &command.dst_folder)?
                .append(dst_uid)?;
        writer.write_all(contents.as_bytes())?;
        let (_, new_appender) = writer.close()?;
        new_appender.close();

        Ok(mparts.authenticated(session))
    }

    fn refile_move(self, command: nmf::command::RefileMove) -> Result<Self, Error> {
        // TODO message range parsing for refiling more than one message
        let msgnum: message::Number = command.msgs[0].parse()?;
        let move_capable = match &self.state {
            State::Authenticated(session) => session.has_capability(Capability::Move),
            State::Selected(_, selected) => {
                selected.mailbox_session.has_capability(Capability::Move)
            }
        };
        if move_capable {
            self.move_message(&command.src_folder, msgnum, &command.dst_folder)
        } else {
            self.copy_message(&command.src_folder, msgnum, &command.dst_folder)?
                .delete_message(&command.src_folder, msgnum)
        }
    }

    fn update_draft(self, command: nmf::command::UpdateDraft) -> Result<Self, Error> {
        let contents: String = load_message(&self.fpm.msg_path(&command.folder, command.msgnum))
            .map_err(|e| nmh::Error::describe(e, format_args!("read {}", command.msgnum)))?;

        // 1. let new_uid = APPEND new contents
        let mailbox: mailbox::Name = self.fmm.folder_name_to_mailbox(&command.folder)?;
        let (state, mparts) = self.destruct();
        let session = match state {
            State::Authenticated(session) => session,
            State::Selected(_, selected) => match selected.mailbox_session.close() {
                Err(e) => return Err(Error::unrecoverable(nmh::Error::wrap(e))),
                Ok(session) => {
                    trace!("update-draft CLOSEd into Authenticated state for APPEND (TODO don't)");
                    session
                }
            },
        };

        let (((uidvalidity, new_uid), session), mparts) = recover_authenticated!(
            mparts,
            session.append(&mailbox, &[Flag::Draft, Flag::Seen,], &contents)
        );

        // If we crash here, the next inc will pull in the updated draft as a
        // new message.  Locally, old and new will be identical, though the
        // old draft won't match what's on the server.
        // TODO test this

        // 2. let old_uid = lookup(msg)
        // TODO check UIDVALIDITY later when we get it
        let store: FolderStore = store::open(&mparts.fpm, &command.folder, uidvalidity)?;
        let mut txn: WriteTransaction = store.write_transaction()?;

        // 3. Update msg->uid & uid->msg tables for new_uid
        let old_uid = txn.replace_uid_msgnum(new_uid, command.msgnum)?;
        txn.commit()?;

        // If we crash here, the next inc will pull in a copy of the OLD draft as a new message.
        // TODO test this

        // 4. Delete the old message.
        let (selected, mparts): (mailbox::Selected, ManagerParts) =
            recover_authenticated!(mparts, session.select(&mailbox));
        let (mailbox_session, selected_parts) = SelectedParts::destruct(selected);
        let (_, _, selected, mparts) = recover_selected!(
            mparts,
            mailbox,
            selected_parts,
            mailbox_session.add_flags(&old_uid.to_string(), &[Flag::Deleted])
        );
        // TODO EXPUNGE rather than CLOSE
        Ok(mparts.authenticated(selected.mailbox_session.close().map_err(nmh::Error::wrap)?))
    }
}

/// [mailbox::Selected] without [mailbox::Session] - used for error recovery.
pub struct SelectedParts {
    message_count: u32,
    uid_next: Uid,
    uid_validity: UidValidity,
}
impl SelectedParts {
    /// Destruct `selected` into session and everything else.
    fn destruct(selected: mailbox::Selected) -> (mailbox::Session, Self) {
        (
            selected.mailbox_session,
            Self {
                message_count: selected.message_count,
                uid_next: selected.uid_next,
                uid_validity: selected.uid_validity,
            },
        )
    }

    /// Put it back together.
    fn construct(self, mailbox_session: mailbox::Session) -> mailbox::Selected {
        mailbox::Selected {
            mailbox_session,
            message_count: self.message_count,
            uid_next: self.uid_next,
            uid_validity: self.uid_validity,
        }
    }
}

/// [Manager] without [State] - used for error recovery.  Get one from [Manager::destruct].
pub struct ManagerParts {
    fmm: FolderMailboxMapper,
    fpm: FolderPathMapper,
    cf: crate::cf::Manager,
    buf: Vec<u8>,
}

impl ManagerParts {
    /// Return `RecoverMapper` for use in recovering [Session].  See [recover_authenticated].
    pub fn recover_authenticated<'a>(
        self,
    ) -> crate::error::RecoverMapper<'a, Session, Manager, Self> {
        crate::error::RecoverMapper::new(&|session, mparts| mparts.authenticated(session), self)
    }

    /// Return `RecoverMapper` for use in recovering [mailbox::Session].  See [recover_selected].
    pub fn recover_selected<'a>(
        self,
        mailbox_name: mailbox::Name,
        selected_parts: SelectedParts,
    ) -> crate::error::RecoverMapper<
        'a,
        mailbox::Session,
        Manager,
        (Self, mailbox::Name, SelectedParts),
    > {
        crate::error::RecoverMapper::new(
            &|mailbox_session, (mparts, name, selected)| {
                mparts.selected(name, selected.construct(mailbox_session))
            },
            (self, mailbox_name, selected_parts),
        )
    }

    /// Return `Manager` in the authenticated state.
    fn authenticated(self, session: Session) -> Manager {
        self.construct(State::Authenticated(session))
    }

    /// Return `Manager` in the selected state.
    fn selected(self, name: mailbox::Name, selected: mailbox::Selected) -> Manager {
        self.construct(State::Selected(name, selected))
    }

    fn construct(self, state: State) -> Manager {
        Manager {
            fmm: self.fmm,
            fpm: self.fpm,
            cf: self.cf,
            buf: self.buf,
            state,
        }
    }
}

/// See [imap] regarding authenticated and selected state.
#[derive(Debug)]
pub enum State {
    Authenticated(Session),
    // TODO Expand Selected with a little cache mapping message arguments to the result, so we
    //  don't have to hit the server repeatedly when the user runs the same pick over and over, or
    //  something like `show unseen:next` over and over, etc.
    Selected(mailbox::Name, mailbox::Selected),
}

/// internal [FolderStore] wrappers
mod store {
    use super::*;

    pub fn open(
        fpm: &FolderPathMapper,
        folder_name: &folder::Name,
        uid_validity: UidValidity,
    ) -> Result<FolderStore, nmh::Error> {
        FolderStore::open(fpm, folder_name, uid_validity)
            .map_err(|e| nmh::Error::describe(e, format_args!("open {}", folder_name)))
    }

    pub fn open_or_create(
        fpm: &FolderPathMapper,
        folder_name: &folder::Name,
        uid_validity: UidValidity,
    ) -> Result<FolderStore, nmh::Error> {
        FolderStore::open_or_create(fpm, folder_name, uid_validity)
            .map_err(|e| nmh::Error::describe(e, format_args!("open {}", folder_name)))
    }
}

impl From<nmh::Error> for Error {
    fn from(e: nmh::Error) -> Self {
        Self::unrecoverable(e)
    }
}

// TODO don't load whole message into memory?
/// Load message from the named file, convert LF to CRLF, and add final CRLF if missing.
fn load_message(path: &std::path::Path) -> std::io::Result<String> {
    let mut contents = std::fs::read_to_string(path)?
        .lines()
        .collect::<Vec<_>>()
        .join("\r\n");
    if !contents.ends_with("\r\n") {
        contents.push_str("\r\n");
    }
    Ok(contents)
}
