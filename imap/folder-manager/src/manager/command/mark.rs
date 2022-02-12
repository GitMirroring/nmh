//! functions implementing mark commands
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use managed_folders as nmf;
use nmf::command;
use nmh::{folder, message};

use crate::imap::{mailbox, Flag};
use crate::manager::pick::{
    check_for_all_or_unseen, pick_messages, write_sequences, LocalPicker, RemotePicker,
};
use crate::manager::{Error, Manager, ManagerParts, SelectedParts, State};
use crate::{recover_authenticated, recover_selected};

mod add;
pub use add::add;

mod delete;
pub use delete::delete;

// TODO Read Unseen-Sequence.

pub fn replace(
    manager: Manager,
    mut command: managed_folders::command::Mark,
) -> Result<Manager, Error> {
    // TODO Support other sequences; map them to flags?  Optionally?
    let need_unseen = check_for_all_or_unseen(&mut command.msgs);
    if need_unseen || command.sequences.contains(&"unseen") {
        mark_with_unseen(
            true,
            |mailbox_session, s, flags| mailbox_session.del_flags(s, flags),
            update_sequences_replacing_marked,
            manager,
            command.folder,
            command.msgs,
            command.sequences,
        )
    } else {
        Ok(mark_without_unseen(
            update_sequences_replacing_marked,
            manager,
            command.folder,
            command.msgs,
            command.sequences,
        )?)
    }
}

fn mark<MarkServer, MarkLocal>(
    mark_server: MarkServer,
    mark_local: MarkLocal,
    manager: Manager,
    mut command: command::Mark,
) -> Result<Manager, Error>
where
    MarkServer:
        Fn(mailbox::Session, &str, &[Flag]) -> Result<((), mailbox::Session), mailbox::Error>,
    MarkLocal: Fn(
        std::slice::Iter<(&str, &str)>,
        message::Set,
        message::Set,
        Vec<&str>,
    ) -> Result<Vec<(String, String)>, nmh::Error>,
{
    // TODO Support other sequences; map them to flags?  Optionally?
    let need_unseen = check_for_all_or_unseen(&mut command.msgs);
    if need_unseen || command.sequences.contains(&"unseen") {
        mark_with_unseen(
            false,
            mark_server,
            mark_local,
            manager,
            command.folder,
            command.msgs,
            command.sequences,
        )
    } else {
        Ok(mark_without_unseen(
            mark_local,
            manager,
            command.folder,
            command.msgs,
            command.sequences,
        )?)
    }
}

