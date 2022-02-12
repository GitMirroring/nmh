//! Implements `mark -del`.
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use crate::manager::pick::parse_msgs;
use crate::manager::{Error, Manager};

pub fn delete(manager: Manager, command: managed_folders::command::Mark) -> Result<Manager, Error> {
    super::mark(
        |mailbox_session, s, flags| mailbox_session.add_flags(s, flags),
        update_sequences_deleting_marked,
        manager,
        command,
    )
}

fn update_sequences_deleting_marked(
    sequences: std::slice::Iter<(&str, &str)>,
    picked_messages: nmh::message::Set,
    unseen_messages: nmh::message::Set,
    mark_sequences: Vec<&str>,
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
        let mut marked = false;
        for mark_seq in &mark_sequences {
            if name == mark_seq {
                let mut ranges = parse_msgs(value)?;
                ranges = ranges.clone_without(&picked_messages);
                if !ranges.is_empty() {
                    result.push((name.to_string(), ranges.to_string()));
                }
                marked = true;
                break;
            }
        }
        if !marked {
            result.push((name.to_string(), value.to_string()));
        }
    }
    Ok(result)
}
