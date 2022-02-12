//! folder manager [Message] writing
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::convert::TryInto;

use crate::Message;

// enough to hold u32::MAX - 4294967295 ought to be enough for anybody
const LEN_BASE: &str = "len:          \n";

pub fn write(message: &Message) -> Vec<u8> {
    let mut len = LEN_BASE.len();
    let mut s = LEN_BASE.to_owned();
    for (name, value) in message.iter() {
        // + 2 for ':' and '\n'
        len += name.len() + value.len() + 2;
        s.push_str(name);
        s.push_str(":");
        s.push_str(value);
        s.push_str("\n");
    }
    let len_u32: u32 = len.try_into().expect("4294967295 ought to be enough for anybody");
    // We already had a beautifully-sized buffer into which to write this but oh well.
    // If profiling shows a problem, we'll look at it.
    let len_string = len_u32.to_string();
    let mut bytes: Vec<u8> = s.into();
    bytes[4..4 + len_string.len()].clone_from_slice(len_string.as_bytes());
    bytes
}

#[cfg(test)]
mod tests;