fn mark_with_unseen<MarkServer, MarkLocal>(
    replace: bool,
    mark_server: MarkServer,
    mark_local: MarkLocal,
    mut manager: Manager,
    folder_name: folder::Name,
    specs: Vec<&str>,
    mark_sequences: Vec<&str>,
) -> Result<Manager, Error>
where
    MarkServer:
        Fn(mailbox::Session, &str, &[Flag]) -> Result<((), mailbox::Session), mailbox::Error>,
    MarkLocal: Fn(
        std::slice::Iter<(&str, &str)>,
        message::Set,
        message::Set,
        Vec<&str>,
    ) -> Result<Vec<(String, String)>, nmh::Error>,
{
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

    let picker = RemotePicker::new(&mparts.fpm, selected.uid_validity, &folder_name)?;

    // SEARCH UNSEEN messages into unseen_uids.
    let (mailbox_session, selected_parts) = SelectedParts::destruct(selected);
    let (unseen_uids, mut mailbox_name, selected, mut mparts) = recover_selected!(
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
    let mut uids_to_add = Vec::<nmhimaptypes::Uid>::new();
    let unseen_messages: message::Set;
    {
        let picker_txn = picker.txn()?;
        // TODO to_message_numbers should return Builder?
        // TODO Rather than clone it, move our unseen_messages in and then take it back out later?
        let unseen_clone: message::Set = picker_txn.to_message_numbers(unseen_uids)?;
        let mut unseen_builder: message::set::Builder = unseen_clone.clone().to_builder();
        pick_messages(
            specs,
            &sequences,
            unseen_clone,
            picker_txn.cursor()?,
            |msgnum_uid| {
                let msgnum_i32: i32 = msgnum_uid.number.into();
                picked_messages.insert(msgnum_i32);
                // TODO move this check out
                if mark_sequences.contains(&"unseen") {
                    unseen_builder.remove(msgnum_i32);
                    uids_to_add.push(msgnum_uid.and);
                }
            },
        )?;
        unseen_messages = unseen_builder.build()?;
    }

    if uids_to_add.is_empty() {
        manager = mparts.selected(mailbox_name, selected);
    } else {
        // TODO Should this be a UidSet, and this below its Display impl?
        // TODO use UID ranges
        let s: String = uids_to_add
            .iter()
            .map(|u| u.to_string())
            .collect::<Vec<String>>()
            .join(",");
        let (mut mailbox_session, mut selected_parts) = SelectedParts::destruct(selected);
        if replace {
            // TODO hack!  Should instead make one `UID STORE 12 FLAGS (\Seen)` request but I backed myself into a corner.
            let uids = format!("1:{}", selected_parts.uid_next);
            let (_, new_mailbox_name, selected, new_mparts) = recover_selected!(
                mparts,
                mailbox_name,
                selected_parts,
                mailbox_session.add_flags(&uids, &[Flag::Seen])
            );
            mailbox_name = new_mailbox_name;
            mparts = new_mparts;
            let (new_mailbox_session, new_selected_parts) = SelectedParts::destruct(selected);
            mailbox_session = new_mailbox_session;
            selected_parts = new_selected_parts;
        }
        let (_, _, selected, mparts) = recover_selected!(
            mparts,
            mailbox_name,
            selected_parts,
            mark_server(mailbox_session, &s, &[Flag::Seen])
        );
        // CLOSE to persist the flag changes.
        manager = mparts.authenticated(selected.mailbox_session.close().map_err(nmh::Error::wrap)?);
    }

    write_sequences(
        seq_file,
        mark_local(
            sequences.iter(),
            picked_messages.build()?,
            unseen_messages,
            mark_sequences,
        )?,
    )?;
    Ok(manager)
}

fn mark_without_unseen<F>(
    mark_sequences: F,
    manager: Manager,
    folder_name: folder::Name,
    specs: Vec<&str>,
    sequences_to_mark: Vec<&str>,
) -> Result<Manager, nmh::Error>
where
    F: Fn(
        std::slice::Iter<(&str, &str)>,
        message::Set,
        message::Set,
        Vec<&str>,
    ) -> Result<Vec<(String, String)>, nmh::Error>,
{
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

    write_sequences(
        seq_file,
        mark_sequences(
            sequences.iter(),
            picked_messages.build()?,
            message::Set::builder().build()?,
            sequences_to_mark,
        )?,
    )?;

    Ok(manager)
}

fn update_sequences_replacing_marked(
    sequences: std::slice::Iter<(&str, &str)>,
    picked_messages: nmh::message::Set,
    unseen_messages: nmh::message::Set,
    mut mark_sequences: Vec<&str>,
) -> Result<Vec<(String, String)>, nmh::Error> {
    // TODO make nmh-picked configurable.  if user already configured Previous-Sequence, use that?
    let mut result = vec![("nmh-picked".to_string(), picked_messages.to_string())];
    if !unseen_messages.is_empty() {
        result.push(("unseen".to_string(), unseen_messages.to_string()));
    }
    for (name, value) in sequences {
        if *name == "nmh-picked" || *name == "unseen" {
            continue;
        }
        let mut marked = None;
        for (i, seq) in mark_sequences.iter().enumerate() {
            if seq == name {
                marked = Some(i);
                let mut builder = message::Set::builder();
                builder.append(&mut picked_messages.clone());
                let ranges = builder.build()?;
                if !ranges.is_empty() {
                    result.push((name.to_string(), ranges.to_string()));
                }
                break;
            }
        }
        if let Some(i) = marked {
            mark_sequences.remove(i);
        } else {
            result.push((name.to_string(), value.to_string()));
        }
    }
    for new_sequence in mark_sequences.iter() {
        result.push((new_sequence.to_string(), picked_messages.to_string()))
    }
    Ok(result)
}
