//! [rmm] implements message removal.
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use nmhimapstore::ReadTransaction as _;

use managed_folders as nmf;
use nmf::command;
use nmh::{folder, message};

use crate::imap::{mailbox, Flag};
use crate::manager::pick::{check_for_all_or_unseen, pick_messages};
use crate::manager::{Error, Manager, ManagerParts, SelectedParts, State};
use crate::{recover_authenticated, recover_selected};
use nmhimapstore::MessageNumberAnd;
use nmhimaptypes::{uid, Uid};

// TODO Read Unseen-Sequence.

pub fn rmm(manager: Manager, mut command: command::Rmm) -> Result<Manager, Error> {
    if check_for_all_or_unseen(&mut command.msgs) {
        todo!("rmm unseen?  ought to support that at some point...")
    } else {
        Ok(rmm_without_unseen(manager, command.folder, command.msgs)?)
    }
}
use crate::manager::store;

fn rmm_without_unseen(
    mut manager: Manager,
    folder_name: folder::Name,
    specs: Vec<&str>,
) -> Result<Manager, Error> {
    let (state, mparts) = manager.destruct();
    let session = match state {
        State::Authenticated(session) => session,
        State::Selected(_, selected) => match selected.mailbox_session.close() {
            Err(e) => return Err(Error::unrecoverable(nmh::Error::wrap(e))),
            Ok(session) => {
                log::trace!("rmm CLOSEd into Authenticated state for STORE (TODO check first)");
                session
            }
        },
    };

    let mailbox_name: mailbox::Name = mparts.fmm.folder_name_to_mailbox(&folder_name)?;
    let (selected, mparts): (mailbox::Selected, ManagerParts) =
        recover_authenticated!(mparts, session.select(&mailbox_name));

    let store = store::open(&mparts.fpm, &folder_name, selected.uid_validity)?;
    let mut txn = store.write_transaction()?;

    let seq_path: std::path::PathBuf = mparts.fpm.seq_path(&folder_name);
    let seq_contents: String;
    match std::fs::read_to_string(&seq_path) {
        Err(e) => match e.kind() {
            std::io::ErrorKind::NotFound => seq_contents = String::new(),
            _ => {
                return Err(Error::unrecoverable(nmh::Error::describe(
                    e,
                    format_args!("unlink({})", seq_path.display()),
                )))
            }
        },
        Ok(s) => seq_contents = s,
    }

    let sequences = nmf::parse_components(&seq_contents)
        .map_err(|e| nmh::Error::describe(e, format_args!("{}", seq_path.display())))?;

    let mut picked_messages: Vec<MessageNumberAnd<Uid>> = vec![];
    let mut uids = uid::Set::new();
    pick_messages(
        specs,
        &sequences,
        message::Set::builder().build()?,
        txn.message_number_to_uid_cursor()?,
        |msgnum_and| {
            picked_messages.push(msgnum_and);
            uids.insert(msgnum_and.and.into());
        },
    )?;

    // 2. STORE + EXPUNGE on deleting all UIDs
    // TODO Should this be a UidSet, and this below its Display impl?
    // TODO use UID ranges
    let uids: String = uids
        .iter()
        .map(|u| u.to_string())
        .collect::<Vec<String>>()
        .join(",");
    let (mailbox_session, selected_parts) = SelectedParts::destruct(selected);
    let (_, _, selected, mparts) = recover_selected!(
        mparts,
        mailbox_name,
        selected_parts,
        mailbox_session.add_flags(&uids, &[Flag::Deleted])
    );
    // If we crash here, nothing is deleted, unless server has some auto-expunge, in which case see below.
    // TODO EXPUNGE rather than CLOSE
    manager = mparts.authenticated(selected.mailbox_session.close().map_err(nmh::Error::wrap)?);

    // If we crash after expunge, the next inc will delete the messages locally; deleting them here
    // is but an optimization.

    for msg_uid in picked_messages {
        txn.delete(msg_uid)?;
    }
    txn.commit()?;

    Ok(manager)
}
