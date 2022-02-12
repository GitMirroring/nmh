//! IMAP
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.
//!
//! RFC 3501 defines these states:
//! - 3.1.    `Not Authenticated State`
//!   We start here.  Use [auth::login] to move to...
//! - 3.2.    `Authenticated State`
//!   Modeled by [Session].
//! - 3.3.    `Selected State`
//!   Modeled by [mailbox::Session].
//!   Entered via [Session::select].
//!   Return to `Authenticated State` with [mailbox::Session::close].
//! - 3.4.    `Logout State`
//!   Entered when we say `LOGOUT` in `Drop` or server says `BYE`.  Either way, we
//!   close the connection in `Drop`.

pub mod auth;
pub mod mailbox;
mod protocol;
mod session;

pub use session::{Error, FetchResult, MessageReader, MessageResult, Session};

pub enum Flag {
    /// `\Deleted`
    Deleted,
    /// `\Draft`
    Draft,
    /// `\Seen`
    Seen,
    // Custom(String) ?
}

impl std::fmt::Display for Flag {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Deleted => "\\Deleted",
            Self::Draft => "\\Draft",
            Self::Seen => "\\Seen",
        })
    }
}

/// Returned by [Session::list].
#[derive(Eq, Ord, PartialEq, PartialOrd)]
pub struct Mailbox {
    pub name: mailbox::Name,
    /// Whether [Session::select] and [mailbox::Session::select] will work with this mailbox.
    pub selectable: bool,
}
