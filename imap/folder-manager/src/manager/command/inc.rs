//! [inc] implements the `inc` command.
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use log::{debug, trace};

use managed_folders as nmf;
use nmh::folder;
use nmhimapstore::{FolderPathMapper, FolderStore, ReadTransaction};
use nmhimaptypes::{uid, Uid};

use crate::imap::{mailbox, FetchResult, Mailbox, MessageResult};
use crate::manager::{store, Error, Manager, SelectedParts, State};
use crate::recover_selected;

/// Incorporate new mail and delete messages gone from server.
/// If `folder` maps to the root of the mailbox hierarchy we synchronize, inc it and all child mailboxes.
/// Else, inc only the specified mailbox.
pub fn inc(
    mut manager: Manager,
    response: &mut nmf::IncResponse,
    folder: &folder::Name,
) -> Result<Manager, Error> {
    let mailbox: mailbox::Name = manager.fmm.folder_name_to_mailbox(folder)?;
    trace!(
        "inc({}) root={} mb={}",
        folder,
        manager.fmm.mailbox_root,
        mailbox
    );
    if mailbox.as_str() != manager.fmm.mailbox_root {
        trace!("inc requested specific mailbox {}", mailbox);
        manager = inc_mailbox(manager, response, mailbox)?;
        return Ok(manager);
    }
    let mut mailboxes: Vec<Mailbox>;
    match manager.state {
        State::Authenticated(session) => {
            let (value, session) = match session.list(&manager.fmm.mailbox_root) {
                Err(e) => match e.recover() {
                    Err(e) => return Err(Error::unrecoverable(e)),
                    Ok((session, e)) => {
                        manager.state = State::Authenticated(session);
                        return Err(Error::recoverable(e, manager));
                    }
                },
                Ok(v) => v,
            };
            manager.state = State::Authenticated(session);
            mailboxes = value
        }
        State::Selected(mailbox_name, mut selected) => {
            match selected.mailbox_session.list(&manager.fmm.mailbox_root) {
                Err(recoverable) => match recoverable.recover() {
                    Err(e) => return Err(Error::unrecoverable(e)),
                    Ok((mailbox_session, e)) => {
                        selected.mailbox_session = mailbox_session;
                        manager.state = State::Selected(mailbox_name, selected);
                        return Err(Error::recoverable(e, manager));
                    }
                },
                Ok((value, mailbox_session)) => {
                    selected.mailbox_session = mailbox_session;
                    manager.state = State::Selected(mailbox_name, selected);
                    mailboxes = value
                }
            }
        }
    }
    mailboxes.sort();
    for mailbox in mailboxes {
        if !mailbox.selectable {
            trace!("inc {} not selectable", mailbox.name);
            // TODO if this is the mailbox named by `folder`, report error here.
            continue;
        }
        if !manager.cf.rules.included(mailbox.name.as_str()) {
            trace!("inc {} excluded by user", mailbox.name);
            continue;
        }
        trace!("inc {}", mailbox.name);
        manager = inc_mailbox(manager, response, mailbox.name)?;
    }
    Ok(manager)
}

fn inc_mailbox(
    manager: Manager,
    response: &mut nmf::IncResponse,
    mailbox_name: mailbox::Name,
) -> Result<Manager, Error> {
    let (state, mparts) = manager.destruct();
    let selected: mailbox::Selected = match state {
        State::Authenticated(session) => match session.select(&mailbox_name) {
            Err(recoverable) => match recoverable.recover() {
                Err(e) => return Err(Error::unrecoverable(e)),
                Ok((session, e)) => {
                    return Err(Error::recoverable(e, mparts.authenticated(session)));
                }
            },
            Ok(selected) => {
                trace!("inc SELECT {} from Authenticated", mailbox_name);
                selected
            }
        },
        State::Selected(selected_name, mut selected) => {
            if selected_name == mailbox_name {
                trace!("inc {} already Selected", mailbox_name);
                selected
            } else {
                match selected.mailbox_session.select(&mailbox_name) {
                    Err(recoverable) => match recoverable.recover() {
                        Err(e) => return Err(Error::unrecoverable(e)),
                        Ok((session, e)) => {
                            selected.mailbox_session = session;
                            return Err(Error::recoverable(
                                e,
                                mparts.selected(selected_name, selected),
                            ));
                        }
                    },
                    Ok(selected) => {
                        trace!(
                            "inc SELECT {} from Selected({})",
                            mailbox_name,
                            selected_name
                        );
                        selected
                    }
                }
            }
        }
    };

    let folder_name: folder::Name = mparts.fmm.mailbox_name_to_folder(mailbox_name.as_str())?;
    let mut store: FolderStore =
        store::open_or_create(&mparts.fpm, &folder_name, selected.uid_validity)?;

    // SEARCH all messages into uid_set.
    let (mailbox_session, selected_parts) = SelectedParts::destruct(selected);
    let (uid_set, mailbox_name, mut selected, mut mparts) = recover_selected!(
        mparts,
        mailbox_name,
        selected_parts,
        mailbox_session.search_all()
    );

    if selected.message_count > 0 {
        // TODO(rust-lang#71126): (selected, store) = fetch(...
        let result = fetch(
            store,
            response,
            selected,
            &mut mparts.buf,
            &uid_set,
            &mparts.cf,
            &mparts.fpm,
            &folder_name,
        )?;
        selected = result.0;
        store = result.1;
    }
    // TODO make deletion optional?  maybe have some option like inc -pick-delete that picks the
    //  messages to be deleted so you can scan, show, maybe even copy before deleting?
    delete(uid_set, store, selected.uid_next).map_err(|e| {
        nmh::Error::describe(
            e,
            format_args!("inc looking for messages to delete in {}", folder_name),
        )
    })?;
    Ok(mparts.selected(mailbox_name, selected))
}

