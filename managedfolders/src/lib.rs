//! poor man's components parser
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use nmh::Error;

pub mod command;

mod components;
mod protocol;

pub use components::Components;
pub use protocol::message::Message;
pub use protocol::{close_with_error, Command, EmptyResponse, FolderManagerProtocol, IncResponse};

// see TODO on Components
/// Primitive m_getfld2 replacement.  Doesn't even support line folding or missing final newline.
pub fn parse_components(message: &str) -> Result<Components> {
    let mut result = Components::new();
    let mut i = 0;
    while i < message.len() {
        let msg_start = i;
        let name_end = i + match message[i..].find(':') {
            None => todo!(
                "error missing colon in component name starting at {}",
                msg_start
            ),
            Some(index) => index,
        };
        i = name_end + 1;
        while &message[i..i + 1] == " " {
            i += 1;
        }
        let value_end = i + match &message[i..].find('\n') {
            None => todo!("error missing newline in {}", &message[msg_start..]),
            Some(index) => index,
        };
        result.push((&message[msg_start..name_end], &message[i..value_end]));
        i = value_end + 1;
    }
    Ok(result)
}

type Result<T> = std::result::Result<T, Error>;
