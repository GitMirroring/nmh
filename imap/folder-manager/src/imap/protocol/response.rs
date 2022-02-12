//! Models of IMAP response data used by the high-level [crate::imap::Session].
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::collections::BTreeSet;

use nmhimaptypes::{uid, Uid, UidValidity};

/// A server greeting returned by [super::read_greeting].
#[derive(Debug)]
pub enum Greeting {
    Ok(ResponseCode),
    PreAuth(ResponseCode),
}

/// RFC 3501 7. Server Responses says server responses are in three forms:
/// - status responses
/// - server data
/// - command continuation request
///   Status responses can be tagged or untagged.
///   Tagged status responses indicate the completion result (OK, NO, or BAD
///   status) of a client command, and have a tag matching the command.
#[derive(Debug)]
pub enum Response {
    ServerData(ServerData),
    UntaggedStatus(Status /*, parsed response bits */),
    // (tag, Status)
    TaggedStatus(String, Status),
    //Bye(&str),
}

//   Server data are untagged.
pub enum ServerData {
    Unknown,
    /// the server's current capabilities, which may vary from state to state
    Capability(Capabilities),
    /// the number of messages existing in the mailbox the response pertains to
    Exists(u32),
    Fetch(Vec<Fetch>),
    /// (mailbox name, flags)
    List(String, String),
    ESearch(uid::Set),
    Search(uid::Set),
}

impl std::fmt::Debug for ServerData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ServerData::Unknown => f.debug_tuple("Unknown").finish(),
            ServerData::Capability(cap) => f.debug_tuple("Capability").field(cap).finish(),
            ServerData::Exists(n) => f.debug_tuple("ServerData::Exists").field(n).finish(),
            ServerData::Fetch(_) => f.debug_tuple("ServerData::Fetch").finish(),
            ServerData::List(mailbox_name, flags) => f
                .debug_tuple("List")
                .field(mailbox_name)
                .field(flags)
                .finish(),
            ServerData::ESearch(set) => f.debug_tuple("ESearch").field(set).finish(),
            ServerData::Search(set) => f.debug_tuple("Search").field(set).finish(),
        }
    }
}

/// A capability offered by a server.
#[derive(Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum Capability {
    /// RFC 3501 - IMAP4rev1
    Auth(nmh::netsec::sasl::Mechanism),
    /// RFC 4731 - SEARCH results in sequence-set syntax
    ESearch,
    /// RFC 3501 - IMAP4rev1
    IMAP4Rev1,
    /// RFC 3501 - IMAP4rev1
    StartTLS,
    /// RFC 4959 - SASL Initial Client Response
    SASLIR,
    /// RFC 4315 - UIDPLUS
    UIDPlus,
    Unknown(String),
}

/// Part of a [crate::imap::FetchResult] operation.
#[derive(Debug)]
pub enum Fetch {
    /// Whether this message has the `\Seen` flag (only flag we care about right now).
    Flags(bool),
    Uid(Uid),
}

#[derive(Debug)]
pub enum Status {
    Ok(ResponseCode),
    No(ResponseCode, String),
    Bad(ResponseCode, String),
}

// TODO
// Status responses we care about:
// [ALERT text...] - display 'text...' to user
// [BADCHARSET ...] - internal error; crash and log
// [PARSE text...] - display 'text...' and skip this message (TODO can we test this?)
// [PERMANENTFLAGS (... \* ...)] - look for '\*' to for keywords
// [READ-ONLY]
// [READ-WRITE]
#[derive(Debug)]
pub enum ResponseCode {
    /// used for both unknown response code and no response code at all because we don't need to distinguish those cases.
    Unknown,
    AppendUid(UidValidity, Uid),
    Capability(Capabilities),
    CopyUid(UidValidity, Uid),
    UidNext(Uid),
    UidValidity(UidValidity),
}

/// Set of [Capability]s a server offers.
pub struct Capabilities(BTreeSet<Capability>);

impl Capabilities {
    /// Return true if `capability` is in this set.
    pub fn has(&self, capability: Capability) -> bool {
        self.0.contains(&capability)
    }

    pub fn iter(&self) -> std::collections::btree_set::Iter<Capability> {
        self.0.iter()
    }
}

impl From<BTreeSet<Capability>> for Capabilities {
    fn from(set: BTreeSet<Capability>) -> Self {
        Self(set)
    }
}

impl std::fmt::Debug for Capabilities {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.0.iter().filter(|c| {
                // Only including known capabilities for less verbose debug output.
                !matches!(c, Capability::Unknown(_))
            }))
            .finish()
    }
}
