//! [pick] implements the message picking.
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use managed_folders as nmf;
use nmf::command;
use nmh::{folder, message};

use crate::imap::mailbox;
use crate::manager::pick::{
    check_for_all_or_unseen, pick_messages, write_sequences, LocalPicker, RemotePicker,
};
use crate::manager::{Error, Manager, ManagerParts, SelectedParts, State};
use crate::{recover_authenticated, recover_selected};

// TODO Read Unseen-Sequence.

pub fn pick(manager: Manager, mut command: command::Pick) -> Result<Manager, Error> {
    let need_unseen = check_for_all_or_unseen(&mut command.msgs);
    if need_unseen || command.need_unseen {
        pick_with_unseen(manager, command.folder, command.msgs)
    } else {
        Ok(pick_without_unseen(manager, command.folder, command.msgs)?)
    }
}

fn pick_without_unseen(
    manager: Manager,
    folder_name: folder::Name,
    specs: Vec<&str>,
) -> Result<Manager, nmh::Error> {
    let picker = LocalPicker::new(&manager.fpm, &folder_name)?;

    let seq_path = manager.fpm.seq_path(&folder_name);
    let mut seq_file = nmh::lock::ReadWrite::open_or_create(&seq_path)?;
    let mut seq_contents = String::new();
    let sequences = crate::manager::pick::read_sequences(&mut seq_contents, &mut seq_file)?;

    let mut picked_messages = message::Set::builder();
    pick_messages(
        specs,
        &sequences,
        message::Set::builder().build()?,
        picker.txn()?.cursor()?,
        |msgnum_and| {
            picked_messages.insert(msgnum_and.number.into());
        },
    )?;

    let unseen = message::Set::builder().build()?;
    write_sequences(
        seq_file,
        update_sequences(sequences.iter(), picked_messages.build()?, unseen),
    )?;

    Ok(manager)
}

// TODO dedup with mark_with_unseen
fn pick_with_unseen(
    mut manager: Manager,
    folder_name: folder::Name,
    specs: Vec<&str>,
) -> Result<Manager, Error> {
    // TODO Support other sequences; map them to flags?  Optionally?
    // 0. SEARCH UNSEEN if need_unseen
    let (state, mparts) = manager.destruct();
    let session = match state {
        State::Authenticated(session) => session,
        State::Selected(_, selected) => match selected.mailbox_session.close() {
            Err(e) => return Err(Error::unrecoverable(nmh::Error::wrap(e))),
            Ok(session) => {
                log::trace!("rmm CLOSEd into Authenticated state for SEARCH (TODO check first)");
                session
            }
        },
    };

    let mailbox_name: mailbox::Name = mparts.fmm.folder_name_to_mailbox(&folder_name)?;
    let (selected, mparts): (mailbox::Selected, ManagerParts) =
        recover_authenticated!(mparts, session.select(&mailbox_name));

    let picker = RemotePicker::new(&mparts.fpm, selected.uid_validity, &folder_name)?;

    // SEARCH UNSEEN messages into unseen_uids.
    let (mailbox_session, selected_parts) = SelectedParts::destruct(selected);
    let (unseen_uids, _, selected, mparts) = recover_selected!(
        mparts,
        mailbox_name,
        selected_parts,
        mailbox_session.search_unseen()
    );

    let seq_path = mparts.fpm.seq_path(&folder_name);
    let mut seq_file = nmh::lock::ReadWrite::open_or_create(&seq_path)?;
    let mut seq_contents = String::new();
    let sequences = crate::manager::pick::read_sequences(&mut seq_contents, &mut seq_file)?;

    let mut picked_messages = message::Set::builder();
    let unseen_messages: message::Set;
    {
        let picker_txn = picker.txn()?;
        unseen_messages = picker_txn.to_message_numbers(unseen_uids)?;
        pick_messages(
            specs,
            &sequences,
            // TODO Rather than clone it, move our unseen_messages in and then take it back out later?
            unseen_messages.clone(),
            picker_txn.cursor()?,
            |msgnum_and| {
                picked_messages.insert(msgnum_and.number.into());
            },
        )?;
    }

    // CLOSE to persist the flag changes.
    manager = mparts.authenticated(selected.mailbox_session.close().map_err(nmh::Error::wrap)?);

    write_sequences(
        seq_file,
        update_sequences(sequences.iter(), picked_messages.build()?, unseen_messages),
    )?;

    Ok(manager)
}

fn update_sequences<'a>(
    sequences: std::slice::Iter<(&'a str, &'a str)>,
    picked_messages: message::Set,
    unseen_messages: message::Set,
) -> Vec<(String, String)> {
    // TODO make nmh-picked configurable.  if user already configured Previous-Sequence, use that?
    let mut result = vec![("nmh-picked".to_string(), picked_messages.to_string())];
    if !unseen_messages.is_empty() {
        result.push(("unseen".to_string(), unseen_messages.to_string()));
    }
    for (name, value) in sequences {
        if *name == "nmh-picked" || *name == "unseen" {
            continue;
        }
        result.push((name.to_string(), value.to_string()));
    }
    result
}
