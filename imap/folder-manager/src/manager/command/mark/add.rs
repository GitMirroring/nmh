//! Implements `mark -add`.
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use crate::manager::pick::parse_msgs_to_builder;
use crate::manager::{Error, Manager};

pub fn add(manager: Manager, command: managed_folders::command::Mark) -> Result<Manager, Error> {
    super::mark(
        |mailbox_session, s, flags| mailbox_session.del_flags(s, flags),
        update_sequences_adding_marked,
        manager,
        command,
    )
}

fn update_sequences_adding_marked(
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
                let mut ranges = parse_msgs_to_builder(value)?;
                ranges.append(&mut picked_messages.clone());
                let ranges = ranges.build()?;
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