/// Use [mailbox::Session::fetch] to fetch messages into `store`.
fn fetch(
    mut store: FolderStore,
    response: &mut nmf::IncResponse,
    mut selected: mailbox::Selected,
    buf: &mut [u8],
    uid_set: &uid::Set,
    cf: &crate::cf::Manager,
    fpm: &FolderPathMapper,
    folder_name: &folder::Name,
) -> Result<(mailbox::Selected, FolderStore), nmh::Error> {
    let mut appender = store
        .append(fpm, folder_name)
        .map_err(|e| nmh::Error::describe(e, format_args!("inc open {}", folder_name)))?;
    // This is not the same as appender.highest_uid as a
    // UID greater than that may have been allocated and then deleted before we
    // got here, and we don't want to waste resources attempting to
    // FETCH nothing from such a folder on every sync.
    if let Some(uidnext) = appender.uidnext {
        if uidnext == selected.uid_next {
            // covered by test-inc:'inc after inc finds no new mail'
            debug!("UIDNEXT hasn't changed from {}", uidnext);
            store = appender.close();
            return Ok((selected, store));
        }
    }

    let highest_uid_or_zero = appender.highest_uid.map(u32::from).unwrap_or(0);
    let mut uids_to_fetch = uid_set
        .iter()
        .skip_while(|uid| **uid <= highest_uid_or_zero);

    let mut result: FetchResult = selected
        .mailbox_session
        .fetch(cf.max_fetch_messages_in_flight, &mut uids_to_fetch)?;
    let mailbox_session: mailbox::Session = loop {
        match result {
            FetchResult::Message(uid, seen, mut message_reader) => {
                trace!("inc receiving uid={} seen={}", uid, seen,);
                let mut writer = appender.append(uid).map_err(|e| {
                    nmh::Error::describe(e, format_args!("inc append message to {}", folder_name))
                })?;
                result = loop {
                    match message_reader.read(buf) {
                        Err(e) => {
                            return Err(e);
                        }
                        Ok(MessageResult::Reading(bytes_read, new_reader)) => {
                            // This is not very sophisticated.  It just drops any CR preceding LF.
                            // But that's what popsbr.c does, so at least we're consistent.
                            let f = |e| {
                                nmh::Error::describe(
                                    e,
                                    format_args!("inc write to message file in {}", folder_name),
                                )
                            };
                            let mut i = 0;
                            while i < bytes_read {
                                if let Some(mut lf) =
                                    buf[i..bytes_read].iter().position(|c| *c == 10)
                                {
                                    lf += i;
                                    let next_i = lf + 1;
                                    if lf > i && buf[lf - 1] == 13 {
                                        lf -= 1;
                                        buf[lf] = 10;
                                    }
                                    writer.write_all(&buf[i..lf + 1]).map_err(f)?;
                                    i = next_i;
                                } else {
                                    writer.write_all(&buf[i..bytes_read]).map_err(f)?;
                                    break;
                                }
                            }
                            message_reader = new_reader;
                        }
                        Ok(MessageResult::Done(r)) => break r,
                    }
                };
                let (msgnum, new_appender) = writer.close().map_err(|e| {
                    nmh::Error::describe(
                        e,
                        format_args!("inc close message file in {}", folder_name),
                    )
                })?;
                appender = new_appender;
                response.message(folder_name, msgnum, !seen)?;
            }
            FetchResult::Done(session) => break session,
        }
    };
    // TODO Don't write uidnext unless it changed.
    store = appender.close();
    let uidnext = selected.uid_next;
    store.write_uidnext(uidnext).map_err(|e| {
        nmh::Error::describe(
            e,
            format_args!("inc store UIDNEXT={} in {}", uidnext, folder_name),
        )
    })?;
    selected.mailbox_session = mailbox_session;
    Ok((selected, store))
}

/// Delete `uid_set` from `store`, as they are gone from the server.
fn delete(uid_set: uid::Set, mut store: FolderStore, uidnext: Uid) -> Result<(), nmh::Error> {
    let mut txn = store.write_transaction()?;
    let mut delete_items = Vec::<(Uid, nmh::message::Number)>::new();
    let uid2msg_iter = txn.uid_to_message_number_cursor()?;
    for result in uid2msg_iter {
        let (uid, msgnum) = result?;
        let uid_u32: u32 = uid.into();
        if uid_u32 >= uidnext.into() {
            break;
        }
        if uid_set.contains(uid_u32) {
            trace!("inc NOT deleting msg={} uid={}", msgnum, uid);
        } else {
            debug!("inc deleting msg={} uid={}", msgnum, uid);
            delete_items.push((uid, msgnum));
        }
    }
    for (uid, msgnum) in &delete_items {
        txn.delete_message(*msgnum, *uid)?;
    }
    store = txn.commit()?;
    for (_, msgnum) in &delete_items {
        let path: std::path::PathBuf = store.folder_path.join(msgnum.to_string());
        if let Err(e) = std::fs::remove_file(&path) {
            match e.kind() {
                std::io::ErrorKind::NotFound => {}
                _ => return Err(nmh::Error::describe(e, format_args!("unlink({:?})", path))),
            }
        }
    }
    Ok(())
}
